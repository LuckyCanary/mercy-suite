-- Lesson: the steps to a guitar video, from one button.

local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local STEPS = {
  { "1. New lesson from a tab...", "New Lesson.lua" },
  { "2. Record the video", "Lesson Video.lua" },
  { "3. Zoom in on the guitar (select the video first)", "Guitar Focus.lua" },
  { "4. Tab over the video, save as MP4...", "Tab on Video.lua" },
}

local names = {}
for i, step in ipairs(STEPS) do names[i] = step[1] end
gfx.init("Lesson", 0, 0, 0, reaper.GetMousePosition())
gfx.x, gfx.y = 0, 0
local step = STEPS[gfx.showmenu(table.concat(names, "|"))]
gfx.quit()
if step then dofile(HERE .. step[2]) end
