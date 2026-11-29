-- Highlight groups shared by kit UI pieces. All are `default`, so a colorscheme
-- or user config that defines them wins.
local M = {}

-- Solid surface of the popup. NormalFloat is a lighter grey, which leaves the
-- secondary text too little contrast, so the popup uses the colorscheme's own
-- editor background instead.
local SURFACE = 0x2d2a2e

local groups = {
  KitPopupNormal = { bg = SURFACE, fg = '#fcfcfa' },
  KitTreeGuide = { fg = '#5b595c' },
  KitTreeChevron = { fg = '#8b8a8b' },
}

-- Drawn on the border row, where a group without a background leaves a
-- transparent hole in the solid frame; they get the popup background.
local border_text = {
  KitPopupTitle = { fg = '#ffd866', bold = true },
  KitPopupTitleDim = { fg = '#a8a7a8' },
  KitHintKey = { fg = '#fcfcfa' },
  KitHintText = { fg = '#8b8a8b' },
}

local FG = 0xfcfcfa

-- Mixes `t` of colour `b` into colour `a`, per RGB channel.
local function blend(a, b, t)
  local out = 0
  for shift = 16, 0, -8 do
    local ca, cb = bit.band(bit.rshift(a, shift), 0xff), bit.band(bit.rshift(b, shift), 0xff)
    out = out + bit.lshift(math.floor(ca + (cb - ca) * t + 0.5), shift)
  end
  return out
end

local function resolved(name) return vim.api.nvim_get_hl(0, { name = name, link = false }) end

local function apply()
  local surface, border = resolved('KitPopupNormal'), resolved('FloatBorder')
  -- The main text colour: a float's own fg is often a dim grey, too close to
  -- its background to blend a visible step toward.
  local bg, fg = surface.bg or SURFACE, resolved('Normal').fg or surface.fg or FG
  local derived = {
    -- A fixed shade can vanish against the popup surface a colorscheme picks; a
    -- step toward the foreground stays visible on any of them.
    KitPopupCursorLine = { bg = blend(bg, fg, 0.16) },
    KitPopupCursorLineNC = { bg = blend(bg, fg, 0.08) },
    KitPopupBorder = { fg = border.fg, bg = bg },
  }
  for name, spec in pairs(border_text) do derived[name] = vim.tbl_extend('force', spec, { bg = bg }) end
  for name, spec in pairs(vim.tbl_extend('error', groups, derived)) do
    vim.api.nvim_set_hl(0, name, vim.tbl_extend('force', spec, { default = true }))
  end
end

-- Defines the groups and re-applies them after every `:colorscheme`, which
-- clears all highlights. Safe to call repeatedly.
function M.setup()
  apply()
  vim.api.nvim_create_autocmd('ColorScheme', {
    group = vim.api.nvim_create_augroup('kit.highlights', { clear = true }),
    callback = apply,
  })
end

return M
