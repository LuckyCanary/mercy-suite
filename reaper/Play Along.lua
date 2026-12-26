-- Play Along: play along to one of your own tabs, a few times and loosely, and keep a recording
-- with a tab that matches it.
--
-- Pick a song and some bars, and "Set up" puts them into the project as a loop with a click. Every
-- time round is a pass. Mercy Suite hears each pass, the best one is used for each bar, and where
-- it differs from the tab you say what you played. What is kept is a clip of the clean guitar and
-- a text with the notes. What was set up is stored with the track, so it is there again later.

local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local tabs = dofile(HERE .. "Play Along Library.lua")
local listen = dofile(HERE .. "Mercy Listen.lua")
local tracks = dofile(HERE .. "Mercy Tracks.lua")

local EXT, TITLE, SETUP = "MercyPlayAlong", "Play Along", "P_EXT:play_along"
local test = play_along_test or {}
local CLIPS = test.clips or os.getenv("USERPROFILE") .. [[\Music\Mercy Suite\Test Clips\]]
local AT_ONCE = 2
local NOTES = { [0] = "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B" }
local TUNINGS = {
  ["40 45 50 55 59 64"] = "Standard", ["38 45 50 55 59 64"] = "Drop D", ["39 44 49 54 58 63"] = "Half step down",
  ["38 43 48 53 57 62"] = "Whole step down", ["36 43 48 53 57 62"] = "Drop C", ["35 42 47 52 56 61"] = "Drop B",
  ["35 40 45 50 55 59 64"] = "Seven strings", ["33 40 45 50 55 59 64"] = "Seven strings, low A",
}

local function kept(name, default) local value = reaper.GetExtState(EXT, name) return value ~= "" and value or default end
local function keep(name, value) reaper.SetExtState(EXT, name, tostring(value), true) end
local function pitch_name(pitch) return NOTES[pitch % 12] end
local function tuning_name(strings)
  local names = {}
  for i, pitch in ipairs(strings) do names[i] = pitch_name(pitch) end
  local name = TUNINGS[table.concat(strings, " ")]
  return (name and name .. "  " or "") .. table.concat(names, " "), name == "Standard"
end

local folder = test.data or kept("folder", "")
local songs = tabs.songs(folder) or {}
local screen, message = "pick", nil
-- What is picked: a song, its part, and the bars.
local pick = { search = "", speed = tonumber(kept("speed", "100")) }
-- What is set up in the project: { track, start, section, song, part }.
local session

-- Picking ----------------------------------------------------------------------------------

