-- Make Tab: turns the selected audio items into tab, or into a MIDI item under their track.
--
-- Mercy Suite listens, in a process of its own, so Reaper goes on playing meanwhile. An item played
-- to the project's tempo keeps its place in the bars. For anything else, such as a riff recorded
-- without a click, "Not played in time" lets each phrase find its own beat.

local EXT = "MercyMakeTab"
local PLUGIN = tab_test_plugin or (os.getenv("CommonProgramFiles") or [[C:\Program Files\Common Files]])
  .. [[\VST3\Mercy Suite.vst3\Contents\x86_64-win\Mercy Suite.vst3]]
local TUNINGS = {
  { "Standard", "40 45 50 55 59 64" }, { "Drop D", "38 45 50 55 59 64" },
  { "Half step down", "39 44 49 54 58 63" }, { "Whole step down", "38 43 48 53 57 62" },
  { "Drop C", "36 43 48 53 57 62" }, { "Drop B", "35 42 47 52 56 61" },
  { "Seven strings", "35 40 45 50 55 59 64" }, { "Bass", "28 33 38 43" }, { "Five-string bass", "23 28 33 38 43" },
}
local RATE, BLOCK, LONGEST = 44100, 65536, 600

local function exists(path) local file = io.open(path, "rb") if file then file:close() end return file ~= nil end

-- The sound of an item as it plays, but before the track's effects. False if there is none.
local function write_sound(item, path)
  local take = reaper.GetActiveTake(item)
  if not take or reaper.TakeIsMIDI(take) then return false, "Select an audio item." end
  local length = math.min(reaper.GetMediaItemInfo_Value(item, "D_LENGTH"), LONGEST)
  local count = math.floor(length * RATE)
  local file = io.open(path, "wb")
  if not file then return false, "The sound couldn't be saved." end
  -- One channel of floating point numbers.
  file:write("RIFF", string.pack("<I4", 36 + count * 4), "WAVEfmt ", string.pack("<I4I2I2I4I4I2I2", 16, 3, 1, RATE, RATE * 4, 4, 32),
    "data", string.pack("<I4", count * 4))
  local accessor = reaper.CreateTakeAudioAccessor(take)
  local buffer = reaper.new_array(BLOCK)
  local gain = reaper.GetMediaItemInfo_Value(item, "D_VOL") * math.abs(reaper.GetMediaItemTakeInfo_Value(take, "D_VOL"))
  for from = 0, count - 1, BLOCK do
    local size = math.min(BLOCK, count - from)
    buffer.clear()
    reaper.GetAudioAccessorSamples(accessor, RATE, 1, from / RATE, size, buffer)
    local part = buffer.table(1, size)
    for i = 1, size, 128 do
      local n = math.min(128, size - i + 1)
      for k = i, i + n - 1 do part[k] = part[k] * gain end
      file:write(string.pack("<" .. ("f"):rep(n), table.unpack(part, i, i + n - 1)))
    end
  end
  reaper.DestroyAudioAccessor(accessor)
  file:close()
  return true
end

local function name_of(item)
  local name = reaper.GetTakeName(reaper.GetActiveTake(item)):gsub("%.%w+$", ""):gsub('[<>:"/\\|%?%*%c]', " ")
  return name ~= "" and name or "Take"
end

local function free_path(folder, name, ending)
  local path, number = folder .. name .. ending, 2
  while exists(path) do path, number = folder .. name .. " " .. number .. ending, number + 1 end
  return path
end

-- Where the notes go as MIDI: a new track under the item's.
local function add_midi(item, notes, tuning)
  local track = reaper.GetMediaItem_Track(item)
  local start = reaper.GetMediaItemInfo_Value(item, "D_POSITION")
  local finish = start + reaper.GetMediaItemInfo_Value(item, "D_LENGTH")
  local index = math.floor(reaper.GetMediaTrackInfo_Value(track, "IP_TRACKNUMBER"))
  reaper.InsertTrackAtIndex(index, true)
  local new = reaper.GetTrack(0, index)
  local _, name = reaper.GetTrackName(track)
  reaper.GetSetMediaTrackInfo_String(new, "P_NAME", name .. " notes", true)
  local midi = reaper.CreateNewMIDIItemInProj(new, start, finish)
  local take = reaper.GetActiveTake(midi)
  for _, note in ipairs(notes) do
    local from = reaper.MIDI_GetPPQPosFromProjTime(take, start + note[1])
    local to = reaper.MIDI_GetPPQPosFromProjTime(take, math.min(start + note[2], finish))
    reaper.MIDI_InsertNote(take, false, false, from, math.max(to, from + 10), 0, note[3], 96, true)
  end
  reaper.MIDI_Sort(take)
  return midi
end

