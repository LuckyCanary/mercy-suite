-- Jam: a project with drums, bass and guitar, ready to play and record.
--
-- Uses the open project if it is empty, else a new project tab. The guitar is armed; selecting
-- another track arms that one instead. The beats open in Drum Beats, and a click on one plays it.

local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local tracks = dofile(HERE .. "Mercy Tracks.lua")

if reaper.GetPlayState() & 4 == 4 then
  reaper.MB("Stop recording first.", "Jam", 0)
  return
end
if reaper.CountTracks(0) > 0 or reaper.CountMediaItems(0) > 0 then reaper.Main_OnCommand(40859, 0) end

reaper.Undo_BeginBlock()
reaper.PreventUIRefresh(1)
-- A project template of the user's own may have put tracks there.
local problem
if reaper.CountTracks(0) == 0 then
  local file = io.open(reaper.GetResourcePath() .. [[\TrackTemplates\MT Drums.RTrackTemplate]], "rb")
  if file then
    local template = file:read("a"):gsub("\r", ""):gsub("(TRACKID ){[^}]*}", function(key) return key .. reaper.genGuid() end)
      :gsub("(FXID ){[^}]*}", function(key) return key .. reaper.genGuid() end)
    file:close()
    reaper.InsertTrackAtIndex(0, false)
    local drums = reaper.GetTrack(0, 0)
    reaper.SetTrackStateChunk(drums, template, false)
    reaper.GetSetMediaTrackInfo_String(drums, "P_NAME", "Drum Beats", true)
    reaper.TrackFX_Show(drums, 0, 3)
  else
    problem = "The drum kit's track template is missing."
  end
  local _, bass_problem = tracks.add_track("Bass")
  local guitar, guitar_problem = tracks.add_track("Guitar")
  problem = problem or bass_problem or guitar_problem
  tracks.select(guitar)
end
reaper.PreventUIRefresh(-1)
reaper.TrackList_AdjustWindows(false)
reaper.UpdateArrange()
reaper.Undo_EndBlock("Jam: drums, bass and guitar", -1)
if problem then reaper.MB(problem, "Jam", 0) end

local beats = reaper.AddRemoveReaScript(true, 0, HERE .. "Drum Beats.lua", true)
if beats ~= 0 and not jam_test then reaper.Main_OnCommand(beats, 0) end
