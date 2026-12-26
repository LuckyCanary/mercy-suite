-- Tab on Video: puts the tab of a Guitar Pro file over a guitar video, in time with the playing.
--
-- "Find what I play" listens to the video and puts each part of the tab where it is played, at the
-- speed it is played. "Put bars here" fits bars into the time selection by hand. Each piece of tab is
-- an item above the video: move it, cut it or delete it like any other. "Save as MP4" writes the
-- finished video with the encoder that Windows has.

local EXT, TRACK = "MercyTabOnVideo", "Tab on video"
local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local tabs = dofile(HERE .. "Play Along Library.lua")
local list = dofile(HERE .. "Play Along Songs.lua")
local listen = dofile(HERE .. "Mercy Listen.lua")
local places = dofile(HERE .. "Tab on Video Places.lua")
local focus = dofile(HERE .. "Guitar Focus Drawing.lua")
local drawing = dofile(HERE .. "Tab on Video Drawing.lua")
local test = tab_on_video_test

local function say(text) if test then test.said = text else reaper.MB(text, "Tab on Video", 0) end end
local function kept(name, default) local value = reaper.GetExtState(EXT, name) return value ~= "" and value or default end
local function keep(name, value) reaper.SetExtState(EXT, name, tostring(value), true) end

-- The look -----------------------------------------------------------------------------------

-- What a card is drawn with, in the order of the video processor's knobs.
local KNOBS = { "style", "size", "place", "shade", "per_page" }
local LOOK = { style = 0, size = 0.3, place = 1, shade = 0.75, per_page = 2, hue = 0.12 }

local function look()
  local now = {}
  for name, default in pairs(LOOK) do now[name] = tonumber(kept(name, default)) or default end
  return now
end

local function card_track()
  for i = 0, reaper.CountTracks(0) - 1 do
    local track = reaper.GetTrack(0, i)
    if select(2, reaper.GetTrackName(track)) == TRACK then return track end
  end
end

local function change_look(name, value)
  keep(name, value)
  local track = card_track()
  if not track then return end
  reaper.Undo_BeginBlock()
  for i = 0, reaper.CountTrackMediaItems(track) - 1 do
    local take = reaper.GetActiveTake(reaper.GetTrackMediaItem(track, i))
    for knob, own in ipairs(KNOBS) do
      if own == name and take and reaper.TakeFX_GetCount(take) > 0 then reaper.TakeFX_SetParam(take, 0, knob - 1, value) end
    end
  end
  reaper.Undo_EndBlock("Tab on Video: look", -1)
end

-- Cards ----------------------------------------------------------------------------------------

local function add_card(card, from)
  local track = card_track()
  if not track then
    -- Reaper draws the first track on top.
    reaper.InsertTrackAtIndex(0, true)
    track = reaper.GetTrack(0, 0)
    reaper.GetSetMediaTrackInfo_String(track, "P_NAME", TRACK, true)
  end
  local item = reaper.AddMediaItemToTrack(track)
  reaper.SetMediaItemPosition(item, from, false)
  reaper.SetMediaItemLength(item, card.length, false)
  local take = reaper.AddTakeToMediaItem(item)
  reaper.GetSetMediaItemTakeInfo_String(take, "P_NAME", card.title, true)
  local fx = reaper.TakeFX_AddByName(take, "Video processor", -1)
  return fx >= 0 and reaper.TakeFX_SetNamedConfigParm(take, fx, "VIDEO_CODE", drawing.code(card, look())) and item or nil
end

local function title(song, part, first, last) return string.format("%s, %s, bars %d-%d", song.name, part.name, first, last) end

-- Seconds in a video to lead in and to let the last note ring.
local BEFORE, AFTER = 0.6, 0.6

