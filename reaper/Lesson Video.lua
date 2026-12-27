-- Lesson Video: opens Mercy Studio, which records a video with OBS, and records here when it does.
--
-- They talk through two small files in %APPDATA%\Mercy Suite\Studio: the program asks in wish.txt,
-- this script answers in reaper.txt. It ends when the program is closed.

local EXT = "MercyLessonVideo"
local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local test = lesson_video_test or {}
local folder = test.folder or (os.getenv("APPDATA") .. "\\Mercy Suite\\Studio")
local RECORD, STOP_AND_SAVE, VIDEO_WINDOW, CLICK = 1013, 40667, 50125, 40364
local VIDEO, OTHERS = "Video", "Other takes"

local function read_wish()
  local file = io.open(folder .. "\\wish.txt", "r")
  if not file then return 0, "" end
  local number, word, seconds, path = file:read("l", "l", "l", "l")
  file:close()
  return tonumber(number) or 0, word or "", tonumber(seconds) or 0, path
end

-- To read the tab from, and to look at the result. It is easily closed by accident.
local function show_video()
  if reaper.GetToggleCommandState(VIDEO_WINDOW) == 0 then reaper.Main_OnCommand(VIDEO_WINDOW, 0) end
end

local function is_recording() return reaper.GetPlayState() & 4 ~= 0 end

-- Where the lesson in this project ends, if it was made by New Lesson.lua.
local function lesson_end() return tonumber((select(2, reaper.GetProjExtState(0, "MercyLesson", "till")))) end

-- What the lesson is called, what is played in it, its number in the tab and its tempo.
local function lesson_words()
  if not lesson_end() then return "" end
  local _, _, at, _, name = reaper.EnumProjectMarkers(0)
  local function own(key) return select(2, reaper.GetProjExtState(0, "MercyLesson", key)) end
  local words = { name or "", own("about"), own("number"), string.format("%.0f", reaper.TimeMap_GetDividedBpmAtTime(at or 0)) }
  for i, word in ipairs(words) do words[i] = word:gsub("%c", " ") end
  return table.concat(words, "\t")
end

local function is_armed()
  for i = 0, reaper.CountTracks(0) - 1 do
    if reaper.GetMediaTrackInfo_Value(reaper.GetTrack(0, i), "I_RECARM") == 1 then return true end
  end
  return false
end

-- What was asked before now is over.
local seen = (read_wish())
-- Kept for when this is clicked again during a recording.
local start = tonumber(reaper.GetExtState(EXT, "start")) or 0
local trouble, last, last_state = "", 0, nil
-- The take of a lesson that is being recorded, whether another one follows, and those since the last
-- video, with when they began.
local pass, goes_on, passes = nil, false, {}
-- Since when a video waits to be saved and how long after its last note it ends, the last one that was,
-- and what was found in it: stills, a line about it, and what is wrong.
local saving, later, saved, checked = nil, 0, "", {}

local function find_track(name)
  for i = 0, reaper.CountTracks(0) - 1 do
    local track = reaper.GetTrack(0, i)
    local _, its_name = reaper.GetTrackName(track)
    -- "Guide (not in the video)" is the guide.
    if its_name == name or its_name:find(name .. " (", 1, true) == 1 then return track end
  end
end

local function add_track(name, key)
  reaper.InsertTrackAtIndex(reaper.CountTracks(0), false)
  local track = reaper.GetTrack(0, reaper.CountTracks(0) - 1)
  reaper.GetSetMediaTrackInfo_String(track, "P_NAME", name, true)
  reaper.SetMediaTrackInfo_Value(track, key, key == "B_MUTE" and 1 or 0)
  return track
end

-- The takes of a lesson. Their items have the number of the take and the track they belong to, so
-- that this still works when the project is opened again. One take is shown; the guitar of the others
-- waits on a muted track, and their videos are muted.
local function noted(item, key, value)
  return select(2, reaper.GetSetMediaItemInfo_String(item, "P_EXT:mercy_" .. key, value or "", value ~= nil))
end

