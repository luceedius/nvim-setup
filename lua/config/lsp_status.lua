-- Lualine component for the language servers attached to the current buffer.
-- It returns an empty string when no server is attached, shows the active
-- work-done progress while a server is busy, and "running" when it is idle.
local M = {}

-- client_id -> token -> { title, message, percentage }
local progress = {}

local function prune_dead_clients()
  local live = {}
  for _, client in ipairs(vim.lsp.get_clients()) do
    live[client.id] = true
  end
  for client_id in pairs(progress) do
    if not live[client_id] then
      progress[client_id] = nil
    end
  end
end

local function on_progress(ev)
  local value = ev.data.params.value
  if type(value) ~= 'table' or type(value.kind) ~= 'string' then
    return
  end

  local client_id = ev.data.client_id
  local token = ev.data.params.token
  local entries = progress[client_id] or {}
  progress[client_id] = entries

  if value.kind == 'begin' then
    entries[token] = {
      title = value.title or 'working',
      message = value.message,
      percentage = value.percentage,
    }
  elseif value.kind == 'report' then
    local entry = entries[token] or { title = 'working' }
    entry.title = value.title or entry.title
    entry.message = value.message or entry.message
    entry.percentage = value.percentage or entry.percentage
    entries[token] = entry
  elseif value.kind == 'end' then
    entries[token] = nil
  end
end

local function format_entry(entry)
  local text = entry.title
  if type(entry.percentage) == 'number' then
    text = text .. string.format(' %d%%', math.floor(entry.percentage))
  end
  if entry.message and entry.message ~= '' then
    text = text .. ' (' .. entry.message .. ')'
  end
  return text
end

function M.status()
  prune_dead_clients()

  local clients = vim.lsp.get_clients({ bufnr = vim.api.nvim_get_current_buf() })
  if #clients == 0 then
    return ''
  end

  local parts = {}
  for _, client in ipairs(clients) do
    local active = {}
    for _, entry in pairs(progress[client.id] or {}) do
      table.insert(active, format_entry(entry))
    end
    if #active == 0 then
      table.insert(active, 'running')
    end
    table.sort(active)
    table.insert(parts, client.name .. ': ' .. table.concat(active, ', '))
  end

  return table.concat(parts, ' · ')
end

function M.setup()
  local group = vim.api.nvim_create_augroup('config_lsp_status', { clear = true })

  vim.api.nvim_create_autocmd('LspProgress', {
    group = group,
    callback = function(ev)
      on_progress(ev)
      vim.cmd('redrawstatus')
    end,
  })

  vim.api.nvim_create_autocmd({ 'LspAttach', 'LspDetach' }, {
    group = group,
    callback = function()
      vim.cmd('redrawstatus')
    end,
  })
end

return M
