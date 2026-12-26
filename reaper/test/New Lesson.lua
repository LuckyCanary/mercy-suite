local function start(t)
  local material = dofile(t.scripts .. "test/Lesson Material.lua")(t)
  new_lesson_test = {}
  t.run("New Lesson")
  local app, part, lessons = new_lesson_test.api, nil, nil
  app.open(material.guitar_pro(), function(_, first, found) part, lessons = first, found end)
  t.wait_for(function() return lessons or new_lesson_test.said end, 30, "the tab")
  t.ok(lessons, new_lesson_test.said)
  return app, part, lessons, material
end

local function item_on(t, track, name)
  t.equal(t.name(track), name, "the track")
  t.equal(reaper.CountTrackMediaItems(track), 1, "items on " .. name)
  local item = reaper.GetTrackMediaItem(track, 0)
  return reaper.GetMediaItemInfo_Value(item, "D_POSITION"), reaper.GetMediaItemInfo_Value(item, "D_LENGTH"), item
end

return {
  { "finds the lessons in a tab", function(t)
    local _, part, lessons = start(t)
    t.equal(#part.bars, 8, "bars")
    t.equal(#lessons, 2, "lessons")
    local words = {}
    for i, one in ipairs(lessons) do words[i] = string.format("%s, %s, %d-%d", one.name, one.about, one.first, one.last) end
    -- With the bar that the last note is tied into, and without the empty one.
    t.equal(words[1], "C major, Arpeggios, 1-4")
    t.equal(words[2], "G major, Arpeggios, 6-8")
  end },

  { "makes a project that is ready to record", function(t)
    t.make_sounds{ { "Clean", "American Clean", 0.3 } }
    local app, part, lessons, material = start(t)
    local folder = t.folder:gsub("/", "\\") .. "lessons\\"
    local path, was_there, problem = app.make(part, lessons[1], app.FORMATS[1], 60, folder)
    t.equal(path, folder .. "C major\\C major.rpp")
    t.equal(was_there, false, "was there") t.equal(problem, nil, "problem")
    t.equal(select(2, reaper.EnumProjects(-1)):gsub("/", "\\"), path, "the open project")
    t.equal(reaper.IsProjectDirty(0), 0, "unsaved changes")
    t.near(reaper.Master_GetTempo(), 60, 0.001, "tempo")
    t.equal(reaper.CountTracks(0), 5, "tracks")
    -- Two bars of 4 s to get ready, and four bars of lesson.
    local at, length = item_on(t, reaper.GetTrack(0, 0), "Title")
    t.near(at, 7.9, 0.001, "the title's start") t.near(length, 17.6, 0.001, "the title's length")
    at, length = item_on(t, reaper.GetTrack(0, 1), "Tab on video")
    t.near(at, 8, 0.001, "the tab's start") t.near(length, 16, 0.001, "the tab's length")
    local guitar = reaper.GetTrack(0, 2)
    t.equal(t.name(guitar), "Guitar")
    t.equal(t.value(guitar, "I_RECARM"), 1, "the guitar is armed")
    t.equal(reaper.GetSelectedTrack(0, 0), guitar, "the selected track")
    local _, _, guide = item_on(t, reaper.GetTrack(0, 3), "Guide (not in the video)")
    t.equal(t.value(reaper.GetTrack(0, 3), "B_MUTE"), 0, "the guide is muted")
    t.equal(t.value(reaper.GetTrack(0, 3), "B_MAINSEND"), 0, "the guide would be in the video")
    t.equal(reaper.GetTrackNumSends(reaper.GetTrack(0, 3), 1), 1, "ways to the speakers")
    at, length = item_on(t, reaper.GetTrack(0, 4), "Count in")
    t.near(at, 0, 0.001, "the start of the count-in") t.near(length, 7.9, 0.001, "its length")
    local notes, should = t.notes(guide), material.notes(4, 0.5, 8)
    t.equal(#notes, #should, "notes")
    for i, note in ipairs(should) do
      t.near(notes[i].from, note[1], 0.01, "start " .. i)
      t.equal(notes[i].pitch, note[3], "pitch " .. i)
    end
    t.near(notes[#notes].to, should[#should][2], 0.05, "the end of the tied note")
    local from, to = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
    t.near(from, 7.9, 0.001, "the video's start") t.near(to, 25.5, 0.001, "the video's end")
    t.equal(select(2, reaper.GetProjExtState(0, "MercyLesson", "size")), "1080x1920")

    -- The first lines of the title, nothing in the middle, and the tab, which has the chords on top.
    local picture = material.look(8.5, 270, 480)
    t.equal(picture.width, 1080, "the picture's width") t.equal(picture.height, 1920, "the picture's height")
    t.ok(picture.bright(0.2, 0.05, 0.8, 0.18, 0.6) > 0.02, "there is no title")
    t.equal(picture.bright(0, 0.25, 1, 0.5, 0.1), 0, "something is in the middle")
    t.ok(picture.bright(0, 0.6, 1, 0.85, 0.6) > 0.005, "there is no tab")

    -- The tab is there to look at from the start, the numbers in the second bar.
    local early, count = material.look(2, 270, 480), material.look(5.5, 270, 480)
    t.ok(early.bright(0, 0.6, 1, 0.85, 0.6) > 0.005, "there is no tab to get ready")
    t.equal(early.bright(0, 0.25, 1, 0.5, 0.1), 0, "it counts too early")
    t.ok(count.bright(0.2, 0.25, 0.8, 0.55, 0.6) > 0.01, "it doesn't count")

    reaper.DeleteTrack(reaper.GetTrack(0, 0))
    reaper.Main_SaveProject(0, false)
    path, was_there = app.make(part, lessons[1], app.FORMATS[1], 90, folder)
    t.equal(was_there, true, "the lesson is there already")
    t.equal(reaper.CountTracks(0), 4, "tracks as they were saved")
    t.near(reaper.Master_GetTempo(), 60, 0.001, "tempo as it was saved")
  end },

  { "follows changes of the time signature, in a wide video", function(t)
    local app, part, lessons = start(t)
    local folder = t.folder:gsub("/", "\\") .. "wide lessons\\"
    local path, _, problem = app.make(part, lessons[2], app.FORMATS[2], 120, folder)
    t.ok(path, "no project")
    t.ok(not problem or problem:find("sounds"), problem)
    t.equal(select(2, reaper.GetProjExtState(0, "MercyLesson", "size")), "1920x1080")
    local _, _, _, count = reaper.TimeMap_GetMeasureInfo(0, 3)
    t.equal(count, 3, "beats in the second bar")
    t.near(reaper.TimeMap_GetMeasureInfo(0, 4), 7.5, 0.001, "the third bar")
    local _, length = item_on(t, reaper.GetTrack(0, 1), "Tab on video")
    t.near(length, 5.5, 0.001, "the tab's length")
  end },

  { "goes on to the next lesson and closes the last", function(t)
    local app, part, lessons, material = start(t)
    local folder = t.folder:gsub("/", "\\") .. "series\\"
    reaper.SetExtState("MercyLesson", "file", material.guitar_pro(), false)
    reaper.SetExtState("MercyLesson", "folder", folder, false)
    reaper.SetExtState("MercyLesson", "tempo", "90", false)
    app.make(part, lessons[1], app.FORMATS[1], 60, folder)
    local function projects() local count = 0 while reaper.EnumProjects(count) do count = count + 1 end return count end
    local count = projects()
    local function front() return reaper.GetProjectName(0) end
    app.follow("C major")
    t.wait_for(function() return front() == "G major.rpp" or new_lesson_test.said end, 30, "the next lesson")
    t.equal(new_lesson_test.said, nil)
    t.near(reaper.Master_GetTempo(), 90, 0.001, "tempo")
    t.wait(0.3)
    t.equal(projects(), count, "open projects")
    t.equal(front(), "G major.rpp", "the project in front")
    app.follow("G major")
    t.wait_for(function() return new_lesson_test.said end, 30, "a message")
    t.has(new_lesson_test.said, "the last lesson")
    for _, key in ipairs{ "file", "folder", "tempo" } do reaper.DeleteExtState("MercyLesson", key, false) end
  end },

  { "says what is wrong with a file", function(t)
    new_lesson_test = {}
    t.run("New Lesson")
    local path = t.folder .. "Broken.gp"
    local file = io.open(path, "wb")
    file:write("not a tab")
    file:close()
    local done = false
    new_lesson_test.api.open(path, function() done = true end)
    t.wait_for(function() return new_lesson_test.said end, 30, "a message")
    t.ok(not done, "it went on")
    new_lesson_test.said = nil
    new_lesson_test.api.open(t.folder .. "Nowhere.gp", function() done = true end)
    t.has(new_lesson_test.said, "isn't there")
  end },
}
