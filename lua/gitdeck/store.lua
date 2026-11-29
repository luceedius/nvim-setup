-- The workspace snapshot: the repo list from the native module, refreshed as a
-- whole or one repo at a time, plus the mutations that change it.
local M = {}

---@class gitdeck.Store
---@field client kit.BridgeClient
---@field root string
---@field list table[] repos in display order
---@field loaded boolean whether a workspace scan has completed yet
---@field scan_error? string why the scans failed while none has completed yet
---@field listeners fun()[]
---@field seq integer request counter, shared by every request kind
---@field applied table<string, integer> per request key, the seq of the newest applied result
---@field queues table<string, table[]> per repo path, pending mutations; the head is running
local Store = {}
Store.__index = Store

---@param client kit.BridgeClient
---@param root string
---@return gitdeck.Store
function M.new(client, root)
  return setmetatable(
    { client = client, root = root, list = {}, loaded = false, listeners = {}, seq = 0, applied = {}, queues = {} }, Store)
end

-- Every listener runs even when one raises: a skipped one could be the watcher sync.
function Store:_emit()
  for _, fn in ipairs(self.listeners) do
    local ok, err = pcall(fn)
    if not ok then vim.notify(('gitdeck: change listener failed: %s'):format(err), vim.log.levels.WARN) end
  end
end

-- Calls native `fn(...)` and passes a successful result to `apply`, unless a
-- newer request under the same `key` was applied first (a superseded job can
-- still complete). A failure is reported, then passed to `fail` if given.
function Store:_request(key, fn, apply, fail, ...)
  self.seq = self.seq + 1
  local seq = self.seq
  local args = { n = select('#', ...), ... }
  args[args.n + 1] = function(ok, value)
    if seq < (self.applied[key] or 0) then return end
    if not ok then
      vim.notify(('gitdeck: %s failed: %s'):format(fn, value), vim.log.levels.WARN)
      if fail then fail(value) end
      return
    end
    self.applied[key] = seq
    apply(value, seq)
  end
  self.client:call(fn, unpack(args, 1, args.n + 1))
end

function Store:refresh_all()
  self:_request('workspace', 'workspace', function(repos, seq)
    -- A repo refreshed after this scan started (e.g. after a mutation) is newer; keep it.
    local current = {}
    for _, r in ipairs(self.list) do current[r.path] = r end
    for i, r in ipairs(repos) do
      if current[r.path] and (self.applied['repo:' .. r.path] or 0) > seq then repos[i] = current[r.path] end
    end
    self.list, self.loaded, self.scan_error = repos, true, nil
    self:_emit()
  end, function(err)
    -- Without any scan the pane would say Loading… forever.
    if not self.loaded then
      self.scan_error = err
      self:_emit()
    end
  end, self.root)
end

---@param path string
function Store:refresh_repo(path)
  local parent
  for _, r in ipairs(self.list) do
    if r.path == path then parent = r.parent end
  end
  self:_request('repo:' .. path, 'repo', function(repo, seq)
    -- A scan issued after this request already holds newer data for the repo.
    if seq < (self.applied.workspace or 0) then return end
    for i, r in ipairs(self.list) do
      if r.path == path then
        self.list[i] = repo
        self:_emit()
        return
      end
    end
  end, nil, path, parent)
end

---@return table[]
function Store:repos() return self.list end

-- The innermost repo containing `file`, so a submodule wins over its parent.
---@param file string absolute path
---@return table|nil
function Store:repo_for_file(file)
  local best
  for _, r in ipairs(self.list) do
    if (file == r.path or vim.startswith(file, r.path .. '/')) and (not best or #r.path > #best.path) then
      best = r
    end
  end
  return best
end

-- Mutations of one repo run one at a time: concurrent git writes would
-- collide on its index.lock.
---@param op 'stage'|'unstage'|'discard'
---@param repo table
---@param paths string[] for discard, the tracked paths only
---@param untracked? string[] discard only: paths to delete
function Store:mutate(op, repo, paths, untracked)
  local queue = self.queues[repo.path] or {}
  self.queues[repo.path] = queue
  queue[#queue + 1] = { op = op, paths = paths, untracked = untracked }
  if #queue == 1 then self:_run_mutation(repo.path) end
end

-- Runs the head of `path`'s queue. A call that raises synchronously counts as
-- a failure, so the queue always advances.
function Store:_run_mutation(path)
  local queue = self.queues[path]
  local m = queue[1]
  local function done(ok, err)
    if ok then
      ok, err = pcall(self.refresh_repo, self, path)
      if not ok then vim.notify(('gitdeck: refresh failed: %s'):format(err), vim.log.levels.WARN) end
    else
      vim.notify(('gitdeck: %s failed: %s'):format(m.op, err), vim.log.levels.WARN)
    end
    table.remove(queue, 1)
    if #queue > 0 then
      self:_run_mutation(path)
    else
      self.queues[path] = nil
    end
  end
  local ok, err = pcall(function()
    if m.op == 'discard' then
      self.client:call(m.op, path, m.paths, m.untracked or {}, done)
    else
      self.client:call(m.op, path, m.paths, done)
    end
  end)
  if not ok then done(false, err) end
end

---@param fn fun()
function Store:on_change(fn)
  self.listeners[#self.listeners + 1] = fn
end

return M