-- Starts listening to an item and returns what to look for, or nothing and why.
local function start(item, options, tag)
  local folder = reaper.GetResourcePath() .. [[\Data\]]
  local base = folder .. "Mercy Make Tab " .. tag
  local job = { item = item, options = options, reply = base .. ".reply", sound = base .. ".wav", request = base .. ".txt" }
  if not exists(PLUGIN) then return nil, "Mercy Suite isn't installed." end
  reaper.RecursiveCreateDirectory(folder, 0)
  os.remove(job.reply)
  local ok, problem = write_sound(item, job.sound)
  if not ok then return nil, problem end
  local place = reaper.GetMediaItemInfo_Value(item, "D_POSITION")
  local count, unit, tempo = reaper.TimeMap_GetTimeSigAtTime(0, place)
  local lines = { "sound=" .. job.sound, "reply=" .. job.reply, "strings=" .. options.strings, "count=" .. count, "unit=" .. unit }
  -- Reaper counts the beats of the time signature, the tab quarters.
  lines[#lines + 1] = string.format("tempo=%.6f", tempo)
  if options.in_time then lines[#lines + 1] = string.format("beat=%.6f", (reaper.TimeMap2_timeToBeats(0, place)) * 4 / unit) end
  local tabs = options.folder or (os.getenv("USERPROFILE") .. [[\Music\Mercy Suite\Tabs\]])
  reaper.RecursiveCreateDirectory(tabs, 0)
  job.tab = options.midi and base .. ".musicxml" or free_path(tabs, name_of(item), ".musicxml")
  lines[#lines + 1] = "tab=" .. job.tab
  local file = io.open(job.request, "wb")
  file:write(table.concat(lines, "\n"), "\n")
  file:close()
  reaper.ExecProcess(string.format('rundll32.exe "%s",make_tab %s', PLUGIN, job.request), -1)
  job.since = reaper.time_precise()
  return job
end

-- What came of it, once it did: the notes, or nothing and why.
local function result(job)
  local file = io.open(job.reply, "rb")
  if not file then
    if reaper.time_precise() - job.since > 180 then return true, nil, "Mercy Suite gave no answer." end
    return false
  end
  local text = file:read("a")
  file:close()
  for _, path in ipairs{ job.reply, job.sound, job.request } do os.remove(path) end
  if job.options.midi then os.remove(job.tab) end
  if not text:find("^ok") then return true, nil, (text:gsub("^error ", ""):gsub("%s+$", "")) end
  local notes = {}
  for from, to, pitch in text:gmatch("\n([%d%.]+) ([%d%.]+) (%d+)") do notes[#notes + 1] = { tonumber(from), tonumber(to), math.tointeger(tonumber(pitch)) } end
  return true, notes, nil, tonumber(text:match("^ok %d+ (%d+)"))
end

if tab_test then return { start = start, result = result, add_midi = add_midi } end

local items = {}
for i = 0, reaper.CountSelectedMediaItems(0) - 1 do items[#items + 1] = reaper.GetSelectedMediaItem(0, i) end
if #items == 0 then
  reaper.MB("Select an audio item first. Any recording works, and files dragged into the project do too.", "Make Tab", 0)
  return
end

local function kept(name, default) local value = reaper.GetExtState(EXT, name) return value ~= "" and value or default end
local strings, free = kept("strings", TUNINGS[1][2]), kept("free", "0") == "1"
local menu, actions = {}, {}
local function entry(label, action) menu[#menu + 1] = label actions[#actions + 1] = action end
local function run(midi)
  local jobs, problems = {}, {}
  for i, item in ipairs(items) do
    local job, problem = start(item, { strings = strings, in_time = not free, midi = midi }, i)
    if job then jobs[#jobs + 1] = job else problems[#problems + 1] = problem end
  end
  local function wait()
    for i = #jobs, 1, -1 do
      local done, notes, problem, missing = result(jobs[i])
      if done then
        local job = table.remove(jobs, i)
        if not notes then problems[#problems + 1] = problem
        elseif midi and reaper.ValidatePtr(job.item, "MediaItem*") then
          reaper.Undo_BeginBlock()
          add_midi(job.item, notes, strings)
          reaper.Undo_EndBlock("Make MIDI of a recording", -1)
        elseif not midi then
          if missing > 0 then problems[#problems + 1] = missing .. " notes don't fit this tuning, so they have no fret." end
          reaper.ExecProcess('cmd.exe /c start "" "' .. job.tab .. '"', -1)
        end
      end
    end
    if #jobs > 0 then
      local x, y = reaper.GetMousePosition()
      reaper.TrackCtl_SetToolTip("Listening...", x + 16, y + 16, true)
      return reaper.defer(wait)
    end
    reaper.TrackCtl_SetToolTip("", 0, 0, false)
    reaper.UpdateArrange()
    if #problems > 0 then reaper.MB(table.concat(problems, "\n"), "Make Tab", 0) end
  end
  wait()
end
entry("Open as tab", function() run(false) end)
entry("Add as MIDI under the track", function() run(true) end)
menu[#menu + 1] = ""
entry((free and "!" or "") .. "Not played in time", function() reaper.SetExtState(EXT, "free", free and "0" or "1", true) end)
menu[#menu + 1] = ">Tuning"
for i, tuning in ipairs(TUNINGS) do
  entry((i == #TUNINGS and "<" or "") .. (tuning[2] == strings and "!" or "") .. tuning[1], function() reaper.SetExtState(EXT, "strings", tuning[2], true) end)
end

-- A menu needs a window to belong to; this one has no size.
local x, y = reaper.GetMousePosition()
gfx.init("Make Tab", 0, 0, 0, x, y)
gfx.x, gfx.y = gfx.screentoclient(x, y)
local pick = gfx.showmenu(table.concat(menu, "|"))
gfx.quit()
if pick > 0 then actions[pick]() end
