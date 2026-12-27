-- Looks at and listens to a video that was saved, for Lesson Video.lua: its loudness, black bars, and
-- a few stills in one bitmap. It reads the finished file, so it also finds what went wrong in saving.

local M = {}
local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local STILLS, EACH = 4, 0.5 -- how many, and seconds of the project it looks in for each of them
local LONG_SIDE = 240
-- What Save Video.lua aims for, in LUFS and dB.
local LOUDNESS, LOUDNESS_LIMIT, PEAK_LIMIT = -14, 1.5, -0.3
-- Video noise leaves black at a few of 255 steps.
local BLACK = 10

-- Copies the picture below it into memory that scripts can read, one place for each still. The last
-- frame counts, as the very first ones can still be black.
local COPY = [[
//@gmem=MercyCheck
colorspace = 'RGBA';
under = input_track(0);
still = floor(project_time / %f);
under >= 0 && still >= 0 && still < %d && project_time - still * %f > %f ? (
  small = gfx_img_resize(small, %d, %d);
  gfx_dest = small; gfx_blit(under, 0, 0, 0, %d, %d); gfx_dest = -1;
  at = 10 + still * %d; y = 0;
  loop(%d, x = 0;
    loop(%d, gfx_getpixel(small, x, y, r, g, b);
      gmem[at] = floor(r + 0.5) * 65536 + floor(g + 0.5) * 256 + floor(b + 0.5); at += 1; x += 1);
    y += 1);
  gmem[still] = 1;
);
under >= 0 ? gfx_blit(under, 1);
]]

-- Renders the project's first seconds as a small video.
local function render(folder, name, width, height, length)
  local mp4 = dofile(HERE .. "Save Video.lua").mp4(width, height, 10)
  local own = { RENDER_SETTINGS = 0, RENDER_BOUNDSFLAG = 0, RENDER_STARTPOS = 0, RENDER_ENDPOS = length, RENDER_SRATE = 48000, RENDER_CHANNELS = 2, RENDER_TAILFLAG = 0, RENDER_ADDTOPROJ = 0, RENDER_NORMALIZE = 0 }
  for key, value in pairs(own) do reaper.GetSetProjectInfo(0, key, value, true) end
  local texts = { RENDER_FILE = folder:gsub("[\\/]$", ""), RENDER_PATTERN = name, RENDER_FORMAT = mp4, RENDER_FORMAT2 = "" }
  for key, value in pairs(texts) do reaper.GetSetProjectInfo_String(0, key, value, true) end
  reaper.Main_OnCommand(42230, 0)
end

local function db(gain) return 20 * math.log(math.max(gain, 1e-9), 10) end

-- Integrated loudness (0) or highest peak (2: sample, 3: true) of a part of a sound. The function gives
-- the gain that would bring it to 0 dB, and exactly 1 for silence.
local function measure(source, what, from, to)
  return -db(reaper.CalculateNormalization(source, what, 0, from, to))
end

-- Whether the guitar was recorded so loud that the sound card cut off its peaks.
function M.is_clipped(item)
  local take = reaper.GetActiveTake(item)
  local from = reaper.GetMediaItemTakeInfo_Value(take, "D_STARTOFFS")
  return measure(reaper.GetMediaItemTake_Source(take), 2, from, from + reaper.GetMediaItemInfo_Value(item, "D_LENGTH")) > -0.05
end

-- The stills of a video, as lists of colours from the top left. Rendered in a project of its own, so
-- that the lesson isn't touched.
local function stills(path, length, width, height, folder)
  local draft, before = folder .. "Checking the video", reaper.EnumProjects(-1)
  local file = io.open(draft .. ".rpp", "wb")
  if not file then return end
  file:write(string.format('<REAPER_PROJECT 0.1 "7.0/win64" 0\n  VIDEO_CONFIG %d %d 65792\n  SAMPLERATE 48000 0 0\n>\n', width, height))
  file:close()
  local size = width * height
  reaper.gmem_attach("MercyCheck")
  for i = 0, STILLS - 1 do reaper.gmem_write(i, 0) end
  reaper.PreventUIRefresh(1)
  reaper.Main_OnCommand(40859, 0) -- a new project tab
  reaper.Main_openProject("noprompt:" .. draft .. ".rpp")
  for index = 0, 1 do reaper.InsertTrackAtIndex(index, false) end
  local looks = reaper.AddMediaItemToTrack(reaper.GetTrack(0, 0))
  reaper.SetMediaItemLength(looks, STILLS * EACH, false)
  local take = reaper.AddTakeToMediaItem(looks)
  reaper.TakeFX_SetNamedConfigParm(take, reaper.TakeFX_AddByName(take, "Video processor", -1), "VIDEO_CODE",
    string.format(COPY, EACH, STILLS, EACH, EACH / 2, width, height, width, height, size, height, width))
  for i = 0, STILLS - 1 do
    local item = reaper.AddMediaItemToTrack(reaper.GetTrack(0, 1))
    reaper.SetMediaItemPosition(item, i * EACH, false)
    reaper.SetMediaItemLength(item, EACH, false)
    local part = reaper.AddTakeToMediaItem(item)
    reaper.SetMediaItemTake_Source(part, reaper.PCM_Source_CreateFromFile(path))
    reaper.SetMediaItemTakeInfo_Value(part, "D_STARTOFFS", math.max(0, (length - EACH) * i / (STILLS - 1)))
  end
  os.remove(draft .. ".mp4") -- or Reaper would ask
  render(folder, "Checking the video", width, height, STILLS * EACH)
  reaper.Main_SaveProject(0, false)
  reaper.Main_OnCommand(40860, 0)
  reaper.SelectProjectInstance(before)
  reaper.PreventUIRefresh(-1)
  for _, ending in ipairs{ ".rpp", ".rpp-bak", ".mp4" } do os.remove(draft .. ending) end
  local found = {}
  for i = 0, STILLS - 1 do
    if reaper.gmem_read(i) < 0.5 then return end
    local still = {}
    for k = 0, size - 1 do still[k] = reaper.gmem_read(10 + i * size + k) // 1 | 0 end
    found[i + 1] = still
  end
  return found
