local launch_cwd = vim.uv.cwd()

local function repo_root(filename)
  return vim.fs.root(filename, { '.git' }) or vim.uv.cwd()
end

local function split_env_list(value)
  local items = {}
  if not value or value == '' then
    return items
  end

  for item in string.gmatch(value, '([^:]+)') do
    table.insert(items, item)
  end

  return items
end

local function workspace_root(filename)
  if #split_env_list(vim.env.RA_LINKED_PROJECTS) > 0 then
    return launch_cwd
  end

  return repo_root(filename)
end

local function to_linked_project(item)
  local path = item
  if not vim.startswith(path, '/') then
    path = vim.fs.joinpath(launch_cwd, path)
  end

  if not vim.endswith(path, 'Cargo.toml') then
    path = vim.fs.joinpath(path, 'Cargo.toml')
  end

  return vim.fs.normalize(path)
end

local function env_number(name)
  local value = tonumber(vim.env[name])
  if value and value > 0 then
    return value
  end

  return nil
end

-- rust-analyzer is started by hand, and at most this many repositories stay
-- loaded in it. rustaceanvim keeps a single server and adds each new repository
-- to it as a workspace folder, so the cap works on workspace folders.
local MAX_LOADED_ROOTS = 2

local function ra_clients()
  return vim.lsp.get_clients({ name = 'rust-analyzer' })
end

-- Repositories loaded in rust-analyzer, oldest first.
local load_order = {}

local function loaded_roots()
  local live = {}
  for _, client in ipairs(ra_clients()) do
    for _, folder in ipairs(client.workspace_folders or {}) do
      live[folder.name] = true
    end
  end

  local kept = {}
  for _, root in ipairs(load_order) do
    if live[root] then
      table.insert(kept, root)
      live[root] = nil
    end
  end
  for root in pairs(live) do
    table.insert(kept, root)
  end

  load_order = kept
  return load_order
end

local function buf_root(bufnr)
  local name = vim.api.nvim_buf_get_name(bufnr)
  if name == '' or #vim.bo[bufnr].buftype > 0 then
    return nil
  end

  return workspace_root(name)
end

-- Removes a repository from rust-analyzer and detaches its buffers.
local function unload_root(root)
  local folder = { uri = vim.uri_from_fname(root), name = root }
  for _, client in ipairs(ra_clients()) do
    client:notify('workspace/didChangeWorkspaceFolders', {
      event = { added = {}, removed = { folder } },
    })
    client.workspace_folders = vim.tbl_filter(function(item)
      return item.name ~= root
    end, client.workspace_folders or {})

    for bufnr in pairs(client.attached_buffers) do
      if buf_root(bufnr) == root then
        vim.lsp.buf_detach_client(bufnr, client.id)
      end
    end
  end
end

local function start_rust_lsp()
  local bufnr = vim.api.nvim_get_current_buf()
  local root = buf_root(bufnr)
  if not root then
    vim.notify('rust-analyzer: this buffer has no file path', vim.log.levels.WARN)
    return
  end

  local roots = loaded_roots()
  if not vim.tbl_contains(roots, root) then
    while #roots >= MAX_LOADED_ROOTS do
      local oldest = table.remove(roots, 1)
      unload_root(oldest)
      vim.notify('rust-analyzer: unloaded ' .. oldest, vim.log.levels.INFO)
    end
  end

  require('rustaceanvim.lsp').start(bufnr)
end

local function stop_rust_lsp()
  local clients = ra_clients()
  for _, client in ipairs(clients) do
    client:stop()
  end
  load_order = {}
  vim.notify(#clients > 0 and 'rust-analyzer: stopped' or 'rust-analyzer: not running', vim.log.levels.INFO)
end

-- Runs rust-analyzer, and the cargo and rustc processes that it starts, at a
-- lower priority so that the machine stays cool and the editor stays responsive.
local function server_cmd()
  local server = vim.fn.exepath('rust-analyzer')
  local logfile = require('rustaceanvim.config.internal').server.logfile
  local cmd = { server ~= '' and server or 'rust-analyzer', '--log-file', logfile }

  if vim.fn.has('mac') == 1 then
    return vim.list_extend({ 'taskpolicy', '-c', 'utility' }, cmd)
  end

  return vim.list_extend({ 'nice', '-n', '10' }, cmd)
end

vim.g.rustaceanvim = function()
  local linked_projects = {}
  for _, item in ipairs(split_env_list(vim.env.RA_LINKED_PROJECTS)) do
    table.insert(linked_projects, to_linked_project(item))
  end

  local ok, cmp_nvim_lsp = pcall(require, 'cmp_nvim_lsp')
  local capabilities = ok and cmp_nvim_lsp.default_capabilities() or nil

  local rust_analyzer = {
    checkOnSave = false,
    check = {
      workspace = false,
      allTargets = false,
    },
    cargo = {
      allTargets = false,
      targetDir = true,
      features = {},
      -- Do not rerun `cargo metadata` when Cargo.toml or Cargo.lock changes
      -- (a branch switch, `cargo add`). Use `:RustLsp reloadWorkspace` instead.
      autoreload = false,
    },
    procMacro = {
      enable = true,
    },
    -- Cache priming warms every crate at startup, which costs a lot of CPU and
    -- RAM. It is off unless RA_CACHE_PRIMING_THREADS is set.
    cachePriming = {
      enable = env_number('RA_CACHE_PRIMING_THREADS') ~= nil,
      numThreads = env_number('RA_CACHE_PRIMING_THREADS'),
    },
    numThreads = env_number('RA_NUM_THREADS') or 4,
    lens = { enable = false },
    -- Syntax trees kept in memory. The server default is 128.
    lru = { capacity = 64 },
    files = {
      exclude = {
        'target',
        'target-ra',
        '.git',
        'node_modules',
        'tmp',
        'generated',
      },
    },
    diagnostics = {
      experimental = { enable = false },
      styleLints = { enable = false },
    },
  }

  if #linked_projects > 0 then
    rust_analyzer.linkedProjects = linked_projects
  end

  return {
    server = {
      cmd = server_cmd,
      -- Started by hand with <leader>ls. Files in a repository that is already
      -- loaded attach on their own.
      auto_attach = function(bufnr)
        local root = buf_root(bufnr)
        return root ~= nil and vim.tbl_contains(loaded_roots(), root)
      end,
      capabilities = capabilities,
      root_dir = function(filename)
        return workspace_root(filename)
      end,
      standalone = false,
      default_settings = {
        ['rust-analyzer'] = rust_analyzer,
      },
    },
  }
end

-- The shared <leader>l keys (see lua/config/lang.lua) call these in Rust buffers.
require('config.lang').register('rust', {
  start = start_rust_lsp,
  stop = stop_rust_lsp,
  check = function()
    vim.cmd.RustLsp({ 'flyCheck', 'run' })
  end,
  cancel = function()
    vim.cmd.RustLsp({ 'flyCheck', 'cancel' })
  end,
  extras = {
    {
      label = 'Reload workspace',
      run = function()
        vim.cmd.RustLsp('reloadWorkspace')
      end,
    },
  },
})
