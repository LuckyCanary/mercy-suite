local STANDARD = "40 45 50 55 59 64"
local RIFF = { { 0.5, 0.95, 45 }, { 1.0, 1.45, 48 }, { 1.5, 1.95, 52 }, { 2.0, 2.45, 57 }, { 2.5, 2.95, 55 }, { 3.0, 3.9, 50 } }

local function check(t, notes, at)
  t.equal(#notes, #RIFF, "notes")
  for i, note in ipairs(RIFF) do
    t.equal(notes[i].pitch, note[3], "pitch " .. i)
    t.near(notes[i].from, at + note[1], 0.05, "start " .. i)
  end
end

local function recording(t, at)
  return t.item(t.track("Riff"), t.guitar("riff", 4.5, RIFF), at)
end

return {
  { "writes the notes of a recording as a tab", function(t)
    tab_test = true
    local tab = t.run("Make Tab")
    local job, problem = tab.start(recording(t, 2), { strings = STANDARD, in_time = true, folder = t.folder .. "tabs/" }, 1)
    t.ok(job, problem)
    local done, notes, missing
    t.wait_for(function() done, notes, problem, missing = tab.result(job) return done end, 60, "the plugin")
    t.ok(notes, problem)
    t.equal(missing, 0, "notes without a fret")
    t.equal(#notes, #RIFF, "notes")
    for i, note in ipairs(RIFF) do t.equal(notes[i][3], note[3], "pitch " .. i) end
    local file = t.ok(io.open(job.tab, "rb"), "no tab at " .. job.tab)
    local text = file:read("a")
    file:close()
    local _, pitches = text:gsub("<pitch>", "")
    local _, frets = text:gsub("<fret>", "")
    t.ok(pitches >= #RIFF, "the tab has " .. pitches .. " notes")
    t.equal(frets, pitches, "frets in the tab")
    t.ok(not io.open(job.sound, "rb"), "the sound is still there")
  end },

  { "adds the notes as MIDI from its menu", function(t)
    local item = recording(t, 2)
    reaper.SetMediaItemSelected(item, true)
    t.keep_state()
    t.pick = 2
    t.run("Make Tab")
    t.has(t.menu, "Open as tab|Add as MIDI under the track")
    t.wait_for(function() return reaper.CountTracks(0) == 2 end, 60, "the MIDI track")
    local track = reaper.GetTrack(0, 1)
    t.equal(t.name(track), "Riff notes")
    check(t, t.notes(reaper.GetTrackMediaItem(track, 0)), 2)
    t.undo("Make MIDI of a recording")
    t.equal(reaper.CountTracks(0), 1, "tracks after undo")
  end },

  { "says what it needs", function(t)
    t.run("Make Tab")
    t.has(t.message(), "Select an audio item first")
    local track = t.track("Notes")
    reaper.SetMediaItemSelected(reaper.CreateNewMIDIItemInProj(track, 0, 2), true)
    t.pick = 2
    t.run("Make Tab")
    t.has(t.message(), "Select an audio item")
    tab_test_plugin = t.folder .. "nothing.vst3"
    t.run("Make Tab")
    tab_test_plugin = t.plugin
    t.has(t.message(), "isn't installed")
  end },

  { "keeps the tuning and rhythm that were chosen", function(t)
    local item = recording(t, 0)
    reaper.SetMediaItemSelected(item, true)
    local lines = {}
    t.run("Make Tab")
    for line in t.menu:gmatch("[^|]+") do if line:sub(1, 1) ~= ">" then lines[#lines + 1] = line end end
    t.equal(lines[4], "!Standard")
    t.pick = 3
    t.run("Make Tab")
    t.pick = 5
    t.run("Make Tab")
    t.pick = 0
    t.run("Make Tab")
    t.has(t.menu, "!Not played in time")
    t.has(t.menu, "!Drop D")
    t.pick = 3
    t.run("Make Tab")
    t.pick = 4
    t.run("Make Tab")
  end },

  { "plays it where it was asked for", function(t)
    local tab, item = nil, recording(t, 0)
    tab_test = true
    tab = t.run("Make Tab")
    local function first_fret(near, tag)
      local job = t.ok(tab.start(item, { strings = STANDARD, in_time = true, near = near, folder = t.folder .. "tabs/" }, tag))
      t.wait_for(function() return (tab.result(job)) end, 60, "the plugin")
      local file = t.ok(io.open(job.tab, "rb"), "no tab at " .. job.tab)
      local text = file:read("a")
      file:close()
      return text:match("<fret>(%d+)")
    end
    t.equal(first_fret("2", 1), "0", "the A when it is played low")
    t.equal(first_fret("5", 2), "5", "the A around the fifth fret")
    -- The choice is the last part of the menu.
    tab_test = nil
    t.keep_state()
    reaper.SetMediaItemSelected(item, true)
    t.run("Make Tab")
    t.has(t.menu, ">Where on the neck|!Automatic|Low, around fret 2")
    t.pick = 14
    t.run("Make Tab")
    t.pick = 0
    t.run("Make Tab")
    t.has(t.menu, "!Low, around fret 2")
  end },
}
