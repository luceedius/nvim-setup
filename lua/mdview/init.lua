-- mdview: a rendered, read-only view of a markdown buffer.
--
-- The native module (rust/plugins/mdview) lays the text out: tables with
-- wrapped cells, code blocks, lists. This file shows the result in a scratch
-- buffer and paints the styles with extmarks. The colors come from the
-- colorscheme: the native module names a role for each element, such as "h2"
-- or "string", and ROLES says which highlight group gives that role its color.
-- The source buffer is never changed, so the view is a snapshot. Press `r` in
-- the view to refresh it.
local api = vim.api

local M = {}

local NS = api.nvim_create_namespace('mdview')
local LAYOUTS = { 'buffer', 'split', 'tab' }
local config = {
  layout = 'buffer', -- buffer (this window), split or tab
  max_width = 110, -- widest text, in columns; wider windows keep blank space
}

-- Used for palette entries that the colorscheme does not define as
-- vim.g.terminal_color_N.
local PALETTE = {
  [0] = '#2d2a2e', '#ff6188', '#a9dc76', '#ffd866', '#fc9867', '#ab9df2', '#78dce8', '#fcfcfa',
  '#727072', '#ff6188', '#a9dc76', '#ffd866', '#fc9867', '#ab9df2', '#78dce8', '#fcfcfa',
}

-- The highlight groups that give each role its color. The first group that
-- sets a color wins, so the list goes from the most to the least specific.
local ROLES = {
  h1 = { '@markup.heading.1.markdown', '@markup.heading.1', 'markdownH1', 'Title' },
  h1_text = { 'Normal', inverse = true }, -- text on the h1 banner: the editor background
  h2 = { '@markup.heading.2.markdown', '@markup.heading.2', 'markdownH2', 'Title' },
  h3 = { '@markup.heading.3.markdown', '@markup.heading.3', 'markdownH3', 'Title' },
  h4 = { '@markup.heading.4.markdown', '@markup.heading.4', 'markdownH4', 'Title' },
  h5 = { '@markup.heading.5.markdown', '@markup.heading.5', 'markdownH5', 'Title' },
  h6 = { '@markup.heading.6.markdown', '@markup.heading.6', 'markdownH6', 'Title' },
  code = { '@markup.raw.markdown_inline', '@markup.raw', 'Special' },
  html = { '@tag', 'Special' },
  link = { '@markup.link.label', '@markup.link', 'Underlined' },
  image_link = { '@markup.link', 'Special' },
  rule = { 'Comment', 'NonText' },
  quote = { '@markup.quote', 'Comment' },
  footnote = { '@markup.link', 'Special' },
  math = { '@markup.math', 'Special' },
  mermaid = { 'Special' },
  note = { 'DiagnosticInfo' },
  tip = { 'DiagnosticHint' },
  important = { 'Special' },
  warning = { 'DiagnosticWarn' },
  caution = { 'DiagnosticError' },
  -- Code blocks
  plain = { 'Normal' },
  comment = { '@comment', 'Comment' },
  string = { '@string', 'String' },
  number = { '@number', 'Number' },
  constant = { '@constant', 'Constant' },
  keyword = { '@keyword', 'Keyword' },
  type = { '@type', 'Type' },
  ['function'] = { '@function', 'Function' },
  variable = { '@variable', 'Normal' },
  parameter = { '@variable.parameter', '@variable', 'Normal' },
  operator = { '@operator', 'Operator' },
  punctuation = { '@punctuation.delimiter', 'Delimiter' },
}

---@class mdview.View
---@field buf integer the view buffer
---@field win integer
---@field source integer the markdown buffer that is shown
---@field seq integer number of the newest render request
---@field width integer window width at the last request
---@field result? table the last native result: { lines, looks, spans }
---@field pending boolean a resize refresh is waiting
---@field layout string
---@field fallback boolean the mdcat command fills a terminal buffer
local views = {} ---@type table<integer, mdview.View> view buffer -> view
local by_source = {} ---@type table<integer, integer> source buffer -> view buffer
local groups = {} ---@type table<string, string> look -> highlight group
local group_count = 0
local client ---@type kit.BridgeClient|nil
local told_fallback = false

