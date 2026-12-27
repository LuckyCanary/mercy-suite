-- New Lesson: a project for a short guitar lesson from the bars of a Guitar Pro file.
--
-- It lists the file's sections, such as the keys of a book of scales. Choosing one makes a project
-- with its tempo, two bars to get ready, a guitar track that is ready to record, the tab in time with
-- the click, and a title. Then Lesson Video.lua records it, and "Save as MP4" in Tab on Video.lua
-- writes the video. The next lesson keeps the format, the tempo and the zoom of the last one.

local EXT = "MercyLesson"
local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local tabs = dofile(HERE .. "Play Along Library.lua")
local list = dofile(HERE .. "Play Along Songs.lua")
local tracks = dofile(HERE .. "Mercy Tracks.lua")
local drawing = dofile(HERE .. "Tab on Video Drawing.lua")
local test = new_lesson_test

-- Shorts cover the lowest part of the picture with their own buttons, so the tab stays above it.
local FORMATS = {
  { name = "Short (tall)", width = 1080, height = 1920, focus = true, look = { size = 0.27, place = 0.78, per_page = 1, shade = 0.75 } },
  { name = "Wide", width = 1920, height = 1080, focus = false, look = { size = 0.3, place = 1, per_page = 2, shade = 0.75 } },
}
local LEAD = 2 -- bars before the lesson
local BEFORE, AFTER = 0.1, 1.5 -- seconds of the video around it

local function say(text) if test then test.said = text else reaper.MB(text, "New Lesson", 0) end end
local function kept(name, default) local value = reaper.GetExtState(EXT, name) return value ~= "" and value or default end
local function keep(name, value) reaper.SetExtState(EXT, name, tostring(value), true) end

