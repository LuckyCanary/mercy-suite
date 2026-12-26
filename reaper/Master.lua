-- Master: finishes a mix, with Reaper's own effects on the master track.
--
-- ReaEQ takes out what is too low to hear, ReaComp holds the mix together with about 1 dB of
-- compression, and ReaLimit brings the song to a loudness. The song is measured by Reaper's dry run
-- render, which also hears the master's other effects and its fader. The limiter never takes more
-- than 4 dB off the peaks: if that isn't enough, the mix has to change, not the master. Running it
-- again sets the same three effects anew. One undo step takes everything back.

local TARGETS = {
  { "Streaming", -14 }, { "Louder", -11 }, { "Leave dynamics", -16 },
}
local LOW_CUT, CEILING, MOST = 28, -1.5, 4
local SQUEEZE = 1 -- dB that the compressor takes off the loudness
local NEAR = 0.2 -- LU from the target that are good enough
local EFFECTS = { "ReaEQ", "ReaComp", "ReaLimit" }
local EQ, COMP, LIMIT = 1, 2, 3
local UNDO = "Master the mix"

local function db(gain) return gain > 1e-8 and 20 * math.log(gain, 10) or -160 end
local function gain(level) return 10 ^ (level / 20) end

-- Measuring --------------------------------------------------------------------------------

local function part_chosen()
  local from, to = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
  return to > from
end

