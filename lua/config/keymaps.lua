local map = vim.keymap.set
local lang = require('config.lang')

local function open_action_menu()
  local buf = vim.api.nvim_get_current_buf()
  local has_lsp = #vim.lsp.get_clients({ bufnr = buf }) > 0

  local actions = {}
  if has_lsp then
    table.insert(actions, {
      label = 'LSP: code action',
      run = function()
        vim.lsp.buf.code_action()
      end,
    })
    table.insert(actions, {
      label = 'LSP: format buffer',
      run = function()
        require('conform').format({ async = true, lsp_format = 'fallback' })
      end,
    })
    table.insert(actions, {
      label = 'LSP: rename symbol',
      run = function()
        vim.lsp.buf.rename()
      end,
    })
  end

  table.insert(actions, {
    label = 'UI: file tree',
    run = function()
      vim.cmd.NvimTreeToggle()
    end,
  })
  table.insert(actions, {
    label = 'UI: reveal file tree',
    run = function()
      vim.cmd.NvimTreeFindFile()
    end,
  })
  table.insert(actions, {
    label = 'Config: reload',
    run = function()
      vim.cmd.source(vim.env.MYVIMRC)
    end,
  })

  table.insert(actions, {
    label = 'Language: check',
    run = function()
      lang.run('check')
    end,
  })
  for _, extra in ipairs(lang.extras(vim.bo[buf].filetype)) do
    table.insert(actions, { label = 'Language: ' .. extra.label:lower(), run = extra.run })
  end

  vim.ui.select(actions, {
    prompt = 'Actions',
    format_item = function(item)
      return item.label
    end,
  }, function(choice)
    if choice then
      choice.run()
    end
  end)
end

map('n', '<Esc>', '<cmd>nohlsearch<CR>')
map('n', '<leader>q', '<cmd>q<CR>', { desc = 'Quit window' })
map('n', '<leader>w', '<cmd>w<CR>', { desc = 'Write buffer' })
map('n', '<leader>gs', function()
  require('gitdeck').toggle()
end, { desc = 'Git workspace (gitdeck)' })
map('n', '<leader>mp', function()
  require('mdview').toggle()
end, { desc = 'Markdown preview (rendered)' })
map('n', '<leader>?', function()
  require('which-key').show({ global = true })
end, { desc = 'Which-key help' })
map('n', '<leader>ud', function()
  vim.cmd.edit(vim.fn.stdpath('config') .. '/NVIM_SETUP.md')
end, { desc = 'Setup documentation' })
map('n', '<leader>sv', '<cmd>source $MYVIMRC<CR>', { desc = 'Reload config' })

-- Language keys. They are the same in every filetype. See lua/config/lang.lua.
-- <leader>lf (format) is defined with conform.nvim in lua/plugins/core.lua.
map('n', '<leader>ls', function() lang.run('start') end, { desc = 'Start language server' })
map('n', '<leader>lS', function() lang.run('stop') end, { desc = 'Stop language server' })
map('n', '<leader>lc', function() lang.run('check') end, { desc = 'Check' })
map('n', '<leader>lC', function() lang.run('cancel') end, { desc = 'Cancel check' })
map('n', '<leader>lr', vim.lsp.buf.rename, { desc = 'Rename symbol' })
map('n', '<leader>la', vim.lsp.buf.code_action, { desc = 'Code action' })
map('n', '<leader>le', lang.pick_extra, { desc = 'Extra actions for this language' })
map({ 'n', 'v' }, '<M-CR>', open_action_menu, { desc = 'Action menu' })
map({ 'n', 'v' }, '<M-Enter>', open_action_menu, { desc = 'Action menu' })
