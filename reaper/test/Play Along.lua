-- Two bars at 120 BPM, as { quarter from one, string from the highest, fret, pitch }.
local RIFF = {
  { 1, 5, 0, 45 }, { 2, 5, 3, 48 }, { 3, 4, 2, 52 }, { 4, 3, 2, 57 },
  { 5, 3, 0, 55 }, { 6, 4, 0, 50 }, { 7, 5, 3, 48 }, { 8, 6, 3, 43 },
}
local TITLE = "A Test Song"

local function write(path, text)
  local file = io.open(path, "wb")
  file:write(text)
  file:close()
end

local function read(path)
  local file = io.open(path, "rb")
  local text = file and file:read("a")
  if file then file:close() end
  return text
end

local function part(shift)
  local notes = {}
  for i, note in ipairs(RIFF) do
    notes[i] = string.format('{"midi_pitch":%d,"string":%d,"fret":%d,"metadata":{"measure":%d,"onset_quarter":%d,"offset_quarter":%.2f,"techniques":[]}}',
      note[4] + shift, note[2], note[3] + shift, (note[1] - 1) // 4 + 1, note[1], note[1] + 0.9)
  end
  return '{"tuning":[64,59,55,50,45,40],"tempos":[{"quarter":1,"bpm":120}],'
    .. '"time_signatures":[{"measure":1,"numerator":4,"denominator":4}],"notes":[' .. table.concat(notes, ",") .. "]}"
end

local function start(t)
  local data = t.folder .. "tabs of songs"
  reaper.RecursiveCreateDirectory(data, 0)
  write(data .. "/lead.json", part(0))
  write(data .. "/second.json", part(2))
  write(data .. "/manifest.json", '{"items":[{"source_file":"' .. TITLE .. '.gp","track_name":"Lead","target":"lead.json"},'
    .. '{"source_file":"' .. TITLE .. '.gp","track_name":"Second","target":"second.json"}]}')
  play_along_test = { places = { data }, clips = t.folder:gsub("/", "\\") .. "clips\\", history = t.folder:gsub("/", "\\") .. "history.txt" }
  t.run("Play Along")
  local app = play_along_test.api
  t.equal(#app.songs, 1, "songs")
  app.choose_song(app.songs[1])
  return app
end

return {
  { "reads and compares tabs", function(t)
    local app = start(t)
    local tab = app.pick.tab
    t.equal(#tab.bars, 2, "bars")
    t.equal(table.concat(tab.strings, " "), "40 45 50 55 59 64", "strings")
    local section = app.tabs.section(tab, 1, 2, 0.5)
    t.near(section.length, 8, 0.001, "seconds at half speed")
    local heard = {}
    for i, note in ipairs(section.notes) do heard[i] = { note.from + 0.1, note.to + 0.1, note.pitch } end
    local result = app.tabs.compare(section, heard)
    t.near(result.shift, 0.1, 0.01, "how late it is")
    for i, bar in ipairs(result.bars) do
      t.equal(#bar.right, 4, "right notes in bar " .. i)
      t.equal(#bar.differences, 0, "differences in bar " .. i)
    end
    heard[6][3] = heard[6][3] + 1
    table.remove(heard, 8)
    local kinds = {}
    for _, one in ipairs(app.tabs.compare(section, heard).bars[2].differences) do kinds[#kinds + 1] = one.kind end
    t.equal(table.concat(kinds, " "), "other missing", "differences")
  end },

  { "sets up, scores a pass and keeps a clip", function(t)
    local app = start(t)
    t.keep_state()
    app.set_up()
    local state = app.state()
    local session = t.ok(state.session, state.message)
    t.equal(state.screen, "play")
    t.equal(t.value(session.track, "I_RECARM"), 1, "the guitar is armed after setting up")
    t.equal(reaper.GetSetRepeat(-1), 1, "the loop")
    local from, to = reaper.GetSet_LoopTimeRange(false, true, 0, 0, false)
    t.near(from, session.start, 0.001, "the loop's start")
    t.near(to - from, 6, 0.001, "the loop's length, with a bar to get ready")
    t.equal(reaper.CountTracks(0), 3, "tracks, with both parts as MIDI")
    local muted = 0
    for i = 1, 2 do muted = muted + t.value(reaper.GetTrack(0, i), "B_MUTE") end
    t.equal(muted, 1, "muted parts")

    -- A track that plays the part into the guitar's track, as the dummy audio device has no input.
    -- I_RECMODE 1 records what comes out of the track.
    local notes = {}
    for i, note in ipairs(session.section.notes) do notes[i] = { note.from, note.to, note.pitch } end
    local player = t.track("Player")
    t.item(player, t.guitar("pass", 4.2, notes), session.origin, 4)
    reaper.SetMediaTrackInfo_Value(player, "B_MAINSEND", 0)
    reaper.CreateTrackSend(player, session.track)
    reaper.SetMediaTrackInfo_Value(session.track, "I_RECMODE", 1)
    app.record()
    t.wait_for(function() return reaper.GetPlayState() & 4 == 4 end, 3, "the recording")
    t.equal(t.value(session.track, "I_RECARM"), 1, "the guitar is armed")
    t.wait(7)
    app.record()
    t.wait_for(function() return app.state().screen == "result" end, 60, "the score")
    state = app.state()
    local judged = state.passes[state.shown].judged
    t.ok(judged.complete, "the pass isn't complete")
    t.ok(judged.percent and judged.percent >= 90, "the score is " .. tostring(judged.percent))
    t.ok(math.abs(judged.average or 0) < 0.03, "it is off by " .. tostring(judged.average))
    t.has(read(play_along_test.history), TITLE)

    app.review()
    for bar = 1, 2 do app.show("review", bar) app.answer_bar("tab") end
    app.keep_clips()
    local wav, text
    local i = 0
    while true do
      local file = reaper.EnumerateFiles(play_along_test.clips, i)
      if not file then break end
      if file:find("%.wav$") then wav = file elseif file:find("%.txt$") then text = read(play_along_test.clips .. file) end
      i = i + 1
    end
    t.ok(wav and text, "no clip was kept")
    local lines = {}
    for line in text:gmatch("[^\r\n]+") do lines[#lines + 1] = line end
    t.equal(lines[1], "40 45 50 55 59 64", "the clip's strings")
    t.equal(#lines - 1, #RIFF, "the clip's notes")
    for n, note in ipairs(RIFF) do
      local _, pitch, string, fret = lines[n + 1]:match("^(%S+) (%d+) (%d+) (%d+)")
      t.equal(pitch .. " " .. string .. " " .. fret, note[4] .. " " .. 6 - note[2] .. " " .. note[3], "note " .. n)
    end
  end },
}