local function notify(message, level)
  vim.notify('mdview: ' .. message, level or vim.log.levels.INFO)
end

local function hex(rgb)
  return rgb and ('#%06x'):format(rgb)
end

-- The color of a role in the current colorscheme. A role used as a background
-- takes the background of its group, or else the foreground.
local function role_color(role, as_bg)
  local spec = ROLES[role]
  if not spec then
    return nil
  end
  for _, name in ipairs(spec) do
    local hl = api.nvim_get_hl(0, { name = name, link = false })
    local rgb
    if spec.inverse then
      rgb = hl.bg
    elseif as_bg then
      rgb = hl.bg or hl.fg
    else
      rgb = hl.fg
    end
    if rgb then
      return hex(rgb)
    end
  end
  if spec.inverse then
    return vim.o.background == 'dark' and '#000000' or '#ffffff'
  end
end

-- A role follows the colorscheme, and so does a palette entry. A string that
-- starts with # is used as it is.
local function color(hue, as_bg)
  if type(hue) == 'number' then
    return vim.g['terminal_color_' .. hue] or PALETTE[hue]
  elseif type(hue) == 'string' and hue:sub(1, 1) ~= '#' then
    return role_color(hue, as_bg)
  end
  return hue
end

-- The highlight group for a look from the native module, created on first use.
local function group_for(look)
  local key = vim.inspect(look)
  if groups[key] then
    return groups[key]
  end

  local spec = {
    fg = color(look.fg),
    bg = color(look.bg, true),
    bold = look.bold,
    italic = look.italic,
    underline = look.underline,
    strikethrough = look.strike,
    reverse = look.reverse,
  }
  if look.dim and not spec.fg then
    spec.fg = hex(api.nvim_get_hl(0, { name = 'Comment', link = false }).fg)
  end

  group_count = group_count + 1
  groups[key] = 'MdView' .. group_count
  api.nvim_set_hl(0, groups[key], spec)
  return groups[key]
end

local function paint(view)
  api.nvim_buf_clear_namespace(view.buf, NS, 0, -1)
  local names = {}
  for i, look in ipairs(view.result.looks) do
    names[i] = group_for(look)
  end
  -- A span is { row, col, end_col, look }; the look is a 0-based index.
  for _, span in ipairs(view.result.spans) do
    api.nvim_buf_set_extmark(view.buf, NS, span[1], span[2], {
      end_col = span[3],
      hl_group = names[span[4] + 1],
    })
  end
end

local function show(view, result)
  view.result = result
  local saved = api.nvim_win_is_valid(view.win) and api.nvim_win_call(view.win, vim.fn.winsaveview)

  vim.bo[view.buf].modifiable = true
  api.nvim_buf_set_lines(view.buf, 0, -1, false, result.lines)
  vim.bo[view.buf].modifiable = false
  paint(view)

  if saved then
    api.nvim_win_call(view.win, function()
      vim.fn.winrestview(saved)
    end)
  end
end

-- Asks the native module to render the source again at the window's width.
local function render(view)
  if not api.nvim_buf_is_valid(view.source) then
    notify('the markdown buffer is gone', vim.log.levels.WARN)
    return
  end

  view.width = api.nvim_win_get_width(view.win)
  view.seq = view.seq + 1
  local seq = view.seq

  local name = api.nvim_buf_get_name(view.source)
  local base = name ~= '' and vim.fs.dirname(vim.fn.fnamemodify(name, ':p')) or nil
  local text = table.concat(api.nvim_buf_get_lines(view.source, 0, -1, false), '\n')
  local width = math.max(20, math.min(view.width, config.max_width))

  client:call('render', 'mdview:' .. view.buf, text, width, base, function(ok, value)
    -- A closed view, or a request that a newer one replaced.
    if views[view.buf] ~= view or seq ~= view.seq then
      return
    end
    if not ok then
      notify(value, vim.log.levels.WARN)
      return
    end
    show(view, value)
  end)
