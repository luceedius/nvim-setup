return {
  {
    'lewis6991/gitsigns.nvim',
    event = { 'BufReadPre', 'BufNewFile' },
    opts = {
      -- Fewer `git` calls: skip files that are not tracked, and wait longer
      -- after an edit before diffing.
      attach_to_untracked = false,
      update_debounce = 300,
      signs = {
        add = { text = '▎' },
        change = { text = '▎' },
        delete = { text = '▎' },
        topdelete = { text = '▎' },
        changedelete = { text = '▎' },
      },
    },
  },
}
