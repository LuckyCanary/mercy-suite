-- What Make Tab.lua and Play Along.lua share: having Mercy Suite listen to a recording, in a
-- process of its own.

local M = {}
local PLUGIN = tab_test_plugin or (os.getenv("CommonProgramFiles") or [[C:\Program Files\Common Files]])
  .. [[\VST3\Mercy Suite.vst3\Contents\x86_64-win\Mercy Suite.vst3]]
local RATE, BLOCK, LONGEST = 44100, 65536, 600

local function exists(path) local file = io.open(path, "rb") if file then file:close() end return file ~= nil end

-- The sound of an item as it plays, but before the track's effects. False if there is none.
-- `range` can name another take than the active one, and where in the item to start and how long.
function M.write_sound(item, path, range)
  range = range or {}
  local take, start = range.take or reaper.GetActiveTake(item), range.from or 0
  if not take or reaper.TakeIsMIDI(take) then return false, "Select an audio item." end
  local length = math.min(range.length or reaper.GetMediaItemInfo_Value(item, "D_LENGTH") - start, LONGEST)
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
    reaper.GetAudioAccessorSamples(accessor, RATE, 1, start + from / RATE, size, buffer)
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

-- Looks into the sound of a take: a function that gives the strengths of the frequencies in a piece
-- of it, with the first at 0 Hz, and the distance between two in Hz. The second one ends it.
function M.spectra(take)
  local rate, size = 11025, 4096
  local accessor, buffer = reaper.CreateTakeAudioAccessor(take), reaper.new_array(size)
  return function(from, length)
    local count = math.min(size, math.floor(length * rate))
    buffer.clear()
    reaper.GetAudioAccessorSamples(accessor, rate, 1, from, count, buffer)
    for i = 1, count do buffer[i] = buffer[i] * (0.5 - 0.5 * math.cos(2 * math.pi * (i - 0.5) / count)) end
    for i = count + 1, size do buffer[i] = 0 end
    buffer.fft_real(size, true)
    local parts, strengths = buffer.table(), {}
    for i = 1, size // 2 - 1 do strengths[i] = math.sqrt(parts[2 * i + 1] ^ 2 + parts[2 * i + 2] ^ 2) end
    return strengths, rate / size
  end, function() reaper.DestroyAudioAccessor(accessor) end
end

-- A name without the characters that files can't have.
function M.file_name(name) return (name:gsub('[<>:"/\\|%?%*%c]', " ")) end

local function name_of(item)
  local name = M.file_name(reaper.GetTakeName(reaper.GetActiveTake(item)):gsub("%.%w+$", ""))
  return name ~= "" and name or "Take"
end

function M.free_path(folder, name, ending)
  local path, number = folder .. name .. ending, 2
  while exists(path) do path, number = folder .. name .. " " .. number .. ending, number + 1 end
  return path
end

-- Has the plugin do something in a process of its own, with a file that says what. False if it
-- isn't there.
function M.run(what, request)
  if not exists(PLUGIN) then return false end
  reaper.ExecProcess(string.format('rundll32.exe "%s",%s %s', PLUGIN, what, request), -1)
  return true
end

-- Starts listening to an item, or the part of it in the options, and returns what to look for, or nothing and why.
function M.start(item, options, tag)
  local folder = reaper.GetResourcePath() .. [[\Data\]]
  local base = folder .. "Mercy Make Tab " .. tag
  local job = { item = item, options = options, reply = base .. ".reply", sound = base .. ".wav", request = base .. ".txt" }
  if not exists(PLUGIN) then return nil, "Mercy Suite isn't installed." end
  reaper.RecursiveCreateDirectory(folder, 0)
  os.remove(job.reply)
  local ok, problem = M.write_sound(item, job.sound, options)
  if not ok then return nil, problem end
  local place = reaper.GetMediaItemInfo_Value(item, "D_POSITION")
  local count, unit, tempo = reaper.TimeMap_GetTimeSigAtTime(0, place)
  local lines = { "sound=" .. job.sound, "reply=" .. job.reply, "strings=" .. options.strings, "count=" .. count, "unit=" .. unit }
  -- Reaper counts the beats of the time signature, the tab quarters.
  lines[#lines + 1] = string.format("tempo=%.6f", tempo)
  if options.in_time then lines[#lines + 1] = string.format("beat=%.6f", (reaper.TimeMap2_timeToBeats(0, place)) * 4 / unit) end
  if options.near then lines[#lines + 1] = "near=" .. options.near end
  local tabs = options.folder or (os.getenv("USERPROFILE") .. [[\Music\Mercy Suite\Tabs\]])
  reaper.RecursiveCreateDirectory(tabs, 0)
  job.tab = options.midi and base .. ".musicxml" or M.free_path(tabs, name_of(item), ".musicxml")
  lines[#lines + 1] = "tab=" .. job.tab
  local file = io.open(job.request, "wb")
  file:write(table.concat(lines, "\n"), "\n")
  file:close()
  M.run("make_tab", job.request)
  job.since = reaper.time_precise()
  return job
end

-- What came of it, once it did: the notes, or nothing and why.
function M.result(job)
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

return M
