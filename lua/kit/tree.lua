local M = {}

local CHEV_DOWN, CHEV_RIGHT = '\u{EAB4}', '\u{EAB6}'
local width_of = vim.fn.strdisplaywidth

---@class kit.TreeItem
---@field id string
---@field label string
---@field label_hl string
---@field icon? string
---@field icon_hl? string
---@field right? {[1]: string, [2]: string, shrink?: boolean}[]  chunks of {text, hl}, concatenated as given;
---  `shrink` chunks are cut before the label drops below `label_min` cells
---@field label_min? integer
---@field children? kit.TreeItem[]  nil means leaf
---@field expanded? boolean

-- Cuts `s` to at most `cells` display cells on a character boundary, ending in
-- an ellipsis when something was removed.
local function truncate(s, cells)
  if width_of(s) <= cells then return s end
  if cells < 1 then return '' end
  local n = vim.fn.strchars(s)
  while n > 0 and width_of(vim.fn.strcharpart(s, 0, n)) + 1 > cells do n = n - 1 end
  return vim.fn.strcharpart(s, 0, n) .. '…'
end

-- Builds one line from `parts` ({text, hl?}) and records a mark per highlighted part.
local function build_line(parts, row, marks)
  local buf, col = {}, 0
  for _, p in ipairs(parts) do
    buf[#buf + 1] = p[1]
    if p[2] and #p[1] > 0 then
      marks[#marks + 1] = { row = row, col = col, end_col = col + #p[1], hl = p[2] }
    end
    col = col + #p[1]
  end
  return table.concat(buf)
end

local function render_item(item, depth, width, row, marks)
  local parts = { { ' ' } }
  for _ = 1, depth do
    parts[#parts + 1] = { '│', 'KitTreeGuide' }
    parts[#parts + 1] = { ' ' }
  end
  local used = 1 + 2 * depth
  if item.children then
    parts[#parts + 1] = { item.expanded and CHEV_DOWN or CHEV_RIGHT, 'KitTreeChevron' }
    parts[#parts + 1] = { ' ' }
    used = used + 2
  else
    parts[#parts + 1] = { '  ' }
    used = used + 2
  end
  if item.icon then
    parts[#parts + 1] = { item.icon, item.icon_hl }
    parts[#parts + 1] = { ' ' }
    used = used + width_of(item.icon) + 1
  end

  local right, right_w = {}, 0
  for _, chunk in ipairs(item.right or {}) do
    right[#right + 1] = { chunk[1], chunk[2], shrink = chunk.shrink }
    right_w = right_w + width_of(chunk[1])
  end
  -- One cell of right padding, plus one space between label and right chunks.
  local avail = width - 1 - right_w - (right_w > 0 and 1 or 0) - used
  local short = math.min(width_of(item.label), item.label_min or 0) - avail
  for _, chunk in ipairs(right) do
    if short > 0 and chunk.shrink then
      local w = width_of(chunk[1])
      chunk[1] = truncate(chunk[1], math.max(1, w - short))
      local cut = w - width_of(chunk[1])
      short, avail, right_w = short - cut, avail + cut, right_w - cut
    end
  end
  local label = truncate(item.label, avail)
  if label == '' then label = '…' end
  parts[#parts + 1] = { label, item.label_hl }

  local left_w = used + width_of(label)
  -- The label is already cut to leave a gap; only the bare "…" fallback may touch the chunks.
  if right_w > 0 and left_w + right_w + 1 <= width then
    parts[#parts + 1] = { string.rep(' ', width - 1 - right_w - left_w) }
    vim.list_extend(parts, right)
  end
  local line = build_line(parts, row, marks)
  if width_of(line) > width then
    -- Nothing fits: fall back to a hard cut so the line never exceeds `width`.
    for i = #marks, 1, -1 do
      if marks[i].row == row then table.remove(marks, i) end
    end
    line = vim.fn.strcharpart(line, 0, width)
    while width_of(line) > width do line = vim.fn.strcharpart(line, 0, vim.fn.strchars(line) - 1) end
  end
  return line .. string.rep(' ', width - width_of(line))
end

---@param items kit.TreeItem[]
---@param width integer
---@return { lines: string[], marks: {row: integer, col: integer, end_col: integer, hl: string}[], rows: kit.TreeItem[] }
function M.render(items, width)
  local lines, marks, rows = {}, {}, {}
  local function walk(list, depth)
    for _, item in ipairs(list) do
      rows[#rows + 1] = item
      lines[#lines + 1] = render_item(item, depth, width, #rows - 1, marks)
      if item.children and item.expanded then walk(item.children, depth + 1) end
    end
  end
  walk(items, 0)
  return { lines = lines, marks = marks, rows = rows }
end

local function new_node(name, path)
  return { name = name, path = path, dirs = {}, files = {} }
end

local function count_files(node)
  local n = #node.files
  for _, d in pairs(node.dirs) do n = n + count_files(d) end
  return n
end

local function sort_key(item) return item.label:lower() end

local function build(node, make_dir, make_file)
  local out = {}
  for _, d in pairs(node.dirs) do
    -- Compact chains of directories that each hold exactly one directory.
    local name, cur = d.name, d
    while #cur.files == 0 and vim.tbl_count(cur.dirs) == 1 do
      local _, only = next(cur.dirs)
      name, cur = name .. '/' .. only.name, only
    end
    local item = make_dir(name, cur.path, count_files(cur))
    item.children = build(cur, make_dir, make_file)
    item.expanded = true
    out[#out + 1] = { item = item, dir = true }
  end
  for _, f in ipairs(node.files) do
    out[#out + 1] = { item = make_file(f.name, f.entry), dir = false }
  end
  table.sort(out, function(a, b)
    if a.dir ~= b.dir then return a.dir end
    local ka, kb = sort_key(a.item), sort_key(b.item)
    -- Byte order breaks ties between case-equal names, so the order never depends on input order.
    if ka ~= kb then return ka < kb end
    return a.item.label < b.item.label
  end)
  return vim.tbl_map(function(e) return e.item end, out)
end

---@param entries {path: string}[]
---@param make_dir fun(name: string, dir: string, file_count: integer): kit.TreeItem
---@param make_file fun(name: string, entry: table): kit.TreeItem
---@return kit.TreeItem[]
function M.path_tree(entries, make_dir, make_file)
  local root = new_node('', '')
  for _, entry in ipairs(entries) do
    local segs = vim.split(entry.path, '/', { plain = true })
    -- A trailing slash marks a directory git reports as a single entry.
    if segs[#segs] == '' and #segs > 1 then
      table.remove(segs)
      segs[#segs] = segs[#segs] .. '/'
    end
    local node = root
    for i = 1, #segs - 1 do
      local name = segs[i]
      local child = node.dirs[name]
      if not child then
        child = new_node(name, node.path == '' and name or node.path .. '/' .. name)
        node.dirs[name] = child
      end
      node = child
    end
    node.files[#node.files + 1] = { name = segs[#segs], entry = entry }
  end
  return build(root, make_dir, make_file)
end

return M
