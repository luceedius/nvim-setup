local M = {}

---@class kit.BridgeClient
---@field private native table
---@field private pending table<integer, fun(ok: boolean, value: any)>
local Client = {}
Client.__index = Client

--- Runs native `fn_name(...)` on the worker pool; `cb` fires on the main loop.
--- The last argument is the callback. Returns the job id.
function Client:call(fn_name, ...)
  local args = { ... }
  local n = select('#', ...)
  local cb = args[n]
  assert(type(cb) == 'function', 'kit.bridge: last argument must be a callback')
  args[n] = nil
  local id = self.native[fn_name](unpack(args, 1, n - 1))
  self.pending[id] = cb
  return id
end

function Client:_drain()
  for _, c in ipairs(self.native.poll()) do
    local cb = self.pending[c.id]
    if c.cancelled then
      -- A superseded keyed job: it never completes, so only free its slot.
      self.pending[c.id] = nil
    elseif cb then
      self.pending[c.id] = nil
      -- Isolated, so one failing callback can't drop the rest of the batch.
      local ok, err
      if c.ok then
        ok, err = pcall(cb, true, c.value)
      else
        ok, err = pcall(cb, false, c.err)
      end
      if not ok then vim.notify(('kit.bridge: callback failed: %s'):format(err), vim.log.levels.WARN) end
    end
  end
end

-- Number of calls still waiting for a completion; a test hook.
function Client:_pending_count()
  local n = 0
  for _ in pairs(self.pending) do n = n + 1 end
  return n
end

local clients = {}

--- Returns the one client for `native`; attaching again must not reopen its wake fd.
---@return kit.BridgeClient
function M.attach(native)
  if clients[native] then return clients[native] end
  local self = setmetatable({ native = native, pending = {} }, Client)
  local pipe = assert(vim.uv.new_pipe(false))
  assert(pipe:open(native.wake_fd()))
  local scheduled = false
  pipe:read_start(function(err, data)
    if err or not data then
      -- No more wake-ups means no more results: say so once rather than freeze silently.
      if not self.read_failed then
        self.read_failed = true
        vim.schedule(function()
          vim.notify(('kit.bridge: wake pipe %s; native results stop arriving'):format(err or 'closed'),
            vim.log.levels.WARN)
        end)
      end
      return
    end
    if not scheduled then
      scheduled = true
      vim.schedule(function()
        scheduled = false
        self:_drain()
      end)
    end
  end)
  self.pipe = pipe
  clients[native] = self
  return self
end

return M
