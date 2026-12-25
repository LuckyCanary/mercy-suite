-- Balance Tracks: sets Reaper's own faders by ear.
--
-- Run it to listen: it plays the song and measures how loud each track is. Run it again, or stop
-- playback, and the faders move: each track to the level its name suggests, all low enough
-- together to leave 6 dB of headroom. One undo step brings the old faders back.
-- The rules are those of Mercy Mix (src/mix/mod.rs), but nothing has to be on the tracks.

local EXT = "BalanceTracks"
local HEADROOM, MEETING, PAUSE, LEAST = 6, 3, -55, 3
local LOWEST, HIGHEST = -40, 12
local LUFS_M = 4 -- the meter mode that makes Reaper measure a track's loudness

-- Loudness each kind of track should have, in LUFS, by words in its name.
local ROLES = {
  { -20, "drum", "kick", "snare", "perc", "beat" },
  { -21, "bass" },
  { -19, "voice", "vocal", "vox", "mic" },
  { -26, "harmon", "pad", "string", "ambient" },
  { -20, "melod", "lead", "solo" },
  { -23.5, "" },
}

local function db(gain) return gain > 1e-8 and 20 * math.log(gain, 10) or -160 end
local function gain(level) return 10 ^ (level / 20) end

local function target(name)
  name = name:lower()
  for _, role in ipairs(ROLES) do
    for i = 2, #role do if name:find(role[i], 1, true) then return role[1] end end
  end
end

-- Faders for what was measured, or nil for tracks that weren't heard long enough.
local function balance(tracks)
  local power = 0
  for _, track in ipairs(tracks) do
    if track.seconds >= LEAST then
      track.level = track.target - db(math.sqrt(track.power / track.count))
      power = power + gain(track.peak + track.level) ^ 2
    end
  end
  local too_high = math.max(0, db(math.sqrt(power)) + MEETING + HEADROOM)
  for _, track in ipairs(tracks) do
    if track.level then track.level = math.max(LOWEST, math.min(HIGHEST, track.level - too_high)) end
  end
end

-- Folders and tracks that only carry others are left out, as their parts are set already.
local function is_part(track)
  if reaper.GetMediaTrackInfo_Value(track, "I_FOLDERDEPTH") == 1 or reaper.GetMediaTrackInfo_Value(track, "B_MUTE") == 1 then return false end
  local own = reaper.CountTrackMediaItems(track) > 0 or reaper.GetMediaTrackInfo_Value(track, "I_RECARM") == 1
  return own or reaper.GetTrackNumSends(track, -1) == 0
end

local function is_automated(track)
  local envelope = reaper.GetTrackEnvelopeByName(track, "Volume")
  return envelope ~= nil and reaper.CountEnvelopePoints(envelope) > 1
end

local function tooltip(words)
  local x, y = reaper.GetMousePosition()
  reaper.TrackCtl_SetToolTip(words, x + 16, y + 16, true)
end

