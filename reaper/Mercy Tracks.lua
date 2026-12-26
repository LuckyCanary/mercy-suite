-- What Jam.lua and Choose Sound.lua share: tracks from Reaper's track templates, and Mercy Suite's
-- sounds as Reaper FX chains.

local M = {}
local TEMPLATES = reaper.GetResourcePath() .. [[\TrackTemplates\Mercy Suite\]]
local SOUNDS = reaper.GetResourcePath() .. [[\FXChains\Mercy Suite\]]
local EXT = "MercyTracks"
-- The settings that belong to the instrument and the input, not to a sound.
local KEPT = { "tm_in", "tm_gn" }

M.ROLES = { "Guitar", "Bass", "Voice" }

local ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
local VALUE = {}
for i = 1, 64 do VALUE[ALPHABET:byte(i)] = i - 1 end

local function decode(text)
  local out, bits, held = {}, 0, 0
  for i = 1, #text do
    local value = VALUE[text:byte(i)]
    if value then
      bits, held = bits << 6 | value, held + 6
      if held >= 8 then
        held = held - 8
        out[#out + 1] = string.char(bits >> held & 255)
        bits = bits & (1 << held) - 1
      end
    end
  end
  return table.concat(out)
end

local function encode(data)
  local out = {}
  for i = 1, #data, 3 do
    local a, b, c = data:byte(i, i + 2)
    local bits = a << 16 | (b or 0) << 8 | (c or 0)
    local four = {}
    for k = 0, 3 do
      local index = bits >> (18 - 6 * k) & 63
      four[k + 1] = ALPHABET:sub(index + 1, index + 1)
    end
    if not b then four[3] = "=" end
    if not c then four[4] = "=" end
    out[#out + 1] = table.concat(four)
  end
  return table.concat(out)
end
M.decode, M.encode = decode, encode

local function read(path)
  local file = io.open(path, "rb")
  if not file then return nil end
  local text = file:read("a"):gsub("\r", "")
  file:close()
  return text
end

-- The rows of base64 of the first Mercy Suite in a track or FX chain, and where they are. The
-- number is its id; Mercy Notes and Mercy Mix have others.
local function find_rows(text)
  local _, head_end = text:find("<VST [^\n]*1265739382[<{][^\n]*\n")
  if not head_end then return nil end
  local stop = text:find("\n%s*>", head_end)
  local rows = {}
  for row in text:sub(head_end + 1, stop - 1):gmatch("[^\n]+") do rows[#rows + 1] = row:match("^%s*(.-)%s*$") end
  return rows, head_end + 1, stop - 1
end

-- The plugin's state, which is JSON after its length and a one.
local function state_in(rows)
  local parts = {}
  for i = 2, #rows - 1 do parts[#parts + 1] = decode(rows[i]) end
  local data = table.concat(parts)
  if #data < 8 then return nil end
  return data:sub(9, 8 + string.unpack("<I4", data))
end

local function chunk_of(track)
  local _, chunk = reaper.GetTrackStateChunk(track, "", false)
  return (chunk:gsub("\r", ""))
end

local function setting(state, id) return state:match('"' .. id .. '":{"f32":([^}]*)}') end

-- What Mercy Suite on a track is set to, or nil without one. TrackFX_GetNamedConfigParm has this
-- as "vst_chunk" only in newer versions of Reaper.
function M.get_state(track)
  local rows = find_rows(chunk_of(track))
  return rows and state_in(rows)
end

-- The gain that "Set gain by playing" found for the instrument on this computer.
local function instrument_gain()
  local file = io.open(os.getenv("APPDATA") .. "\\Mercy Suite\\gain", "r")
  local gain = file and tonumber(file:read("a"))
  if file then file:close() end
  return gain and string.format("%.4f", gain)
end

-- The input and instrument gain of a track, or for a new one those found on this computer last.
-- The gain is the guitar's, not a microphone's.
local function kept(state, role)
  local values = {}
  for _, id in ipairs(KEPT) do
    values[id] = state and setting(state, id)
    if values[id] then reaper.SetExtState(EXT, id, values[id], true) end
    values[id] = values[id] or id == "tm_gn" and (role == "Voice" and "0" or instrument_gain()) or reaper.GetExtState(EXT, id)
  end
  return values
end

-- { bank = , name = , path = } of every FX chain in Reaper's folder "Mercy Suite", the user's too.
function M.sounds()
  local list = {}
  local function files(bank, folder)
    local i = 0
    while true do
      local file = reaper.EnumerateFiles(folder, i)
      if not file then break end
      local name = file:match("^(.*)%.RfxChain$")
      if name then list[#list + 1] = { bank = bank, name = name, path = folder .. "\\" .. file } end
      i = i + 1
    end
  end
  files("", SOUNDS:sub(1, -2))
  local i = 0
  while true do
    local bank = reaper.EnumerateSubdirectories(SOUNDS, i)
    if not bank then break end
    files(bank, SOUNDS .. bank)
    i = i + 1
  end
  table.sort(list, function(a, b)
    if a.bank ~= b.bank then return a.bank < b.bank end
    return a.name < b.name
  end)
  return list
end

-- Sets Mercy Suite on a track to a sound and adds it if it's missing. The input stays as it is.
function M.apply(track, sound, role)
  local text = read(sound.path)
  local rows = text and find_rows(text)
  local state = rows and state_in(rows)
  if not state then return false, "That FX chain has no Mercy Suite in it." end
  local chunk = chunk_of(track)
  local now, from, to = find_rows(chunk)
  local values = kept(now and state_in(now), role or M.role_of(track))
  if not now then
    if reaper.TrackFX_AddByName(track, "VST3:Mercy Suite", false, -1) < 0 then return false, "Reaper can't find Mercy Suite." end
    chunk = chunk_of(track)
    now, from, to = find_rows(chunk)
  end
  for id, value in pairs(values) do
    if value ~= "" then state = state:gsub('("' .. id .. '":{"f32":)[^}]*}', function(key) return key .. value .. "}" end) end
  end
  -- The first row holds the track's routing into the plugin, which stays, and the length.
  local body = string.pack("<I4I4", #state, 1) .. state .. ("\0"):rep(8)
  local head = decode(now[1])
  local fresh = { encode(head:sub(1, -13) .. string.pack("<I4", #body) .. head:sub(-8)) }
  for at = 1, #body, 96 do fresh[#fresh + 1] = encode(body:sub(at, at + 95)) end
  fresh[#fresh + 1] = now[#now]
  local ok = reaper.SetTrackStateChunk(track, chunk:sub(1, from - 1) .. table.concat(fresh, "\n") .. chunk:sub(to + 1), false)
  return ok, not ok and "The sound couldn't be loaded." or nil
end

function M.sound_named(name)
  for _, sound in ipairs(M.sounds()) do if sound.name == name then return sound end end
end

local START = {
  Guitar = { input = 1, sound = "American Clean", colour = { 156, 100, 48 } },
  Bass = { input = 1, sound = "Guitar to Bass", colour = { 74, 96, 140 } },
  Voice = { input = 0, sound = "Vocal Polish", colour = { 108, 82, 146 } },
}

-- Selecting such a track arms it and lets it be heard, so only the one in hand plays.
local function make_playable(track)
  reaper.SetMediaTrackInfo_Value(track, "I_RECMON", 1)
  reaper.SetMediaTrackInfo_Value(track, "B_AUTO_RECARM", 1)
end

local function template_of(role) return TEMPLATES .. role .. ".RTrackTemplate" end

-- A track for a role: from the user's template if there is one, else a fresh one.
function M.add_track(role, index)
  index = index or reaper.CountTracks(0)
  reaper.InsertTrackAtIndex(index, false)
  local track = reaper.GetTrack(0, index)
  local template, start = read(template_of(role)), START[role]
  if template then
    -- Only the first track of a template, with ids of its own.
    local first = template:match("^%s*(<TRACK.-\n>)") or template
    first = first:gsub("(TRACKID ){[^}]*}", function(key) return key .. reaper.genGuid() end)
      :gsub("(FXID ){[^}]*}", function(key) return key .. reaper.genGuid() end)
      :gsub("^(<TRACK ){[^}]*}", function(key) return key .. reaper.genGuid() end)
    reaper.SetTrackStateChunk(track, first, false)
  else
    reaper.SetMediaTrackInfo_Value(track, "I_NCHAN", 4)
    reaper.SetMediaTrackInfo_Value(track, "I_RECINPUT", start.input)
    reaper.SetMediaTrackInfo_Value(track, "I_CUSTOMCOLOR", reaper.ColorToNative(table.unpack(start.colour)) | 0x1000000)
    local sound = M.sound_named(start.sound)
    local ok, problem = false, "The sounds aren't installed."
    if sound then ok, problem = M.apply(track, sound, role) end
    if not ok then return track, problem end
  end
  reaper.GetSetMediaTrackInfo_String(track, "P_NAME", role, true)
  make_playable(track)
  return track
end

-- Keeps a track, without its recordings, as the one that new tracks of this role start from.
-- It is an ordinary Reaper track template.
function M.remember(track, role)
  local _, chunk = reaper.GetTrackStateChunk(track, "", false)
  chunk = chunk:gsub("\r", "")
  local kept_lines, depth, item_depth = {}, 0, nil
  for line in chunk:gmatch("[^\n]+") do
    if line:sub(1, 1) == "<" then
      depth = depth + 1
      if not item_depth and line:match("^<ITEM") then item_depth = depth end
    end
    if not item_depth then kept_lines[#kept_lines + 1] = line end
    if line == ">" then
      if item_depth == depth then item_depth = nil end
      depth = depth - 1
    end
  end
  reaper.RecursiveCreateDirectory(TEMPLATES, 0)
  local file = io.open(template_of(role), "wb")
  if not file then return false end
  file:write(table.concat(kept_lines, "\r\n"), "\r\n")
  file:close()
  return true
end

function M.role_of(track)
  local _, name = reaper.GetTrackName(track)
  name = name:lower()
  if name:find("bass", 1, true) then return "Bass" end
  if name:find("voi", 1, true) or name:find("vocal", 1, true) or name:find("mic", 1, true) then return "Voice" end
  return "Guitar"
end

function M.select(track)
  reaper.SetOnlyTrackSelected(track)
  -- Auto-arm only follows clicks, so the first track is armed here.
  for t = 0, reaper.CountTracks(0) - 1 do
    local other = reaper.GetTrack(0, t)
    if reaper.GetMediaTrackInfo_Value(other, "B_AUTO_RECARM") == 1 then
      reaper.SetMediaTrackInfo_Value(other, "I_RECARM", other == track and 1 or 0)
    end
  end
end

return M