-- The card of a place that was found, with each note at the time it was played.
local function card_of(place, song, part_of_song, part)
  local section = tabs.section(part, place.first, place.last, 1)
  local card = drawing.card(part, section, title(song, part_of_song, place.first, place.last))
  local own = {}
  for index in pairs(place.times) do own[#own + 1] = index end
  table.sort(own)
  local start = place.from - BEFORE
  for i, index in ipairs(own) do card.notes[i].at = place.times[index] - start end
  for i, bar in ipairs(card.bars) do bar.at = place.bars[i] - start end
  card.length = place.to - start + AFTER
  return card, start
end

-- The video ------------------------------------------------------------------------------------

local function is_video(item)
  local take = reaper.GetActiveTake(item)
  local source = take and not reaper.TakeIsMIDI(take) and reaper.GetMediaItemTake_Source(take)
  return source and reaper.GetMediaSourceType(source) == "VIDEO"
end

local function has_sound(item)
  local take = reaper.GetActiveTake(item)
  local source = take and not reaper.TakeIsMIDI(take) and reaper.GetMediaItemTake_Source(take)
  return source and reaper.GetMediaSourceNumChannels(source) > 0
end

-- What to listen to: the selected items, such as the guitar's own recording, or else all videos.
local function sounds()
  local items = {}
  for i = 0, reaper.CountSelectedMediaItems(0) - 1 do
    local item = reaper.GetSelectedMediaItem(0, i)
    if has_sound(item) then items[#items + 1] = item end
  end
  if #items > 0 then return items end
  for i = 0, reaper.CountMediaItems(0) - 1 do
    local item = reaper.GetMediaItem(0, i)
    if is_video(item) and has_sound(item) then items[#items + 1] = item end
  end
  return items
end

-- Listening takes a while. `done` gets the notes of all items, in the project's time.
local LONGEST = 540
local function hear(items, tuning, done)
  local jobs, heard = {}, {}
  for _, item in ipairs(items) do
    local length, from = reaper.GetMediaItemInfo_Value(item, "D_LENGTH"), 0
    while from < length do
      jobs[#jobs + 1] = { item = item, from = from, length = math.min(LONGEST, length - from) }
      from = from + LONGEST
    end
  end
  local index, job = 0, nil
  local function step()
    if job then
      local is_done, notes, problem = listen.result(job)
      if not is_done then return reaper.defer(step) end
      if problem then return done(nil, problem) end
      local at = reaper.GetMediaItemInfo_Value(job.item, "D_POSITION") + jobs[index].from
      for _, note in ipairs(notes) do heard[#heard + 1] = { note[1] + at, note[2] + at, note[3] } end
    end
    index = index + 1
    if not jobs[index] then return done(heard) end
    local options = { strings = tuning, midi = true, in_time = true, from = jobs[index].from, length = jobs[index].length }
    local problem
    job, problem = listen.start(jobs[index].item, options, "video")
    if not job then return done(nil, problem) end
    reaper.defer(step)
  end
  step()
end

-- A small window that tells what is going on.
local function busy(text)
  if test then return end
  if gfx.w == 0 then gfx.init("Tab on Video", 420, 70) end
  gfx.set(0.12, 0.13, 0.15) gfx.rect(0, 0, gfx.w, gfx.h)
  gfx.set(0.9, 0.9, 0.9) gfx.setfont(1, "Arial", 18)
  gfx.x, gfx.y = 16, 24 gfx.drawstr(text) gfx.update()
end

local function time_text(seconds) return reaper.format_timestr_pos(seconds, "", 0) end

local function find_all(song, choice, part)
  local items = sounds()
  if #items == 0 then return say("Drag your video into the project first.") end
  busy("Listening to the guitar...")
  hear(items, table.concat(part.strings, " "), function(heard, problem)
    if not heard then gfx.quit() return say(problem) end
    local section = tabs.section(part, 1, #part.bars, 1)
    -- Others go on while it looks.
    local work = coroutine.create(function()
      return places.find(section, heard, function(share)
        busy(string.format("Finding the tab in it... %d%%", math.floor(share * 100)))
        coroutine.yield()
      end)
    end)
    local function step()
      local ok, found = coroutine.resume(work)
      if coroutine.status(work) ~= "dead" then return reaper.defer(step) end
      gfx.quit()
      if not ok then return say("Something went wrong: " .. tostring(found)) end
      if #found == 0 then
        return say("None of this tab was found in the video.\n\nIs it the right file, part and tuning? Bars that are played "
          .. "with long breaks inside can be put in by hand: select the time where you play them, then choose \"Put bars here\".")
      end
      reaper.Undo_BeginBlock()
      local lines = {}
      for _, place in ipairs(found) do
        local card, start = card_of(place, song, choice, part)
        add_card(card, start)
        lines[#lines + 1] = string.format("%s   bars %d-%d   %d%% of the notes heard", time_text(place.from), place.first, place.last, math.floor(place.share * 100 + 0.5))
      end
      reaper.Undo_EndBlock("Tab on Video: find what I play", -1)
      reaper.UpdateArrange()
      if test then test.found = found end
      say("Tab was added in " .. #found .. (#found == 1 and " place:\n\n" or " places:\n\n") .. table.concat(lines, "\n", 1, math.min(#lines, 25)))
    end
    step()
  end)
end

local function put_bars(song, choice, part)
  local from, to = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
  if to - from < 0.2 then return say("Select the time in which you play the bars first: drag along the ruler, from the first note to the end of the last bar.") end
  local ok, text = true, test and test.bars
  if not text then ok, text = reaper.GetUserInputs("Tab on Video", 1, "Bars, such as 5-8 (of " .. #part.bars .. "),extrawidth=60", kept("bars", "1-4")) end
  if not ok then return end
  local first, last = text:match("(%d+)%D+(%d+)")
  first = tonumber(first or text:match("%d+")) last = tonumber(last) or first
  if not first or first < 1 or last < first or last > #part.bars then return say("The tab has bars 1 to " .. #part.bars .. ".") end
  keep("bars", text)
  local section = tabs.section(part, first, last, 1)
  section = tabs.section(part, first, last, section.length / (to - from))
  reaper.Undo_BeginBlock()
  add_card(drawing.card(part, section, title(song, choice, first, last)), from)
  reaper.Undo_EndBlock("Tab on Video: put bars", -1)
  reaper.UpdateArrange()
end

-- Saving -----------------------------------------------------------------------------------------

local function base64(text)
  local signs = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
  return (text:gsub("..?.?", function(part)
    local a, b, c = part:byte(1, 3)
    local bits, out = a << 16 | (b or 0) << 8 | (c or 0), ""
    for i = 3, 0, -1 do
      local sign = bits >> 6 * i & 63
      out = out .. (i < 3 - #part and "=" or signs:sub(sign + 1, sign + 1))
    end
    return out
  end))
end

-- Windows' own encoder: H.264 and AAC. Kilobits for the picture and the sound, then the size.
local function mp4(width, height, rate)
  return base64(string.pack("<c4i4i4i4i4i4i4i4fi4i4", " FMW", 0, 0, 16000, 0, 192, width, height, rate, 1, 95) .. "\0\0")
end

-- The width and height of a video, from its file, as Reaper doesn't tell them to scripts.
local function size_of(path)
  local file = io.open(path, "rb")
  if not file then return end
  local length, piece = file:seek("end"), 4 * 1024 * 1024
  file:seek("set", 0)
  local start = file:read(piece) or ""
  file:seek("set", math.max(0, length - piece))
  local texts = { start, file:read("a") or "" }
  file:close()
  -- Matroska, as OBS writes it.
  local wide, high = start:match("\xB0\x82(..)\xBA\x82(..)")
  if start:sub(1, 4) == "\x1A\x45\xDF\xA3" and wide then return (string.unpack(">I2", wide)), (string.unpack(">I2", high)) end
  for _, text in ipairs(texts) do
    local at = 1
    while true do
      local _, found = text:find("tkhd", at, true)
      if not found then break end
      -- The second version has longer times.
      local place = found + (text:byte(found + 1) == 1 and 89 or 77)
      if #text >= place + 7 then
        local width, height = string.unpack(">I4I4", text, place)
        if width > 0 and height > 0 then return width >> 16, height >> 16 end
      end
      at = found + 1
    end
  end
end

local SETTINGS = { "RENDER_SETTINGS", "RENDER_BOUNDSFLAG", "RENDER_STARTPOS", "RENDER_ENDPOS", "RENDER_SRATE", "RENDER_CHANNELS", "RENDER_TAILFLAG", "RENDER_ADDTOPROJ", "RENDER_NORMALIZE", "RENDER_NORMALIZE_TARGET", "RENDER_BRICKWALL" }
local TEXTS = { "RENDER_FILE", "RENDER_PATTERN", "RENDER_FORMAT", "RENDER_FORMAT2" }

local function save()
  local video
  for i = 0, reaper.CountMediaItems(0) - 1 do
    local item = reaper.GetMediaItem(0, i)
    if not video and is_video(item) then video = item end
  end
  if not video then return say("There is no video in this project.") end
  local path = reaper.GetMediaSourceFileName(reaper.GetMediaItemTake_Source(reaper.GetActiveTake(video)))
  local folder, name = path:match("^(.*[\\/])(.-)%.?[^%.\\/]*$")
  folder = test and test.folder or folder
  local before, texts = {}, {}
  for _, key in ipairs(SETTINGS) do before[key] = reaper.GetSetProjectInfo(0, key, 0, false) end
  for _, key in ipairs(TEXTS) do texts[key] = select(2, reaper.GetSetProjectInfo_String(0, key, "", false)) end
  local from, to = reaper.GetSet_LoopTimeRange(false, false, 0, 0, false)
  local own = { RENDER_SETTINGS = 0, RENDER_BOUNDSFLAG = to - from > 0.2 and 2 or 1, RENDER_SRATE = 48000, RENDER_CHANNELS = 2, RENDER_TAILFLAG = 0, RENDER_ADDTOPROJ = 0, RENDER_NORMALIZE = 0 }
  for key, value in pairs(own) do reaper.GetSetProjectInfo(0, key, value, true) end
  -- The next video starts with this one's focus.
  focus.remember()
  local width, height = select(2, reaper.GetProjExtState(0, "MercyLesson", "size")):match("(%d+)x(%d+)")
  -- A lesson has only the guitar as it was played, so it gets the loudness that video sites play at:
  -- -14 LUFS, and no peak over -1 dB.
  if width then
    reaper.GetSetProjectInfo(0, "RENDER_NORMALIZE", 1 | 64, true)
    reaper.GetSetProjectInfo(0, "RENDER_NORMALIZE_TARGET", 10 ^ (-14 / 20), true)
    reaper.GetSetProjectInfo(0, "RENDER_BRICKWALL", 10 ^ (-1 / 20), true)
  end
  if width then width, height, name = tonumber(width), tonumber(height), reaper.GetProjectName(0):gsub("%.[rR][pP][pP]$", "")
  else width, height = size_of(path) end
  if not width then width, height = 1920, 1080 end
  local target = listen.free_path(folder, name .. " with tab", ".mp4")
  local rate = reaper.TimeMap_curFrameRate(0)
  if rate < 50 then rate = 60 end
  local file = { RENDER_FILE = folder:gsub("[\\/]$", ""), RENDER_PATTERN = target:match("([^\\/]*)%.mp4$"), RENDER_FORMAT = mp4(width, height, rate), RENDER_FORMAT2 = "" }
  for _, key in ipairs(TEXTS) do reaper.GetSetProjectInfo_String(0, key, file[key], true) end
  -- Reaper may have let go of the files while another program was in front, and would save silence.
  reaper.Main_OnCommand(40101, 0)
  -- With the settings just made, closing its window when it is done.
  reaper.Main_OnCommand(42230, 0)
  for key, value in pairs(before) do reaper.GetSetProjectInfo(0, key, value, true) end
  for key, value in pairs(texts) do reaper.GetSetProjectInfo_String(0, key, value, true) end
  local written = io.open(target, "rb")
  if not written then return say("The video wasn't saved.") end
  written:close()
  say("Saved:\n" .. target)
end

-- The menu ---------------------------------------------------------------------------------------

-- Opens a Guitar Pro file, and calls `done` with the song, the part of it that was chosen and its notes.
local function open(path, done)
  local song = { path = path, name = path:match("([^\\/]*)%.%w+$") or path }
  local is_open = false
  local function go(opened, problem)
    is_open = true
    if problem then gfx.quit() return say(problem) end
    local choice = opened.parts[tonumber(kept("part", 1))] or opened.parts[1]
    local part = tabs.load(choice)
    if not part then gfx.quit() return say("This part has no notes.") end
    done(opened, choice, part)
  end
  list.open(song, go)
  local function wait()
    if is_open then return end
    list.keep_reading()
    reaper.defer(wait)
  end
  wait()
end

local function choose_file()
  local ok, path = reaper.GetUserFileNameForRead(kept("file", kept("folder", "")), "The tab for your video", "gp")
  if ok then keep("file", path) keep("part", 1) return path end
end

local function show_menu(song, choice, part)
  local menu, actions = {}, {}
  local function entry(label, action) menu[#menu + 1] = label if action then actions[#actions + 1] = action end end
  local function wish(name, value, label, ends)
    entry((ends and "<" or "") .. (math.abs(look()[name] - value) < 0.001 and "!" or "") .. label, function() change_look(name, value) end)
  end
  if song then
    actions[#actions + 1] = function() end
    menu[#menu + 1] = "#" .. song.name:gsub("[|<>#!]", " ") .. "|"
    entry("Find what I play", function() find_all(song, choice, part) end)
    entry("Put bars here (time selection)|", function() put_bars(song, choice, part) end)
    menu[#menu + 1] = ">Part"
    for i, one in ipairs(song.parts) do
      entry((i == #song.parts and "<" or "") .. (one == choice and "!" or "") .. one.name:gsub("[|<>#!]", " "), function() keep("part", i) end)
    end
  end
  entry("Choose a Guitar Pro file...|", function() if choose_file() then return "again" end end)
  menu[#menu + 1] = ">Look"
  wish("style", 0, "Bars that stay") wish("style", 1, "Scrolling|")
  wish("place", 1, "At the bottom") wish("place", 0, "At the top|")
  wish("size", 0.2, "Small") wish("size", 0.3, "Medium") wish("size", 0.42, "Large|")
  for bars = 1, 4 do wish("per_page", bars, bars .. (bars == 1 and " bar at once" or " bars at once") .. (bars == 4 and "|" or "")) end
  wish("shade", 0, "No background") wish("shade", 0.75, "Dark background") wish("shade", 1, "Black background", true)
  entry("|Save as MP4", save)
  gfx.init("Tab on Video", 0, 0, 0, reaper.GetMousePosition())
  gfx.x, gfx.y = 0, 0
  local pick = gfx.showmenu(table.concat(menu, "|"))
  gfx.quit()
  return actions[pick] and actions[pick]()
end

if test then
  test.api = { open = open, find_all = find_all, put_bars = put_bars, save = save, size_of = size_of, change_look = change_look, keep = keep, sounds = sounds, card_track = card_track }
  return
end

local function start()
  local path = kept("file", "")
  if path == "" or not reaper.file_exists(path) then path = choose_file() end
  if not path then return end
  open(path, function(song, choice, part) if show_menu(song, choice, part) == "again" then reaper.defer(start) end end)
end
start()