end

-- Window options that a view changes. They are put back when the view goes.
local VIEW_OPTIONS = {
  number = false,
  relativenumber = false,
  signcolumn = 'no',
  foldcolumn = '0',
  colorcolumn = '',
  wrap = false,
  list = false,
  spell = false,
  conceallevel = 0,
}

local function open_window(buf, layout)
  if layout == 'buffer' then
    -- The view takes the place of the markdown in the current window.
    local win = api.nvim_get_current_win()
    api.nvim_win_set_buf(win, buf)
    return win
  end

  -- The split starts out showing the source; the view buffer replaces it.
  vim.cmd(layout == 'tab' and 'tab split' or 'botright vsplit')
  local win = api.nvim_get_current_win()
  api.nvim_win_set_buf(win, buf)
  return win
end

-- Leaves the view: the markdown comes back in a buffer layout, and the window
-- goes away in the others.
local function close(view)
  if not api.nvim_win_is_valid(view.win) then
    return
  end
  if view.layout == 'buffer' and api.nvim_buf_is_valid(view.source) then
    api.nvim_win_set_buf(view.win, view.source)
  else
    api.nvim_win_close(view.win, true)
  end
end

-- The fallback: the mdcat command renders into a terminal buffer. A terminal
-- cannot lay its text out again, so the width is fixed when the view opens.
local function run_mdcat(view)
  local width = math.max(20, math.min(api.nvim_win_get_width(view.win), config.max_width))
  local text = table.concat(api.nvim_buf_get_lines(view.source, 0, -1, false), '\n')
  local chan = api.nvim_open_term(view.buf, {})

  -- `--ansi` keeps the styles although the output goes to a pipe.
  vim.system({ 'mdcat', '--ansi', '--columns', tostring(width) }, { stdin = text, text = true }, function(out)
    vim.schedule(function()
      if views[view.buf] ~= view then
        return
      end
      local body = out.code == 0 and out.stdout or ('mdcat failed: ' .. out.stderr)
      -- A terminal needs a carriage return as well as the line feed.
      api.nvim_chan_send(chan, (body:gsub('\r?\n', '\r\n')))
    end)
  end)
end

local create_view

-- Closes the view and opens a new one, for a view that cannot render again.
local function reopen(view)
  close(view)
  if api.nvim_get_current_buf() == view.source then
    create_view(view.source, view.layout, view.fallback)
  end
end

create_view = function(source, layout, fallback)
  local buf = api.nvim_create_buf(false, true)
  vim.bo[buf].bufhidden = 'wipe'
  vim.bo[buf].filetype = 'mdview'
  -- A terminal buffer is filled through its channel, so it stays modifiable.
  vim.bo[buf].modifiable = fallback or false

  local name = vim.fn.fnamemodify(api.nvim_buf_get_name(source), ':t')
  pcall(api.nvim_buf_set_name, buf, 'mdview://' .. (name ~= '' and name or 'markdown'))

  -- Read before the view takes the window: a new buffer starts with defaults.
  local saved = {}
  for option in pairs(VIEW_OPTIONS) do
    saved[option] = api.nvim_get_option_value(option, { scope = 'local', win = 0 })
  end
  local win = open_window(buf, layout)
  for option, value in pairs(VIEW_OPTIONS) do
    api.nvim_set_option_value(option, value, { scope = 'local', win = win })
  end

  local view = {
    buf = buf, win = win, source = source, seq = 0, width = 0, pending = false,
    layout = layout, fallback = fallback or false,
  }
  views[buf] = view
  by_source[source] = buf

  local function map(lhs, rhs, desc)
    vim.keymap.set('n', lhs, rhs, { buffer = buf, desc = desc, nowait = true })
  end
  map('q', function() close(view) end, 'Close the rendered view')
  map('<Esc>', function() close(view) end, 'Close the rendered view')
  map('r', function()
    if view.fallback then reopen(view) else render(view) end
  end, 'Render the markdown again')

  -- The window keeps its options when another buffer takes it over.
  if layout == 'buffer' then
    api.nvim_create_autocmd('BufWinLeave', {
      buffer = buf,
      once = true,
      callback = function()
        vim.schedule(function()
          if api.nvim_win_is_valid(win) and api.nvim_win_get_buf(win) ~= buf then
            for option, value in pairs(saved) do
              api.nvim_set_option_value(option, value, { scope = 'local', win = win })
            end
          end
        end)
      end,
    })
  end

  api.nvim_create_autocmd('BufWipeout', {
    buffer = buf,
    once = true,
    callback = function()
      views[buf] = nil
      if by_source[source] == buf then
        by_source[source] = nil
      end
    end,
  })
  if fallback then
    run_mdcat(view)
  end
  return view