local function take_items()
  local found, most = {}, 0
  for i = 0, reaper.CountMediaItems(0) - 1 do
    local item = reaper.GetMediaItem(0, i)
    local number = tonumber(noted(item, "take"))
    if number then found[#found + 1], most = { item = item, number = number }, math.max(most, number) end
  end
  return found, most
end

local function shown_take()
  return tonumber((select(2, reaper.GetProjExtState(0, "MercyLesson", "take")))) or 0
end

local function show_take(number)
  for _, one in ipairs(take_items()) do
    local home = noted(one.item, "home")
    if home == "" then reaper.SetMediaItemInfo_Value(one.item, "B_MUTE", one.number == number and 0 or 1)
    else
      local track
      for i = 0, reaper.CountTracks(0) - 1 do
        if one.number == number and reaper.GetTrackGUID(reaper.GetTrack(0, i)) == home then track = reaper.GetTrack(0, i) end
      end
      track = track or find_track(OTHERS) or add_track(OTHERS, "B_MUTE")
      if reaper.GetMediaItem_Track(one.item) ~= track then reaper.MoveMediaItemToTrack(one.item, track) end
    end
  end
  reaper.SetProjExtState(0, "MercyLesson", "take", tostring(number))
  reaper.UpdateArrange()
end

-- What is on the armed tracks without a number becomes the take with this one.
local function number_items(number)
  local has_any = false
  for i = 0, reaper.CountTracks(0) - 1 do
    local track = reaper.GetTrack(0, i)
    if reaper.GetMediaTrackInfo_Value(track, "I_RECARM") == 1 then
      for k = 0, reaper.CountTrackMediaItems(track) - 1 do
        local item = reaper.GetTrackMediaItem(track, k)
        if noted(item, "take") == "" then
          noted(item, "take", tostring(number))
          noted(item, "home", reaper.GetTrackGUID(track))
          has_any = true
        end
      end
    end
  end
  return has_any
end

-- To listen to a take, the guide and the click are off. To record, they are as they were.
local function set_help(is_on)
  local guide = find_track("Guide")
  local before = reaper.GetExtState(EXT, "help")
  if is_on and before ~= "" then
    if guide then reaper.SetMediaTrackInfo_Value(guide, "B_MUTE", tonumber(before:sub(1, 1)) or 0) end
    if tostring(reaper.GetToggleCommandState(CLICK)) ~= before:sub(2, 2) then reaper.Main_OnCommand(CLICK, 0) end
    reaper.DeleteExtState(EXT, "help", false)
  elseif not is_on and before == "" then
    local click = reaper.GetToggleCommandState(CLICK)
    reaper.SetExtState(EXT, "help", string.format("%d%d", guide and reaper.GetMediaTrackInfo_Value(guide, "B_MUTE") // 1 | 0 or 0, click), false)
    if guide then reaper.SetMediaTrackInfo_Value(guide, "B_MUTE", 1) end
    if click == 1 then reaper.Main_OnCommand(CLICK, 0) end
  end
end

local function begin_pass(till)
  local _, most = take_items()
  -- From before there were numbers.
  if number_items(most + 1) then
    most = most + 1
    local videos = find_track(VIDEO)
    for i = 0, videos and reaper.CountTrackMediaItems(videos) - 1 or -1 do
      local item = reaper.GetTrackMediaItem(videos, i)
      if noted(item, "take") == "" and reaper.GetMediaItemInfo_Value(item, "B_MUTE") == 0 then noted(item, "take", tostring(most)) end
    end
  end
  show_take(most + 1) -- puts all others aside
  set_help(true)
  reaper.SetEditCurPos(0, true, false)
  pass = { number = most + 1, till = till, at = reaper.time_precise(), is_in_lesson = false, is_complete = false }
  reaper.Main_OnCommand(RECORD, 0)
end

local function end_pass()
  local done = pass
  pass = nil
  done.length = reaper.time_precise() - done.at
  local has_any = number_items(done.number)
  local _, _, lesson = reaper.EnumProjectMarkers(0)
  -- One that was stopped before the lesson began isn't a take. Its file stays in the folder.
  if not done.is_complete and done.last < (lesson or 0) + 1 then
    for _, one in ipairs(take_items()) do
      if one.number == done.number then reaper.DeleteTrackMediaItem(reaper.GetMediaItem_Track(one.item), one.item) end
    end
    has_any = false
  end
  if has_any then passes[#passes + 1] = done end
  if goes_on and done.is_complete then return begin_pass(done.till) end
  goes_on = false
  local _, most = take_items()
  show_take(most)
end

local function follow_pass()
  if not pass then return end
  if not is_recording() then
    -- It may take a moment to start.
    if pass.last or reaper.time_precise() - pass.at > 2 then
      pass.last = pass.last or 0
      end_pass()
    end
    return
  end
  local now = reaper.GetPlayPosition2()
  -- At first, Reaper may still tell where it was before.
  if now < pass.till then pass.is_in_lesson, pass.last = true, now end
  if now >= pass.till and pass.is_in_lesson then
    pass.is_complete = true
    reaper.Main_OnCommand(STOP_AND_SAVE, 0)
  end
end

local function tell()
  local now, state = reaper.time_precise(), saving and "saving" or (pass or is_recording()) and "recording" or "stopped"
  local _, most = take_items()
  local takes = string.format("%d %d", math.max(most, pass and pass.number or 0), shown_take())
  local words = lesson_words()
  local told = seen .. state .. trouble .. takes .. saved .. words
  if told == last_state and now - last < 0.5 then return end
  local _, project = reaper.EnumProjects(-1)
  local draft = folder .. "\\reaper.part"
  local file = io.open(draft, "w")
  if not file then return end
  file:write(seen, "\n", state, "\n", string.format("%.4f", start), "\n", project, "\n", trouble, "\n", takes, "\n", saved, "\n", words, "\n", table.concat(checked, "\n"), "\n")
  file:close()
  -- Windows doesn't rename onto a file that is there. The program looks again if it is missing.
  os.remove(folder .. "\\reaper.txt")
  if os.rename(draft, folder .. "\\reaper.txt") then last, last_state = now, told end
end

-- Puts a part of the video, or all that follows, on the track for it. It stays silent, as the project
-- has the guitar itself.
local function add_part(track, path, from, place, length)
  local source = reaper.PCM_Source_CreateFromFile(path)
  local item = reaper.AddMediaItemToTrack(track)
  local take = reaper.AddTakeToMediaItem(item)
  reaper.SetMediaItemTake_Source(take, source)
  reaper.GetSetMediaItemTakeInfo_String(take, "P_NAME", path:match("([^\\/]*)$"), true)
  -- Nothing can be before the project's start.
  local cut = math.max(0, -place)
  reaper.SetMediaItemTakeInfo_Value(take, "D_STARTOFFS", from + cut)
  reaper.SetMediaItemPosition(item, place + cut, false)
  reaper.SetMediaItemLength(item, math.max(0.1, math.min(length, reaper.GetMediaSourceLength(source) - from) - cut), false)
  -- New Lesson.lua wants the guitar large.
  if select(2, reaper.GetProjExtState(0, "MercyLesson", "focus")) == "1" then dofile(HERE .. "Guitar Focus Drawing.lua").add_to(item) end
  return item
end

-- Adds the video in time with what was recorded here: `seconds` of it are from before that.
local function add_video(seconds, path)
  local source = path and reaper.file_exists(path) and reaper.PCM_Source_CreateFromFile(path)
  if not source or reaper.GetMediaSourceLength(source) <= 0 then
    trouble = "the video can't be opened."
    return
  end
  reaper.Undo_BeginBlock()
  local track = find_track(VIDEO) or add_track(VIDEO, "D_VOL")
  if #passes == 0 then add_part(track, path, 0, start - seconds, math.huge) end
  for _, one in ipairs(passes) do
    local from = seconds + one.at - passes[1].at
    noted(add_part(track, path, math.max(0, from), math.max(0, -from), one.length), "take", tostring(one.number))
  end
  if #passes > 0 then
    show_take(passes[#passes].number)
    reaper.SetEditCurPos(0, true, false)
  end
  passes = {}
  reaper.Undo_EndBlock("Lesson Video: add the video", -1)
  reaper.UpdateArrange()
  -- Nobody should lose takes by closing Reaper. Without a name it would ask for one.
  if lesson_end() and select(2, reaper.EnumProjects(-1)) ~= "" then reaper.Main_SaveProject(0, false) end
end

-- Shows a take and plays it, or stops it if it is the one that plays.
local function look_at(number)
  local plays = reaper.GetPlayState() & 1 == 1
  if plays then reaper.Main_OnCommand(1016, 0) end
  if plays and shown_take() == number then return end
  show_take(number)
  set_help(false)
  show_video()
  local from = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
  reaper.SetEditCurPos(from, true, false)
  reaper.Main_OnCommand(1007, 0)
end

local function save_video()
  saving = nil
  if reaper.GetPlayState() ~= 0 then reaper.Main_OnCommand(1016, 0) end
  local saver = dofile(HERE .. "Save Video.lua")
  local target, width, height = saver.save(test.folder and test.folder .. "\\", later)
  if not target then trouble = width return end
  local stills, about, wrong = dofile(HERE .. "Check Video.lua").check(target, saver.shown_guitar(), width, height, folder .. "\\")
  saved, trouble, checked = target, "", { stills, about, table.unpack(wrong) }
end

local function obey(word, seconds, path)
  trouble = ""
  if (word == "record" or word == "takes") and not is_recording() and not pass then
    if not is_armed() then
      trouble = "no track is armed for recording."
      return
    end
    local till = lesson_end()
    if reaper.GetPlayState() ~= 0 then reaper.Main_OnCommand(1016, 0) end
    passes, saved, checked = {}, "", {}
    start = till and 0 or reaper.GetCursorPosition()
    reaper.SetExtState(EXT, "start", tostring(start), false)
    goes_on = till ~= nil and word == "takes"
    if till then show_video() begin_pass(till) else reaper.Main_OnCommand(RECORD, 0) end
  elseif word == "stop" and is_recording() then
    goes_on = false
    reaper.Main_OnCommand(STOP_AND_SAVE, 0)
  elseif word == "video" then
    add_video(seconds, path)
  elseif word == "take" and not is_recording() then
    look_at(seconds // 1 | 0)
  elseif word == "save" and not is_recording() then
    -- Reaper stands still meanwhile, so Mercy Studio has to know first.
    saving, later, saved, checked = reaper.time_precise(), seconds, "", {}
  elseif word == "next" and not is_recording() then
    if reaper.IsProjectDirty(0) ~= 0 and lesson_end() then reaper.Main_SaveProject(0, false) end
    if reaper.GetPlayState() ~= 0 then reaper.Main_OnCommand(1016, 0) end
    saved, checked = "", {}
    reaper.SetExtState("MercyLesson", "after", (reaper.GetProjectName(0):gsub("%.[rR][pP][pP]$", "")), false)
    if not test.folder then dofile(HERE .. "New Lesson.lua") end
  end
end

reaper.RecursiveCreateDirectory(folder, 0)
local program = folder .. "\\mercy-studio.exe"
if not test.folder then
  if not reaper.file_exists(program) then
    reaper.MB("Mercy Studio isn't installed. It belongs here:\n" .. program, "Lesson Video", 0)
    return
  end
  reaper.ExecProcess('"' .. program .. '"', -1)
  show_video()
end

-- Clicked again, the new one takes over.
local me = reaper.genGuid("")
reaper.SetExtState(EXT, "running", me, false)
local function run()
  if reaper.GetExtState(EXT, "running") ~= me then return end
  local number, word, seconds, path = read_wish()
  if number > seen then
    seen = number
    if word == "close" then
      os.remove(folder .. "\\reaper.txt")
      return
    end
    obey(word, seconds, path)
  end
  if saving and reaper.time_precise() - saving > 0.3 then save_video() end
  follow_pass()
  tell()
  reaper.defer(run)
end
run()
