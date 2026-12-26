local function noise(level)
  return function() local value = level * (2 * math.random() - 1) return value, value end
end

-- The loudness of a track after its fader, from Reaper's dry run render.
local function loudness(track)
  reaper.SetOnlyTrackSelected(track)
  local _, stats = reaper.GetSetProjectInfo_String(0, "RENDER_STATS", "42438", false)
  return tonumber(stats:match("LUFSI:([-%d.]+)"))
end

local function peak_of_mix()
  local _, stats = reaper.GetSetProjectInfo_String(0, "RENDER_STATS", "42440", false)
  return tonumber(stats:match("PEAK:([-%d.]+)"))
end

local function listen(t, seconds)
  t.run("Balance Tracks")
  t.wait(seconds)
  t.equal(reaper.GetPlayState() & 1, 1, "playing")
  t.run("Balance Tracks")
  t.wait_for(function() return t.tooltip and not t.tooltip:find("^Listening") end, 3, "the result")
end

return {
  { "sets each track to the level of its role", function(t)
    local loud, quiet = t.sound("loud", 8, noise(0.5)), t.sound("quiet", 8, noise(0.05))
    local band = t.track("Band")
    local drums, bass, voice = t.track("Kick Drum"), t.track("BASS di"), t.track("Lead Vocal")
    reaper.SetMediaTrackInfo_Value(band, "I_FOLDERDEPTH", 1)
    reaper.SetMediaTrackInfo_Value(voice, "I_FOLDERDEPTH", -1)
    t.item(drums, loud) t.item(bass, quiet) t.item(voice, quiet)
    reaper.SetMediaTrackInfo_Value(voice, "D_VOL", 0.5)
    local muted, moving, silent = t.track("Muted Pad"), t.track("Solo"), t.track("Take 3")
    t.item(muted, loud) t.item(moving, quiet) t.item(silent, t.sound("silence", 8, function() return 0 end))
    reaper.SetMediaTrackInfo_Value(muted, "B_MUTE", 1)
    reaper.SetOnlyTrackSelected(moving)
    reaper.Main_OnCommand(40406, 0) -- shows the volume envelope
    local envelope = t.ok(reaper.GetTrackEnvelopeByName(moving, "Volume"), "no volume envelope")
    for time = 0, 4, 2 do reaper.InsertEnvelopePoint(envelope, time, 1 - time / 100, 0, 0, false, false) end
    local meter = t.value(drums, "I_VUMODE")
    t.keep_state()

    listen(t, 4.5)
    t.has(t.tooltip, "Balanced")
    t.has(t.tooltip, "Left alone (silent or automated): Solo, Take 3")
    t.ok(not t.tooltip:find("Muted") and not t.tooltip:find("Band"), "muted tracks and folders aren't its business")
    t.equal(t.value(band, "D_VOL"), 1, "the folder's fader")
    t.equal(t.value(muted, "D_VOL"), 1, "the muted track's fader")
    t.equal(t.value(moving, "D_VOL"), 1, "the automated track's fader")
    t.equal(t.value(drums, "I_VUMODE"), meter, "the meter")
    reaper.OnStopButton()
    reaper.SetMediaTrackInfo_Value(moving, "B_MUTE", 1)
    local first = loudness(drums)
    t.near(loudness(bass) - first, -21 - -20, 0.5, "bass against drums")
    t.near(loudness(voice) - first, -19 - -20, 0.5, "voice against drums")
    t.ok(peak_of_mix() <= -6, "there is less than 6 dB of headroom")
    reaper.SetMediaTrackInfo_Value(moving, "B_MUTE", 0)
    t.undo("Balance tracks")
    t.equal(t.value(drums, "D_VOL"), 1, "the drums' fader after undo")
    t.near(t.value(voice, "D_VOL"), 0.5, 1e-6, "the voice's fader after undo")
  end },

  { "moves nothing after too short a listen", function(t)
    local track = t.track("Guitar")
    t.item(track, t.sound("short", 8, noise(0.3)))
    listen(t, 1.5)
    t.has(t.tooltip, "Nothing was heard for 3 seconds")
    t.equal(t.value(track, "D_VOL"), 1, "the fader")
  end },

  { "finishes by itself when playback stops", function(t)
    local track = t.track("Guitar")
    t.item(track, t.sound("short", 8, noise(0.3)))
    t.run("Balance Tracks")
    t.wait(4.5)
    reaper.OnStopButton()
    t.wait_for(function() return t.tooltip:find("^Balanced") end, 3, "the result")
    t.ok(t.value(track, "D_VOL") ~= 1, "the fader didn't move")
  end },
}