-- Loudness and peak of each file that a dry run render would write. Its actions come in pairs, the
-- second of which only takes the time selection.
local function dry_run(action)
  local _, text = reaper.GetSetProjectInfo_String(0, "RENDER_STATS", tostring(action + (part_chosen() and 1 or 0)), false)
  local files = {}
  -- Nothing comes back if the user stopped it.
  if text == "" then return files end
  for stats in (text .. ";FILE:"):gmatch("(.-);FILE:") do
    files[#files + 1] = { peak = tonumber(stats:match("PEAK:([-+%d.]+)")) or -160, loudness = tonumber(stats:match("LUFSI:([-+%d.]+)")) or -160 }
  end
  return files
end

local function measure_mix()
  local mix = reaper.GetProjectLength(0) > 0 and dry_run(42440)[1]
  if not mix or mix.loudness < -70 then error("Nothing was heard, so nothing is changed.", 0) end
  return mix
end

-- What each of these tracks sounds like alone, in the same order, or nothing if that can't be told.
local function measure_tracks(tracks)
  local selected = {}
  for t = 0, reaper.CountTracks(0) - 1 do
    local track = reaper.GetTrack(0, t)
    selected[track] = reaper.IsTrackSelected(track)
    reaper.SetTrackSelected(track, false)
  end
  for _, track in ipairs(tracks) do reaper.SetTrackSelected(track, true) end
  local files = #tracks > 0 and dry_run(42438) or {}
  for track, was in pairs(selected) do reaper.SetTrackSelected(track, was) end
  return #files == #tracks and files or {}
end

local function plays_something(track)
  if reaper.GetMediaTrackInfo_Value(track, "B_MUTE") == 1 or reaper.GetMediaTrackInfo_Value(track, "D_VOL") < 1e-4 then return false end
  local from, to = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
  for i = 0, reaper.CountTrackMediaItems(track) - 1 do
    local item = reaper.GetTrackMediaItem(track, i)
    local start = reaper.GetMediaItemInfo_Value(item, "D_POSITION")
    local here = to <= from or start < to and start + reaper.GetMediaItemInfo_Value(item, "D_LENGTH") > from
    if here and reaper.GetMediaItemInfo_Value(item, "B_MUTE") == 0 then return true end
  end
  return false
end

local function playing_tracks(only_instruments)
  local tracks = {}
  for t = 0, reaper.CountTracks(0) - 1 do
    local track = reaper.GetTrack(0, t)
    if plays_something(track) and (not only_instruments or reaper.TrackFX_GetInstrument(track) >= 0) then tracks[#tracks + 1] = track end
  end
  return tracks
end

local function name_of(track) return (select(2, reaper.GetTrackName(track))) end

-- The name of the track with the highest peak.
local function loudest_track()
  local tracks, loudest = playing_tracks(false), 1
  local files = measure_tracks(tracks)
  for i, file in ipairs(files) do if file.peak > files[loudest].peak then loudest = i end end
  return files[1] and name_of(tracks[loudest])
end

-- Some instruments, such as MT Power Drum Kit, stay silent in a render until their window has been
-- open for a while. The mix would be measured without them.
local function check_instruments()
  local tracks, silent = playing_tracks(true), {}
  for i, file in ipairs(measure_tracks(tracks)) do
    if file.loudness < -70 then silent[#silent + 1] = '"' .. name_of(tracks[i]) .. '"' end
  end
  if #silent == 0 then return end
  error("No sound came from " .. table.concat(silent, ", ") .. ", so nothing is changed. Open the instrument's window, wait 20 seconds and run Master again. "
    .. "If the track is meant to be silent, mute it.", 0)
end

-- Effects ----------------------------------------------------------------------------------

-- They are known by a name of their own, so another ReaEQ on the master is left alone.
local function label(i) return "Mercy Master: " .. EFFECTS[i] end

local function find(master)
  local found, count = {}, 0
  for fx = 0, reaper.TrackFX_GetCount(master) - 1 do
    local _, name = reaper.TrackFX_GetNamedConfigParm(master, fx, "renamed_name")
    for i in ipairs(EFFECTS) do
      if name == label(i) and not found[i] then found[i], count = fx, count + 1 end
    end
  end
  return found, count
end

-- The three effects, new ones unless all are there, as their order matters.
local function effects(master)
  local found, count = find(master)
  if count == #EFFECTS then return found end
  for fx = reaper.TrackFX_GetCount(master) - 1, 0, -1 do
    for i in ipairs(EFFECTS) do if found[i] == fx then reaper.TrackFX_Delete(master, fx) end end
  end
  for i, name in ipairs(EFFECTS) do
    found[i] = reaper.TrackFX_AddByName(master, name, false, -1)
    if found[i] < 0 then error("Reaper can't find " .. name .. ".", 0) end
    reaper.TrackFX_SetNamedConfigParm(master, found[i], "renamed_name", label(i))
  end
  return found
end

local function set(master, fx, values)
  for param, value in pairs(values) do reaper.TrackFX_SetParam(master, fx, param, value) end
end

local function set_up(master, fx)
  for i in ipairs(EFFECTS) do
    -- As it left the factory: the user may have a default of their own.
    reaper.TrackFX_SetPresetByIndex(master, fx[i], -2)
    reaper.TrackFX_SetEnabled(master, fx[i], i == EQ)
  end
  reaper.TrackFX_SetEQBandEnabled(master, fx[EQ], 0, 0, true)
  reaper.TrackFX_SetEQParam(master, fx[EQ], 0, 0, 0, LOW_CUT, false)
  -- Ratio 2:1, attack 30 ms, release 150 ms, knee 6 dB.
  set(master, fx[COMP], { [1] = 1 / 99, [2] = 30 / 500, [3] = 150 / 5000, [14] = 6 / 24 })
end

-- Mastering --------------------------------------------------------------------------------

-- The master's fader comes after its effects, but is in what was measured.
local function fader(master) return db(reaper.GetMediaTrackInfo_Value(master, "D_VOL")) end

-- Lowers the compressor's threshold until it takes enough, and returns the mix behind it.
local function compress(master, fx, before)
  local threshold, after = before.loudness - fader(master) - 1, nil
  reaper.TrackFX_SetEnabled(master, fx, true)
  for _ = 1, 4 do
    set(master, fx, { [0] = gain(threshold) })
    after = measure_mix()
    local off = before.loudness - after.loudness - SQUEEZE
    if math.abs(off) <= 0.25 then break end
    threshold = threshold + 1.5 * off
  end
  return after
end

-- Sets the limiter, whose gain is what lies between its threshold and its ceiling. Returns the mix
-- behind it, the dB it takes off the highest peak, and whether the target was too far.
local function limit(master, fx, before, target)
  local ceiling = math.max(-24, math.min(0, CEILING - fader(master)))
  local peak = before.peak - fader(master)
  local most, louder, after = MOST + ceiling - peak, target - before.loudness, nil
  reaper.TrackFX_SetEnabled(master, fx, true)
  for _ = 1, 4 do
    louder = math.min(louder, most)
    set(master, fx, { [0] = (ceiling - louder + 60) / 72, [1] = (ceiling + 24) / 24 })
    after = measure_mix()
    local missing = target - after.loudness
    if math.abs(missing) <= NEAR or louder == most and missing > 0 then break end
    louder = louder + missing
  end
  return after, math.max(0, peak + louder - ceiling), target - after.loudness > NEAR
end

local function finish(target)
  check_instruments()
  local master = reaper.GetMasterTrack(0)
  local fx = effects(master)
  set_up(master, fx)
  local mix = measure_mix()
  local squeezed = compress(master, fx[COMP], mix)
  local done, limited, short = limit(master, fx[LIMIT], squeezed, target)
  return { before = mix.loudness, after = done.loudness, peak = done.peak, squeezed = mix.loudness - squeezed.loudness, limited = limited, loudest = short and (loudest_track() or "") }
end

local function report(result, target)
  local lines = {
    string.format("%.1f LUFS, with peaks at %.1f dB. It was %.1f LUFS.", result.after, result.peak, result.before),
    string.format("The compressor takes %.1f dB, the limiter up to %.1f dB.", result.squeezed, result.limited),
  }
  if result.loudest then
    lines[#lines + 1] = string.format("\nThat is quieter than the %d LUFS you chose. For more, the limiter would have to cut the peaks so far that you hear it.", target)
    if result.loudest ~= "" then
      lines[#lines + 1] = string.format('The highest peaks are on "%s". Turn it down or compress it, then run Master again.', result.loudest)
    end
  end
  return table.concat(lines, "\n")
end

local function run(target)
  if reaper.GetPlayState() & 4 == 4 then return nil, "Stop recording first." end
  if reaper.AnyTrackSolo(0) then return nil, "Some tracks are on solo. Switch that off first, so the whole mix is heard." end
  if reaper.GetPlayState() ~= 0 then reaper.OnStopButton() end
  reaper.Undo_BeginBlock()
  local ok, result = pcall(finish, target)
  reaper.Undo_EndBlock(UNDO, -1)
  if ok then return result end
  if reaper.Undo_CanUndo2(0) == UNDO then reaper.Undo_DoUndo2(0) end
  return nil, result
end

if master_test then return { run = run, report = report } end

local menu = { part_chosen() and "#Measures only the time selection" or "#Measures the whole song" }
for _, target in ipairs(TARGETS) do menu[#menu + 1] = string.format("%s: %d LUFS", target[1], target[2]) end

-- A menu needs a window to belong to; this one has no size.
local x, y = reaper.GetMousePosition()
gfx.init("Master", 0, 0, 0, x, y)
gfx.x, gfx.y = gfx.screentoclient(x, y)
local pick = gfx.showmenu(table.concat(menu, "|"))
gfx.quit()
if pick > 1 then
  local target = TARGETS[pick - 1][2]
  local result, problem = run(target)
  reaper.MB(result and report(result, target) or problem, "Master", 0)
end
