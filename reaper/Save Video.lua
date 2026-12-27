-- Saves a project's picture and sound as an MP4: for Tab on Video.lua and Lesson Video.lua.

local M = {}
local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local listen = dofile(HERE .. "Mercy Listen.lua")
local focus = dofile(HERE .. "Guitar Focus Drawing.lua")
-- How much New Lesson.lua leaves around a lesson, in seconds.
local BEFORE, AFTER = 0.1, 1.5

function M.is_video(item)
  local take = reaper.GetActiveTake(item)
  local source = take and not reaper.TakeIsMIDI(take) and reaper.GetMediaItemTake_Source(take)
  return source and reaper.GetMediaSourceType(source) == "VIDEO"
end

local function base64(text)
  local signs = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
  return (text:gsub("..?.?", function(part)
    local a, b, c = part:byte(1, 3)
    local bits, out = a << 16 | (b or 0) << 8 | (c or 0), ""
    for i = 3, 0, -1 do
      local sign = bits >> 6 * i & 63
      out = out .. (i < 3 - #part and "=" or signs:sub(sign + 1, sign + 1))
    end
    return out
  end))
end

-- Windows' own encoder: H.264 and AAC. Kilobits for the picture and the sound, then the size.
function M.mp4(width, height, rate)
  return base64(string.pack("<c4i4i4i4i4i4i4i4fi4i4", " FMW", 0, 0, 16000, 0, 192, width, height, rate, 1, 95) .. "\0\0")
end

-- The width and height of a video, from its file, as Reaper doesn't tell them to scripts.
function M.size_of(path)
  local file = io.open(path, "rb")
  if not file then return end
  local length, piece = file:seek("end"), 4 * 1024 * 1024
  file:seek("set", 0)
  local start = file:read(piece) or ""
  file:seek("set", math.max(0, length - piece))
  local texts = { start, file:read("a") or "" }
  file:close()
  -- Matroska, as OBS writes it.
  local wide, high = start:match("\xB0\x82(..)\xBA\x82(..)")
  if start:sub(1, 4) == "\x1A\x45\xDF\xA3" and wide then return (string.unpack(">I2", wide)), (string.unpack(">I2", high)) end
  for _, text in ipairs(texts) do
    local at = 1
    while true do
      local _, found = text:find("tkhd", at, true)
      if not found then break end
      -- The second version has longer times.
      local place = found + (text:byte(found + 1) == 1 and 89 or 77)
      if #text >= place + 7 then
        local width, height = string.unpack(">I4I4", text, place)
        if width > 0 and height > 0 then return width >> 16, height >> 16 end
      end
      at = found + 1
    end
  end
end

local SETTINGS = { "RENDER_SETTINGS", "RENDER_BOUNDSFLAG", "RENDER_STARTPOS", "RENDER_ENDPOS", "RENDER_SRATE", "RENDER_CHANNELS", "RENDER_TAILFLAG", "RENDER_ADDTOPROJ", "RENDER_NORMALIZE", "RENDER_NORMALIZE_TARGET", "RENDER_BRICKWALL" }
local TEXTS = { "RENDER_FILE", "RENDER_PATTERN", "RENDER_FORMAT", "RENDER_FORMAT2" }

-- When the shown take of a lesson stops to sound, at most at the lesson's end. After it there is only
-- the hand that goes to the mouse.
local function sound_end(item, from, ends)
  local take = reaper.GetActiveTake(item)
  local at = reaper.GetMediaItemInfo_Value(item, "D_POSITION")
  local RATE, PIECE = 8000, 400
  local reader, buffer = reaper.CreateTakeAudioAccessor(take), reaper.new_array(PIECE)
  local levels, loudest = {}, 0
  for i = 0, math.floor((ends - from) * RATE / PIECE) - 1 do
    buffer.clear()
    reaper.GetAudioAccessorSamples(reader, RATE, 1, from - at + i * PIECE / RATE, PIECE, buffer)
    local sum = 0
    for k = 1, PIECE do sum = sum + buffer[k] * buffer[k] end
    levels[#levels + 1] = sum
    loudest = math.max(loudest, sum)
  end
  reaper.DestroyAudioAccessor(reader)
  -- 35 dB below the loudest note, a string is hardly heard any more.
  for i = #levels, 1, -1 do
    if levels[i] > loudest * 10 ^ -3.5 then return from + i * PIECE / RATE end
  end
  return ends
end

-- The guitar of the take that is shown, if there are takes.
function M.shown_guitar()
  local shown = select(2, reaper.GetProjExtState(0, "MercyLesson", "take"))
  for i = 0, reaper.CountMediaItems(0) - 1 do
    local item = reaper.GetMediaItem(0, i)
    local function noted(key) return select(2, reaper.GetSetMediaItemInfo_String(item, "P_EXT:mercy_" .. key, "", false)) end
    if shown ~= "" and noted("take") == shown and noted("home") ~= "" then return item end
  end
end

-- Makes a lesson end with its last note, or `later` seconds after it, faded out. Returns from where to
-- where to save it, and what puts the project back as it was.
local function trim_lesson(later)
  local till = tonumber((select(2, reaper.GetProjExtState(0, "MercyLesson", "till"))))
  local _, _, origin = reaper.EnumProjectMarkers(0)
  local item = M.shown_guitar()
  if not till or not origin or not item then return end
  local ends = till - AFTER
  local cut = math.max(sound_end(item, origin, ends), ends - 4) + later
  cut = math.min(math.max(cut, origin + 1), till)
  local get, set = reaper.GetMediaItemInfo_Value, reaper.SetMediaItemInfo_Value
  local at, length, fade = get(item, "D_POSITION"), get(item, "D_LENGTH"), get(item, "D_FADEOUTLEN")
  set(item, "D_LENGTH", math.min(length, cut - at))
  set(item, "D_FADEOUTLEN", 0.4)
  return origin - BEFORE, cut, function()
    set(item, "D_LENGTH", length)
    set(item, "D_FADEOUTLEN", fade)
    reaper.UpdateArrange()
  end
end

-- Saves the project's video beside the camera's, or in `into`. A lesson ends `later` seconds
-- after its last note. Returns its path, width and height, or nothing and why.
function M.save(into, later)
  local video
  for i = 0, reaper.CountMediaItems(0) - 1 do
    local item = reaper.GetMediaItem(0, i)
    if not video and M.is_video(item) then video = item end
  end
  if not video then return nil, "There is no video in this project." end
  local path = reaper.GetMediaSourceFileName(reaper.GetMediaItemTake_Source(reaper.GetActiveTake(video)))
  local folder, name = path:match("^(.*[\\/])(.-)%.?[^%.\\/]*$")
  folder = into or folder
  local before, texts = {}, {}
  for _, key in ipairs(SETTINGS) do before[key] = reaper.GetSetProjectInfo(0, key, 0, false) end
  for _, key in ipairs(TEXTS) do texts[key] = select(2, reaper.GetSetProjectInfo_String(0, key, "", false)) end
  local from, to = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
  local first, last, put_back = trim_lesson(later or 0)
  if first then reaper.GetSet_LoopTimeRange(true, false, first, last, false) end
  local own = { RENDER_SETTINGS = 0, RENDER_BOUNDSFLAG = (first or to - from > 0.2) and 2 or 1, RENDER_SRATE = 48000, RENDER_CHANNELS = 2, RENDER_TAILFLAG = 0, RENDER_ADDTOPROJ = 0, RENDER_NORMALIZE = 0 }
  for key, value in pairs(own) do reaper.GetSetProjectInfo(0, key, value, true) end
  -- The next video starts with this one's focus.
  focus.remember()
  local width, height = select(2, reaper.GetProjExtState(0, "MercyLesson", "size")):match("(%d+)x(%d+)")
  -- A lesson has only the guitar as it was played, so it gets the loudness that video sites play at:
  -- -14 LUFS, and no peak over -1 dB.
  if width then
    reaper.GetSetProjectInfo(0, "RENDER_NORMALIZE", 1 | 64, true)
    reaper.GetSetProjectInfo(0, "RENDER_NORMALIZE_TARGET", 10 ^ (-14 / 20), true)
    reaper.GetSetProjectInfo(0, "RENDER_BRICKWALL", 10 ^ (-1 / 20), true)
  end
  if width then width, height, name = tonumber(width), tonumber(height), reaper.GetProjectName(0):gsub("%.[rR][pP][pP]$", "")
  else width, height = M.size_of(path) end
  if not width then width, height = 1920, 1080 end
  local target = listen.free_path(folder, name .. (first and " lesson" or " with tab"), ".mp4")
  local rate = reaper.TimeMap_curFrameRate(0)
  if rate < 50 then rate = 60 end
  local file = { RENDER_FILE = folder:gsub("[\\/]$", ""), RENDER_PATTERN = target:match("([^\\/]*)%.mp4$"), RENDER_FORMAT = M.mp4(width, height, rate), RENDER_FORMAT2 = "" }
  for _, key in ipairs(TEXTS) do reaper.GetSetProjectInfo_String(0, key, file[key], true) end
  -- Reaper may have let go of the files while another program was in front, and would save silence.
  reaper.Main_OnCommand(40101, 0)
  -- With the settings just made, closing its window when it is done.
  reaper.Main_OnCommand(42230, 0)
  for key, value in pairs(before) do reaper.GetSetProjectInfo(0, key, value, true) end
  for key, value in pairs(texts) do reaper.GetSetProjectInfo_String(0, key, value, true) end
  if first then
    put_back()
    reaper.GetSet_LoopTimeRange(true, false, from, to, false)
  end
  if not reaper.file_exists(target) then return nil, "The video wasn't saved." end
  return target, width, height
end

return M