local function choose_part(part)
  pick.part, pick.tab = part, tabs.load(part.path)
  message = not pick.tab and "This part can't be read." or nil
  if not pick.tab then return end
  local first = 1
  for i, bar in ipairs(pick.tab.bars) do if bar.notes > 0 then first = i break end end
  pick.first, pick.last = first, math.min(first + 3, #pick.tab.bars)
end

local function choose_song(song)
  pick.song = song
  choose_part(song.parts[1])
end

local function found_songs()
  local found = {}
  for _, song in ipairs(songs) do
    local all, name = true, song.name:lower()
    for word in pick.search:lower():gmatch("%S+") do all = all and name:find(word, 1, true) end
    if all then found[#found + 1] = song end
  end
  return found
end

local function choose_folder()
  local ok, path = reaper.GetUserFileNameForRead(folder .. "/manifest.json", "The list of the tabs (manifest.json)", "json")
  if not ok then return end
  local new = path:match("^(.*)[\\/]")
  local list = tabs.songs(new)
  if not list then message = "There are no tabs in this folder." return end
  folder, songs, pick.song, pick.part, pick.tab, message = new, list, nil, nil, nil, nil
  keep("folder", folder)
end

-- Setting up -------------------------------------------------------------------------------

local function item_end(item)
  return reaper.GetMediaItemInfo_Value(item, "D_POSITION") + reaper.GetMediaItemInfo_Value(item, "D_LENGTH")
end

-- A bar line with nothing after it, so that new tempos move nothing: at the cursor if possible,
-- else after everything. Nothing if the last tempo is a ramp, which a new one would change.
local function free_bar()
  local last = 0
  for i = 0, reaper.CountMediaItems(0) - 1 do last = math.max(last, item_end(reaper.GetMediaItem(0, i))) end
  local count = reaper.CountTempoTimeSigMarkers(0)
  for i = 0, count - 1 do
    local _, time, _, _, _, _, _, ramp = reaper.GetTempoTimeSigMarker(0, i)
    if ramp and i == count - 1 then return nil end
    last = math.max(last, time)
  end
  local index = 0
  while true do
    local more, is_region, from, to = reaper.EnumProjectMarkers(index)
    if more == 0 then break end
    last, index = math.max(last, is_region and to or from), index + 1
  end
  local place = math.max(last, reaper.GetCursorPosition())
  local beats, bar = reaper.TimeMap2_timeToBeats(0, place)
  return beats > 0.0001 and bar + 1 or bar
end

-- The track to record on: the selected one if it takes a guitar.
local function selected_track()
  local track = reaper.CountSelectedTracks(0) == 1 and reaper.GetSelectedTrack(0, 0)
  if not track then return nil end
  local input = reaper.GetMediaTrackInfo_Value(track, "I_RECINPUT")
  local _, role = reaper.GetSetMediaTrackInfo_String(track, "P_EXT:play_along_backing", "", false)
  return input >= 0 and input < 4096 and role == "" and track or nil
end

local function set_tempos(section, bar)
  local empty = reaper.CountMediaItems(0) == 0 and reaper.CountTempoTimeSigMarkers(0) == 0
  local count, unit, tempo = reaper.TimeMap_GetTimeSigAtTime(0, reaper.TimeMap_GetMeasureInfo(0, bar))
  local function add(at, quarter, bpm, new_count, new_unit)
    reaper.SetTempoTimeSigMarker(0, -1, -1, at, quarter, bpm, new_count or 0, new_unit or 0, false)
  end
  local before = section.tempos[1]
  add(bar, 0, before.bpm, before.count, before.unit)
  for i = 2, #section.tempos do
    local now = section.tempos[i]
    local new_signature = now.count and (now.count ~= before.count or now.unit ~= before.unit)
    if new_signature or math.abs(now.bpm - before.bpm) > 0.001 then
      local unit_now = now.unit or before.unit
      add(bar + now.bar, now.quarter * unit_now / 4, now.bpm, new_signature and now.count, new_signature and now.unit)
    end
    before = { bpm = now.bpm, count = now.count or before.count, unit = now.unit or before.unit }
  end
  -- Whatever comes later goes on as before.
  if not empty then add(bar + 1 + #section.bars, 0, tempo, count, unit) end
  reaper.UpdateTimeline()
end

local function add_backing(section, name, own, origin, index)
  reaper.InsertTrackAtIndex(index, false)
  local track = reaper.GetTrack(0, index)
  reaper.GetSetMediaTrackInfo_String(track, "P_NAME", own and name .. " (your part)" or name, true)
  reaper.GetSetMediaTrackInfo_String(track, "P_EXT:play_along_backing", "1", true)
  reaper.SetMediaTrackInfo_Value(track, "D_VOL", 0.2)
  reaper.SetMediaTrackInfo_Value(track, "B_MUTE", own and 1 or 0)
  reaper.TrackFX_AddByName(track, "ReaSynth", false, -1)
  local item = reaper.CreateNewMIDIItemInProj(track, origin, origin + section.length)
  local take = reaper.GetActiveTake(item)
  for _, note in ipairs(section.notes) do
    local from = reaper.MIDI_GetPPQPosFromProjTime(take, origin + note.from)
    local to = reaper.MIDI_GetPPQPosFromProjTime(take, origin + note.to)
    reaper.MIDI_InsertNote(take, false, false, from, math.max(to - 5, from + 10), 0, note.pitch, 80, true)
  end
  reaper.MIDI_Sort(take)
end

local function recording() return reaper.GetPlayState() & 4 == 4 end

local function loop_on()
  reaper.GetSet_LoopTimeRange(true, true, session.start, session.origin + session.section.length, false)
  reaper.GetSetRepeat(1)
end

local passes, pinned, left_out, chosen, bar_shown = {}, {}, {}, {}, 1

local function start_session(new)
  session = new
  session.origin = session.start + session.section.lead
  passes, pinned, left_out, chosen, bar_shown = {}, {}, {}, {}, 1
end

-- Puts the picked bars into the project, as one undo step.
local function set_up()
  if recording() then message = "Stop recording first." return end
  local bar, moved = free_bar(), false
  if not bar then
    reaper.Main_OnCommand(40859, 0)
    bar, moved = free_bar() or 0, true
  end
  local section = tabs.section(pick.tab, pick.first, pick.last, pick.speed / 100)
  local track, problem = selected_track(), nil
  reaper.Undo_BeginBlock()
  reaper.PreventUIRefresh(1)
  set_tempos(section, bar)
  local start = reaper.TimeMap_GetMeasureInfo(0, bar)
  if not track then
    track, problem = tracks.add_track("Guitar")
    reaper.GetSetMediaTrackInfo_String(track, "P_NAME", "Guitar", true)
    -- Each pass gets a lane of its own.
    reaper.SetMediaTrackInfo_Value(track, "I_FREEMODE", 2)
  end
  reaper.SetMediaTrackInfo_Value(track, "I_RECARM", 1)
  start_session{ track = track, start = start, section = section, song = pick.song.name, part = pick.part.name }
  reaper.GetSetMediaTrackInfo_String(track, SETUP, table.concat({
    string.format("%.9f", start), pick.first, pick.last, pick.speed, pick.part.target, session.song, session.part,
  }, "\t"), true)
  local index = math.floor(reaper.GetMediaTrackInfo_Value(track, "IP_TRACKNUMBER"))
  for _, part in ipairs(pick.song.parts) do
    local own = part == pick.part
    local tab = own and pick.tab or tabs.load(part.path)
    if tab and #tab.bars >= pick.first then
      local backing = tabs.section(tab, pick.first, math.min(pick.last, #tab.bars), section.speed)
      if #backing.notes > 0 then
        add_backing(backing, part.name, own, session.origin, index)
        index = index + 1
      end
    end
  end
  reaper.AddProjectMarker(0, true, start, session.origin + section.length, session.song .. ", bars " .. pick.first .. " to " .. pick.last, -1)
  loop_on()
  -- The metronome, which also counts the free bar before each pass.
  reaper.Main_OnCommand(41745, 0)
  reaper.SetOnlyTrackSelected(track)
  reaper.SetEditCurPos(start, true, false)
  reaper.PreventUIRefresh(-1)
  reaper.TrackList_AdjustWindows(false)
  reaper.UpdateArrange()
  reaper.Undo_EndBlock("Play Along: set up " .. session.song, -1)
  message = problem or moved and "Set up in a new project tab, as the tempo here is still changing at the end." or nil
  screen = "play"
end

-- What was set up in this project before, if anything.
local function find_session()
  for i = reaper.CountTracks(0) - 1, 0, -1 do
    local track = reaper.GetTrack(0, i)
    local _, text = reaper.GetSetMediaTrackInfo_String(track, SETUP, "", false)
    local start, first, last, speed, target, song, part = text:match("^([^\t]+)\t(%d+)\t(%d+)\t(%d+)\t([^\t]+)\t([^\t]*)\t([^\t]*)$")
    local tab = start and tabs.load(folder .. "/" .. target)
    if tab and tonumber(last) <= #tab.bars then
      start_session{
        track = track, start = tonumber(start), song = song, part = part,
        section = tabs.section(tab, tonumber(first), tonumber(last), tonumber(speed) / 100),
      }
      return true
    end
  end
  session = nil
  return false
end

-- Recording and listening ------------------------------------------------------------------

local function record()
  if not recording() then
    message = nil
    loop_on()
    reaper.SetMediaTrackInfo_Value(session.track, "I_RECARM", 1)
    reaper.SetEditCurPos(session.start, true, false)
    reaper.Main_OnCommand(1013, 0)
  else
    reaper.Main_OnCommand(40667, 0)
  end
end

-- How much of an item a take has sound for. The last time round is often only a moment.
local function sound_length(take)
  local source = reaper.GetMediaItemTake_Source(take)
  local length = source and reaper.GetMediaSourceLength(source) or 0
  return (length - reaper.GetMediaItemTakeInfo_Value(take, "D_STARTOFFS")) / reaper.GetMediaItemTakeInfo_Value(take, "D_PLAYRATE")
end

-- The passes on the track, whether Reaper made takes, lanes or items of them.
local function recorded()
  local found, finish = {}, session.origin + session.section.length
  for i = 0, reaper.CountTrackMediaItems(session.track) - 1 do
    local item = reaper.GetTrackMediaItem(session.track, i)
    local position = reaper.GetMediaItemInfo_Value(item, "D_POSITION")
    local from = math.max(session.start, position)
    for k = 0, reaper.CountTakes(item) - 1 do
      local take = reaper.GetTake(item, k)
      if take and not reaper.TakeIsMIDI(take) then
        local to = math.min(finish, item_end(item), position + sound_length(take))
        -- Not worth hearing unless it reaches into the first bar.
        if to > session.origin + 0.5 and to - from > 0.5 then
          found[#found + 1] = {
            item = item, take = take, from = from - position, length = to - from, late = from - session.origin,
            key = string.format("%s %.3f %.3f", select(2, reaper.GetSetMediaItemTakeInfo_String(take, "GUID", "", false)), from, to),
            lane = math.floor(reaper.GetMediaItemInfo_Value(item, "I_FIXEDLANE")), place = #found,
          }
        end
      end
    end
  end
  table.sort(found, function(a, b) return a.lane < b.lane or a.lane == b.lane and a.place < b.place end)
  return found
end

local queue, jobs, heard_now = {}, {}, {}

local function choose_passes()
  chosen = tabs.choose(passes, #session.section.bars, pinned)
end

local function open_questions(bar)
  local count = 0
  for _, one in ipairs(passes[chosen[bar]].bars[bar].differences) do if not one.answer then count = count + 1 end end
  return left_out[bar] and 0 or count
end

local function hear()
  local known = {}
  for _, pass in ipairs(passes) do known[pass.key] = pass end
  queue, heard_now = {}, recorded()
  for i, pass in ipairs(heard_now) do
    if known[pass.key] then heard_now[i] = known[pass.key] else queue[#queue + 1] = pass end
  end
  message = #heard_now == 0 and "Nothing is recorded in these bars yet." or nil
end

local function keep_listening()
  while #queue > 0 and #jobs < AT_ONCE do
    local pass = table.remove(queue, 1)
    local job, problem = listen.start(pass.item, {
      take = pass.take, from = pass.from, length = pass.length, strings = table.concat(session.section.strings, " "),
      in_time = true, midi = true,
    }, "pass " .. #queue + 1)
    if job then
      job.pass, job.session = pass, session
      jobs[#jobs + 1] = job
    else message = problem end
  end
  for i = #jobs, 1, -1 do
    local done, notes, problem = listen.result(jobs[i])
    if done then
      local job = table.remove(jobs, i)
      if notes and job.session == session then
        for _, note in ipairs(notes) do note[1], note[2] = note[1] + job.pass.late, note[2] + job.pass.late end
        local result = tabs.compare(session.section, notes)
        job.pass.bars, job.pass.shift = result.bars, result.shift
      elseif not notes then message = problem end
      if #jobs == 0 and #queue == 0 and job.session == session then
        passes = {}
        for _, pass in ipairs(heard_now) do if pass.bars then passes[#passes + 1] = pass end end
        if #passes > 0 then
          -- A pass chosen by hand may have moved to another place in the list, and one without
          -- any notes doesn't matter.
          pinned, message = {}, nil
          choose_passes()
          screen, bar_shown = "review", 1
          for bar = 1, #chosen do if open_questions(bar) > 0 then bar_shown = bar break end end
        end
      end
    end
  end
end

-- Answers ----------------------------------------------------------------------------------

local function shown() return passes[chosen[bar_shown]].bars[bar_shown] end

local function answer_bar(answer)
  for _, one in ipairs(shown().differences) do one.answer = answer end
  left_out[bar_shown] = nil
end

local function next_pass()
  pinned[bar_shown] = chosen[bar_shown] % #passes + 1
  choose_passes()
end

local playing_until
local function play_bar()
  if playing_until then reaper.OnStopButton() return end
  local pass, bar = passes[chosen[bar_shown]], session.section.bars[bar_shown]
  if not reaper.ValidatePtr2(0, pass.item, "MediaItem*") then return end
  if reaper.GetMediaTrackInfo_Value(session.track, "I_FREEMODE") == 2 then
    reaper.SetMediaTrackInfo_Value(session.track, "C_LANEPLAYS:" .. pass.lane, 1)
  end
  reaper.SetActiveTake(pass.take)
  reaper.UpdateArrange()
  reaper.GetSetRepeat(0)
  reaper.SetEditCurPos(session.origin + bar.from + math.min(0, pass.shift), true, false)
  reaper.OnPlayButton()
  playing_until = { time = session.origin + bar.to + math.max(0, pass.shift), since = reaper.time_precise() }
end

local function watch_playing()
  if not playing_until then return end
  local on = reaper.GetPlayState() & 1 == 1
  if on and reaper.GetPlayPosition() < playing_until.time then return end
  -- Playing takes a moment to start.
  if not on and reaper.time_precise() - playing_until.since < 0.3 then return end
  if on then reaper.OnStopButton() end
  reaper.GetSetRepeat(1)
  playing_until = nil
end

-- Keeping bars of the same pass again replaces the clip made of them before.
local kept_clips = {}
local function replace_clips(pass, first, last)
  for i = #kept_clips, 1, -1 do
    local old = kept_clips[i]
    if old.key == pass.key and old.first <= last and old.last >= first then
      os.remove(old.path)
      os.remove((old.path:gsub("%.wav$", ".txt")))
      table.remove(kept_clips, i)
    end
  end
end

local function keep_clips()
  local clips = tabs.clips(session.section, passes, chosen, left_out)
  local count, open = 0, 0
  for bar = 1, #chosen do if open_questions(bar) > 0 then open = open + 1 end end
  reaper.RecursiveCreateDirectory(CLIPS, 0)
  for _, clip in ipairs(clips) do
    local pass, section = passes[clip.pass], session.section
    local first, last = section.bars[clip.first].number, section.bars[clip.last].number
    local name = listen.file_name(string.format("%s - %s - %s", session.song, session.part, first == last and "bar " .. first or "bars " .. first .. " to " .. last))
    replace_clips(pass, first, last)
    local path = listen.free_path(CLIPS, name, ".wav")
    local from = clip.from - pass.late
    local ok, problem = listen.write_sound(pass.item, path, { take = pass.take, from = pass.from + from, length = clip.to - clip.from })
    local file = ok and io.open((path:gsub("%.wav$", ".txt")), "wb")
    if not file then message = problem or "The clip couldn't be saved." return end
    file:write(tabs.clip_text(section, clip))
    file:close()
    kept_clips[#kept_clips + 1] = { path = path, key = pass.key, first = first, last = last }
    count = count + #clip.notes
  end
  local rest = open > 0 and string.format("  %d %s left out, with questions still open.", open, open == 1 and "bar was" or "bars were") or ""
  message = #clips == 0 and "Nothing to keep yet: say what you played where it differs from the tab."
    or string.format("Kept %d %s with %d notes.", #clips, #clips == 1 and "clip" or "clips", count) .. rest
  return clips
end

-- Window -----------------------------------------------------------------------------------

local me = reaper.genGuid()
local scale, clicked, down, pressed_on, wheel, scroll = 1, nil, false, nil, 0, 0
local TEAL, RED = { 42, 110, 108 }, { 156, 72, 72 }
local BACK, PAPER = { 27, 29, 36 }, { 34, 37, 46 }
local WHITE, GREY, GREEN, AMBER, PINK = { 236, 238, 243 }, { 150, 155, 168 }, { 110, 200, 140 }, { 240, 185, 80 }, { 245, 120, 120 }
local SIGNS = { { "palm_mute", "PM" }, { "bend", "b" }, { "hammer_pull", "h" }, { "slide", "/" }, { "vibrato", "~" }, { "harmonic", "<>" }, { "trill", "tr" } }

local function colour(c, a) gfx.set(c[1] / 255, c[2] / 255, c[3] / 255, a or 1) end
local function font(size, bold) gfx.setfont(1, "Segoe UI", math.floor(size + 0.5), bold and 98 or 0) end
local function inside(x, y, w, h)
  return gfx.mouse_x >= x and gfx.mouse_x < x + w and gfx.mouse_y >= y and gfx.mouse_y < y + h
end
local function text(label, x, y, w, h, flags)
  gfx.x, gfx.y = x, y
  gfx.drawstr(label, flags or 5, x + w, y + h)
end
local function area(id, x, y, w, h)
  if clicked == "down" and inside(x, y, w, h) then pressed_on = id end
  return clicked == "up" and pressed_on == id and inside(x, y, w, h)
end
local function button(id, label, x, y, w, h, tint, off)
  local over, back = inside(x, y, w, h) and not off, tint or { 46, 50, 61 }
  colour(off and { 35, 38, 46 } or { back[1] + (over and 18 or 0), back[2] + (over and 18 or 0), back[3] + (over and 20 or 0) })
  gfx.rect(x, y, w, h)
  colour(off and { 110, 114, 124 } or WHITE)
  font(math.min(16 * scale, h * 0.55))
  text(label, x, y, w, h)
  return area(id, x, y, w, h) and not off
end

-- What the tab shows: each mark has a time, an end, a string, a label and a colour.
local function marks_of(notes)
  local marks = {}
  for i, note in ipairs(notes) do
    local sign
    for _, pair in ipairs(SIGNS) do if note.marks[pair[1]] then sign = pair[2] break end end
    marks[i] = { from = note.from, to = note.to, string = note.string, label = tostring(note.fret), sign = sign, colour = WHITE }
  end
  return marks
end

-- A piece of tab from the time `left`. `now` lights up the notes that sound.
local function draw_tab(section, marks, x, y, w, h, left, per_second, now)
  local strings = #section.strings
  local gap = h / (strings + 1.6)
  local size, top = gap * 1.05, y + gap * 1.3
  local function to_x(time) return x + (time - left) * per_second end
  local right = left + w / per_second
  colour(PAPER) gfx.rect(x, y, w, h)
  for i = 1, strings do
    colour(GREY, 0.45)
    gfx.rect(x, top + (i - 1) * gap, w, math.max(1, scale))
  end
  font(gap * 0.6)
  for _, bar in ipairs(section.bars) do
    if bar.from >= left - 0.001 and bar.from <= right then
      colour(GREY, 0.9) gfx.rect(to_x(bar.from), top, 2 * scale, gap * (strings - 1))
      text(tostring(bar.number), to_x(bar.from) + 4 * scale, y, gap * 3, gap * 0.8, 4)
    end
    for beat = 1, bar.count - 1 do
      local time = bar.from + (bar.to - bar.from) * beat / bar.count
      if time >= left and time <= right then colour(GREY, 0.18) gfx.rect(to_x(time), top, 1, gap * (strings - 1)) end
    end
  end
  if section.length >= left and section.length <= right then colour(GREY, 0.9) gfx.rect(to_x(section.length), top, 4 * scale, gap * (strings - 1)) end
  local signed
  for _, mark in ipairs(marks) do
    if mark.from >= left - 0.05 and mark.from <= right then
      local on = now and now >= mark.from and now < math.max(mark.to, mark.from + 0.1)
      font(size, true)
      local width, height = gfx.measurestr(mark.label)
      local at, line = to_x(mark.from) + 5 * scale, top + (mark.string - 1) * gap
      if at + width < x + w then
        colour(on and TEAL or PAPER) gfx.rect(at - 1, line - gap * 0.45, width + 2, gap * 0.9)
        colour(mark.colour)
        gfx.x, gfx.y = at, line - height / 2
        gfx.drawstr(mark.label)
        if mark.sign and signed ~= mark.from then
          signed = mark.from
          font(gap * 0.5) colour(AMBER)
          text(mark.sign, at, y + gap * 0.6, gap * 2, gap * 0.4, 4)
        end
      end
    end
  end
end

local function draw_strings(section, x, y, w, h)
  local gap = h / (#section.strings + 1.6)
  font(gap * 0.7, true) colour(AMBER)
  for i = 1, #section.strings do
    text(pitch_name(section.strings[#section.strings - i + 1]), x, y + gap * (0.8 + i - 1), w, gap)
  end
end

-- Wide enough for the closest notes, but with some of the next bar in sight.
local function tab_width(section, w, h)
  local digit = h / (#section.strings + 1.6) * 1.05
  local closest, before = {}, nil
  for _, note in ipairs(section.notes) do
    if before and note.from - before > 0.01 then closest[#closest + 1] = note.from - before end
    before = note.from
  end
  table.sort(closest)
  local space = closest[#closest // 10 + 1] or 1
  local bar = section.length / #section.bars
  return math.min(math.max(digit * 1.2 / space, w / (3 * bar)), w / (1.3 * bar))
end

local function draw_tuning(strings, x, y, w, h)
  local name, standard = tuning_name(strings)
  font(h * 0.75, true)
  colour(standard and GREY or AMBER)
  text("Tuning: " .. name, x, y, w, h, 6)
end

local function draw_message(x, y, w, h)
  if not message then return end
  font(15 * scale) colour(AMBER)
  text(message, x, y, w, h, 4)
end

local preview
local function draw_pick(w, h, pad)
  local s = scale
  local bh, list_w = 30 * s, w * 0.42
  colour(PAPER) gfx.rect(pad, pad, list_w, bh)
  font(16 * s) colour(pick.search == "" and GREY or WHITE)
  text(pick.search == "" and "Type to search" or pick.search .. "|", pad + 8 * s, pad, list_w - 16 * s, bh, 4)
  local found, row, top = found_songs(), 24 * s, pad * 2 + bh
  local rows = math.floor((h - top - pad * 2 - bh) / row)
  if inside(pad, top, list_w, rows * row) then scroll = scroll - wheel end
  scroll = math.max(0, math.min(scroll, #found - rows))
  for i = 1, rows do
    local song = found[i + scroll]
    if not song then break end
    local y = top + (i - 1) * row
    if song == pick.song then colour(TEAL) gfx.rect(pad, y, list_w, row) elseif inside(pad, y, list_w, row) then colour({ 46, 50, 61 }) gfx.rect(pad, y, list_w, row) end
    font(15 * s) colour(WHITE)
    text(song.name, pad + 8 * s, y, list_w - 16 * s, row, 4)
    if area(song, pad, y, list_w, row) then choose_song(song) end
  end
  if button("folder", "Folder of the tabs", pad, h - pad - bh, 150 * s, bh) then choose_folder() end
  font(14 * s) colour(GREY)
  text(#found .. " songs", pad + 160 * s, h - pad - bh, list_w - 160 * s, bh, 4)

  local x = pad * 2 + list_w
  local right = w - x - pad
  if not pick.song then
    font(18 * s) colour(GREY)
    text(#songs == 0 and "There are no tabs in " .. folder or "Pick a song to play along to.", x, pad, right, h - pad * 2)
    draw_message(x, h - pad - bh, right, bh)
    return
  end
  local y = pad
  font(14 * s) colour(GREY) text("Guitar part", x, y, right, 18 * s, 4)
  y = y + 20 * s
  local at = x
  for _, part in ipairs(pick.song.parts) do
    font(16 * s)
    local width = math.min(right, gfx.measurestr(part.name) + 24 * s)
    if at + width > x + right then at, y = x, y + bh + 5 * s end
    if button(part, part.name, at, y, width, bh, part == pick.part and TEAL) then choose_part(part) end
    at = at + width + 5 * s
  end
  y = y + bh + pad
  if pick.tab then
    draw_tuning(pick.tab.strings, x - 8 * s, y, right, 26 * s)
    y = y + 26 * s + pad
    font(14 * s) colour(GREY)
    text(string.format("Bars %d to %d.  Click a bar, or drag over some.", pick.first, pick.last), x, y, right, 18 * s, 4)
    y = y + 20 * s
    local columns = math.max(8, math.floor(right / (34 * s) / 4) * 4)
    local cell_w, cell_h = right / columns, math.min(24 * s, (h - y - 230 * s) / math.ceil(#pick.tab.bars / columns))
    font(math.min(13 * s, cell_h * 0.8))
    for number, bar in ipairs(pick.tab.bars) do
      local cx, cy = x + (number - 1) % columns * cell_w, y + (number - 1) // columns * cell_h
      local chosen_bar = number >= pick.first and number <= pick.last
      colour(chosen_bar and TEAL or bar.notes > 0 and { 52, 57, 70 } or PAPER)
      gfx.rect(cx, cy, cell_w - 2, cell_h - 2)
      colour(bar.notes > 0 and WHITE or GREY)
      text(tostring(number), cx, cy, cell_w - 2, cell_h - 2)
      if inside(cx, cy, cell_w, cell_h) then
        if clicked == "down" then pick.anchor = number end
        if pick.anchor and down then pick.first, pick.last = math.min(pick.anchor, number), math.max(pick.anchor, number) end
      end
    end
    if not down then pick.anchor = nil end
    -- How the picked bars start.
    local tab_y, tab_h = h - pad * 3 - bh * 2 - 130 * s, 130 * s
    local key = table.concat({ pick.part.path, pick.first, pick.last }, " ")
    if not preview or preview.key ~= key then
      local section = tabs.section(pick.tab, pick.first, pick.last, 1)
      preview = { key = key, section = section, marks = marks_of(section.notes) }
    end
    draw_tab(preview.section, preview.marks, x, tab_y, right, tab_h, -0.05, tab_width(preview.section, right, tab_h))
  end
  y = h - pad - bh
  draw_message(x, y - bh - pad, right, bh)
  font(16 * s) colour(WHITE) text("Speed", x, y, 50 * s, bh, 4)
  if button("slower", "-", x + 55 * s, y, bh, bh, nil, pick.speed <= 50) then pick.speed = pick.speed - 5 keep("speed", pick.speed) end
  font(16 * s, true) colour(WHITE) text(pick.speed .. "%", x + 55 * s + bh, y, 60 * s, bh)
  if button("faster", "+", x + 115 * s + bh, y, bh, bh, nil, pick.speed >= 100) then pick.speed = pick.speed + 5 keep("speed", pick.speed) end
  if session and button("back", "Back", x + right - 235 * s, y, 70 * s, bh) then screen = "play" end
  if button("set up", "Set up", x + right - 160 * s, y, 160 * s, bh, TEAL, not pick.tab) then set_up() end
end

local function draw_title(w, pad)
  font(18 * scale, true) colour(WHITE)
  text(session.song .. "  -  " .. session.part, pad, pad, w * 0.6, 26 * scale, 4)
  draw_tuning(session.section.strings, w * 0.6, pad, w * 0.4 - pad, 26 * scale)
end

local function draw_play(w, h, pad)
  local s, section = scale, session.section
  draw_title(w, pad)
  session.marks = session.marks or marks_of(section.notes)
  local bh, on = 40 * s, reaper.GetPlayState() & 1 == 1
  local now = (on and reaper.GetPlayPosition() or reaper.GetCursorPosition()) - session.origin
  if now < -section.lead - 0.1 or now > section.length + 0.1 then now = -section.lead end
  local names, top = 30 * s, pad * 2 + 26 * s
  local whole = h - top - bh - pad * 2
  local big, small = whole * 0.62, whole * 0.32
  local tab_w = w - pad * 2 - names
  local per_second = tab_width(section, tab_w, big)
  local cursor = tab_w * 0.2
  draw_strings(section, pad, top, names, big)
  draw_tab(section, session.marks, pad + names, top, tab_w, big, now - cursor / per_second, per_second, on and now)
  colour(TEAL) gfx.rect(pad + names + cursor, top, 3 * s, big)
  if now < 0 then
    -- The free bar counts down to the first one.
    local bar = section.bars[1]
    local beat = math.floor((now + section.lead) / section.lead * bar.count + 0.001) + 1
    font(big * 0.35, true) colour(AMBER)
    text(on and tostring(math.max(1, math.min(beat, bar.count))) or "", pad + names, top, cursor, big)
  end
  -- The bars after this one, standing still so that they can be read ahead.
  local current = 0
  for i, bar in ipairs(section.bars) do if now >= bar.from - 0.001 then current = i end end
  local ahead = section.bars[current % #section.bars + 1]
  font(14 * s) colour(GREY)
  text("Next", pad, top + big + whole * 0.06, names, small, 4)
  local shown_bars = math.max(2, math.min(3, section.length / #section.bars > 3 and 2 or 3))
  draw_tab(section, session.marks, pad + names, top + big + whole * 0.06, tab_w, small, ahead.from - 0.03, tab_w / (shown_bars * section.length / #section.bars))

  local y, rec = h - pad - bh, recording()
  if button("record", rec and "Stop" or "Record", pad, y, 170 * s, bh, RED, #jobs > 0) then record() end
  if button("bars", "Other bars", pad + 180 * s, y, 120 * s, bh, nil, rec) then screen, message = "pick", nil end
  if button("hear", #passes > 0 and "Compare" or "Listen", pad + 310 * s, y, 120 * s, bh, nil, rec or #jobs > 0) then hear() end
  if #jobs > 0 or #queue > 0 then
    font(16 * s) colour(AMBER)
    text(string.format("Listening, %d of %d passes to go...", #jobs + #queue, #heard_now), pad + 445 * s, y, w - 455 * s, bh, 4)
  elseif rec then
    font(16 * s) colour(GREY)
    text("Play loosely. It goes round until you press Stop, or the space bar.", pad + 445 * s, y, w - 455 * s, bh, 4)
  else draw_message(pad + 445 * s, y, w - 455 * s, bh) end
end

local function string_name(section, number)
  return string.format("string %d (%s)", number, pitch_name(section.strings[#section.strings - number + 1]))
end

-- The marks of a compared bar: right notes white, the tab's own amber, what was heard pink.
local function marks_of_bar(bar)
  local marks = {}
  for _, note in ipairs(bar.right) do marks[#marks + 1] = { from = note.from, to = note.to, string = note.string, label = tostring(note.fret), colour = WHITE } end
  for _, one in ipairs(bar.differences) do
    local tab, heard = one.answer ~= "heard" and one.note, one.answer ~= "tab" and one.spot
    if tab then
      marks[#marks + 1] = { from = one.note.from, to = one.note.to, string = one.note.string, label = tostring(one.note.fret), colour = one.answer and GREEN or AMBER }
    end
    if heard and not (tab and one.spot.string == one.note.string) then
      marks[#marks + 1] = { from = one.at, to = one.sound.to, string = one.spot.string, label = tostring(one.spot.fret), colour = one.answer and GREEN or PINK }
    elseif heard then
      marks[#marks].label = one.note.fret .. ">" .. one.spot.fret
    end
  end
  return marks
end

local function draw_review(w, h, pad)
  local s, section = scale, session.section
  draw_title(w, pad)
  local y, bh, full = pad * 2 + 26 * s, 32 * s, w - pad * 2
  -- A box for each bar, with the pass that is used.
  local columns = math.min(#section.bars, 16)
  local cell_w, cell_h = math.min(full / columns, 110 * s), 40 * s
  for i, bar in ipairs(section.bars) do
    local x, cy = pad + (i - 1) % columns * cell_w, y + (i - 1) // columns * cell_h
    local score, open = passes[chosen[i]].bars[i].score, open_questions(i)
    colour(left_out[i] and { 35, 38, 46 } or open == 0 and { 44, 104, 70 } or score >= 0.7 and { 140, 104, 40 } or { 140, 62, 62 })
    gfx.rect(x, cy, cell_w - 3, cell_h - 3)
    if i == bar_shown then colour(WHITE) for k = 0, math.floor(2 * s) do gfx.rect(x + k, cy + k, cell_w - 3 - 2 * k, cell_h - 3 - 2 * k, false) end end
    colour(left_out[i] and GREY or WHITE)
    font(14 * s, true) text("Bar " .. bar.number, x, cy + 2 * s, cell_w - 3, 18 * s)
    font(12 * s) text(left_out[i] and "left out" or open > 0 and open .. " open" or "ready", x, cy + 18 * s, cell_w - 3, 16 * s)
    if area("bar" .. i, x, cy, cell_w - 3, cell_h - 3) then bar_shown, scroll = i, 0 end
  end
  y = y + math.ceil(#section.bars / columns) * cell_h + pad
  local bar, place = shown(), section.bars[bar_shown]
  local names, tab_h = 30 * s, math.min(200 * s, h * 0.3)
  draw_strings(section, pad, y, names, tab_h)
  local space = (place.to - place.from) * 1.04
  draw_tab(section, marks_of_bar(bar), pad + names, y, full - names, tab_h, place.from - space * 0.02, (full - names) / space)
  if playing_until then
    local at = (reaper.GetPlayPosition() - session.origin - passes[chosen[bar_shown]].shift - place.from) / space + 0.02
    if at >= 0 and at < 1 then colour(TEAL) gfx.rect(pad + names + at * (full - names), y, 3 * s, tab_h) end
  end
  y = y + tab_h + 6 * s
  font(14 * s) colour(GREY)
  text(#bar.differences == 0 and "This bar matches the tab." or left_out[bar_shown] and "This bar is left out." or
    string.format("%d of %d notes are right. Amber is the tab, pink is what was heard. What did you play?", #bar.right, #bar.right + #bar.differences), pad, y, full, 20 * s, 4)
  y = y + 24 * s

  -- One row for each difference.
  local row, bottom = 32 * s, h - pad * 2 - bh * 2 - 34 * s
  local rows = math.max(1, math.floor((bottom - y) / row))
  if inside(pad, y, full, rows * row) then scroll = scroll - wheel end
  scroll = math.max(0, math.min(scroll, #bar.differences - rows))
  local bw = 185 * s
  for i = 1, rows do
    local one = bar.differences[i + scroll]
    if not one then break end
    local ry = y + (i - 1) * row
    local tab = one.note and string.format("%d on %s", one.note.fret, string_name(section, one.note.string)) or "nothing"
    local sound = one.sound and (one.spot and string.format("%s, %d on %s", pitch_name(one.sound.pitch), one.spot.fret, string_name(section, one.spot.string)) or pitch_name(one.sound.pitch)) or "nothing"
    font(15 * s) colour(WHITE)
    local beat = (one.at - place.from) / (place.to - place.from) * place.count + 1
    text(string.format("Beat %.1f", beat), pad, ry, 70 * s, row, 4)
    colour(AMBER) text("Tab: " .. tab, pad + 72 * s, ry, 190 * s, row, 4)
    colour(PINK) text("Heard: " .. sound .. (one.guess and "  (easily misheard)" or ""), pad + 265 * s, ry, full - 275 * s - bw * 2, row, 4)
    if button("tab" .. i, "I played the tab", pad + full - bw * 2 - 5 * s, ry + 2 * s, bw, row - 4 * s, one.answer == "tab" and TEAL) then one.answer, left_out[bar_shown] = "tab", nil end
    if button("heard" .. i, "I played what was heard", pad + full - bw, ry + 2 * s, bw, row - 4 * s, one.answer == "heard" and TEAL) then one.answer, left_out[bar_shown] = "heard", nil end
  end
  if #bar.differences > rows then
    font(13 * s) colour(GREY)
    text(string.format("%d to %d of %d, scroll for more", scroll + 1, math.min(#bar.differences, scroll + rows), #bar.differences), pad, y + rows * row, full, 18 * s, 4)
  end

  y = h - pad * 2 - bh * 2
  local none = #bar.differences == 0
  local x = pad
  local function add(id, label, width, tint, off)
    local hit = button(id, label, x, y, width * s, bh, tint, off)
    x = x + (width + 6) * s
    return hit
  end
  if add("play bar", playing_until and "Stop" or "Hear this bar", 130) then play_bar() end
  if add("pass", string.format("Pass %d of %d", chosen[bar_shown], #passes), 120, nil, #passes < 2) then next_pass() end
  if add("all tab", "Whole bar: the tab", 160, nil, none) then answer_bar("tab") end
  if add("all heard", "Whole bar: as heard", 170, nil, none) then answer_bar("heard") end
  if add("out", left_out[bar_shown] and "Use this bar" or "Leave this bar out", 160) then left_out[bar_shown] = not left_out[bar_shown] or nil end
  x, y = pad, y + bh + pad
  if add("more", "More passes", 130) then screen, message = "play", nil end
  if add("keep", "Keep as test clip", 170, TEAL) then keep_clips() end
  draw_message(x + 6 * s, y, w - x - pad, bh)
end

-- Running ----------------------------------------------------------------------------------

local function type_search(key)
  if key == 8 then pick.search = pick.search:sub(1, (utf8.offset(pick.search, -1) or 1) - 1)
  elseif key >= 32 and key < 256 then pick.search = pick.search .. utf8.char(key)
  elseif key == 13 and pick.tab then set_up() return
  else return end
  scroll = 0
end

local function press(key)
  if screen == "pick" then type_search(key)
  elseif key == 26 then reaper.Undo_DoUndo2(0)
  elseif screen == "play" and key == 32 and #jobs == 0 then record()
  elseif screen == "review" then
    if key == 32 then play_bar()
    elseif key == 1818584692 then bar_shown, scroll = math.max(1, bar_shown - 1), 0
    elseif key == 1919379572 then bar_shown, scroll = math.min(#chosen, bar_shown + 1), 0 end
  end
end

local project_seen, was_recording, to_hear
local function loop()
  scale = math.max(1, gfx.ext_retina)
  local held = gfx.mouse_cap & 1 == 1
  clicked = held and not down and "down" or not held and down and "up" or nil
  if clicked == "down" then pressed_on = nil end
  down = held
  wheel, gfx.mouse_wheel = gfx.mouse_wheel // 40, 0
  local project = reaper.EnumProjects(-1)
  if project ~= project_seen or session and not reaper.ValidatePtr2(0, session.track, "MediaTrack*") then
    -- Setting up may have opened this project.
    if not (session and reaper.ValidatePtr2(0, session.track, "MediaTrack*")) then
      screen = find_session() and "play" or "pick"
    end
    project_seen = project
  end
  if session then
    if was_recording and not recording() then to_hear = true end
    if to_hear and #jobs == 0 and #queue == 0 then
      to_hear = false
      hear()
    end
    was_recording = recording()
    keep_listening()
    watch_playing()
  end
  colour(BACK) gfx.rect(0, 0, gfx.w, gfx.h)
  local draw = screen == "pick" and draw_pick or screen == "play" and draw_play or draw_review
  draw(gfx.w, gfx.h, 10 * scale)
  gfx.update()
  local key = gfx.getchar()
  if key == -1 or key == 27 or reaper.GetExtState(EXT, "owner") ~= me then return end
  if key > 0 then press(key) end
  reaper.defer(loop)
end

local _, _, action_section, command = reaper.get_action_context()
local function light(on)
  reaper.SetToggleCommandState(action_section, command, on)
  reaper.RefreshToolbar2(action_section, command)
end

local function open()
  local dock, x, y, w, h = reaper.GetExtState(EXT, "window"):match("(%-?%d+) (%-?%d+) (%-?%d+) (%d+) (%d+)")
  gfx.ext_retina = 1
  gfx.init(TITLE, tonumber(w) or 1000, tonumber(h) or 680, tonumber(dock) or 0, tonumber(x) or 160, tonumber(y) or 100)
  reaper.SetExtState(EXT, "open", me, false)
  light(1)
  reaper.atexit(function()
    keep("window", string.format("%d %d %d %d %d", gfx.dock(-1, 0, 0, 0, 0)))
    gfx.quit()
    reaper.SetExtState(EXT, "open", "", false)
    if reaper.GetExtState(EXT, "owner") == me then light(0) end
  end)
  loop()
end

if play_along_test then
  play_along_test.api = {
    songs = songs, pick = pick, choose_song = choose_song, choose_part = choose_part, set_up = set_up, record = record,
    hear = hear, answer_bar = answer_bar, next_pass = next_pass, play_bar = play_bar, keep_clips = keep_clips, tabs = tabs,
    show = function(name, bar) screen, bar_shown = name, bar or bar_shown end,
    state = function() return { screen = screen, session = session, passes = passes, chosen = chosen, message = message, left_out = left_out, jobs = #jobs + #queue } end,
  }
end

-- Running the script again replaces the open window, which saves its place and closes first.
reaper.SetExtState(EXT, "owner", me, false)
local asked = reaper.time_precise()
local function wait()
  if reaper.GetExtState(EXT, "open") == "" or reaper.time_precise() - asked > 0.5 then open() else reaper.defer(wait) end
end
wait()
