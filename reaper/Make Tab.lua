-- Make Tab: turns the selected audio items into tab, or into a MIDI item under their track.
--
-- Mercy Suite listens, in a process of its own, so Reaper goes on playing meanwhile. An item played
-- to the project's tempo keeps its place in the bars. For anything else, such as a riff recorded
-- without a click, "Not played in time" lets each phrase find its own beat.

local EXT = "MercyMakeTab"
local listen = dofile(debug.getinfo(1, "S").source:match("^@(.*[\\/])") .. "Mercy Listen.lua")
local TUNINGS = {
  { "Standard", "40 45 50 55 59 64" }, { "Drop D", "38 45 50 55 59 64" },
  { "Half step down", "39 44 49 54 58 63" }, { "Whole step down", "38 43 48 53 57 62" },
  { "Drop C", "36 43 48 53 57 62" }, { "Drop B", "35 42 47 52 56 61" },
  { "Seven strings", "35 40 45 50 55 59 64" }, { "Bass", "28 33 38 43" }, { "Five-string bass", "23 28 33 38 43" },
}

-- The fret the first finger stays around. The same notes can be played in many places, so without it
-- the plugin can only guess.
local AREAS = { { "Automatic", "" }, { "Low, around fret 2", "2" }, { "Around fret 5", "5" }, { "Around fret 8", "8" }, { "Around fret 12", "12" } }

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

if tab_test then return { start = listen.start, result = listen.result, add_midi = add_midi } end

local items = {}
for i = 0, reaper.CountSelectedMediaItems(0) - 1 do items[#items + 1] = reaper.GetSelectedMediaItem(0, i) end
if #items == 0 then
  reaper.MB("Select an audio item first. Any recording works, and files dragged into the project do too.", "Make Tab", 0)
  return
end

local function kept(name, default) local value = reaper.GetExtState(EXT, name) return value ~= "" and value or default end
local strings, free = kept("strings", TUNINGS[1][2]), kept("free", "0") == "1"
local near = kept("near", "")
local menu, actions = {}, {}
local function entry(label, action) menu[#menu + 1] = label actions[#actions + 1] = action end
local function run(midi)
  local jobs, problems = {}, {}
  for i, item in ipairs(items) do
    local job, problem = listen.start(item, { strings = strings, in_time = not free, midi = midi, near = near ~= "" and near or nil }, i)
    if job then jobs[#jobs + 1] = job else problems[#problems + 1] = problem end
  end
  local function wait()
    for i = #jobs, 1, -1 do
      local done, notes, problem, missing = listen.result(jobs[i])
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
menu[#menu + 1] = ">Where on the neck"
for i, area in ipairs(AREAS) do
  entry((i == #AREAS and "<" or "") .. (area[2] == near and "!" or "") .. area[1], function() reaper.SetExtState(EXT, "near", area[2], true) end)
end

-- A menu needs a window to belong to; this one has no size.
local x, y = reaper.GetMousePosition()
gfx.init("Make Tab", 0, 0, 0, x, y)
gfx.x, gfx.y = gfx.screentoclient(x, y)
local pick = gfx.showmenu(table.concat(menu, "|"))
gfx.quit()
if pick > 0 then actions[pick]() end
