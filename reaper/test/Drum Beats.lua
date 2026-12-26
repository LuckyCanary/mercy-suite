local PITCHES = {}
for _, pitch in ipairs{ 36, 38, 37, 42, 44, 46, 65, 57, 49, 51, 53, 52, 48, 45, 41 } do PITCHES[pitch] = true end

local function start(t)
  drum_beats_test = true
  return t.run("Drum Beats")
end

local function named(drums, name)
  for _, beat in ipairs(drums.beats) do if beat.name == name then return beat end end
  error("there is no beat " .. name, 2)
end

-- In quarter notes from the start of the project.
local function range(item)
  local from = reaper.GetMediaItemInfo_Value(item, "D_POSITION")
  return reaper.TimeMap2_timeToQN(0, from), reaper.TimeMap2_timeToQN(0, from + reaper.GetMediaItemInfo_Value(item, "D_LENGTH"))
end

return {
  { "says that the drum kit is missing", function(t)
    os.remove(reaper.GetResourcePath() .. "/TrackTemplates/MT Drums.RTrackTemplate")
    local drums = start(t)
    drums.choose(drums.beats[1])
    t.has(drums.message(), "template is missing")
    t.equal(reaper.CountTracks(0), 0, "tracks")
  end },

  { "plays every beat in every section", function(t)
    local drums = start(t)
    local kinds = { "Beat" }
    for _, kind in ipairs(drums.kinds) do kinds[#kinds + 1] = kind.name end
    for _, beat in ipairs(drums.beats) do
      for _, kind in ipairs(kinds) do
        for fill = 0, 2 do
          local events, ticks = drums.render(beat, kind, 8, fill, "Normal")
          local words, last = beat.id .. ", " .. kind .. ", fill " .. fill, {}
          t.equal(ticks, math.floor(8 * beat.beats * 960), words)
          t.ok(#events > 0, words .. " is empty")
          for _, note in ipairs(events) do
            t.ok(PITCHES[note.pitch] and note.velocity >= 1 and note.velocity <= 127, words .. " has a wrong note")
            t.ok(note.on >= (last[note.pitch] or 0) and note.off > note.on and note.off <= ticks, words .. " has a wrong time")
            last[note.pitch] = note.off
          end
        end
      end
    end
  end },

  { "loops a beat under the whole song", function(t)
    t.make_drum_template()
    local song = t.track("Song")
    t.item(song, t.sound("song", 1, function() return 0 end), 300, 10)
    t.keep_state()
    local drums = start(t)
    local beat = named(drums, "Straight Rock")
    drums.choose(beat)
    t.equal(drums.message(), "")
    local track = t.ok(drums.song().track, "no drum track")
    t.equal(t.name(track), "Drum Beats")
    t.equal(reaper.CountTrackMediaItems(track), 1, "items")
    local item = reaper.GetTrackMediaItem(track, 0)
    local from, to = range(item)
    t.near(from, 0, 0.001, "its start")
    t.ok(to >= 620 and to % 32 < 0.001, "it ends at quarter " .. to)
    t.near(t.notes(item)[1].quarter, 0, 0.001, "the first note")
    t.undo("Drum beat: Straight Rock")
    t.equal(reaper.CountTracks(0), 1, "tracks after undo")
    -- Another beat replaces the first on the same track.
    drums.choose(beat)
    drums.choose(drums.beats[#drums.beats])
    t.equal(reaper.CountTracks(0), 2, "tracks")
    t.equal(#drums.song().sections, 1, "items after another beat")
    t.equal(drums.song().sections[1].beat, drums.beats[#drums.beats], "the beat")
  end },

  { "builds every song without gaps", function(t)
    local drums = start(t)
    for _, song in ipairs(drums.songs) do
      drums.make_song(song[2])
      local sections, at, i = drums.song().sections, 0, 0
      for kind, bars in song[2]:gmatch("(%a+) (%d+)") do
        i = i + 1
        local section = t.ok(sections[i], song[1] .. " has too few sections")
        t.equal(section.kind, kind, song[1])
        t.equal(section.bars, tonumber(bars), song[1])
        t.near(section.from, at, 0.001, song[1])
        at = section.to
        local notes = t.notes(section.item)
        t.ok(#notes > 0 and notes[1].quarter >= section.from - 0.01 and notes[#notes].quarter < section.to, song[1] .. ": notes outside " .. kind)
      end
      t.equal(#sections, i, song[1])
    end
    t.equal(reaper.CountTracks(0), 1, "tracks")
  end },

  { "keeps up with sections that are changed in Reaper", function(t)
    local drums = start(t)
    drums.make_song("Intro 4, Verse 8, Chorus 8")
    local verse = drums.song().sections[2]
    drums.follow()
    local count = #t.notes(verse.item)
    -- The verse is cut to half its length.
    reaper.SetMediaItemInfo_Value(verse.item, "D_LENGTH", 8)
    drums.follow()
    verse = drums.song().sections[2]
    t.equal(verse.bars, 4, "bars")
    t.near(#t.notes(verse.item), count / 2, count / 8, "notes in half the bars")
    -- Notes changed by hand stay.
    reaper.MIDI_DeleteNote(reaper.GetActiveTake(verse.item), 0)
    local mine = #t.notes(verse.item)
    reaper.SetMediaItemInfo_Value(verse.item, "D_LENGTH", 4)
    drums.follow()
    t.equal(#t.notes(drums.song().sections[2].item), mine, "notes changed by hand")
    -- A new section goes behind the selected one, and what follows makes room.
    reaper.SelectAllMediaItems(0, false)
    reaper.SetMediaItemSelected(drums.song().sections[1].item, true)
    drums.add_section(drums.kinds[3])
    local order = {}
    for i, section in ipairs(drums.song().sections) do order[i] = section.kind end
    t.equal(table.concat(order, " "), "Intro Build Verse Chorus")
    for i = 2, #drums.song().sections do
      t.ok(drums.song().sections[i].from >= drums.song().sections[i - 1].to - 0.001, order[i] .. " overlaps the one before")
    end
  end },

  { "works in other time signatures and tempos", function(t)
    local drums = start(t)
    local odd
    for _, beat in ipairs(drums.beats) do if beat.beats ~= 4 then odd = odd or beat end end
    drums.set_tempo(90)
    drums.choose(odd)
    drums.make_song("Verse 4, Chorus 4")
    local sections = drums.song().sections
    t.equal(sections[1].beat, odd, "the beat")
    t.near(sections[2].from, 4 * odd.beats, 0.001, "the chorus")
    t.near(sections[2].to, 8 * odd.beats, 0.001, "the end")
  end },

  { "asks before it changes the tempo of recordings", function(t)
    local drums = start(t)
    drums.choose(drums.beats[1])
    drums.set_tempo(100)
    t.near(reaper.Master_GetTempo(), 100, 0.001, "without recordings")
    t.item(t.track("Guitar"), t.sound("take", 1, function() return 0 end))
    t.answer = 7
    drums.set_tempo(140)
    t.has(t.message(), "already has recordings")
    t.near(reaper.Master_GetTempo(), 100, 0.001, "after no")
    t.answer = 6
    drums.set_tempo(140)
    t.message()
    t.near(reaper.Master_GetTempo(), 140, 0.001, "after yes")
  end },
}
