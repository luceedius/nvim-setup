-- One set of language keys for every filetype.
--
-- The keys live under <leader>l and are mapped once, in keymaps.lua. Each key
-- runs an action. A language can register its own version of an action. When
-- it has none, the key uses a default or says that nothing is configured.
--
--   start    start the language server       (default: attach the enabled servers)
--   stop     stop the language server        (default: :lsp stop)
--   check    run a check on request          (no default)
--   cancel   cancel a running check          (no default)
--   extras   a list of { label, run } items  (opened by <leader>le)
--
-- Formatting, rename and code action work the same in every language, so they
-- are not handled here. <leader>lf uses conform, and the other two use the LSP.
local M = {}

local handlers = {}

--- Adds or replaces the actions of a filetype.
function M.register(filetype, actions)
  handlers[filetype] = vim.tbl_extend('force', handlers[filetype] or {}, actions)
end

local function notify(message)
  vim.notify(message, vim.log.levels.INFO)
end

local defaults = {
  -- `:lsp restart` and `:lsp enable` do not start a server that was stopped.
  -- Firing FileType again makes vim.lsp.enable() attach the matching servers.
  start = function()
    if #vim.lsp.get_clients({ bufnr = 0 }) > 0 then
      notify('A language server is already running for this buffer')
      return
    end
    vim.api.nvim_exec_autocmds('FileType', { buffer = 0 })
  end,
  stop = function()
    if #vim.lsp.get_clients({ bufnr = 0 }) == 0 then
      notify('No language server is running for this buffer')
      return
    end
    vim.cmd('lsp stop')
  end,
}

--- Runs an action for the filetype of the current buffer.
function M.run(action)
  local filetype = vim.bo.filetype
  local handler = (handlers[filetype] or {})[action] or defaults[action]
  if not handler then
    notify('No ' .. action .. ' is set up for ' .. (filetype ~= '' and filetype or 'this buffer'))
    return
  end

  handler()
end

--- Returns the extra items of a filetype.
function M.extras(filetype)
  return (handlers[filetype] or {}).extras or {}
end

--- Lets the user pick one of the extra items for the current buffer.
function M.pick_extra()
  local extras = M.extras(vim.bo.filetype)
  if #extras == 0 then
    notify('No extra actions for ' .. vim.bo.filetype)
    return
  end

  vim.ui.select(extras, {
    prompt = 'Extra actions (' .. vim.bo.filetype .. ')',
    format_item = function(item)
      return item.label
    end,
  }, function(choice)
    if choice then
      choice.run()
    end
  end)
end

-- Markdown. Linting runs only on request.
local function markdown_lint()
  local lint = require('lint')
  for _, linter in ipairs({ 'markdownlint-cli2', 'markdownlint' }) do
    if vim.fn.executable(linter) == 1 then
      lint.try_lint(linter)
      return
    end
  end

  notify('Install markdownlint-cli2 or markdownlint to lint markdown')
end

M.register('markdown', {
  check = markdown_lint,
  extras = {
    {
      label = 'Format table',
      run = function()
        vim.cmd.TableFormat()
      end,
    },
  },
})

return M
