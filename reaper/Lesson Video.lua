-- Lesson Video: opens Mercy Studio, which records a video with OBS, and records here when it does.
--
-- They talk through two small files in %APPDATA%\Mercy Suite\Studio: the program asks in wish.txt,
-- this script answers in reaper.txt. It ends when the program is closed.

local EXT = "MercyLessonVideo"
local test = lesson_video_test or {}
local folder = test.folder or (os.getenv("APPDATA") .. "\\Mercy Suite\\Studio")
local RECORD, STOP_AND_SAVE = 1013, 40667

local function read_wish()
  local file = io.open(folder .. "\\wish.txt", "r")
  if not file then return 0, "" end
  local number, word = file:read("l", "l")
  file:close()
  return tonumber(number) or 0, word or ""
end

local function is_recording() return reaper.GetPlayState() & 4 ~= 0 end

local function is_armed()
  for i = 0, reaper.CountTracks(0) - 1 do
    if reaper.GetMediaTrackInfo_Value(reaper.GetTrack(0, i), "I_RECARM") == 1 then return true end
  end
  return false
end

-- What was asked before now is over.
local seen = read_wish()
-- Kept for when this is clicked again during a recording.
local start = tonumber(reaper.GetExtState(EXT, "start")) or 0
local trouble, last, last_state = "", 0, nil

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

local function obey(word)
  trouble = ""
  if word == "record" and not is_recording() then
    if not is_armed() then
      trouble = "no track is armed for recording."
      return
    end
    start = reaper.GetCursorPosition()
    reaper.SetExtState(EXT, "start", tostring(start), false)
    reaper.Main_OnCommand(RECORD, 0)
  elseif word == "stop" and is_recording() then
    reaper.Main_OnCommand(STOP_AND_SAVE, 0)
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
end

-- Clicked again, the new one takes over.
local me = reaper.genGuid("")
reaper.SetExtState(EXT, "running", me, false)
local function run()
  if reaper.GetExtState(EXT, "running") ~= me then return end
  local number, word = read_wish()
  if number > seen then
    seen = number
    if word == "close" then
      os.remove(folder .. "\\reaper.txt")
      return
    end
    obey(word)
  end
  tell()
  reaper.defer(run)
end
run()
