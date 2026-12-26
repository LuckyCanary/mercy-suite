-- What the tests of the lesson scripts share: a small Guitar Pro file, a guitar that plays it, videos,
-- and a look at the picture. Give it the harness.

return function(t)
local M = {}

-- The tab: two keys as sections, a name that comes again in both, chords over the beats, a last note
-- tied into a bar of its own, an empty bar, and a bar in 3/4. Each beat is { length in quarters, string
-- from the lowest, fret, words over it, tied to the one before }.
local function eighths(chord, ...)
  local beats = {}
  for i, one in ipairs{ ... } do beats[i] = { 0.5, one // 100, one % 100, i == 1 and chord or nil } end
  return beats
end
local BARS = {
  { section = "C major", beats = eighths("C", 103, 202, 300, 401, 500, 401, 300, 202) },
  { section = "Arpeggios", beats = eighths("F", 203, 302, 401, 501, 505, 501, 401, 302) },
  { beats = eighths("G7", 300, 400, 403, 503, 507, 503, 403, 400) },
  { beats = { { 4, 4, 0, nil, true } } },
  { beats = { { 4 } } },
  { section = "G major", beats = eighths("G", 3, 102, 200, 300, 400, 300, 200, 102) },
  { section = "Arpeggios", count = 3, beats = eighths("D", 200, 204, 302, 403, 302, 204) },
  { beats = { { 4, 0, 3 } } },
}
local OPEN = { [0] = 40, 45, 50, 55, 59, 64 }
local LENGTHS = { [0.5] = 0, [4] = 1 }
M.TEMPO = 120

-- { from, to, pitch } in seconds of the first bars, up to `last`, at a speed.
function M.notes(last, speed, start)
  local notes, at, quarter = {}, 0, 60 / M.TEMPO / speed
  for number = 1, last do
    local place = at
    for _, beat in ipairs(BARS[number].beats) do
      if beat[5] then notes[#notes][2] = start + (place + beat[1]) * quarter
      elseif beat[2] then notes[#notes + 1] = { start + place * quarter, start + (place + beat[1]) * quarter, OPEN[beat[2]] + beat[3] } end
      place = place + beat[1]
    end
    at = at + (BARS[number].count or 4)
  end
  return notes
end

local function score()
  local masters, bars, voices, beats, notes = {}, {}, {}, {}, {}
  for number, bar in ipairs(BARS) do
    local id, own = number - 1, {}
    masters[number] = string.format("<MasterBar><Time>%d/4</Time><Bars>%d</Bars>%s</MasterBar>", bar.count or 4, id,
      bar.section and "<Section><Letter></Letter><Text><![CDATA[" .. bar.section .. "]]></Text></Section>" or "")
    bars[number] = string.format('<Bar id="%d"><Voices>%d -1 -1 -1</Voices></Bar>', id, id)
    for _, beat in ipairs(bar.beats) do
      local note = ""
      if beat[2] then
        note = "<Notes>" .. #notes .. "</Notes>"
        notes[#notes + 1] = string.format('<Note id="%d">%s<Properties><Property name="Fret"><Fret>%d</Fret></Property><Property name="String"><String>%d</String></Property></Properties></Note>',
          #notes, beat[5] and '<Tie origin="false" destination="true" />' or "", beat[3], beat[2])
      end
      own[#own + 1] = #beats
      beats[#beats + 1] = string.format('<Beat id="%d"><Rhythm ref="%d" />%s%s</Beat>', #beats, LENGTHS[beat[1]],
        beat[4] and "<FreeText><![CDATA[" .. beat[4] .. "]]></FreeText>" or "", note)
    end
    voices[number] = string.format('<Voice id="%d"><Beats>%s</Beats></Voice>', id, table.concat(own, " "))
  end
  return '<?xml version="1.0" encoding="utf-8"?>\n<GPIF><Score><Title><![CDATA[Keys]]></Title></Score><MasterTrack><Tracks>0</Tracks>'
    .. "<Automations><Automation><Type>Tempo</Type><Bar>0</Bar><Position>0</Position><Value>" .. M.TEMPO .. " 2</Value></Automation></Automations></MasterTrack>"
    .. '<Tracks><Track id="0"><Name><![CDATA[Guitar]]></Name><GeneralMidi><Program>27</Program></GeneralMidi>'
    .. '<Properties><Property name="Tuning"><Pitches>40 45 50 55 59 64</Pitches></Property></Properties></Track></Tracks>'
    .. "<MasterBars>" .. table.concat(masters) .. "</MasterBars><Bars>" .. table.concat(bars) .. "</Bars><Voices>" .. table.concat(voices) .. "</Voices>"
    .. "<Beats>" .. table.concat(beats) .. "</Beats><Notes>" .. table.concat(notes) .. "</Notes>"
    .. '<Rhythms><Rhythm id="0"><NoteValue>Eighth</NoteValue></Rhythm><Rhythm id="1"><NoteValue>Whole</NoteValue></Rhythm></Rhythms></GPIF>\n'
end

-- A zip with one file in it that isn't packed. The plugin doesn't look at the check sum.
function M.guitar_pro()
  local path, name, data = t.folder .. "Keys.gp", "Content/score.gpif", score()
  local shared = string.pack("<I2I2I2I4I4I4I4I2", 20, 0, 0, 0, 0, #data, #data, #name)
  local first = "PK\3\4" .. shared .. "\0\0" .. name .. data
  local entry = "PK\1\2" .. string.pack("<I2", 20) .. shared .. ("\0"):rep(16) .. name
  local file = io.open(path, "wb")
  file:write(first, entry, "PK\5\6", string.pack("<I4I2I2I4I4I2", 0, 1, 1, #entry, #first, 0))
  file:close()
  return path
end

-- Pictures ---------------------------------------------------------------------------------

-- An item with a video processor on a track, from `at` on.
function M.add_picture(track, code, at, length)
  local item = reaper.AddMediaItemToTrack(track)
  reaper.SetMediaItemPosition(item, at, false)
  reaper.SetMediaItemLength(item, length, false)
  local take = reaper.AddTakeToMediaItem(item)
  local fx = reaper.TakeFX_AddByName(take, "Video processor", -1)
  t.ok(fx >= 0 and reaper.TakeFX_SetNamedConfigParm(take, fx, "VIDEO_CODE", code), "no video processor")
  return item
end

-- Renders some seconds with Windows' MP4 encoder.
function M.render_video(name, from, to, width, height)
  local format = t.run("Mercy Tracks").encode(string.pack("<c4i4i4i4i4i4i4i4fi4i4", " FMW", 0, 0, 8000, 0, 192, width, height, 30, 1, 95) .. "\0\0")
  reaper.GetSetProjectInfo(0, "RENDER_STARTPOS", from, true)
  reaper.GetSetProjectInfo(0, "RENDER_ENDPOS", to, true)
  return t.render(name, format, 0, ".mp4")
end

-- Stripes one after the other, which a blur makes grey, with a guitar playing the tab to them.
local STRIPES = [[
gfx_set(0, 0, 0, 1); gfx_fillrect(0, 0, project_w, project_h);
gfx_set(1, 1, 1, 1); x = 0;
loop(project_w / 8, gfx_fillrect(x, 0, 4, project_h); x += 8);
]]
M.WIDTH, M.HEIGHT, M.LENGTH, M.SPEED, M.START = 320, 180, 12.5, 0.8, 1

function M.video()
  local video = t.folder .. "renders/playing.mp4"
  if not reaper.file_exists(video) then
    local track = t.track("Made for the test")
    t.item(track, t.guitar("playing", M.LENGTH, M.notes(4, M.SPEED, M.START)))
    M.add_picture(t.track("Stripes"), STRIPES, 0, M.LENGTH)
    M.render_video("playing", 0, M.LENGTH, M.WIDTH, M.HEIGHT)
    while reaper.CountTracks(0) > 0 do reaper.DeleteTrack(reaper.GetTrack(0, 0)) end
  end
  return video
end

-- Copies the picture below it, at the size asked for, into memory that scripts can read.
local COPY = [[
//@gmem=MercyTest
colorspace = 'RGBA';
under = input_track(0);
under >= 0 ? (
  gfx_blit(under, 0);
  gmem[0] = project_w; gmem[1] = project_h; gmem[2] += 1;
  small = gfx_img_resize(small, gmem[3], gmem[4]);
  gfx_dest = small; gfx_blit(under, 0, 0, 0, gmem[3], gmem[4]); gfx_dest = -1;
  y = 0; at = 10;
  loop(gmem[4], x = 0;
    loop(gmem[3], gfx_getpixel(small, x, y, r, g, b); gmem[at] = (r + g + b) / 765; at += 1; x += 1);
    y += 1);
);
]]

-- How bright each point of the project's picture is at a time, from 0 to 1. A project with a size of
-- its own keeps that, and is only looked at in this one.
function M.look(at, width, height)
  reaper.gmem_attach("MercyTest")
  for i, value in ipairs{ 0, width, height } do reaper.gmem_write(1 + i, value) end
  reaper.InsertTrackAtIndex(0, false)
  local track = reaper.GetTrack(0, 0)
  M.add_picture(track, COPY, at - 1, 3)
  M.render_video("look", at, at + 0.1, width, height)
  reaper.DeleteTrack(track)
  t.ok(reaper.gmem_read(2) > 0, "there was no picture")
  local points = {}
  for i = 0, width * height - 1 do points[i] = reaper.gmem_read(10 + i) end
  local picture = { width = reaper.gmem_read(0), height = reaper.gmem_read(1) }
  -- The points of a part of it, given in shares of its size.
  local function each(left, top, right, bottom, visit)
    for y = math.floor(top * height), math.ceil(bottom * height) - 1 do
      for x = math.floor(left * width), math.ceil(right * width) - 1 do visit(points[y * width + x], x, y) end
    end
  end
  -- What share of a part is brighter than a level.
  function picture.bright(left, top, right, bottom, level)
    local count, all = 0, 0
    each(left, top, right, bottom, function(value) all = all + 1 if value > level then count = count + 1 end end)
    return count / all
  end
  -- How much neighbours differ in a part, which is little where it is blurred.
  function picture.contrast(left, top, right, bottom)
    local low, high = 1, 0
    each(left, top, right, bottom, function(value) low, high = math.min(low, value), math.max(high, value) end)
    return high - low
  end
  -- How often it goes from dark to bright and back along a line.
  function picture.edges(left, right, y)
    local count, before = 0, nil
    each(left, y, right, y + 1 / height, function(value)
      if before ~= nil and before ~= (value > 0.5) then count = count + 1 end
      before = value > 0.5
    end)
    return count
  end
  return picture
end

return M
end
