local M = {}

local groups = {
  GitdeckRepoSelected = { fg = '#ffd866', bold = true },
  GitdeckRepoDirty = { fg = '#fcfcfa' },
  GitdeckRepoClean = { fg = '#a8a7a8' },
  GitdeckRepoIconDirty = { fg = '#78dce8' },
  GitdeckRepoIconClean = { fg = '#8b8a8b' },
  GitdeckBranch = { fg = '#ab9df2' },
  GitdeckSync = { fg = '#78dce8' },
  GitdeckCount = { fg = '#fc9867' },
  GitdeckStagedHeader = { fg = '#a9dc76', bold = true },
  GitdeckChangesHeader = { fg = '#fc9867', bold = true },
  GitdeckStagedCount = { fg = '#a9dc76' },
  GitdeckChangesCount = { fg = '#fc9867' },
  GitdeckDir = { fg = '#a8a7a8' },
  GitdeckDirIcon = { fg = '#78dce8' },
  GitdeckFile = { fg = '#fcfcfa' },
  GitdeckAdded = { fg = '#a4cf72' },
  GitdeckRemoved = { fg = '#f0708f' },
  GitdeckFaint = { fg = '#8b8a8b' },
  GitdeckDim = { fg = '#8b8a8b' },
  GitdeckStatusM = { fg = '#fc9867' },
  GitdeckStatusA = { fg = '#a9dc76' },
  GitdeckStatusD = { fg = '#ff6188' },
  GitdeckStatusU = { fg = '#a9dc76' },
  GitdeckStatusR = { fg = '#78dce8' },
  GitdeckError = { fg = '#ff6188' },
  -- The graph pane: label pills, lane lines, message, right block.
  -- The edge groups paint the round caps: the pill colour as the foreground
  -- and no background, so the cap half that is not filled shows the row's own
  -- background (the popup, or the cursor line).
  GitDeckPillCheckedOut = { bg = '#ffd866', fg = '#222222', bold = true },
  GitDeckPillCheckedOutEdge = { fg = '#ffd866' },
  GitDeckPillLocal = { bg = '#5f543b', fg = '#ffd866' },
  GitDeckPillLocalEdge = { fg = '#5f543b' },
  GitDeckPillRemote = { bg = '#3f555b', fg = '#78dce8' },
  GitDeckPillRemoteEdge = { fg = '#3f555b' },
  GitDeckPillTag = { bg = '#4b465d', fg = '#c3b9f7' },
  GitDeckPillTagEdge = { fg = '#4b465d' },
  GitDeckGraphMain = { fg = '#ffd866' },
  GitDeckGraph1 = { fg = '#78dce8' },
  GitDeckGraph2 = { fg = '#ab9df2' },
  GitDeckGraph3 = { fg = '#a9dc76' },
  GitDeckGraph4 = { fg = '#fc9867' },
  GitDeckGraph5 = { fg = '#ff6188' },
  GitDeckGraphDim = { fg = '#7d7b7e' },
  -- Pinned bright: the float's own fg is already the merge grey, so an
  -- unpainted message would not recede below a merge's.
  GitDeckGraphMsg = { fg = '#fcfcfa' },
  GitDeckMergeMsg = { fg = '#a8a7a8' },
  GitDeckAgeDim = { fg = '#8b8a8b' },
  GitDeckHashFaint = { fg = '#8b8a8b' },
  GitDeckAuthorDim = { fg = '#8b8a8b' },
  GitDeckUncommitted = { fg = '#fc9867' },
}

local function apply()
  for name, spec in pairs(groups) do
    vim.api.nvim_set_hl(0, name, vim.tbl_extend('force', spec, { default = true }))
  end
end

-- Defines the groups and re-applies them after every `:colorscheme`. Safe to call repeatedly.
function M.setup()
  apply()
  vim.api.nvim_create_autocmd('ColorScheme', {
    group = vim.api.nvim_create_augroup('gitdeck.highlights', { clear = true }),
    callback = apply,
  })
end

return M
