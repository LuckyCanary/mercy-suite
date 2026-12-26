local SOUNDS = { { "Clean", "American Clean", 0.3 }, { "Bass", "Guitar to Bass", 0.6 } }

return {
  { "says what is missing", function(t)
    jam_test = true
    t.run("Jam")
    t.has(t.message(), "track template is missing")
    t.equal(reaper.CountTracks(0), 2, "tracks")
  end },

  { "makes drums, bass and guitar", function(t)
    jam_test = true
    t.make_drum_template()
    t.make_sounds(SOUNDS)
    t.keep_state()
    t.run("Jam")
    t.equal(reaper.CountTracks(0), 3, "tracks")
    local drums, bass, guitar = reaper.GetTrack(0, 0), reaper.GetTrack(0, 1), reaper.GetTrack(0, 2)
    t.equal(t.name(drums), "Drum Beats") t.equal(t.name(bass), "Bass") t.equal(t.name(guitar), "Guitar")
    t.ok(reaper.TrackFX_GetInstrument(drums) >= 0, "the drums have no instrument")
    t.near(t.drive(bass), 0.6, 0.01, "the bass's sound")
    t.near(t.drive(guitar), 0.3, 0.01, "the guitar's sound")
    t.equal(t.value(guitar, "I_RECARM"), 1, "the guitar is armed")
    t.equal(t.value(bass, "I_RECARM"), 0, "the bass is armed")
    t.equal(t.value(guitar, "I_RECMON"), 1, "the guitar is heard")
    t.equal(reaper.GetSelectedTrack(0, 0), guitar, "the selected track")
    t.equal(reaper.CountSelectedTracks(0), 1, "selected tracks")
    t.undo("Jam: drums, bass and guitar")
    t.equal(reaper.CountTracks(0), 0, "tracks after undo")
  end },

  { "leaves a project with something in it alone", function(t)
    jam_test = true
    local first = reaper.EnumProjects(-1)
    t.track("Mine")
    t.run("Jam")
    t.ok(reaper.EnumProjects(-1) ~= first, "it used the same project")
    t.equal(reaper.CountTracks(first), 1, "tracks in the old project")
    t.equal(reaper.CountTracks(0), 3, "tracks in the new one")
  end },
}