-- The lessons in a tab: its sections, each with the bars up to the next. A name that comes again and
-- again, such as "Arpeggios" in each key, belongs to the lesson before it.
local function lessons_in(part)
  local names, found = {}, {}
  for _, section in ipairs(part.sections) do
    section.name = section.words:gsub("^%s+", ""):gsub("%s+$", "")
    names[section.name:lower()] = (names[section.name:lower()] or 0) + 1
  end
  local all_again = true
  for _, count in pairs(names) do if count == 1 then all_again = false end end
  for _, section in ipairs(part.sections) do
    local first
    for number, bar in ipairs(part.bars) do if math.abs(bar.at - section.at) < 0.01 then first = number end end
    if first and (all_again or names[section.name:lower()] == 1) then found[#found + 1] = { name = section.name, first = first }
    elseif first and #found > 0 and not found[#found].about then found[#found].about = section.name end
  end
  if #found == 0 then found[1] = { name = "All of it", first = 1 } end
  for i, lesson in ipairs(found) do
    lesson.number = i
    lesson.last = found[i + 1] and found[i + 1].first - 1 or #part.bars
    -- Without empty bars at the end, but with those in which the last note still sounds.
    local sounds_till = 0
    for _, note in ipairs(part.notes) do
      if note.bar >= lesson.first and note.bar <= lesson.last then sounds_till = math.max(sounds_till, note.till) end
    end
    while lesson.last > lesson.first and part.bars[lesson.last].at >= sounds_till - 0.01 do lesson.last = lesson.last - 1 end
  end
  return found
end

local function file_name(name) return (name:gsub('[<>:"/\\|%?%*%c]', " "):gsub("%s+$", "")) end

-- The parts of a project that scripts can't set: the size of the video and where recordings go.
local function project_text(format, tempo, bar)
  return string.format([[
<REAPER_PROJECT 0.1 "7.0/win64" 0
  VIDEO_CONFIG %d %d 65792
  RECORD_PATH "Media" ""
  LOOP 0
  SAMPLERATE 44100 0 0
  TEMPO %.6f %d %d
>
]], format.width, format.height, tempo, bar.count, bar.unit)
end

local function add_card(track, code, name, from, length)
  local item = reaper.AddMediaItemToTrack(track)
  reaper.SetMediaItemPosition(item, from, false)
  reaper.SetMediaItemLength(item, length, false)
  local take = reaper.AddTakeToMediaItem(item)
  reaper.GetSetMediaItemTakeInfo_String(take, "P_NAME", name, true)
  reaper.TakeFX_SetNamedConfigParm(take, reaper.TakeFX_AddByName(take, "Video processor", -1), "VIDEO_CODE", code)
end

local function add_track(name, index)
  reaper.InsertTrackAtIndex(index, false)
  local track = reaper.GetTrack(0, index)
  reaper.GetSetMediaTrackInfo_String(track, "P_NAME", name, true)
  return track
end

-- The notes of the tab, to play along to. They go straight to the speakers and not to the master, so
-- they are never in the video.
local function add_guide(section, origin, index)
  local track = add_track("Guide (not in the video)", index)
  reaper.SetMediaTrackInfo_Value(track, "B_MAINSEND", 0)
  reaper.CreateTrackSend(track, nil)
  reaper.SetMediaTrackInfo_Value(track, "D_VOL", 0.3)
  reaper.TrackFX_AddByName(track, "ReaSynth", false, -1)
  local take = reaper.GetActiveTake(reaper.CreateNewMIDIItemInProj(track, origin, origin + section.length))
  for _, note in ipairs(section.notes) do
    local from = reaper.MIDI_GetPPQPosFromProjTime(take, origin + note.from)
    local to = reaper.MIDI_GetPPQPosFromProjTime(take, origin + note.to)
    reaper.MIDI_InsertNote(take, false, false, from, math.max(to - 5, from + 10), 0, note.pitch, 80, true)
  end
  reaper.MIDI_Sort(take)
end

local function set_later_tempos(section)
  local before = section.tempos[1]
  for i = 2, #section.tempos do
    local now = section.tempos[i]
    local is_new = now.count and (now.count ~= before.count or now.unit ~= before.unit)
    local unit = now.unit or before.unit
    if is_new or math.abs(now.bpm - before.bpm) > 0.001 then
      reaper.SetTempoTimeSigMarker(0, -1, -1, LEAD + now.bar - 1, now.quarter * unit / 4, now.bpm, is_new and now.count or 0, is_new and now.unit or 0, false)
    end
    before = { bpm = now.bpm, count = now.count or before.count, unit = unit }
  end
  reaper.UpdateTimeline()
end

local function make(part, lesson, format, tempo, folder)
  local own = tabs.section(part, lesson.first, lesson.last, 1).tempos[1].bpm
  local section = tabs.section(part, lesson.first, lesson.last, tempo / own)
  local name = file_name(lesson.name)
  local path = folder .. name .. "\\" .. name .. ".rpp"
  reaper.Main_OnCommand(40859, 0) -- a new project tab
  if reaper.file_exists(path) then
    reaper.Main_openProject(path)
    return path, true
  end
  reaper.RecursiveCreateDirectory(folder .. name .. "\\Media", 0)
  local file = io.open(path, "wb")
  if not file then return nil end
  file:write(project_text(format, tempo, part.bars[lesson.first]))
  file:close()
  reaper.Main_openProject("noprompt:" .. path)

  reaper.PreventUIRefresh(1)
  set_later_tempos(section)
  local origin = reaper.TimeMap_GetMeasureInfo(0, LEAD)
  local from, to = origin - BEFORE, origin + section.length + AFTER
  add_card(add_track("Title", 0), drawing.title_code(lesson.name, lesson.about or ""), lesson.name, from, to - from)
  local card = drawing.card(part, section, lesson.name)
  -- A lesson is a piece of its own, wherever it is in the tab.
  for i, one in ipairs(card.bars) do one.number = i end
  add_card(add_track("Tab on video", 1), drawing.code(card, format.look), lesson.name, origin, section.length)
  local guitar, problem = tracks.add_track("Guitar", 2)
  add_guide(section, origin, 3)
  local bar = part.bars[lesson.first]
  local beat = origin / LEAD / bar.count
  add_card(add_track("Count in", 4), drawing.count_in_code(card, format.look, origin - BEFORE, bar.count, beat), "Count in", 0, origin - BEFORE)
  reaper.SetProjExtState(0, EXT, "size", format.width .. "x" .. format.height)
  reaper.SetProjExtState(0, EXT, "focus", format.focus and "1" or "0")
  -- For the title and the description in Mercy Studio.
  reaper.SetProjExtState(0, EXT, "about", lesson.about or "")
  reaper.SetProjExtState(0, EXT, "number", tostring(lesson.number))
  -- Where Lesson Video.lua stops to record.
  reaper.SetProjExtState(0, EXT, "till", string.format("%.4f", to))
  reaper.AddProjectMarker(0, false, origin, 0, lesson.name, -1)
  -- What is saved as the video.
  reaper.GetSet_LoopTimeRange(true, false, from, to, false)
  reaper.Main_OnCommand(41745, 0) -- the metronome
  reaper.SetEditCurPos(0, true, false)
  reaper.SetOnlyTrackSelected(guitar or reaper.GetTrack(0, 2))
  reaper.SetMediaTrackInfo_Value(guitar or reaper.GetTrack(0, 2), "I_RECARM", 1)
  reaper.PreventUIRefresh(-1)
  reaper.TrackList_AdjustWindows(false)
  reaper.UpdateArrange()
  reaper.Main_SaveProject(0, false)
  return path, false, problem
end

-- Where Reaper saves new projects, if that is set.
local function folder()
  local _, own = reaper.get_config_var_string("defsavepath")
  if not own or own == "" then own = os.getenv("USERPROFILE") .. "\\Documents\\REAPER Media" end
  return kept("folder", own .. "\\Lessons\\")
end

-- Opens a Guitar Pro file and calls `done` with its first guitar and the lessons in it.
local function open(path, done)
  local song, is_open = { path = path, name = path:match("([^\\/]*)%.%w+$") or path }, false
  list.open(song, function(opened, problem)
    is_open = true
    if problem then return say(problem) end
    local part = tabs.load(opened.parts[1])
    if not part then return say("This tab has no notes.") end
    done(opened, part, lessons_in(part))
  end)
  local function wait()
    if is_open then return end
    list.keep_reading()
    reaper.defer(wait)
  end
  wait()
end

local function choose_file()
  local ok, path = reaper.GetUserFileNameForRead(kept("file", ""), "The tab for your lessons", "gp")
  if ok then keep("file", path) return path end
end

local function start_lesson(part, lesson, format)
  local own = tabs.section(part, lesson.first, lesson.last, 1).tempos[1].bpm
  local ok, text = reaper.GetUserInputs("New Lesson: " .. lesson.name, 1, string.format("Tempo (the tab has %.0f)", own), kept("tempo", string.format("%.0f", own)))
  local tempo = tonumber(text)
  if not ok then return end
  if not tempo or tempo < 20 or tempo > 400 then return say("The tempo has to be between 20 and 400.") end
  keep("tempo", text)
  local path, was_there, problem = make(part, lesson, format, tempo, folder())
  if not path then return say("The project couldn't be made in\n" .. folder()) end
  if problem then say(problem) end
  dofile(HERE .. "Lesson Video.lua")
end

-- Makes or opens the lesson after the one with this name.
local function follow(name)
  open(kept("file", ""), function(_, part, lessons)
    local at
    for i, lesson in ipairs(lessons) do if file_name(lesson.name) == name then at = i end end
    local lesson = at and lessons[at + 1]
    if not lesson then
      return say(at and "That was the last lesson of this tab." or "This project isn't a lesson of the tab that was used last.")
    end
    local own = tabs.section(part, lesson.first, lesson.last, 1).tempos[1].bpm
    local before = reaper.EnumProjects(-1)
    local path, _, problem = make(part, lesson, FORMATS[tonumber(kept("format", 1))], tonumber(kept("tempo", own)), folder())
    if not path then return say("The project couldn't be made in\n" .. folder()) end
    if problem then say(problem) end
    -- A dozen lessons at once would fill the memory. They are saved with each take, and once more here
    -- as plugins can say late that they have changed.
    local now = reaper.EnumProjects(-1)
    if now ~= before and select(2, reaper.GetProjExtState(before, EXT, "till")) ~= "" then
      reaper.SelectProjectInstance(before)
      reaper.Main_SaveProject(0, false)
      reaper.Main_OnCommand(40860, 0)
      reaper.SelectProjectInstance(now)
    end
    if not test then dofile(HERE .. "Lesson Video.lua") end
  end)
end

local function start()
  local path = kept("file", "")
  if path == "" or not reaper.file_exists(path) then path = choose_file() end
  if not path then return end
  open(path, function(song, part, lessons)
    local format = tonumber(kept("format", 1))
    local menu, actions = { "#" .. song.name:gsub("[|<>#!]", " ") .. "|" }, { function() end }
    for _, lesson in ipairs(lessons) do
      local is_made = reaper.file_exists(folder() .. file_name(lesson.name) .. "\\" .. file_name(lesson.name) .. ".rpp")
      menu[#menu + 1] = (is_made and "!" or "") .. lesson.name:gsub("[|<>#!]", " ")
      actions[#actions + 1] = function() start_lesson(part, lesson, FORMATS[format]) end
    end
    menu[#menu] = menu[#menu] .. "|"
    for i, one in ipairs(FORMATS) do
      menu[#menu + 1] = (i == 1 and ">Format|" or "") .. (i == #FORMATS and "<" or "") .. (i == format and "!" or "") .. one.name
      actions[#actions + 1] = function() keep("format", i) return true end
    end
    menu[#menu + 1] = "Choose another Guitar Pro file..."
    actions[#actions + 1] = choose_file
    gfx.init("New Lesson", 0, 0, 0, reaper.GetMousePosition())
    gfx.x, gfx.y = 0, 0
    local pick = gfx.showmenu(table.concat(menu, "|"))
    gfx.quit()
    if actions[pick] and actions[pick]() then reaper.defer(start) end
  end)
end
if test then
  test.api = { open = open, make = make, follow = follow, FORMATS = FORMATS }
  return
end
-- Lesson Video.lua asks for the next one.
local after = reaper.GetExtState(EXT, "after")
reaper.DeleteExtState(EXT, "after", false)
if after ~= "" then follow(after) else start() end
