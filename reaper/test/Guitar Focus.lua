return {
  { "keeps the guitar sharp and blurs the rest", function(t)
    local material = dofile(t.scripts .. "test/Lesson Material.lua")(t)
    local focus = t.run("Guitar Focus Drawing")
    -- Made first, as that empties the project.
    local path = material.video()
    local track = t.track("Video")
    local video = t.item(track, path)
    t.equal(focus.add_to(t.item(track, t.sound("no video", 1, function() return 0 end), 20)), nil, "a sound has a guitar")
    t.equal(focus.remember(), nil, "there is nothing to remember yet")
    local before = material.look(2, material.WIDTH, material.HEIGHT)
    t.ok(before.contrast(0, 0, 0.1, 0.1) > 0.8, "the test video has no stripes")
    local take, fx = focus.add_to(video)
    t.ok(take, "it isn't taken for a video")
    t.equal(select(2, focus.add_to(video)), fx, "a second one was added")
    t.equal(reaper.TakeFX_GetCount(take), 1, "effects")
    -- The area lies straight in the middle, and nothing is zoomed.
    for knob, value in pairs{ [0] = 0.5, 0.5, 0, 0.5, 0.3, 0.2, 0.6, 0, 0 } do reaper.TakeFX_SetParam(take, fx, knob, value) end
    local picture = material.look(2, material.WIDTH, material.HEIGHT)
    t.ok(picture.contrast(0.45, 0.45, 0.55, 0.55) > 0.8, "the guitar isn't sharp")
    t.ok(picture.contrast(0.02, 0.02, 0.12, 0.12) < 0.3, "the corner isn't blurred")
    t.ok(picture.contrast(0.4, 0.85, 0.6, 0.95) < 0.3, "it isn't blurred below the guitar")
    -- The area is half as wide as the video, so it can come twice as near, and half the stripes fit.
    reaper.TakeFX_SetParam(take, fx, 7, 1)
    local near = material.look(2, material.WIDTH, material.HEIGHT)
    t.ok(near.contrast(0.45, 0.45, 0.55, 0.55) > 0.8, "the guitar isn't sharp in the zoom")
    t.near(near.edges(0.4, 0.6, 0.5), picture.edges(0.4, 0.6, 0.5) / 2, 1, "stripes in the zoom")
    -- In a tall video the guitar is higher up, and still sharp.
    local tall = material.look(2, 180, 320)
    t.ok(tall.contrast(0.4, 0.33, 0.6, 0.39) > 0.6, "the guitar isn't sharp in a tall video")
    -- However high or low the guitar is held, the video fills the picture.
    for _, middle in ipairs{ 0.05, 0.95 } do
      reaper.TakeFX_SetParam(take, fx, 1, middle)
      local moved = material.look(2, 180, 320)
      t.ok(moved.bright(0, 0, 1, 0.03, 0.1) > 0.3, "a black bar at the top, at " .. middle)
      t.ok(moved.bright(0, 0.97, 1, 1, 0.1) > 0.3, "a black bar at the bottom, at " .. middle)
    end
  end },

  { "starts the next video with the knobs of the last", function(t)
    local material = dofile(t.scripts .. "test/Lesson Material.lua")(t)
    local focus = t.run("Guitar Focus Drawing")
    local video = material.video()
    local track = t.track("Video")
    local take, fx = focus.add_to(t.item(track, video))
    reaper.TakeFX_SetParam(take, fx, 2, -30)
    reaper.TakeFX_SetParam(take, fx, 9, 1)
    t.equal(focus.remember(), true)
    local next_take, next_fx = focus.add_to(t.item(track, video, 20))
    t.near((reaper.TakeFX_GetParam(next_take, next_fx, 2)), -30, 0.01, "the lean")
    t.near((reaper.TakeFX_GetParam(next_take, next_fx, 9)), 0, 0.01, "showing the area")
    reaper.SetExtState("MercyGuitarFocus", "knobs", "", true)
    reaper.TakeFX_Show(take, fx, 2)
  end },

  { "asks for a video", function(t)
    t.pick = 3
    t.run("Lesson")
    t.has(t.menu, "3. Zoom in on the guitar")
    t.has(t.message(), "Select the video first")
  end },
}
