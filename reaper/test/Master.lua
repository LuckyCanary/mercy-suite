-- Twelve seconds of a band: `hits` is the level of the drums.
local function song(t, hits)
  local drums, bass, guitar = t.track("Drums"), t.track("Bass"), t.track("Guitar")
  -- Not as bright as plain noise, whose true peak is far above its samples as no recording's is.
  local dark, darker = 0, 0
  t.item(drums, t.sound("drums", 12, function(time)
    dark = dark + 0.5 * (2 * math.random() - 1 - dark)
    darker = darker + 0.5 * (dark - darker)
    local since = time % 0.5
    local kick = math.sin(2 * math.pi * (50 * since + 4 * (1 - math.exp(-since * 40)))) * math.exp(-since * 14)
    local snare = (time % 1 >= 0.5) and 2 * darker * math.exp(-since * 22) or 0
    return hits * (kick + 0.6 * snare)
  end))
  t.item(bass, t.sound("bass", 12, function(time)
    local since = time % 1
    return 0.16 * math.exp(-since * 1.5) * (math.sin(2 * math.pi * 55 * time) + 0.4 * math.sin(2 * math.pi * 110 * time))
  end))
  t.item(guitar, t.sound("guitar", 12, function(time)
    local loud = 0.05 * (time > 6 and 1 or 0.6)
    local a, b = 0, 0
    for n = 1, 6 do a = a + math.sin(2 * math.pi * 220 * n * time) / n b = b + math.sin(2 * math.pi * 331 * n * time) / n end
    return loud * (a + 0.4 * b), loud * (0.4 * a + b)
  end))
end

