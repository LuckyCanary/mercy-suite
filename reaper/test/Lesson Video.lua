-- The test is Mercy Studio here: it writes wish.txt and reads the script's answers.
local folder, number

local function start(t, name)
  folder, number = t.folder:gsub("/", "\\") .. name, 0
  lesson_video_test = { folder = folder }
  t.run("Lesson Video")
end

local function answer()
  local file = io.open(folder .. "\\reaper.txt", "r")
  if not file then return {} end
  local seen, state, from, project, trouble, takes, saved, words, stills, about = file:read("l", "l", "l", "l", "l", "l", "l", "l", "l", "l")
  local wrong = file:read("a")
  file:close()
  return { seen = tonumber(seen), state = state, from = tonumber(from), project = project, trouble = trouble, takes = takes, saved = saved, words = words, stills = stills, about = about, wrong = wrong }
end

local function wish(t, word, seconds, path)
  number = number + 1
  local file = io.open(folder .. "\\wish.txt", "w")
  file:write(number, "\n", word, "\n", seconds or 0, "\n", path or "", "\n")
  file:close()
  if word == "close" then return end
  t.wait_for(function() return answer().seen == number end, 3, "an answer to " .. word)
end

return {
  { "records when it is asked to, and adds the video in time", function(t)
    local material = dofile(t.scripts .. "test/Lesson Material.lua")(t)
    local video = material.video()
    start(t, "studio")
    t.wait_for(function() return answer().state == "stopped" end, 3, "the first answer")
    wish(t, "record")
    t.has(answer().trouble, "no track is armed")
    t.equal(reaper.GetPlayState(), 0, "the play state")

    -- What the guitar's track plays is recorded, as there is no input.
    local guitar, player = t.track("Guitar"), t.track("Player")
    t.item(player, t.guitar("lesson", 6, material.notes(1, 1, 3.5)))
    reaper.SetMediaTrackInfo_Value(player, "B_MAINSEND", 0)
    reaper.CreateTrackSend(player, guitar)
    reaper.SetMediaTrackInfo_Value(guitar, "I_RECMODE", 1)
    reaper.SetMediaTrackInfo_Value(guitar, "I_RECARM", 1)
    reaper.SetEditCurPos(3, false, false)
    wish(t, "record")
    t.equal(answer().trouble, "")
    t.near(answer().from, 3, 0.001, "where it records from")
    t.wait_for(function() return answer().state == "recording" end, 3, "the recording")
    t.wait(1.5)
    wish(t, "stop")
    t.wait_for(function() return answer().state == "stopped" end, 3, "the end of the recording")
    t.equal(reaper.CountTrackMediaItems(guitar), 1, "recordings")
    local item = reaper.GetTrackMediaItem(guitar, 0)
    t.near(reaper.GetMediaItemInfo_Value(item, "D_POSITION"), 3, 0.05, "the recording's start")
    t.ok(reaper.GetMediaItemInfo_Value(item, "D_LENGTH") > 1, "the recording is too short")

    reaper.SetProjExtState(0, "MercyLesson", "focus", "1")
    wish(t, "video", 1.25, video)
    t.equal(answer().trouble, "")
    t.equal(reaper.CountTracks(0), 3, "tracks")
    local track = reaper.GetTrack(0, 2)
    t.equal(t.name(track), "Video")
    t.equal(t.value(track, "D_VOL"), 0, "the video's sound")
    item = reaper.GetTrackMediaItem(track, 0)
    t.near(reaper.GetMediaItemInfo_Value(item, "D_POSITION"), 1.75, 0.001, "the video's start")
    t.near(reaper.GetMediaItemInfo_Value(item, "D_LENGTH"), material.LENGTH, 0.1, "the video's length")
    t.ok(t.run("Guitar Focus Drawing").find(reaper.GetActiveTake(item)), "the video has no zoom")
    t.equal(reaper.Undo_CanUndo2(0), "Lesson Video: add the video", "the undo step")
    reaper.Undo_DoUndo2(0)
    t.equal(reaper.CountTracks(0), 2, "tracks after undo")

    -- What would be before the project's start is cut off.
    wish(t, "video", 5, video)
    item = reaper.GetTrackMediaItem(reaper.GetTrack(0, 2), 0)
    t.near(reaper.GetMediaItemInfo_Value(item, "D_POSITION"), 0, 0.001, "the start of a video that is cut")
    t.near(reaper.GetMediaItemTakeInfo_Value(reaper.GetActiveTake(item), "D_STARTOFFS"), 2, 0.001, "what is cut off")
    t.near(reaper.GetMediaItemInfo_Value(item, "D_LENGTH"), material.LENGTH - 2, 0.1, "the length of a video that is cut")
    local broken = io.open(t.folder .. "broken.mp4", "wb")
    broken:write("not a video")
    broken:close()
    for _, name in ipairs{ "nowhere.mp4", "broken.mp4" } do
      wish(t, "video", 0, t.folder .. name)
      t.has(answer().trouble, "can't be opened")
    end
    t.equal(reaper.CountTrackMediaItems(reaper.GetTrack(0, 2)), 1, "videos")

    wish(t, "close")
    t.wait_for(function() return not reaper.file_exists(folder .. "\\reaper.txt") end, 3, "it to end")
    t.wait(0.8)
    t.ok(not reaper.file_exists(folder .. "\\reaper.txt"), "it still answers")
  end },

  { "records take after take of a lesson, and shows the one that is picked", function(t)
    local video = dofile(t.scripts .. "test/Lesson Material.lua")(t).video()
    local guitar, guide = t.track("Guitar"), t.track("Guide (not in the video)")
    reaper.SetMediaTrackInfo_Value(guitar, "I_RECMODE", 1)
    reaper.SetMediaTrackInfo_Value(guitar, "I_RECARM", 1)
    reaper.SetProjExtState(0, "MercyLesson", "till", "1.5")
    local function track_of(name)
      for i = 0, reaper.CountTracks(0) - 1 do if t.name(reaper.GetTrack(0, i)) == name then return reaper.GetTrack(0, i) end end
    end
    -- Which videos are seen, such as "010" for the second of three, and where each begins.
    local function videos()
      local seen, starts, track = "", {}, track_of("Video")
      for i = 0, reaper.CountTrackMediaItems(track) - 1 do
        local item = reaper.GetTrackMediaItem(track, i)
        local number = tonumber(select(2, reaper.GetSetMediaItemInfo_String(item, "P_EXT:mercy_take", "", false)))
        starts[number] = reaper.GetMediaItemTakeInfo_Value(reaper.GetActiveTake(item), "D_STARTOFFS")
        starts[-number] = reaper.GetMediaItemInfo_Value(item, "B_MUTE")
      end
      for i = 1, #starts do seen = seen .. (starts[-i] == 0 and "1" or "0") end
      return seen, starts
    end
    start(t, "studio lesson")
    t.wait_for(function() return answer().state == "stopped" end, 3, "the first answer")
    -- Beyond the end, where the last take was left.
    reaper.SetEditCurPos(3, false, false)

    reaper.Main_SaveProjectEx(0, t.folder .. "lesson.rpp", 8) -- as this file from now on

    wish(t, "takes")
    t.near(answer().from, 0, 0.001, "where the lesson starts")
    t.wait_for(function() return answer().takes == "3 3" end, 15, "the third take")
    t.equal(answer().state, "recording", "between and in the takes")
    -- The third has hardly begun, so it doesn't count.
    wish(t, "stop")
    t.wait_for(function() return answer().state == "stopped" end, 3, "the end")
    t.equal(answer().takes, "2 2", "takes")
    t.equal(reaper.CountTrackMediaItems(guitar), 1, "recordings on the guitar's track")
    t.near(reaper.GetMediaItemInfo_Value(reaper.GetTrackMediaItem(guitar, 0), "D_LENGTH"), 1.5, 0.5, "a take's length")
    t.equal(reaper.CountTrackMediaItems(track_of("Other takes")), 1, "recordings that wait")
    t.equal(t.value(track_of("Other takes"), "B_MUTE"), 1, "they are muted")
    wish(t, "video", 0.25, video)
    t.equal(answer().trouble, "")
    t.equal(reaper.IsProjectDirty(0), 0, "unsaved changes")
    local seen, starts = videos()
    t.equal(seen, "01", "the videos that are seen")
    t.near(starts[1], 0.25, 0.001, "the first take in the video")
    t.near(starts[2], 0.25 + 1.6, 0.5, "the second take in the video")

    -- To pick the first one: its guitar and its video, without the guide.
    local second = reaper.GetTrackMediaItem(guitar, 0)
    wish(t, "take", 1)
    t.wait_for(function() return reaper.GetPlayState() == 1 end, 2, "it to play")
    t.equal((videos()), "10", "the videos that are seen")
    t.ok(reaper.GetTrackMediaItem(guitar, 0) ~= second, "the guitar is still that of the second")
    t.equal(t.value(guide, "B_MUTE"), 1, "the guide is muted")
    wish(t, "take", 1)
    t.wait_for(function() return reaper.GetPlayState() == 0 end, 2, "it to stop")

    -- One more, and the guide is back for it.
    wish(t, "record")
    t.equal(t.value(guide, "B_MUTE"), 0, "the guide is muted while recording")
    t.wait_for(function() return answer().state == "stopped" end, 6, "the end by itself")
    t.equal(answer().takes, "3 3", "takes")
    wish(t, "video", 0, video)
    t.equal((videos()), "001", "the videos that are seen")
    t.equal(reaper.CountTrackMediaItems(track_of("Other takes")), 2, "recordings that wait")
    wish(t, "close")
  end },

  { "saves the take that is shown up to its last note", function(t)
    local material = dofile(t.scripts .. "test/Lesson Material.lua")(t)
    local video = material.video() -- first, as that empties the project
    local guitar = t.track("Guitar")
    -- The hand goes to the mouse at 4.5 s, when the lesson is over.
    local item = t.item(guitar, t.guitar("ending", 6, { { 1, 1.9, 50 }, { 2, 3, 52 }, { 4.5, 4.7, 45 } }))
    t.item(t.track("Video"), video)
    for key, value in pairs{ take = "1", home = reaper.GetTrackGUID(guitar) } do
      reaper.GetSetMediaItemInfo_String(item, "P_EXT:mercy_" .. key, value, true)
    end
    for key, value in pairs{ take = "1", till = "5.5", size = "320x180", about = "Arpeggios", number = "3" } do reaper.SetProjExtState(0, "MercyLesson", key, value) end
    reaper.AddProjectMarker(0, false, 1, 0, "C major", -1)
    reaper.GetSet_LoopTimeRange(true, false, 0.2, 0.7, false)
    start(t, "studio saves")
    t.wait_for(function() return answer().state == "stopped" end, 3, "the first answer")
    wish(t, "save")
    t.wait_for(function() local now = answer() return now.saved and now.saved ~= "" or now.trouble ~= "" and now.trouble end, 40, "the video")
    t.equal(answer().trouble, "")
    local path = answer().saved
    t.has(path, " lesson.mp4")
    local source = reaper.PCM_Source_CreateFromFile(path)
    local length = reaper.GetMediaSourceLength(source)
    t.ok(length > 2 and length < 3, "the video's length: " .. length)
    t.near(reaper.GetMediaItemInfo_Value(item, "D_LENGTH"), 6, 0.05, "the guitar's length afterwards")
    local from, to = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
    t.near(from, 0.2, 0.001, "the selection's start") t.near(to, 0.7, 0.001, "the selection's end")
    t.equal(answer().words, "C major\tArpeggios\t3\t120", "the lesson's words")
    t.note("checked", answer().about, answer().wrong)
    t.has(answer().about, "0:02, 320x180, -1")
    t.equal((answer().wrong:gsub("%s", "")), "", "what is wrong")
    -- Four stills beside each other.
    local file = t.ok(io.open(answer().stills, "rb"), "there are no stills")
    local picture = file:read("a")
    file:close()
    local wide, high = string.unpack("<i4i4", picture, 19)
    t.equal(wide .. "x" .. high, "960x136", "the stills' size")
    t.ok(not reaper.file_exists(folder .. "\\Checking the video.rpp"), "the project for checking is still there")
    t.equal(reaper.EnumProjects(1), nil, "another project is open")

    -- A second more, and a guitar that is cut off.
    reaper.SetMediaItemTake_Source(reaper.GetActiveTake(item), reaper.PCM_Source_CreateFromFile(
      t.sound("too loud", 6, function(time) return math.max(-1, math.min(1, 3 * math.sin(time * 900) * math.exp(-time * 2))) end)))
    wish(t, "save", 1)
    t.wait_for(function() local now = answer() return now.saved and now.saved ~= "" or now.trouble ~= "" and now.trouble end, 40, "the second video")
    t.has(answer().wrong, "recorded too loud")
    source = reaper.PCM_Source_CreateFromFile(answer().saved)
    t.ok(reaper.GetMediaSourceLength(source) > length + 0.5, "it isn't longer")
    wish(t, "close")
  end },

  { "finds black bars and silence in a video", function(t)
    local material = dofile(t.scripts .. "test/Lesson Material.lua")(t)
    material.add_picture(t.track("Bars"), [[
      gfx_set(0, 0, 0, 1); gfx_fillrect(0, 0, project_w, project_h);
      project_time < 3 ? (gfx_set(0.5, 0.5, 0.5, 1); gfx_fillrect(0, 0, project_w, project_h * 0.8));
    ]], 0, 4)
    local path = material.render_video("bars", 0, 4, 320, 180)
    local stills, about, wrong = t.run("Check Video").check(path, nil, 320, 180, t.folder)
    t.ok(stills ~= "", "there are no stills")
    t.has(about, "silent")
    t.has(table.concat(wrong, " "), "The video is silent. The picture is black at 4 s. There is a black bar at the bottom, 20%")
    t.equal(#wrong, 3, "things that are wrong")
  end },

  { "ignores what was asked before it ran, and makes way for a new one", function(t)
    start(t, "studio again")
    t.wait_for(function() return answer().seen == 0 end, 3, "the first answer")
    reaper.SetMediaTrackInfo_Value(t.track("Guitar"), "I_RECARM", 1)
    wish(t, "stop")
    t.run("Lesson Video")
    t.wait(0.8)
    t.equal(answer().seen, number)
    t.equal(reaper.GetPlayState(), 0, "the play state")
    wish(t, "close")
    t.wait_for(function() return not reaper.file_exists(folder .. "\\reaper.txt") end, 3, "it to end")
  end },

  { "says that Mercy Studio is missing", function(t)
    lesson_video_test = nil
    t.run("Lesson Video")
    t.has(t.message(), "Mercy Studio isn't installed")
  end },
}
