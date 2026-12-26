-- Lesson Video: opens Mercy Studio, which records a video with OBS, and records here when it does.
--
-- They talk through two small files in %APPDATA%\Mercy Suite\Studio: the program asks in wish.txt,
-- this script answers in reaper.txt. It ends when the program is closed.

local EXT = "MercyLessonVideo"
local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local test = lesson_video_test or {}
local folder = test.folder or (os.getenv("APPDATA") .. "\\Mercy Suite\\Studio")
local RECORD, STOP_AND_SAVE, VIDEO_WINDOW, VIDEO = 1013, 40667, 50125, "Video"

local function read_wish()
  local file = io.open(folder .. "\\wish.txt", "r")
  if not file then return 0, "" end
  local number, word, seconds, path = file:read("l", "l", "l", "l")
  file:close()
  return tonumber(number) or 0, word or "", tonumber(seconds) or 0, path
end

local function is_recording() return reaper.GetPlayState() & 4 ~= 0 end

-- Where the lesson in this project ends, if it was made by New Lesson.lua.
local function lesson_end() return tonumber((select(2, reaper.GetProjExtState(0, "MercyLesson", "till")))) end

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
local trouble, last, last_state, stops_at, is_in_lesson = "", 0, nil, nil, false

local function tell()
  local now, state = reaper.time_precise(), is_recording() and "recording" or "stopped"
  local told = seen .. state .. trouble
  if told == last_state and now - last < 0.5 then return end
  local _, project = reaper.EnumProjects(-1)
  local draft = folder .. "\\reaper.part"
  local file = io.open(draft, "w")
  if not file then return end
  file:write(seen, "\n", state, "\n", string.format("%.4f", start), "\n", project, "\n", trouble, "\n")
  file:close()
  -- Windows doesn't rename onto a file that is there. The program looks again if it is missing.
  os.remove(folder .. "\\reaper.txt")
  if os.rename(draft, folder .. "\\reaper.txt") then last, last_state = now, told end
end

-- Puts the video on a track of its own, in time with what was recorded here: `seconds` of it are
-- from before that. It stays silent, as the project has the guitar itself.
local function add_video(seconds, path)
  -- Reaper makes a source of any path, also of one where nothing is or that it can't read.
  local source = path and reaper.file_exists(path) and reaper.PCM_Source_CreateFromFile(path)
  if not source or reaper.GetMediaSourceLength(source) <= 0 then
    if source then reaper.PCM_Source_Destroy(source) end
    trouble = "the video can't be opened."
    return
  end
  local track
  for i = 0, reaper.CountTracks(0) - 1 do
    local _, name = reaper.GetTrackName(reaper.GetTrack(0, i))
    if name == VIDEO then track = reaper.GetTrack(0, i) end
  end
  reaper.Undo_BeginBlock()
  if not track then
    reaper.InsertTrackAtIndex(reaper.CountTracks(0), false)
    track = reaper.GetTrack(0, reaper.CountTracks(0) - 1)
    reaper.GetSetMediaTrackInfo_String(track, "P_NAME", VIDEO, true)
    reaper.SetMediaTrackInfo_Value(track, "D_VOL", 0)
  end
  -- What was filmed before at the same place stays, but isn't seen.
  for i = 0, reaper.CountTrackMediaItems(track) - 1 do
    reaper.SetMediaItemInfo_Value(reaper.GetTrackMediaItem(track, i), "B_MUTE", 1)
  end
  local item = reaper.AddMediaItemToTrack(track)
  local take = reaper.AddTakeToMediaItem(item)
  reaper.SetMediaItemTake_Source(take, source)
  reaper.GetSetMediaItemTakeInfo_String(take, "P_NAME", path:match("([^\\/]*)$"), true)
  local place = start - seconds
  -- Nothing can be before the project's start.
  local cut = math.max(0, -place)
  reaper.SetMediaItemTakeInfo_Value(take, "D_STARTOFFS", cut)
  reaper.SetMediaItemPosition(item, place + cut, false)
  reaper.SetMediaItemLength(item, math.max(0.1, reaper.GetMediaSourceLength(source) - cut), false)
  -- New Lesson.lua wants the guitar large.
  if select(2, reaper.GetProjExtState(0, "MercyLesson", "focus")) == "1" then dofile(HERE .. "Guitar Focus Drawing.lua").add_to(item) end
  reaper.Undo_EndBlock("Lesson Video: add the video", -1)
  if lesson_end() then reaper.SetEditCurPos(0, true, false) end
  reaper.UpdateArrange()
end

local function obey(word, seconds, path)
  trouble = ""
  if word == "record" and not is_recording() then
    if not is_armed() then
      trouble = "no track is armed for recording."
      return
    end
    if lesson_end() then reaper.SetEditCurPos(0, true, false) end
    start = reaper.GetCursorPosition()
    stops_at, is_in_lesson = lesson_end(), false
    reaper.SetExtState(EXT, "start", tostring(start), false)
    reaper.Main_OnCommand(RECORD, 0)
  elseif word == "stop" and is_recording() then
    stops_at = nil
    reaper.Main_OnCommand(STOP_AND_SAVE, 0)
  elseif word == "video" then
    add_video(seconds, path)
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
  -- To read the tab from, and to look at the result.
  if reaper.GetToggleCommandState(VIDEO_WINDOW) == 0 then reaper.Main_OnCommand(VIDEO_WINDOW, 0) end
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
  if stops_at and is_recording() then
    local is_over = reaper.GetPlayPosition2() >= stops_at
    if is_over and is_in_lesson then
      stops_at = nil
      reaper.Main_OnCommand(STOP_AND_SAVE, 0)
    end
    -- At first, Reaper may still tell where it was before.
    is_in_lesson = not is_over
  end
  tell()
  reaper.defer(run)
end
run()
