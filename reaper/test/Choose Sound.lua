local SOUNDS = { { "Clean", "American Clean", 0.3 }, { "Clean", "Bright", 0.5 }, { "Leads", "Singing", 0.8 }, { "", "My own", 0.9 } }

-- Chooses a line of the menu by what it says.
local function choose(t, words)
  sound_test = true
  local menu = t.run("Choose Sound")
  local at = 0
  for _, line in ipairs(menu.menu) do
    -- Submenus and separators can't be chosen.
    if line ~= "" and line:sub(1, 1) ~= ">" then
      at = at + 1
      if line:gsub("^[<!#]+", "") == words then menu.actions[at]() return line end
    end
  end
  error("the menu has no " .. words, 2)
end

local function names(track)
  local list = {}
  for fx = 0, reaper.TrackFX_GetCount(track) - 1 do list[#list + 1] = select(2, reaper.TrackFX_GetFXName(track, fx)) end
  return table.concat(list, ", ")
end

return {
  { "puts a sound on a track and keeps the input gain", function(t)
    t.make_sounds(SOUNDS)
    local track = t.track("Guitar")
    reaper.SetOnlyTrackSelected(track)
    t.keep_state()
    choose(t, "Bright")
    t.equal(reaper.TrackFX_GetCount(track), 1, "effects")
    t.near(t.drive(track), 0.5, 0.01, "Bright")
    local gain = t.param(track, 0, "Input Gain")
    reaper.TrackFX_SetParamNormalized(track, 0, gain, 0.7)
    t.wait(0.3)
    local before = reaper.TrackFX_GetParamNormalized(track, 0, gain)
    choose(t, "Singing")
    t.equal(reaper.TrackFX_GetCount(track), 1, "effects after another sound")
    t.near(t.drive(track), 0.8, 0.01, "Singing")
    t.near(reaper.TrackFX_GetParamNormalized(track, 0, gain), before, 0.001, "the input gain")
    choose(t, "My own")
    t.near(t.drive(track), 0.9, 0.01, "a chain without a folder")
    t.equal(reaper.Undo_CanUndo2(0), "Sound: My own")
    -- The next new track starts with the input gain found here.
    choose(t, "Add a guitar track")
    local new = reaper.GetSelectedTrack(0, 0)
    t.near(t.drive(new), 0.3, 0.01, "the new track's sound")
    t.near(reaper.TrackFX_GetParamNormalized(new, 0, gain), before, 0.001, "the new track's input gain")
  end },

  { "gives new guitar tracks the gain that was found by playing", function(t)
    t.make_sounds({ SOUNDS[1], { "Voice", "Vocal Polish", 0.2 } })
    local folder = os.getenv("APPDATA") .. "\\Mercy Suite"
    reaper.RecursiveCreateDirectory(folder, 0)
    local file = io.open(folder .. "\\gain", "w")
    file:write("7.25") file:close()
    local function gain_of(role)
      choose(t, "Add a " .. role .. " track")
      t.wait(0.3)
      local track = reaper.GetSelectedTrack(0, 0)
      return tonumber((select(2, reaper.TrackFX_GetFormattedParamValue(track, 0, t.param(track, 0, "Input Gain"))):match("-?[%d.]+")))
    end
    local guitar, voice = gain_of("guitar"), gain_of("voice")
    os.remove(folder .. "\\gain")
    t.near(guitar, 7.25, 0.06, "the guitar's gain")
    t.near(voice, 0, 0.06, "the voice's gain")
  end },

  { "adds every Reaper effect and takes it off again", function(t)
    local track = t.track("Guitar")
    reaper.SetOnlyTrackSelected(track)
    choose(t, "American Clean")
    local list = t.run("Reaper Effects").entries(track)
    t.ok(#list > 10, "there are few effects")
    for _, effect in ipairs(list) do
      choose(t, effect.name)
      t.ok(reaper.TrackFX_GetCount(track) > 1, effect.name .. " added nothing")
      t.ok(choose(t, effect.name):find("!", 1, true), effect.name .. " isn't ticked")
      t.equal(reaper.TrackFX_GetCount(track), 1, "effects after taking off " .. effect.name)
    end
    choose(t, "Ring Mod: Bell")
    choose(t, "Ring Mod: Metal")
    t.equal(reaper.TrackFX_GetCount(track), 2, "effects after changing the ring modulator: " .. names(track))
    t.has(select(2, reaper.TrackFX_GetFXName(track, 1)), "Mercy Suite")
  end },

  { "starts new tracks like the one remembered", function(t)
    local track = t.track("Bass 2")
    reaper.SetOnlyTrackSelected(track)
    choose(t, "Singing")
    t.item(track, t.sound("bass", 1, function() return 0 end))
    reaper.SetMediaTrackInfo_Value(track, "D_VOL", 0.5)
    choose(t, "Start new bass tracks like this one")
    choose(t, "Add a bass track")
    local new = reaper.GetTrack(0, 1)
    t.equal(t.name(new), "Bass")
    t.near(t.drive(new), 0.8, 0.01, "its sound")
    t.near(t.value(new, "D_VOL"), 0.5, 1e-6, "its fader")
    t.equal(reaper.CountTrackMediaItems(new), 0, "its items")
    t.ok(reaper.GetTrackGUID(new) ~= reaper.GetTrackGUID(track), "both tracks have the same id")
  end },

  { "offers new tracks when none is selected", function(t)
    sound_test = true
    t.equal(table.concat(t.run("Choose Sound").menu, ","), "Add a guitar track,Add a bass track,Add a voice track")
  end },
}
