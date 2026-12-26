local function start(t)
  local material = dofile(t.scripts .. "test/Lesson Material.lua")(t)
  local video = material.video()
  tab_on_video_test = { folder = t.folder .. "saved/" }
  reaper.RecursiveCreateDirectory(tab_on_video_test.folder, 0)
  t.run("Tab on Video")
  local app, song, choice, part = tab_on_video_test.api, nil, nil, nil
  app.open(material.guitar_pro(), function(...) song, choice, part = ... end)
  t.wait_for(function() return part or tab_on_video_test.said end, 30, "the tab")
  t.ok(part, tab_on_video_test.said)
  return app, song, choice, part, material, video
end

local function cards(app)
  local list, track = {}, app.card_track()
  for i = 0, track and reaper.CountTrackMediaItems(track) - 1 or -1 do
    local item = reaper.GetTrackMediaItem(track, i)
    list[#list + 1] = {
      item = item, take = reaper.GetActiveTake(item), from = reaper.GetMediaItemInfo_Value(item, "D_POSITION"),
      length = reaper.GetMediaItemInfo_Value(item, "D_LENGTH"), name = reaper.GetTakeName(reaper.GetActiveTake(item)),
    }
  end
  return list
end

local SETTINGS = { RENDER_SETTINGS = 1, RENDER_BOUNDSFLAG = 0, RENDER_STARTPOS = 3, RENDER_ENDPOS = 4, RENDER_SRATE = 22050, RENDER_CHANNELS = 1, RENDER_TAILFLAG = 1, RENDER_ADDTOPROJ = 1, RENDER_NORMALIZE = 4 }
local TEXTS = { RENDER_FILE = "C:\\somewhere", RENDER_PATTERN = "mine", RENDER_FORMAT = "ZXZhdxgAAQ==", RENDER_FORMAT2 = "" }

return {
  { "finds what is played in a video", function(t)
    local app, song, choice, part, material, video = start(t)
    app.find_all(song, choice, part)
    t.has(tab_on_video_test.said, "Drag your video")
    tab_on_video_test.said = nil
    -- Not at the start of the project, and slower than the tab.
    t.item(t.track("Video"), video, 5)
    t.keep_state()
    app.find_all(song, choice, part)
    t.wait_for(function() return tab_on_video_test.said end, 90, "the places")
    t.has(tab_on_video_test.said, "Tab was added in 1 place:")
    local place = tab_on_video_test.found[1]
    t.equal(place.first, 1, "first bar")
    t.ok(place.last >= 3 and place.last <= 4, "the last bar is " .. place.last)
    local index = 0
    for i, note in ipairs(material.notes(3, material.SPEED, 5 + material.START)) do
      t.near(place.times[i], note[1], 0.06, "note " .. i)
      index = i
    end
    t.equal(index, 24, "notes")
    local list = cards(app)
    t.equal(#list, 1, "cards")
    t.near(list[1].from, 5 + material.START - 0.6, 0.1, "the card's start")
    t.has(list[1].name, "bars 1-")
    t.undo("Tab on Video: find what I play")
    t.equal(app.card_track(), nil, "the track after undo")
  end },

  { "puts bars into the time selection and changes the look", function(t)
    local app, song, choice, part = start(t)
    reaper.GetSet_LoopTimeRange(true, false, 0, 0, false)
    app.put_bars(song, choice, part)
    t.has(tab_on_video_test.said, "Select the time")
    reaper.GetSet_LoopTimeRange(true, false, 2, 8, false)
    for _, bars in ipairs{ "0-2", "3-2", "5-9", "none" } do
      tab_on_video_test.bars, tab_on_video_test.said = bars, nil
      app.put_bars(song, choice, part)
      t.has(tab_on_video_test.said, "has bars 1 to 8")
    end
    t.equal(app.card_track(), nil, "the track")
    tab_on_video_test.bars = "2-3"
    app.put_bars(song, choice, part)
    reaper.GetSet_LoopTimeRange(true, false, 9, 12, false)
    tab_on_video_test.bars = "6"
    app.put_bars(song, choice, part)
    local list = cards(app)
    t.equal(#list, 2, "cards")
    t.near(list[1].from, 2, 0.001, "start") t.near(list[1].length, 6, 0.001, "length")
    t.has(list[1].name, "bars 2-3") t.has(list[2].name, "bars 6-6")
    app.change_look("size", 0.42)
    app.change_look("style", 1)
    for i, card in ipairs(list) do
      t.near((reaper.TakeFX_GetParam(card.take, 0, 1)), 0.42, 0.001, "size of card " .. i)
      t.near((reaper.TakeFX_GetParam(card.take, 0, 0)), 1, 0.001, "style of card " .. i)
    end
    -- The next card has it too.
    app.put_bars(song, choice, part)
    t.near((reaper.TakeFX_GetParam(cards(app)[3].take, 0, 1)), 0.42, 0.001, "size of a new card")
    app.change_look("size", 0.3)
    app.change_look("style", 0)
  end },

  { "saves the video with the tab in it", function(t)
    local app, song, choice, part, material, video = start(t)
    reaper.Main_OnCommand(40100, 0) -- as when another program was in front
    app.save()
    t.has(tab_on_video_test.said, "There is no video")
    local width, height = app.size_of(video)
    t.equal(width .. "x" .. height, material.WIDTH .. "x" .. material.HEIGHT, "the size it reads from a file")
    t.item(t.track("Video"), video)
    reaper.GetSet_LoopTimeRange(true, false, 1, 4, false)
    tab_on_video_test.bars = "1"
    app.put_bars(song, choice, part)
    reaper.GetSet_LoopTimeRange(true, false, 0.5, 5.5, false)
    for key, value in pairs(SETTINGS) do reaper.GetSetProjectInfo(0, key, value, true) end
    for key, value in pairs(TEXTS) do reaper.GetSetProjectInfo_String(0, key, value, true) end
    app.save()
    for key, value in pairs(SETTINGS) do t.equal(reaper.GetSetProjectInfo(0, key, 0, false), value, key) end
    for key, value in pairs(TEXTS) do t.equal(select(2, reaper.GetSetProjectInfo_String(0, key, "", false)), value, key) end
    local path = t.ok(tab_on_video_test.said:match("^Saved:\n(.*)$"), tab_on_video_test.said)
    t.has(path, "playing with tab.mp4")
    width, height = app.size_of(path)
    t.equal(width .. "x" .. height, material.WIDTH .. "x" .. material.HEIGHT, "the video's size")
    -- The saved video alone, while the tab is on and after it.
    while reaper.CountTracks(0) > 0 do reaper.DeleteTrack(reaper.GetTrack(0, 0)) end
    local item = t.item(t.track("Saved"), path)
    t.near(reaper.GetMediaItemInfo_Value(item, "D_LENGTH"), 5, 0.1, "seconds")
    local source = reaper.GetMediaItemTake_Source(reaper.GetActiveTake(item))
    t.equal(reaper.GetMediaSourceType(source), "VIDEO")
    t.ok(reaper.GetMediaSourceNumChannels(source) > 0, "it has no sound")
    local with, without = material.look(1.5, material.WIDTH, material.HEIGHT), material.look(4.5, material.WIDTH, material.HEIGHT)
    t.near(without.bright(0, 0.75, 1, 1, 0.5), 0.5, 0.1, "stripes where no tab is")
    t.near(with.bright(0, 0, 1, 0.6, 0.5), 0.5, 0.1, "stripes above the tab")
    local share = with.bright(0, 0.75, 1, 1, 0.5)
    t.ok(share > 0.005 and share < 0.3, "bright points in the tab: " .. share)
    app.save()
  end },
}
