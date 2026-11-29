-- Paints spans for visible lines only, via nvim_set_decoration_provider: the
-- cost of highlighting a long list stops scaling with its length, because the
-- provider is called for the rows a window actually redraws. The marks are
-- set ephemeral, so they exist only for the redraw that asked for them.
--
-- `get` returns a per-line span map for the CURRENT buffer content:
-- { [row] = { {start_col, end_col, hl}, ... } }. Rows are 0-based, matching
-- both the rows a redraw covers and kit.tree's mark rows; cols are 0-based
-- bytes. Rows absent from the map paint nothing.
local api = vim.api
local M = {}

-- The one attachment per buffer; the ns belongs to the caller.
local attached = {} ---@type table<integer, {ns: integer, get: fun(): table}>

---@param buf integer
---@param ns integer marks are set into this namespace, ephemerally
---@param get fun(): table<[integer], {[1]: integer, [2]: integer, [3]: string}[]>
function M.attach(buf, ns, get)
  M.detach(buf)
  for other, a in pairs(attached) do
    if a.ns == ns then
      error(('kit.decor: namespace is already attached to buffer %d, not %d'):format(other, buf))
    end
  end
  attached[buf] = { ns = ns, get = get }
  -- The getter runs once per window redraw; ranges carry its rows to paint.
  local spans ---@type table
  api.nvim_set_decoration_provider(ns, {
    on_win = function(_, _, b)
      if b ~= buf then return false end
      spans = get()
      return true
    end,
    on_range = function(_, _, b, r1, _, r2, c2)
      -- Ranges are end-exclusive; an end of (row, 0) includes the row above.
      for row = r1, c2 == 0 and r2 - 1 or r2 do
        for _, s in ipairs(spans[row] or {}) do
          api.nvim_buf_set_extmark(b, ns, row, s[1], { end_col = s[2], hl_group = s[3], ephemeral = true })
        end
      end
    end,
  })
end

-- The empty opts table removes the provider; the ns is then free to re-attach.
---@param buf integer
function M.detach(buf)
  local a = attached[buf]
  if not a then return end
  attached[buf] = nil
  api.nvim_set_decoration_provider(a.ns, {})
end

-- The span map `get` currently provides for `buf`, or nil when unattached.
-- Specs (and panes) assert on this instead of hunting ephemeral extmarks.
---@return table|nil
function M.get(buf)
  local a = attached[buf]
  if not a then return nil end
  return a.get()
end

return M