local function master_effects()
  local master, list = reaper.GetMasterTrack(0), {}
  for fx = 0, reaper.TrackFX_GetCount(master) - 1 do list[#list + 1] = select(2, reaper.TrackFX_GetNamedConfigParm(master, fx, "renamed_name")) end
  return table.concat(list, ", "), #list
end

local OURS = "Mercy Master: ReaEQ, Mercy Master: ReaComp, Mercy Master: ReaLimit"

local function start(t)
  master_test = true
  return t.run("Master")
end

local function check(t, name, result, target)
  local loudness, true_peak, peak = t.loudness(t.render(name))
  t.note(string.format("%s: %.2f LUFS, true peak %.2f, peak %.2f; it said %.2f and %.2f, was %.2f, compressor %.2f, limiter %.2f, %s",
    name, loudness, true_peak, peak, result.after, result.peak, result.before, result.squeezed, result.limited, tostring(result.loudest)))
  t.near(result.after, loudness, 0.1, name .. ": the loudness it tells")
  if target then t.near(loudness, target, 0.3, name .. ": LUFS") end
  t.ok(peak <= -1.45, name .. " peaks at " .. peak)
  t.ok(true_peak <= -0.9, name .. " has a true peak of " .. true_peak)
  t.ok(result.limited <= 4.01, name .. ": the limiter takes " .. result.limited)
end

return {
  { "reaches each target, with the same three effects", function(t)
    song(t, 0.3)
    local master = reaper.GetMasterTrack(0)
    local other = reaper.TrackFX_AddByName(master, "ReaEQ", false, -1)
    reaper.TrackFX_SetNamedConfigParm(master, other, "renamed_name", "Mine")
    t.keep_state()
    local app = start(t)
    for i, target in ipairs{ -14, -16, -14 } do
      local result, problem = app.run(target)
      t.ok(result, problem)
      check(t, "target" .. i, result, target)
      t.near(result.squeezed, 1, 0.4, "the compressor")
      t.ok(not result.loudest, "the target is out of reach")
      t.equal(master_effects(), "Mine, " .. OURS)
    end
    local frequency
    for p = 0, reaper.TrackFX_GetNumParams(master, 1) - 1 do
      local _, band, _, kind = reaper.TrackFX_GetEQParam(master, 1, p)
      if band == 0 and kind == 0 then frequency = select(2, reaper.TrackFX_GetFormattedParamValue(master, 1, p)) end
    end
    t.near(tonumber(frequency), 28, 0.5, "the low cut")
    t.ok(reaper.TrackFX_GetEQBandEnabled(master, 1, 0, 0), "the low cut is off")
  end },

  { "is one undo step", function(t)
    song(t, 0.3)
    t.keep_state()
    t.ok(start(t).run(-14))
    t.undo("Master the mix")
    t.equal(select(2, master_effects()), 0, "effects after undo")
  end },

  { "stops before the limiter does too much, and names the track", function(t)
    song(t, 0.9)
    t.track("Empty")
    local app = start(t)
    local result, problem = app.run(-11)
    t.ok(result, problem)
    check(t, "peaks", result)
    t.ok(result.after < -11.2, "it reached the target")
    t.near(result.limited, 4, 0.05, "the limiter")
    t.equal(result.loudest, "Drums")
    t.has(app.report(result, -11), 'The highest peaks are on "Drums"')
    t.equal(reaper.CountSelectedTracks(0), 0, "selected tracks")
  end },

  { "allows for the master's fader", function(t)
    song(t, 0.3)
    for name, level in pairs{ up = 3, down = -1 } do
      reaper.SetMediaTrackInfo_Value(reaper.GetMasterTrack(0), "D_VOL", t.gain(level))
      local result, problem = start(t).run(-14)
      t.ok(result, problem)
      check(t, "fader" .. name, result, -14)
    end
  end },

  { "changes nothing when it hears nothing", function(t)
    t.keep_state()
    local app = start(t)
    local result, problem = app.run(-14)
    t.equal(result, nil)
    t.has(problem, "Nothing was heard")
    local track = t.track("Quiet")
    t.item(track, t.sound("silence", 3, function() return 0 end))
    t.keep_state()
    result, problem = app.run(-14)
    t.equal(result, nil)
    t.has(problem, "Nothing was heard")
    t.equal(select(2, master_effects()), 0, "effects")
    t.equal(reaper.CountTracks(0), 1, "tracks")
    reaper.SetMediaTrackInfo_Value(track, "I_SOLO", 1)
    result, problem = app.run(-14)
    t.equal(result, nil)
    t.has(problem, "solo")
  end },

  { "names an instrument that made no sound", function(t)
    song(t, 0.3)
    local kit = t.track("Drum Beats")
    reaper.TrackFX_AddByName(kit, "ReaSynth", false, -1)
    local item = reaper.CreateNewMIDIItemInProj(kit, 0, 4)
    reaper.MIDI_InsertNote(reaper.GetActiveTake(item), false, false, 0, 960, 0, 60, 100)
    t.keep_state()
    local app = start(t)
    local result, problem = app.run(-14)
    t.ok(result, problem)
    -- Without its notes it is as silent as a drum kit that isn't ready.
    reaper.MIDI_DeleteNote(reaper.GetActiveTake(item), 0)
    reaper.TrackFX_Delete(reaper.GetMasterTrack(0), 0)
    t.keep_state()
    local before = master_effects()
    result, problem = app.run(-14)
    t.equal(result, nil)
    t.has(problem, 'No sound came from "Drum Beats"')
    t.equal(master_effects(), before)
    reaper.SetMediaTrackInfo_Value(kit, "B_MUTE", 1)
    result, problem = app.run(-14)
    t.ok(result, problem)
    reaper.SetMediaTrackInfo_Value(kit, "B_MUTE", 0)
    reaper.GetSet_LoopTimeRange(true, false, 5, 11, false)
    result, problem = app.run(-14)
    t.ok(result, problem)
  end },

  { "measures the time selection and tells what it did", function(t)
    song(t, 0.3)
    reaper.GetSet_LoopTimeRange(true, false, 7, 11, false)
    t.pick = 2
    t.run("Master")
    t.equal(t.menu, "#Measures only the time selection|Streaming: -14 LUFS|Louder: -11 LUFS|Leave dynamics: -16 LUFS")
    t.has(t.message(), "LUFS, with peaks at")
    t.equal(master_effects(), OURS)
    reaper.GetSet_LoopTimeRange(true, false, 0, 0, false)
    local whole = t.loudness(t.render("part"))
    t.ok(whole < -14.05, "the quiet first half was measured too: " .. whole)
    t.pick = 0
    t.run("Master")
    t.has(t.menu, "#Measures the whole song")
  end },
}
