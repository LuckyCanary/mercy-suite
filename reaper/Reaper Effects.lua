-- Reaper's own effects, set up for guitar, for the Sound menu.
--
-- They stand in for what Mercy Suite doesn't do because Reaper already does. Choosing the one that
-- is on takes it off, and choosing another setting of the same effect changes it in place.

-- ReaTune set to send the notes it hears as MIDI. That switch isn't a parameter, only part of this.
local HEARS_NOTES = "AAAAAAEAAAAeAAAAuAEAAAAAAAD/DwAA+gAAADIAAAAyAAAAAAAAAAAAAAAAAAAAAACAQgAAQEEAAAAAAAAgQgEAAAAB"
  .. "AAAAAAALAAEAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="

local CRUSHER, GLITCH, RING = "JS: remaincalm_org/paranoia_mangler", "JS: remaincalm_org/avocado_glitch", "JS: Liteon/ringmodulator"
local ARP, MUTE = "JS: midi/midi_arp", "JS: utility/volume"

-- The guitar itself, which would go on through the synthesizer.
local SILENT = { [0] = -150, [1] = -150 }

-- Each effect is a list of plugins, and each setting the parameters of each plugin by number.
-- What makes or bends notes goes before Mercy Suite, so its amp, echo and reverb come after.
local EFFECTS = {
  { name = "Bit Crusher", plugins = { CRUSHER }, before = true, settings = {
    { "Old Sampler", { { [1] = -96, [2] = -8, [3] = 16000, [4] = 1, [6] = 8, [8] = 0, [9] = 0, [10] = 0 } } },
    { "Game Console", { { [1] = -96, [2] = -6, [3] = 8000, [4] = 1, [6] = 5, [8] = 0, [9] = 0, [10] = 0 } } },
    { "Broken Speaker", { { [1] = -12, [2] = -3, [3] = 4000, [4] = 2, [6] = 4, [8] = 60, [9] = 30, [10] = 1 } } },
  } },
  { name = "Glitch", plugins = { GLITCH }, settings = {
    { "Stutter in Time", { { [1] = 100, [2] = 4, [3] = 80, [4] = 0, [5] = 0, [6] = 0, [10] = 4 } } },
    { "Reversed Bits", { { [1] = 90, [2] = 6, [3] = 50, [4] = 0, [5] = 70, [6] = 10, [10] = 8 } } },
    { "Random", { { [1] = 80, [2] = 8, [3] = 70, [4] = 20, [5] = 20, [6] = 18, [10] = 4 } } },
  } },
  { name = "Ring Mod", plugins = { RING }, before = true, settings = {
    { "Bell", { { [2] = 60, [3] = 0, [4] = 0, [5] = 50, [6] = 3 } } },
    { "Robot", { { [2] = 8, [3] = 0, [4] = 10, [5] = 100 } } },
    { "Metal", { { [2] = 85, [3] = 30, [4] = 20, [5] = 60, [6] = 3 } } },
  } },
  { name = "Synth (single notes)", plugins = { "ReaTune", MUTE, "ReaSynth" }, before = true, settings = {
    { "Lead", { {}, SILENT, { [0] = 0.001, [1] = 0.02, [2] = 0.2, [3] = 0.6, [5] = 0.13 } } },
    { "Pluck", { {}, SILENT, { [0] = 0, [1] = 0.01, [2] = 0.6, [3] = 0.2, [5] = 0.15 } } },
    { "Soft Pad", { {}, SILENT, { [0] = 0.03, [1] = 0.05, [3] = 0.15, [4] = 0.8, [5] = 0.18 } } },
  } },
  { name = "Arpeggio (single notes)", plugins = { "ReaTune", ARP, MUTE, "ReaSynth" }, before = true, settings = {
    { "Power Chord", { {}, { [0] = 4, [2] = 1, [3] = 2, [4] = 7, [5] = 12 }, SILENT, { [2] = 0.2, [3] = 0.5, [5] = 0.13 } } },
    { "Major", { {}, { [0] = 4, [2] = 1, [3] = 3, [4] = 4, [5] = 7, [6] = 12 }, SILENT, { [2] = 0.2, [3] = 0.5, [5] = 0.13 } } },
    { "Minor", { {}, { [0] = 4, [2] = 1, [3] = 3, [4] = 3, [5] = 7, [6] = 12 }, SILENT, { [2] = 0.2, [3] = 0.5, [5] = 0.13 } } },
    { "Octaves", { {}, { [0] = 2, [2] = 1, [3] = 1, [4] = 12 }, SILENT, { [2] = 0.2, [3] = 0.5, [5] = 0.13 } } },
  } },
}

-- The plugins are known by a name of their own in the chain, which also says their setting.
local function label(effect, setting) return "Mercy " .. effect.name .. ": " .. setting[1] end

local function renamed(track, fx)
  local _, name = reaper.TrackFX_GetNamedConfigParm(track, fx, "renamed_name")
  return name or ""
end

-- Takes the effect off and says which setting it had.
local function remove(track, effect)
  local had
  for fx = reaper.TrackFX_GetCount(track) - 1, 0, -1 do
    local name = renamed(track, fx)
    if name:sub(1, #effect.name + 7) == "Mercy " .. effect.name .. ":" then
      had = name
      reaper.TrackFX_Delete(track, fx)
    end
  end
  return had
end

local function current(track, effect)
  for fx = 0, reaper.TrackFX_GetCount(track) - 1 do
    local name = renamed(track, fx)
    if name:sub(1, #effect.name + 7) == "Mercy " .. effect.name .. ":" then return name end
  end
end

local function mercy_suite(track)
  for fx = 0, reaper.TrackFX_GetCount(track) - 1 do
    local _, name = reaper.TrackFX_GetFXName(track, fx)
    if name:find("Mercy Suite", 1, true) then return fx end
  end
end

-- Adds it, or takes it off if it already has this setting. False if Reaper lacks a plugin.
local function choose(track, effect, setting)
  local name = label(effect, setting)
  if remove(track, effect) == name then return true end
  local suite = mercy_suite(track)
  local at = effect.before and suite or reaper.TrackFX_GetCount(track)
  for i, plugin in ipairs(effect.plugins) do
    local fx = reaper.TrackFX_AddByName(track, plugin, false, -1000 - at)
    if fx < 0 then
      remove(track, effect)
      return false, "Reaper doesn't have " .. plugin .. "."
    end
    reaper.TrackFX_SetNamedConfigParm(track, fx, "renamed_name", name)
    if plugin == "ReaTune" then reaper.TrackFX_SetNamedConfigParm(track, fx, "vst_chunk", HEARS_NOTES) end
    for param, value in pairs(setting[2][i]) do reaper.TrackFX_SetParam(track, fx, param, value) end
    at = fx + 1
  end
  return true
end

-- What a menu lists: a name for each setting, whether it is on, and what choosing it does.
local function entries(track)
  local list = {}
  for _, effect in ipairs(EFFECTS) do
    local on = current(track, effect)
    for _, setting in ipairs(effect.settings) do
      list[#list + 1] = {
        name = effect.name .. ": " .. setting[1],
        on = on == label(effect, setting),
        choose = function() return choose(track, effect, setting) end,
      }
    end
  end
  return list
end

return { effects = EFFECTS, choose = choose, entries = entries }
