local M = {}

local CAP_L, CAP_R = '\u{E0B6}', '\u{E0B4}'
local CLOUD_REMOTE, CLOUD_SYNCED = '\u{F0163}', '\u{F0160}'
local width_of = vim.fn.strdisplaywidth

-- Label kinds arriving from git-core. Detached HEAD shares the filled
-- checked-out look, so the highlights module only needs the four pill groups.
-- Each group has an `Edge` twin for the caps (see gitdeck.highlights).
local GROUPS = {
  checked_out = 'GitDeckPillCheckedOut',
  ['local'] = 'GitDeckPillLocal',
  remote = 'GitDeckPillRemote',
  tag = 'GitDeckPillTag',
  detached = 'GitDeckPillCheckedOut',
}

-- The pill interior: a remote's cloud outline stands in for the leading pad; a
-- synced or diverged upstream trails the name, up before down.
local function pill_text(label)
  local body
  if label.kind == 'remote' then
    body = CLOUD_REMOTE .. ' ' .. label.name
  else
    body = ' ' .. label.name
  end
  if label.synced_upstream then
    body = body .. CLOUD_SYNCED
  elseif label.ahead or label.behind then
    local marks = {}
    if label.ahead then marks[#marks + 1] = '↑' .. label.ahead end
    if label.behind then marks[#marks + 1] = '↓' .. label.behind end
    body = body .. table.concat(marks, ' ')
  end
  return ' ' .. CAP_L .. body .. CAP_R
end

---@param labels {kind: string, name: string, ahead?: integer, behind?: integer,
---               synced_upstream?: boolean}[]
---@param budget integer max display cells for all pills together
---@return { text: string, spans: {[1]: integer, [2]: integer, [3]: string}[] }
--- spans are {start_col, end_col, hl_group}, byte cols. Each pill gets three:
--- the left cap, the text, and the right cap.
function M.chunks(labels, budget)
  local pills, total = {}, 0
  for _, label in ipairs(labels) do
    local text = pill_text(label)
    total = total + width_of(text)
    -- HEAD markers are pinned: never dropped, even when they alone exceed the budget.
    pills[#pills + 1] = { text = text, group = GROUPS[label.kind],
      pinned = label.kind == 'checked_out' or label.kind == 'detached' }
  end
  -- Shed width from the right, whole pills only; pinned pills stay, so the
  -- result may remain over budget when nothing else can go.
  for i = #pills, 1, -1 do
    if total <= budget then break end
    if not pills[i].pinned then
      total = total - width_of(pills[i].text)
      table.remove(pills, i)
    end
  end
  local text, spans = '', {}
  for _, pill in ipairs(pills) do
    -- The leading pad is outside every span. Both caps are multibyte glyphs.
    local first, last = #text + 1, #text + #pill.text
    spans[#spans + 1] = { first, first + #CAP_L, pill.group .. 'Edge' }
    spans[#spans + 1] = { first + #CAP_L, last - #CAP_R, pill.group }
    spans[#spans + 1] = { last - #CAP_R, last, pill.group .. 'Edge' }
    text = text .. pill.text
  end
  return { text = text, spans = spans }
end

return M
