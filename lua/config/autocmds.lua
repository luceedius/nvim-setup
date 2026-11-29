local group = vim.api.nvim_create_augroup('maxim-nvim-config', { clear = true })

vim.api.nvim_create_autocmd('TextYankPost', {
  group = group,
  desc = 'Highlight yanked text',
  callback = function()
    vim.highlight.on_yank()
  end,
})

vim.api.nvim_create_autocmd('FileType', {
  group = group,
  pattern = { 'markdown' },
  desc = 'Markdown writing tweaks',
  callback = function()
    vim.opt_local.wrap = true
    vim.opt_local.linebreak = true
    vim.opt_local.spell = true
    -- Honor treesitter @nospell captures so code blocks/inline code aren't spellchecked
    vim.opt_local.spelloptions = 'noplainbuffer'
  end,
})

local preview_ns = vim.api.nvim_create_namespace('lsp-preview-fences')

vim.api.nvim_create_autocmd('FileType', {
  group = group,
  pattern = { 'markdown' },
  desc = 'Style LSP preview floats (hover, signature help)',
  callback = function(args)
    -- The float's window exists before its buffer gets the markdown filetype.
    for _, win in ipairs(vim.fn.win_findbuf(args.buf)) do
      if vim.w[win].lsp_floating_bufnr then
        vim.wo[win].winhighlight = 'NormalFloat:LspPreviewNormal,FloatBorder:LspPreviewBorder,'
          .. '@markup.raw.block.markdown:LspPreviewCode'

        -- Treesitter is meant to hide the ``` lines of a code block, but that
        -- does not work in this setup, so hide them here and trim the float.
        for row, line in ipairs(vim.api.nvim_buf_get_lines(args.buf, 0, -1, false)) do
          if line:match('^```') then
            vim.api.nvim_buf_set_extmark(args.buf, preview_ns, row - 1, 0, { conceal_lines = '' })
          end
        end
        vim.api.nvim_win_set_height(win, vim.api.nvim_win_text_height(win, {}).all)
      end
    end
  end,
})