end

--- Opens the rendered view of the current markdown buffer, or closes it when
--- it is already open. `layout` is 'buffer', 'split' or 'tab'.
function M.toggle(layout)
  layout = layout or config.layout
  if not vim.tbl_contains(LAYOUTS, layout) then
    notify(('unknown layout "%s"; use %s'):format(layout, table.concat(LAYOUTS, ', ')), vim.log.levels.WARN)
    return
  end
  local current = api.nvim_get_current_buf()

  -- Inside a view, or in a source that has one: close it.
  local view = views[current] or views[by_source[current]]
  if view then
    close(view)
    return
  end

  if vim.bo[current].filetype ~= 'markdown' then
    notify('this is not a markdown buffer')
    return
  end
  local native = require('kit.native').load('mdview_native', true)
  if native then
    client = require('kit.bridge').attach(native)
    render(create_view(current, layout))
  elseif vim.fn.executable('mdcat') == 1 then
    if not told_fallback then
      told_fallback = true
      notify('native library not built; using the mdcat command (the view will not resize)')
    end
    create_view(current, layout, true)
  else
    -- Neither is available: the loader explains how to build the library.
    require('kit.native').load('mdview_native')
    notify('or install the mdcat command, which mdview uses until the library is built')
  end
end

-- Renders again the views whose window changed its width.
local function refit(wins)
  for _, view in pairs(views) do
    local win = view.win
    if api.nvim_win_is_valid(win) and not view.pending and not view.fallback
        and vim.tbl_contains(wins, win) then
      if api.nvim_win_get_width(win) ~= view.width then
        -- One render after a drag, not one per column.
        view.pending = true
        vim.defer_fn(function()
          view.pending = false
          if views[view.buf] == view and api.nvim_win_is_valid(view.win) then
            render(view)
          end
        end, 60)
      end
    end
  end
end

---@param opts? { layout?: 'buffer'|'split'|'tab', max_width?: integer }
function M.setup(opts)
  config = vim.tbl_extend('force', config, opts or {})

  api.nvim_create_user_command('MdView', function(args)
    M.toggle(args.args ~= '' and args.args or nil)
  end, {
    nargs = '?',
    complete = function() return LAYOUTS end,
    desc = 'Rendered markdown view (buffer, split or tab)',
  })

  local group = api.nvim_create_augroup('mdview', { clear = true })
  api.nvim_create_autocmd('WinResized', {
    group = group,
    callback = function() refit(vim.v.event.windows) end,
  })
  -- :colorscheme clears every highlight group, including ours.
  api.nvim_create_autocmd('ColorScheme', {
    group = group,
    callback = function()
      groups = {}
      for _, view in pairs(views) do
        if view.result then
          paint(view)
        end
      end
    end,
  })
end

return M
