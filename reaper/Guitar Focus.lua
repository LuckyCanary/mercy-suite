-- Guitar Focus: zooms a video in on the guitar and blurs what is around it.
--
-- Select the video item and run it. It puts a video processor on the item, whose knobs say where the
-- guitar is: the middle of the area, how it leans, how long and how thick it is. All can be
-- automated, for a guitar that moves. Running it again shows them again. The next video starts with
-- the knobs of the last one.

local focus = dofile(debug.getinfo(1, "S").source:match("^@(.*[\\/])") .. "Guitar Focus Drawing.lua")

focus.remember()
reaper.Undo_BeginBlock()
local take, fx
for i = 0, reaper.CountSelectedMediaItems(0) - 1 do
  local one, own = focus.add_to(reaper.GetSelectedMediaItem(0, i))
  if one then take, fx = one, own end
end
reaper.Undo_EndBlock("Guitar Focus", -1)
if take then
  reaper.TakeFX_Show(take, fx, 3)
  reaper.Main_OnCommand(50125, 0) -- the video window
else reaper.MB("Select the video first: click its item in the project.", "Guitar Focus", 0) end
