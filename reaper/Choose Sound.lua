-- Choose Sound: a menu with every Mercy Suite sound for the selected track.
--
-- The sounds are the FX chains in Reaper's folder FXChains\Mercy Suite, so a chain saved there
-- from Reaper shows up here too. The input gain stays as it is.

local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local tracks = dofile(HERE .. "Mercy Tracks.lua")
local effects = dofile(HERE .. "Reaper Effects.lua")

local track = reaper.GetSelectedTrack(0, 0)
local actions, menu = {}, {}
local function entry(label, action)
  -- These mean something else at the start of a menu line.
  menu[#menu + 1] = label
  actions[#actions + 1] = action
end

if track then
  local _, name = reaper.GetTrackName(track)
  local state = tracks.get_state(track)
  local now = state and state:match('"l1_sound":"([^"]*)"') or ""
  entry("#" .. name .. (now ~= "" and ": " .. now or ""), function() end)
  local sounds, bank = tracks.sounds(), nil
  for i, sound in ipairs(sounds) do
    if sound.bank ~= bank and sound.bank ~= "" then menu[#menu + 1] = ">" .. sound.bank bank = sound.bank end
    local ends = sound.bank ~= "" and (not sounds[i + 1] or sounds[i + 1].bank ~= sound.bank)
    entry((ends and "<" or "") .. (sound.name == now and "!" or "") .. sound.name, function()
      reaper.Undo_BeginBlock()
      local ok, problem = tracks.apply(track, sound)
      reaper.Undo_EndBlock("Sound: " .. sound.name, 2)
      if not ok then reaper.MB(problem, "Sound", 0) end
    end)
  end
  if #sounds == 0 then entry("#The sounds aren't installed", function() end) end
  menu[#menu + 1] = ">Reaper effects"
  local extra = effects.entries(track)
  for i, effect in ipairs(extra) do
    entry((extra[i + 1] and "" or "<") .. (effect.on and "!" or "") .. effect.name, function()
      reaper.Undo_BeginBlock()
      local ok, problem = effect.choose()
      reaper.Undo_EndBlock("Effect: " .. effect.name, 2)
      if not ok then reaper.MB(problem, "Sound", 0) end
    end)
  end
  menu[#menu + 1] = ""
  local role = tracks.role_of(track)
  if state then
    entry("Start new " .. role:lower() .. " tracks like this one", function()
      if not tracks.remember(track, role) then reaper.MB("The template couldn't be saved.", "Sound", 0) end
    end)
  end
end
for _, role in ipairs(tracks.ROLES) do
  entry("Add a " .. role:lower() .. " track", function()
    reaper.Undo_BeginBlock()
    local new, problem = tracks.add_track(role)
    tracks.select(new)
    reaper.TrackList_AdjustWindows(false)
    reaper.Undo_EndBlock("Add a " .. role:lower() .. " track", -1)
    if problem then reaper.MB(problem, "Sound", 0) end
  end)
end

if sound_test then return { menu = menu, actions = actions } end

-- A menu needs a window to belong to; this one has no size.
local x, y = reaper.GetMousePosition()
gfx.init("Sound", 0, 0, 0, x, y)
gfx.x, gfx.y = gfx.screentoclient(x, y)
local pick = gfx.showmenu(table.concat(menu, "|"))
gfx.quit()
if pick > 0 then actions[pick]() end