end

local function is_black(colour) return colour >> 16 <= BLACK and (colour >> 8 & 255) <= BLACK and colour & 255 <= BLACK end

-- What is black in all stills at each side, in percent of the picture, and which stills are all black.
local function black_parts(found, width, height)
  local function line_is_black(still, first, step, count)
    for k = 0, count - 1 do if not is_black(still[first + k * step]) then return false end end
    return true
  end
  local lit, dark = {}, {}
  for i, still in ipairs(found) do
    dark[i] = line_is_black(still, 0, 1, width * height)
    if not dark[i] then lit[#lit + 1] = still end
  end
  local function depth(most, line)
    for n = 0, most - 1 do
      for _, still in ipairs(lit) do if not line(still, n) then return n / most * 100 end end
    end
    return 0
  end
  local bars = {
    { "at the top", depth(height, function(still, n) return line_is_black(still, n * width, 1, width) end) },
    { "at the bottom", depth(height, function(still, n) return line_is_black(still, (height - 1 - n) * width, 1, width) end) },
    { "on the left", depth(width, function(still, n) return line_is_black(still, n, width, height) end) },
    { "on the right", depth(width, function(still, n) return line_is_black(still, width - 1 - n, width, height) end) },
  }
  return bars, dark
end

-- The stills side by side as a Windows bitmap, lowest row first.
local function write_bitmap(path, found, width, height)
  local wide = width * #found
  local fill, rows = ("\0"):rep(-wide * 3 % 4), {}
  for y = height - 1, 0, -1 do
    local row = {}
    for _, still in ipairs(found) do
      for x = 0, width - 1 do row[#row + 1] = string.pack("<I3", still[y * width + x]) end
    end
    rows[#rows + 1] = table.concat(row) .. fill
  end
  local data = table.concat(rows)
  local file = io.open(path, "wb")
  if not file then return "" end
  file:write("BM", string.pack("<I4I4I4", 54 + #data, 0, 54), string.pack("<I4i4i4I2I2I4I4i4i4I4I4", 40, wide, height, 1, 24, 0, #data, 0, 0, 0, 0), data)
  file:close()
  return path
end

-- Checks the video and the guitar's item in it. Returns the path of the bitmap with the stills, one
-- line about the video, and a list of what is wrong. `width` and `height` are the video's.
function M.check(path, guitar, width, height, folder)
  local wrong = {}
  local function say(...) wrong[#wrong + 1] = string.format(...) end
  local source = reaper.PCM_Source_CreateFromFile(path)
  local length = source and reaper.GetMediaSourceLength(source) or 0
  if length <= 0 then return "", "", { "The saved video can't be opened." } end
  if guitar and M.is_clipped(guitar) then say("The guitar was recorded too loud and is cut off. Turn down the gain of the sound card.") end
  local loudness, peak = measure(source, 0, 0, length), measure(source, 3, 0, length)
  reaper.PCM_Source_Destroy(source)
  local about = string.format("%d:%02d, %dx%d, ", length // 60, length // 1 % 60, width, height)
  if loudness == 0 or peak < -60 then
    about = about .. "silent"
    say("The video is silent.")
  else
    about = about .. string.format("%.1f LUFS, peaks at %.1f dB", loudness, peak)
    if math.abs(loudness - LOUDNESS) > LOUDNESS_LIMIT then say("It is %s than other videos: %.1f LUFS instead of %d.", loudness < LOUDNESS and "quieter" or "louder", loudness, LOUDNESS) end
    if peak > PEAK_LIMIT then say("Its peaks go up to %.1f dB and may distort.", peak) end
  end
  local scale = LONG_SIDE / math.max(width, height)
  -- The encoder wants even numbers.
  local w, h = math.floor(width * scale / 2 + 0.5) * 2, math.floor(height * scale / 2 + 0.5) * 2
  local found = stills(path, length, w, h, folder)
  if not found then
    say("The picture couldn't be checked.")
    return "", about, wrong
  end
  local bars, dark = black_parts(found, w, h)
  for i, is_dark in ipairs(dark) do
    if is_dark then say("The picture is black at %.0f s.", (length - EACH) * (i - 1) / (STILLS - 1)) end
  end
  for _, bar in ipairs(bars) do
    if bar[2] >= 1.5 then say("There is a black bar %s, %.0f%% of the picture.", bar[1], bar[2]) end
  end
  return write_bitmap(folder .. "stills.bmp", found, w, h), about, wrong
end

return M
