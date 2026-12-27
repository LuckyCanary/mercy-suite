-- Runs the tests in this folder inside the Reaper that run.ps1 starts.
--
-- A test file returns a list of { name, function(t) }. Each test gets an empty project, and may wait
-- while Reaper goes on. A message box is kept in t.messages instead of shown, and one that the test
-- doesn't take out of there with t.message() is a failure.

local RUN = test_run
local FILES = { "Balance Tracks", "Jam", "Drum Beats", "Choose Sound", "Make Tab", "Play Along", "Master", "New Lesson", "Tab on Video", "Guitar Focus", "Lesson Video" }
local RATE = 44100

local log = io.open(RUN.folder .. "log.txt", "wb")
local function out(...)
  local words = table.pack(...)
  for i = 1, words.n do words[i] = tostring(words[i]) end
  log:write(table.concat(words, " "), "\n")
  log:flush()
end

local t = { scripts = RUN.scripts, folder = RUN.folder, plugin = RUN.plugin, messages = {}, answer = 6 }

reaper.MB = function(words)
  t.messages[#t.messages + 1] = words
  return t.answer
end
reaper.ShowMessageBox = reaper.MB

-- Reaper reads no samples for a coroutine, which every test is, so step() does it for them.
local samples = reaper.GetAudioAccessorSamples
reaper.GetAudioAccessorSamples = function(...)
  if not coroutine.isyieldable() then return samples(...) end
  local words, got = table.pack(...), nil
  coroutine.yield(function() got = samples(table.unpack(words, 1, words.n)) end)
  return got
end

local tooltip = reaper.TrackCtl_SetToolTip
reaper.TrackCtl_SetToolTip = function(words, ...)
  t.tooltip = words ~= "" and words or t.tooltip
  return tooltip(words, ...)
end

-- A menu is not shown either: the test says in t.pick which line is chosen, and finds it in t.menu.
gfx.showmenu = function(menu)
  t.menu = menu
  return t.pick
end

-- Something worth knowing in the log, which run.ps1 doesn't show.
function t.note(...) out("note", ...) end

function t.message() return table.remove(t.messages, 1) or error("no message was shown", 2) end

-- Checks -----------------------------------------------------------------------------------

function t.ok(value, words, level) if not value then error(words or "not so", (level or 1) + 1) end return value end
function t.equal(is, should, words)
  if is ~= should then error(string.format("%s: %s instead of %s", words or "different", tostring(is), tostring(should)), 2) end
end
function t.near(is, should, by, words)
  if type(is) ~= "number" or math.abs(is - should) > by then
    error(string.format("%s: %s instead of %s, give or take %s", words or "different", tostring(is), tostring(should), tostring(by)), 2)
  end
end
function t.has(text, part) if not tostring(text):find(part, 1, true) then error(string.format('"%s" has no "%s"', tostring(text), part), 2) end end

-- Waiting ----------------------------------------------------------------------------------

function t.wait(seconds)
  local till = reaper.time_precise() + seconds
  repeat coroutine.yield() until reaper.time_precise() >= till
end

function t.wait_for(what, seconds, words)
  local till = reaper.time_precise() + seconds
  while not what() do
    if reaper.time_precise() > till then error("waited " .. seconds .. " s for " .. words, 2) end
    coroutine.yield()
  end
end

-- Material ---------------------------------------------------------------------------------

function t.run(name) return dofile(RUN.scripts .. name .. ".lua") end

function t.db(gain) return gain > 1e-8 and 20 * math.log(gain, 10) or -160 end
function t.gain(db) return 10 ^ (db / 20) end

function t.track(name)
  local index = reaper.CountTracks(0)
  reaper.InsertTrackAtIndex(index, false)
  local track = reaper.GetTrack(0, index)
  reaper.GetSetMediaTrackInfo_String(track, "P_NAME", name, true)
  return track
end

function t.name(track) return (select(2, reaper.GetSetMediaTrackInfo_String(track, "P_NAME", "", false))) end
function t.value(track, key) return reaper.GetMediaTrackInfo_Value(track, key) end

-- A stereo file of `seconds` from a function that gives both sides at a time.
function t.sound(name, seconds, wave)
  local path, count = RUN.folder .. name .. ".wav", math.floor(seconds * RATE)
  local file = io.open(path, "wb")
  file:write("RIFF", string.pack("<I4", 36 + count * 8), "WAVEfmt ", string.pack("<I4I2I2I4I4I2I2", 16, 3, 2, RATE, RATE * 8, 8, 32),
    "data", string.pack("<I4", count * 8))
  local part = {}
  for i = 0, count - 1 do
    local left, right = wave(i / RATE)
    part[#part + 1] = string.pack("<ff", left, right or left)
    if #part == 4096 then file:write(table.concat(part)) part = {} end
  end
  file:write(table.concat(part))
  file:close()
  return path
end

function t.item(track, path, at, length)
  local item = reaper.AddMediaItemToTrack(track)
  local take = reaper.AddTakeToMediaItem(item)
  local source = reaper.PCM_Source_CreateFromFile(path)
  reaper.SetMediaItemTake_Source(take, source)
  reaper.SetMediaItemInfo_Value(item, "D_POSITION", at or 0)
  reaper.SetMediaItemInfo_Value(item, "D_LENGTH", length or reaper.GetMediaSourceLength(source))
  reaper.UpdateItemInProject(item)
  return item
end

-- Plucked strings, as { from, to, pitch } in seconds, for what listens to a guitar.
function t.guitar(name, seconds, notes)
  local sound = {}
  for i = 1, math.floor(seconds * RATE) do sound[i] = 0 end
  local seed = 1
  for _, note in ipairs(notes) do
    local period = RATE / (440 * 2 ^ ((note[3] - 69) / 12)) - 0.5
    local whole = math.floor(period)
    local line, last, at = {}, 0, math.floor(note[1] * RATE)
    for i = 0, whole + 1 do
      seed = (seed * 1103515245 + 12345) % 2147483648
      last = 0.6 * last + 0.4 * (seed / 1073741824 - 1)
      line[i] = last
    end
    local size, share, damp = whole + 2, period - whole, 1
    for i = 0, math.floor((note[2] - note[1]) * RATE) - 1 do
      local a, b, c = line[(i - whole) % size], line[(i - whole - 1) % size], line[(i - whole - 2) % size]
      local value = i < size and line[i] or 0.998 * 0.5 * ((1 - share) * a + b + share * c)
      line[i % size] = value
      -- Muted by hand at the end.
      damp = math.min(1, ((note[2] - note[1]) * RATE - i) / 800)
      if at + i + 1 <= #sound then sound[at + i + 1] = sound[at + i + 1] + 0.7 * damp * value end
    end
  end
  return t.sound(name, seconds, function(time) return sound[math.floor(time * RATE + 0.5) + 1] or 0 end)
end

-- Renders the project to a file, without a tail: all of it as sound, or with another format and other
-- bounds.
function t.render(name, format, bounds, ending)
  local function set(key, value) reaper.GetSetProjectInfo(0, key, value, true) end
  for key, value in pairs{ RENDER_SETTINGS = 0, RENDER_BOUNDSFLAG = bounds or 1, RENDER_SRATE = RATE, RENDER_CHANNELS = 2, RENDER_TAILFLAG = 0, RENDER_ADDTOPROJ = 0 } do set(key, value) end
  reaper.GetSetProjectInfo_String(0, "RENDER_FORMAT", format or "ZXZhdyAAAQ==", true) -- WAV, 32-bit floating point
  reaper.GetSetProjectInfo_String(0, "RENDER_FILE", RUN.folder .. "renders", true)
  reaper.GetSetProjectInfo_String(0, "RENDER_PATTERN", name, true)
  local path = RUN.folder .. "renders/" .. name .. (ending or ".wav")
  -- Reaper would ask before it writes over a file.
  os.remove(path)
  reaper.Main_OnCommand(42230, 0)
  return path
end

-- The two sides of such a file.
local function read_sound(path)
  local file = t.ok(io.open(path, "rb"), "nothing was rendered")
  local text = file:read("a")
  file:close()
  local at, format, bits, sides = 13, nil, nil, { {}, {} }
  while at < #text do
    local name, size = text:sub(at, at + 3), string.unpack("<I4", text, at + 4)
    if name == "fmt " then
      format, bits = string.unpack("<I2", text, at + 8), string.unpack("<I2", text, at + 22)
    elseif name == "data" then
      t.ok(bits == 32 and format ~= 1, "the file has another format")
      for i = 0, size // 8 - 1 do sides[1][i + 1], sides[2][i + 1] = string.unpack("<ff", text, at + 8 + i * 8) end
    end
    at = at + 8 + size + size % 2
  end
  return sides
end

local function filter(input, b0, b1, b2, a1, a2)
  local out, x1, x2, y1, y2 = {}, 0, 0, 0, 0
  for i, x in ipairs(input) do
    local y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2
    out[i], x1, x2, y1, y2 = y, x, x1, y, y1
  end
  return out
end

-- Integrated loudness by ITU-R BS.1770, the true peak and the highest sample of a file at 44.1 kHz.
-- It is worked out here so that Reaper doesn't check itself.
function t.loudness(path)
  local sides, tenth = read_sound(path), RATE // 10
  local power, high = {}, 0
  for _, side in ipairs(sides) do
    local k = math.tan(math.pi * 1681.974450955533 / RATE)
    local q, vh = 0.7071752369554196, 10 ^ (3.999843853973347 / 20)
    local vb, a0 = vh ^ 0.4996667741545416, 1 + k / q + k * k
    local weighted = filter(side, (vh + vb * k / q + k * k) / a0, 2 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0, 2 * (k * k - 1) / a0, (1 - k / q + k * k) / a0)
    k, q = math.tan(math.pi * 38.13547087602444 / RATE), 0.5003270373238773
    a0 = 1 + k / q + k * k
    weighted = filter(weighted, 1, -2, 1, 2 * (k * k - 1) / a0, (1 - k / q + k * k) / a0)
    for n = 0, #weighted // tenth - 1 do
      local sum = 0
      for i = n * tenth + 1, (n + 1) * tenth do sum = sum + weighted[i] ^ 2 end
      power[n + 1] = (power[n + 1] or 0) + sum / tenth
    end
    for _, x in ipairs(side) do high = math.max(high, math.abs(x)) end
  end
  local blocks = {}
  for n = 1, #power - 3 do blocks[n] = (power[n] + power[n + 1] + power[n + 2] + power[n + 3]) / 4 end
  local function level(value) return -0.691 + 10 * math.log(value + 1e-12, 10) end
  local function mean_above(limit)
    local sum, count = 0, 0
    for _, block in ipairs(blocks) do if level(block) > limit then sum, count = sum + block, count + 1 end end
    return count > 0 and sum / count or 0
  end
  local loudness = level(mean_above(level(mean_above(-70)) - 10))
  -- Between the samples, wherever they come within 6 dB of the highest one.
  local peak = high
  for _, side in ipairs(sides) do
    for i = 17, #side - 16 do
      if math.abs(side[i]) > high / 2 then
        for part = 1, 3 do
          local sum, shift = 0, part / 4
          for n = -15, 16 do
            local d = math.pi * (n - shift)
            sum = sum + side[i + n] * math.sin(d) / d * (0.5 + 0.5 * math.cos(d / 16.5))
          end
          peak = math.max(peak, math.abs(sum))
        end
      end
    end
  end
  return loudness, t.db(peak), t.db(high)
end

function t.notes(item)
  local take, notes = reaper.GetActiveTake(item), {}
  local _, count = reaper.MIDI_CountEvts(take)
  for i = 0, count - 1 do
    local _, _, _, from, to, _, pitch, velocity = reaper.MIDI_GetNote(take, i)
    notes[#notes + 1] = {
      from = reaper.MIDI_GetProjTimeFromPPQPos(take, from), to = reaper.MIDI_GetProjTimeFromPPQPos(take, to),
      quarter = reaper.MIDI_GetProjQNFromPPQPos(take, from), pitch = pitch, velocity = velocity,
    }
  end
  return notes
end

-- What a script does after this is one undo step away from the project as it is now.
function t.keep_state() reaper.Undo_OnStateChangeEx("made by the test", -1, -1) end

function t.undo(name)
  t.equal(reaper.Undo_CanUndo2(0), name, "the undo step")
  reaper.Undo_DoUndo2(0)
  t.equal(reaper.Undo_CanUndo2(0), "made by the test", "the undo step before it")
end

function t.param(track, fx, name)
  for p = 0, reaper.TrackFX_GetNumParams(track, fx) - 1 do
    if select(2, reaper.TrackFX_GetParamName(track, fx, p)) == name then return p end
  end
  error("there is no parameter " .. name, 2)
end

-- FX chains with Mercy Suite, one for each { bank, name, drive }, in place of the real sounds.
function t.make_sounds(list)
  local track = t.track("Sounds")
  t.ok(reaper.TrackFX_AddByName(track, "VST3:Mercy Suite", false, -1) == 0, "Reaper can't find Mercy Suite")
  local drive = t.param(track, 0, "Drive Drive")
  for _, sound in ipairs(list) do
    reaper.TrackFX_SetParamNormalized(track, 0, drive, sound[3])
    -- The plugin's state has it a moment later.
    t.wait(0.3)
    local _, chunk = reaper.GetTrackStateChunk(track, "", false)
    local folder = reaper.GetResourcePath() .. "/FXChains/Mercy Suite/" .. sound[1]
    reaper.RecursiveCreateDirectory(folder, 0)
    local file = io.open(folder .. "/" .. sound[2] .. ".RfxChain", "wb")
    file:write(t.ok(chunk:match("\n(BYPASS .-\n)>\n>"), "no effects in the chunk"))
    file:close()
  end
  reaper.DeleteTrack(track)
end

function t.drive(track) return reaper.TrackFX_GetParamNormalized(track, 0, t.param(track, 0, "Drive Drive")) end

-- Drum Beats and Jam need a track template with a drum plugin. This one has Reaper's own
-- synthesizer, so the tests don't need the drum plugin.
function t.make_drum_template()
  local track = t.track("MT Drums")
  t.ok(reaper.TrackFX_AddByName(track, "ReaSynth", false, -1) >= 0, "no ReaSynth")
  local _, chunk = reaper.GetTrackStateChunk(track, "", false)
  reaper.DeleteTrack(track)
  local folder = reaper.GetResourcePath() .. "/TrackTemplates"
  reaper.RecursiveCreateDirectory(folder, 0)
  local file = io.open(folder .. "/MT Drums.RTrackTemplate", "wb")
  file:write(chunk)
  file:close()
end

-- Running ----------------------------------------------------------------------------------

local blank = RUN.folder .. "blank.rpp"
local file = io.open(blank, "wb")
-- Without VIDEO_CONFIG, as in every project that Reaper makes, a render has no picture.
file:write('<REAPER_PROJECT 0.1 "7.0/win64" 0\n  TEMPO 120 4 4\n  SAMPLERATE 44100 1 0\n  VIDEO_CONFIG 0 0 65792\n>\n')
file:close()

local function empty_project()
  reaper.OnStopButton()
  -- A script may have opened more tabs.
  while reaper.EnumProjects(1) do
    reaper.Main_openProject("noprompt:" .. blank)
    reaper.Main_OnCommand(40860, 0)
  end
  reaper.Main_openProject("noprompt:" .. blank)
  reaper.GetSetProjectInfo_String(0, "RECORD_PATH", RUN.folder .. "recordings", true)
  t.messages, t.tooltip, t.answer, t.menu, t.pick = {}, nil, 6, nil, 0
end

-- A part with a colon, such as "Jam: makes", picks single tests.
local function wanted(name, test)
  for _, part in ipairs(RUN.only) do
    local file, own = part:lower():match("^(.-):%s*(.*)$")
    if name:lower():find(file or part:lower(), 1, true) and (not own or not test or test:lower():find(own, 1, true)) then return true end
  end
  return #RUN.only == 0
end

-- Nothing but Reaper's own globals may be left for the next test.
local globals = {}
for key in pairs(_G) do globals[key] = true end
local function clean() for key in pairs(_G) do if not globals[key] then _G[key] = nil end end end

local function run_all()
  for _, name in ipairs(FILES) do
    if wanted(name) then
      local loaded, tests = xpcall(dofile, debug.traceback, RUN.scripts .. "test/" .. name .. ".lua")
      if not loaded then out("FAILED " .. name .. ": " .. tests) tests = {} end
      for _, test in ipairs(tests) do if wanted(name, test[1]) then
        out("started " .. name .. ": " .. test[1])
        clean()
        tab_test_plugin = RUN.plugin
        empty_project()
        coroutine.yield()
        local began = reaper.time_precise()
        local body = coroutine.create(test[2])
        local ok, problem
        repeat
          ok, problem = coroutine.resume(body, t)
          if ok and coroutine.status(body) ~= "dead" then coroutine.yield(problem) end
        until not ok or coroutine.status(body) == "dead"
        if ok and #t.messages > 0 then ok, problem = false, "it showed: " .. table.concat(t.messages, " / ") end
        if ok then out(string.format("ok %s: %s (%.1f s)", name, test[1], reaper.time_precise() - began))
        else out("FAILED " .. name .. ": " .. test[1] .. "\n  " .. tostring(problem)) end
      end end
    end
  end
  empty_project()
end

local all = coroutine.create(run_all)
local function step()
  local ok, problem
  repeat
    ok, problem = coroutine.resume(all)
    local asked = ok and problem
    if asked then asked() end
  until not asked
  if not ok then out("FAILED the tests themselves: " .. debug.traceback(all, problem)) end
  if ok and coroutine.status(all) ~= "dead" then reaper.defer(step) else out("finished") end
end
reaper.defer(step)