local tracks = {}
local function start()
  for t = 0, reaper.CountTracks(0) - 1 do
    local track = reaper.GetTrack(0, t)
    if is_part(track) then
      local _, name = reaper.GetTrackName(track)
      local mode = reaper.GetMediaTrackInfo_Value(track, "I_VUMODE")
      tracks[#tracks + 1] = { track = track, name = name, target = target(name), mode = mode, seconds = 0, power = 0, count = 0, peak = -160, automated = is_automated(track) }
      reaper.SetMediaTrackInfo_Value(track, "I_VUMODE", LUFS_M)
    end
  end
end

local function valid(track) return reaper.ValidatePtr2(0, track.track, "MediaTrack*") end

-- Measured after the fader, so the fader is taken off again.
local function listen(elapsed)
  for _, track in ipairs(tracks) do
    if valid(track) then
      local fader = db(reaper.GetMediaTrackInfo_Value(track.track, "D_VOL"))
      -- Reaper tells the loudness of each side.
      local left, right = reaper.Track_GetPeakInfo(track.track, 1024), reaper.Track_GetPeakInfo(track.track, 1025)
      local loud = db(math.sqrt(left ^ 2 + right ^ 2)) - fader
      local peak = db(math.max(reaper.Track_GetPeakInfo(track.track, 0), reaper.Track_GetPeakInfo(track.track, 1))) - fader
      if fader > -100 then track.peak = math.max(track.peak, peak) end
      if fader > -100 and loud > PAUSE then
        track.seconds, track.count, track.power = track.seconds + elapsed, track.count + 1, track.power + gain(loud) ^ 2
      end
    end
  end
end

local function restore_meters()
  for _, track in ipairs(tracks) do
    if track.mode and valid(track) then reaper.SetMediaTrackInfo_Value(track.track, "I_VUMODE", track.mode) end
    track.mode = nil
  end
end

local function finish()
  restore_meters()
  local heard, skipped = {}, {}
  for _, track in ipairs(tracks) do
    if valid(track) and not track.automated then heard[#heard + 1] = track elseif valid(track) then skipped[#skipped + 1] = track.name end
  end
  balance(heard)
  local lines = {}
  reaper.Undo_BeginBlock()
  for _, track in ipairs(heard) do
    if track.level then
      reaper.SetMediaTrackInfo_Value(track.track, "D_VOL", gain(track.level))
      lines[#lines + 1] = string.format("%s: %+.1f dB", track.name, track.level)
    else
      skipped[#skipped + 1] = track.name
    end
  end
  reaper.Undo_EndBlock("Balance tracks", 1)
  reaper.TrackList_AdjustWindows(false)
  if #lines == 0 then return "Nothing was heard for 3 seconds. Balance again and let the song play longer." end
  table.insert(lines, 1, "Balanced, Ctrl+Z undoes it:")
  if #skipped > 0 then lines[#lines + 1] = "Left alone (silent or automated): " .. table.concat(skipped, ", ") end
  return table.concat(lines, "\n")
end

if balance_test then
  return { start = start, listen = listen, finish = finish, tracks = tracks, target = target, db = db }
end

local now = reaper.time_precise()
-- Already listening: this run only tells the first one to finish.
local beat = tonumber(reaper.GetExtState(EXT, "listening")) or -10
if now - beat < 1 then
  reaper.SetExtState(EXT, "finish", "1", false)
  return
end
if reaper.GetPlayState() & 4 == 4 then
  reaper.MB("Stop recording first, then balance.", "Balance", 0)
  return
end

local _, _, section, command = reaper.get_action_context()
local function light(on)
  reaper.SetToggleCommandState(section, command, on)
  reaper.RefreshToolbar2(section, command)
end

reaper.SetExtState(EXT, "finish", "", false)
start()
light(1)
reaper.atexit(function()
  restore_meters()
  reaper.SetExtState(EXT, "listening", "", false)
  reaper.TrackCtl_SetToolTip("", 0, 0, true)
  light(0)
end)
if reaper.GetPlayState() & 1 == 0 then reaper.OnPlayButton() end
tooltip("Listening. Let the loud parts play, then click Balance again.")

local began, last, shown = now, now, nil
local function loop()
  local time = reaper.time_precise()
  if shown then
    if time - shown < 6 then reaper.defer(loop) end
    return
  end
  local playing = reaper.GetPlayState() & 1 == 1
  reaper.SetExtState(EXT, "listening", tostring(time), false)
  if reaper.GetExtState(EXT, "finish") == "1" or (not playing and time - began > 1) then
    reaper.SetExtState(EXT, "listening", "", false)
    light(0)
    tooltip(finish())
    shown = time
  elseif playing and time - last >= 0.1 then
    listen(time - last)
    last = time
  elseif not playing then
    last = time
  end
  reaper.defer(loop)
end
loop()
