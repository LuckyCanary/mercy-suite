-- Drum Beats: drums as ordinary Reaper items, at the song's tempo.
--
-- Click a beat to loop it under the song, or build a song out of sections. Each section is an
-- item: move, copy, split, stretch or delete it as usual, and the drums fill its new length.
-- What an item plays is kept with it (P_EXT), so undo and saving are Reaper's own. Notes changed
-- by hand are left alone until another beat is chosen for that item.

local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local TEMPLATE = reaper.GetResourcePath() .. [[\TrackTemplates\MT Drums.RTrackTemplate]]
local EXT, TRACK = "DrumBeats", "Drum Beats"
local PLAYS, MADE, OLD = "P_EXT:drum_section", "P_EXT:drum_made", "P_EXT:drum_beat"
local PPQ = 960
local LOOP = "Beat"

local NOTE = { K = 36, S = 38, R = 37, H = 42, h = 44, O = 46, P = 65, C = 57, L = 49, D = 51, B = 53, N = 52, T = 48, M = 45, F = 41 }
local VELOCITY = { X = 118, x = 98, ["-"] = 74, o = 38, m = 92 }
local CYMBALS = "HhODLNB"
local ROWS = { "K", "S", "R", "H", "h", "O", "P", "C", "L", "D", "B", "N", "T", "M", "F" }
local LEVELS = { "Soft", "Normal", "Hard" }
local GAIN = { Soft = -22, Normal = 0, Hard = 9 }
local KINDS = {
  { name = "Intro", bars = 4, colour = { 74, 96, 140 } },
  { name = "Verse", bars = 8, colour = { 42, 110, 108 } },
  { name = "Build", bars = 4, colour = { 150, 118, 48 } },
  { name = "Chorus", bars = 8, colour = { 156, 72, 72 } },
  { name = "Bridge", bars = 8, colour = { 108, 82, 146 } },
  { name = "Break", bars = 4, colour = { 70, 104, 78 } },
  { name = "Stop", bars = 1, colour = { 84, 88, 98 } },
  { name = "Outro", bars = 4, colour = { 74, 96, 140 } },
}
local KIND = { [LOOP] = { name = LOOP, bars = 8, colour = { 42, 110, 108 } } }
for _, kind in ipairs(KINDS) do KIND[kind.name] = kind end
local SONGS = {
  { "Verse and chorus song", "Intro 4, Verse 8, Chorus 8, Verse 8, Chorus 8, Bridge 8, Chorus 8, Outro 4" },
  { "Build and drop", "Intro 8, Build 4, Chorus 16, Break 8, Build 4, Chorus 16, Outro 4" },
  { "12-bar blues", "Intro 4, Verse 12, Verse 12, Chorus 12, Verse 12, Outro 4" },
  { "Long jam", "Verse 16, Chorus 16, Verse 16, Chorus 16, Verse 16, Chorus 16" },
  { "Short demo", "Intro 2, Verse 4, Chorus 4, Outro 2" },
}

local library = dofile(HERE .. "Drum Beats Library.lua")
local beats, fills = library.beats, library.fills
local by_id = {}
for _, beat in ipairs(beats) do by_id[beat.id] = beat end

-- Beats to notes ---------------------------------------------------------------------------

local ALSO = { toms = "descent", descent = "toms", snare = "roll", roll = "snare", light = "tap", tap = "light", ["break"] = "chop", chop = "break", reggae = "tap", metal = "toms", triplet = "shuffle", quintuplet = "cascade", heartbeat = "cascade" }

-- The fills a beat offers: its own, and a second one.
local function fill_of(beat, number)
  if number == 2 then
    if type(beat.fill) == "string" then return fills[ALSO[beat.fill]] end
    local triplets = true
    for _, steps in pairs(beat.fill) do if #steps % (beat.beats * 4) == 0 then triplets = false end end
    return fills[triplets and "shuffle" or "descent"]
  end
  return type(beat.fill) == "string" and fills[beat.fill] or beat.fill
end

local function without(rows, letters)
  local kept = {}
  for row, steps in pairs(rows) do if not letters:find(row, 1, true) then kept[row] = steps end end
  return kept
end

local function with(rows, more)
  local all = {}
  for row, steps in pairs(rows) do all[row] = steps end
  for row, steps in pairs(more) do all[row] = steps end
  return all
end

-- How a beat divides a quarter note: 4, 3 for triplets or 5 for quintuplets.
local function division(beat)
  local steps = beat.a.K or beat.a.S or beat.a.H
  for _, per in ipairs { 3, 5 } do if #steps == beat.beats * per then return per end end
  return 4
end

-- A bar with a hit on every quarter note.
local function quarters(beat, letter)
  local per = division(beat)
  return (letter .. ("."):rep(per - 1)):rep(math.ceil(beat.beats)):sub(1, math.floor(beat.beats * per))
end

-- What each bar of a section plays: rows, and whether it starts with a crash.
local function bars_of(beat, kind, count)
  local list = {}
  local function verse(n)
    if n % 4 == 3 then return beat.a2 end
    return n % 2 == 1 and beat.alt or beat.a
  end
  local function chorus(n) return n % 4 == 3 and beat.b2 or beat.b end
  for n = 0, count - 1 do
    local bar = { rows = verse(n), crash = n % 8 == 0 }
    if kind == LOOP then
      bar.rows = n % 8 < 4 and verse(n) or chorus(n)
      bar.crash = n % 4 == 0
    elseif kind == "Chorus" then
      bar.rows, bar.crash = chorus(n), n % 4 == 0
    elseif kind == "Intro" then
      bar.crash = false
      if n < count / 2 then
        bar.rows = without(beat.a, "SRTMF")
        if next(bar.rows) == nil then bar.rows = { P = quarters(beat, "x") } end
      end
    elseif kind == "Build" then
      bar.crash, bar.build = false, true
    elseif kind == "Bridge" then
      -- Half-time on the ride, for beats in four; others keep their pattern on the ride.
      bar.rows = with(without(beat.a, CYMBALS), { D = quarters(beat, "X") })
      if beat.beats == 4 then
        local per = division(beat)
        local snare = ("."):rep(2 * per) .. (beat.soft and "x" or "X") .. ("."):rep(2 * per - 1)
        bar.rows = with(without(bar.rows, "SRTMF"), { [beat.soft and "R" or "S"] = snare })
      end
    elseif kind == "Break" then
      bar.crash = n == 0
      bar.rows = { P = quarters(beat, "-"), K = n < count / 2 and quarters(beat, "."):gsub("^.", "x") or beat.a.K }
    elseif kind == "Stop" then
      bar.rows, bar.crash = n == 0 and { K = "X" .. quarters(beat, "."):sub(2) } or {}, n == 0
    elseif kind == "Outro" and n == count - 1 and count > 1 then
      bar.rows, bar.crash = { K = "X" .. quarters(beat, "."):sub(2) }, true
    end
    list[#list + 1] = bar
  end
  return list
end

-- The same section always comes out the same.
local function noise(seed)
  local state = seed
  local function uniform()
    state = (state * 1103515245 + 12345) % 2147483648
    return state / 2147483648
  end
  return function() return uniform() + uniform() + uniform() + uniform() + uniform() + uniform() - 3 end
end

local function render(beat, kind, count, fill, level)
  local bar = beat.beats * PPQ
  local gain = GAIN[level] or 0
  local seed = count * 31 + fill
  for i = 1, #beat.id do seed = (seed * 33 + beat.id:byte(i)) % 1000003 end
  local random = noise(seed)
  local notes = {}
  local function hit(at, row, velocity)
    notes[#notes + 1] = { math.max(0, math.min(math.floor(at + 0.5), math.floor(count * bar) - 1)), NOTE[row], math.max(1, math.min(127, math.floor(velocity + gain + 0.5))) }
  end
  local function play(rows, start, length, from, to, crash)
    for _, row in ipairs(ROWS) do
      local steps = rows[row]
      if steps then
        local per = length / #steps
        local straight = #steps % (length / PPQ * 4) == 0
        for i = 0, #steps - 1 do
          local letter = steps:sub(i + 1, i + 1)
          local at = i * per
          if letter ~= "." and at >= from - 1 and at < to - 1 and not (crash and i == 0 and CYMBALS:find(row, 1, true)) then
            if straight and i % 2 == 1 then at = at + beat.swing * per end
            -- About 3 ms of human timing; the very first hit stays on the beat.
            if start + at > 0 then at = at + random() * 0.004 * beat.bpm / 60 * PPQ end
            hit(start + at, row, VELOCITY[letter] + random() * 6)
          end
        end
      end
    end
  end
  for n, this in ipairs(bars_of(beat, kind, count)) do
    local start = (n - 1) * bar
    local last_of_eight = kind == LOOP and n % 8 == 0
    local fills_here = fill > 0 and kind ~= "Stop" and kind ~= "Build"
      and (last_of_eight or kind ~= LOOP and kind ~= "Outro" and n == count or kind == "Outro" and n == count - 1)
    if this.build then
      -- Kick on every beat and a snare that gets denser and louder.
      local per = division(beat)
      for i = 0, math.floor(beat.beats * per) - 1 do
        local done = (n - 1 + i / (beat.beats * per)) / count
        local at = start + i * PPQ / per
        if i % per == 0 then hit(at, "K", 96 + 14 * done) end
        if done >= 0.5 or (per == 4 and i % 2 == 0) or (per ~= 4 and i % per == 0) or (per == 5 and i % 5 == 3) then hit(at, "S", 42 + 78 * done + random() * 4) end
      end
    elseif fills_here then
      local tail = fill_of(beat, fill)
      if tail == beat.fill then
        play(tail, start, bar, 0, bar, this.crash)
      else
        play(this.rows, start, bar, 0, bar - 2 * PPQ, this.crash)
        play(tail, start + bar - 2 * PPQ, 2 * PPQ, 0, 2 * PPQ)
      end
    else
      play(this.rows, start, bar, 0, bar, this.crash)
    end
    if this.crash then hit(start, "C", beat.soft and 70 or 112) end
  end
  -- One hit per drum at a time.
  table.sort(notes, function(a, b)
    if a[1] ~= b[1] then return a[1] < b[1] end
    if a[2] ~= b[2] then return a[2] < b[2] end
    return a[3] > b[3]
  end)
  local events, last = {}, {}
  for _, note in ipairs(notes) do
    local before = last[note[2]]
    if not before or note[1] - before.on >= 20 then
      if before then before.off = math.min(before.off, note[1] - 1) end
      local this = { on = note[1], off = math.min(note[1] + PPQ // 4, math.floor(count * bar)), pitch = note[2], velocity = note[3] }
      last[note[2]] = this
      events[#events + 1] = this
    end
  end
  return events, math.floor(count * bar)
end

local function source_chunk(events, ticks)
  local list = {}
  for _, note in ipairs(events) do
    list[#list + 1] = { note.on, 1, string.format("99 %02x %02x", note.pitch, note.velocity) }
    list[#list + 1] = { note.off, 0, string.format("89 %02x 00", note.pitch) }
  end
  table.sort(list, function(a, b)
    if a[1] ~= b[1] then return a[1] < b[1] end
    if a[2] ~= b[2] then return a[2] < b[2] end
    return a[3] < b[3]
  end)
  local lines, at = { "<SOURCE MIDI", "HASDATA 1 " .. PPQ .. " QN" }, 0
  for _, event in ipairs(list) do
    lines[#lines + 1] = "E " .. event[1] - at .. " " .. event[3]
    at = event[1]
  end
  lines[#lines + 1] = "E " .. ticks - at .. " b0 7b 00"
  lines[#lines + 1] = ">"
  return table.concat(lines, "\n")
end

-- Items ------------------------------------------------------------------------------------

local function ext(item, key, value)
  local _, text = reaper.GetSetMediaItemInfo_String(item, key, value or "", value ~= nil)
  return text
end

local function to_qn(time) return reaper.TimeMap2_timeToQN(0, time) end
local function to_time(qn) return reaper.TimeMap2_QNToTime(0, qn) end

local function read_section(item)
  local kind, fill, level, id = ext(item, PLAYS):match("^(%a+);(%d);(%a+);(.*)$")
  if not kind then
    -- Items of the first version, which could only loop a beat.
    id = ext(item, OLD)
    if id == "" then return nil end
    kind, fill, level = LOOP, "1", "Normal"
  end
  local beat = by_id[id]
  if not beat or not KIND[kind] then return nil end
  local start = reaper.GetMediaItemInfo_Value(item, "D_POSITION")
  local from = to_qn(start)
  local to = to_qn(start + reaper.GetMediaItemInfo_Value(item, "D_LENGTH"))
  return { item = item, kind = kind, fill = tonumber(fill), level = level, beat = beat, from = from, to = to, bars = math.max(1, math.ceil((to - from) / beat.beats - 0.02)) }
end

local function place(item, from, to)
  local start = to_time(from)
  reaper.SetMediaItemInfo_Value(item, "D_POSITION", start)
  reaper.SetMediaItemInfo_Value(item, "D_LENGTH", to_time(to) - start)
end

local function hash_of(item)
  local take = reaper.GetActiveTake(item)
  if not take or not reaper.TakeIsMIDI(take) then return "" end
  local _, hash = reaper.MIDI_GetHash(take, false, "")
  return hash
end

local function length_key(section) return string.format("%.2f", section.to - section.from) end

-- Writes the notes of a section into its item, from section.from to section.to.
local function write(section)
  local is_loop = section.kind == LOOP
  local events, ticks = render(section.beat, section.kind, is_loop and 8 or section.bars, section.fill, section.level)
  local selected = reaper.IsMediaItemSelected(section.item)
  local colour = KIND[section.kind].colour
  local name = is_loop and section.beat.name or section.kind .. ": " .. section.beat.name
  local chunk = table.concat({ "<ITEM", "POSITION 0", "LENGTH 1", "LOOP 1", "IGUID " .. reaper.genGuid(), 'NAME "' .. name .. '"', "GUID " .. reaper.genGuid(), source_chunk(events, ticks), ">" }, "\n")
  if not reaper.SetItemStateChunk(section.item, chunk, false) then return false end
  reaper.SetMediaItemInfo_Value(section.item, "C_BEATATTACHMODE", 1)
  reaper.SetMediaItemInfo_Value(section.item, "I_CUSTOMCOLOR", reaper.ColorToNative(table.unpack(colour)) | 0x1000000)
  place(section.item, section.from, section.to)
  reaper.SetMediaItemSelected(section.item, selected)
  ext(section.item, PLAYS, table.concat({ section.kind, section.fill, section.level, section.beat.id }, ";"))
  ext(section.item, MADE, length_key(section) .. ";" .. hash_of(section.item))
  return true
end

-- Everything below works on this picture of the project; it is read again after each change.
local song = { sections = {} }

-- The beats' track: the one in use, else an empty one with a kit. A track with anything else on
-- it is left alone.
local function read_song()
  song = { sections = {} }
  local spare = {}
  for t = 0, reaper.CountTracks(0) - 1 do
    local track = reaper.GetTrack(0, t)
    local sections, foreign = {}, false
    for i = 0, reaper.CountTrackMediaItems(track) - 1 do
      local section = read_section(reaper.GetTrackMediaItem(track, i))
      if section then sections[#sections + 1] = section else foreign = true end
    end
    if #sections > 0 then
      song.track, song.sections = track, sections
      table.sort(sections, function(a, b) return a.from < b.from end)
      return
    end
    local _, name = reaper.GetTrackName(track)
    if not foreign and reaper.TrackFX_GetInstrument(track) >= 0 then spare[name] = spare[name] or track end
  end
  song.track = spare[TRACK] or spare["MT Drums"]
end

local function make_track()
  local file = io.open(TEMPLATE, "rb")
  if not file then return nil end
  local template = file:read("a"):gsub("\r", "")
  file:close()
  local function fresh(key) return key .. reaper.genGuid() end
  template = template:gsub("(TRACKID ){[^}]*}", fresh):gsub("(FXID ){[^}]*}", fresh)
  local index = reaper.CountTracks(0)
  reaper.InsertTrackAtIndex(index, false)
  local track = reaper.GetTrack(0, index)
  reaper.SetTrackStateChunk(track, template, false)
  reaper.GetSetMediaTrackInfo_String(track, "P_NAME", TRACK, true)
  reaper.TrackFX_Show(track, 0, 3)
  return track
end

local function selected()
  local list = {}
  for _, section in ipairs(song.sections) do if reaper.IsMediaItemSelected(section.item) then list[#list + 1] = section end end
  return list
end

local function is_loop() return #song.sections == 0 or #song.sections == 1 and song.sections[1].kind == LOOP end

-- The beat most of the song uses.
local function main_beat()
  local bars, best = {}, nil
  for _, section in ipairs(song.sections) do
    bars[section.beat] = (bars[section.beat] or 0) + section.bars
    if not best or bars[section.beat] > bars[best] then best = section.beat end
  end
  return best
end

local message = ""
local function recording() return reaper.GetPlayState() & 4 == 4 end

-- Runs a change as one undo step.
local function change(name, action)
  if recording() then message = "Recording: stop first, then change the drums." return end
  message = ""
  read_song()
  reaper.Undo_BeginBlock()
  reaper.PreventUIRefresh(1)
  song.track = song.track or make_track()
  local ok, problem = true, nil
  if song.track then ok, problem = pcall(action) else message = "The drum kit's track template is missing." end
  reaper.PreventUIRefresh(-1)
  reaper.UpdateArrange()
  reaper.Undo_EndBlock(name, 1 | 4)
  read_song()
  if not ok then message = "That didn't work: " .. tostring(problem) end
end

local function new_section(kind, beat, from, bars)
  local section = { item = reaper.AddMediaItemToTrack(song.track), kind = kind, fill = 1, level = kind == "Intro" and "Soft" or "Normal", beat = beat, from = from, to = from + bars * beat.beats, bars = bars }
  if not write(section) then
    reaper.DeleteTrackMediaItem(song.track, section.item)
    error("the item couldn't be written")
  end
  return section
end

local function clear()
  for _, section in ipairs(song.sections) do reaper.DeleteTrackMediaItem(song.track, section.item) end
  song.sections = {}
end

local function select_only(section)
  reaper.SelectAllMediaItems(0, false)
  reaper.SetMediaItemSelected(section.item, true)
end

-- A looped beat runs to the end of the other tracks, and for at least 128 bars of four.
local function loop_beat(beat)
  local last = 0
  for i = 0, reaper.CountMediaItems(0) - 1 do
    local item = reaper.GetMediaItem(0, i)
    if reaper.GetMediaItem_Track(item) ~= song.track then
      last = math.max(last, reaper.GetMediaItemInfo_Value(item, "D_POSITION") + reaper.GetMediaItemInfo_Value(item, "D_LENGTH"))
    end
  end
  local eight = 8 * beat.beats
  clear()
  new_section(LOOP, beat, 0, 8 * math.ceil(math.max(512, to_qn(last)) / eight - 1e-6))
end

-- Moves the sections from `index` on by `by` quarter notes.
local function shift(index, by)
  for i = index, #song.sections do
    local section = song.sections[i]
    section.from, section.to = section.from + by, section.to + by
    place(section.item, section.from, section.to)
  end
end

local function index_of(wanted)
  for i, section in ipairs(song.sections) do if section.item == wanted.item then return i end end
end

-- Changes a section's length. What follows keeps its distance.
local function resize(section, bars)
  local by = bars * section.beat.beats - (section.to - section.from)
  section.bars, section.to = bars, section.to + by
  shift(index_of(section) + 1, by)
end

local function choose(beat, play)
  change("Drum beat: " .. beat.name, function()
    local chosen = selected()
    if is_loop() then
      loop_beat(beat)
    else
      local main = main_beat()
      for _, section in ipairs(#chosen > 0 and chosen or song.sections) do
        if #chosen > 0 or section.beat == main then
          section.beat = beat
          resize(section, section.bars)
          write(section)
        end
      end
    end
  end)
  if play and message == "" and reaper.GetPlayState() & 1 == 0 then
    local first = not is_loop() and selected()[1]
    if first then reaper.SetEditCurPos(to_time(first.from), true, false) end
    reaper.OnPlayButton()
  end
end

local function add_section(kind)
  change("Add drum section: " .. kind.name, function()
    local beat = main_beat() or by_id["Rock - Straight Rock - 120 BPM"]
    if is_loop() then clear() end
    local chosen = selected()
    local after = chosen[#chosen] or song.sections[#song.sections]
    local from, index = after and after.to or 0, after and index_of(after) + 1 or 1
    if after then beat = after.beat end
    local length = kind.bars * beat.beats
    local following = song.sections[index]
    if following then shift(index, math.max(0, from + length - following.from)) end
    select_only(new_section(kind.name, beat, from, kind.bars))
  end)
end

local function make_song(plan)
  change("Drum song", function()
    local beat = main_beat() or by_id["Rock - Straight Rock - 120 BPM"]
    clear()
    local from = 0
    for kind, bars in plan:gmatch("(%a+) (%d+)") do
      from = new_section(kind, beat, from, tonumber(bars)).to
    end
  end)
end

local function edit(name, action)
  change(name, function()
    for _, section in ipairs(selected()) do action(section) write(section) end
  end)
end

-- Fills items that were stretched, split or cut in Reaper. This makes no undo step of its own:
-- one would come back after every undo.
local function follow()
  if recording() then return end
  local changed = false
  for _, section in ipairs(song.sections) do
    local length, hash = ext(section.item, MADE):match("^([^;]*);(.*)$")
    if section.kind ~= LOOP and length and length ~= length_key(section) and hash == hash_of(section.item) then
      write(section)
      changed = true
    end
  end
  if changed then reaper.UpdateArrange() read_song() end
end

local function tempo() return reaper.TimeMap_GetDividedBpmAtTime(reaper.GetCursorPosition()) end

local function set_tempo(bpm)
  if recording() then message = "Recording: stop first, then change the tempo." return end
  for i = 0, reaper.CountMediaItems(0) - 1 do
    if reaper.GetMediaItem_Track(reaper.GetMediaItem(0, i)) ~= song.track then
      if reaper.MB("This song already has recordings. Changing its tempo can stretch or move them.\n\nChange the tempo anyway?", TRACK, 4) ~= 6 then return end
      break
    end
  end
  reaper.SetCurrentBPM(0, bpm, true)
end

local ALL, FITS = "All beats", "Fits my tempo"
local families = { FITS, ALL }
do
  local seen = {}
  for _, beat in ipairs(beats) do
    if not seen[beat.family] then seen[beat.family] = true families[#families + 1] = beat.family end
  end
  table.sort(families, function(a, b)
    local function rank(name) return name == FITS and 0 or name == ALL and 1 or name == "Odd Time" and 3 or 2 end
    if rank(a) ~= rank(b) then return rank(a) < rank(b) end
    return a < b
  end)
end

local function distance(beat, bpm) return math.abs(math.log(beat.bpm / bpm)) end

local function listed(family)
  local list, bpm = {}, tempo()
  for _, beat in ipairs(beats) do
    if family == ALL or family == beat.family or family == FITS and distance(beat, bpm) < math.log(1.12) then list[#list + 1] = beat end
  end
  table.sort(list, function(a, b)
    if family == FITS and distance(a, bpm) ~= distance(b, bpm) then return distance(a, bpm) < distance(b, bpm) end
    if a.family ~= b.family then return a.family < b.family end
    return a.name < b.name
  end)
  return list
end

if drum_beats_test then
  return {
    beats = beats, kinds = KINDS, songs = SONGS, families = families, listed = listed, render = render, choose = choose, add_section = add_section,
    make_song = make_song, edit = edit, resize = resize, follow = function() read_song() follow() end, set_tempo = set_tempo,
    song = function() read_song() return song end, message = function() return message end,
  }
end

-- Window -----------------------------------------------------------------------------------

local me = reaper.genGuid()
local family = reaper.GetExtState(EXT, "family")
if not (" " .. table.concat(families, " ")):find(" " .. family, 1, true) or family == "" then family = ALL end
local scroll, scale, clicked, down, pressed_on = 0, 1, nil, false, nil
local state_seen, project_seen

local function colour(r, g, b, a) gfx.set(r / 255, g / 255, b / 255, a or 1) end
local function font(size, bold) gfx.setfont(1, "Segoe UI", math.floor(size * scale + 0.5), bold and 98 or 0) end
local function inside(x, y, w, h)
  return gfx.mouse_x >= x and gfx.mouse_x < x + w and gfx.mouse_y >= y and gfx.mouse_y < y + h
end
local function text(label, x, y, w, h, flags)
  gfx.x, gfx.y = x, y
  gfx.drawstr(label, flags or 5, x + w, y + h)
end
local function area(id, x, y, w, h)
  if clicked == "down" and inside(x, y, w, h) then pressed_on = id end
  return clicked == "up" and pressed_on == id and inside(x, y, w, h)
end
local function button(id, label, x, y, w, h, tint, off)
  local over = inside(x, y, w, h) and not off
  if off then colour(35, 38, 46) elseif tint then colour(tint[1] + (over and 20 or 0), tint[2] + (over and 20 or 0), tint[3] + (over and 20 or 0)) elseif over then colour(62, 68, 82) else colour(46, 50, 61) end
  gfx.rect(x, y, w, h)
  if off then colour(110, 114, 124) else colour(236, 238, 243) end
  font(14)
  text(label, x, y, w, h)
  return area(id, x, y, w, h) and not off
end
local TEAL = { 42, 110, 108 }

local function describe(chosen)
  if is_loop() then return #song.sections == 0 and "Click a beat to start." or "One looped beat. Add sections below to build a song." end
  if #chosen == 0 then return "A click changes the whole song. Select a section in Reaper to change just that one." end
  if #chosen == 1 then return "Changing: " .. chosen[1].kind .. ", " .. chosen[1].beat.name end
  return "Changing: " .. #chosen .. " sections"
end

local function draw()
  local s, w, h, pad = scale, gfx.w, gfx.h, 10 * scale
  colour(27, 29, 36) gfx.rect(0, 0, w, h)
  local chosen = not is_loop() and selected() or {}
  local bpm = tempo()
  local playing_beat = chosen[1] and chosen[1].beat or main_beat()

  -- What a click changes, and the kit and tempo, which Reaper has no quick button for.
  local y, bh, gap = pad, 28 * s, 5 * s
  local label = playing_beat and "Use " .. playing_beat.bpm .. " BPM" or "Use beat's BPM"
  local same = not playing_beat or math.abs(playing_beat.bpm - bpm) < 0.05
  if button("bpm", label, w - pad - 200 * s, y, 110 * s, bh, nil, same or reaper.CountTempoTimeSigMarkers(0) > 0) then set_tempo(playing_beat.bpm) end
  if button("kit", "Drum kit", w - pad - 85 * s, y, 85 * s, bh, nil, not song.track) then
    reaper.TrackFX_Show(song.track, math.max(0, reaper.TrackFX_GetInstrument(song.track)), 3)
  end
  colour(214, 218, 226) font(14)
  text(message ~= "" and message or describe(chosen), pad, y, w - 2 * pad - 210 * s, bh, 4)

  -- Sections to add, or the ones selected.
  y = y + bh + gap
  local each = (w - 2 * pad - 8 * gap) / 9
  if button("song", "Song...", pad, y, each, bh, TEAL) then
    local menu = {}
    for i, plan in ipairs(SONGS) do menu[i] = plan[1] end
    gfx.x, gfx.y = pad, y + bh
    local pick = gfx.showmenu(table.concat(menu, "|") .. "||One looped beat")
    if SONGS[pick] then make_song(SONGS[pick][2])
    elseif pick == #SONGS + 1 then change("One drum beat", function() loop_beat(main_beat() or by_id["Rock - Straight Rock - 120 BPM"]) end) end
    down, clicked, pressed_on = false, nil, nil
  end
  for i, kind in ipairs(KINDS) do
    if button("add " .. kind.name, "+ " .. kind.name, pad + i * (each + gap), y, each, bh, kind.colour) then add_section(kind) end
  end
  y = y + bh + gap
  if #chosen > 0 then
    local first = chosen[1]
    colour(236, 238, 243) font(14, true)
    local x = pad
    if button("less", "-", x, y, 28 * s, bh, nil, first.bars <= 1) then edit("Drum section length", function(section) resize(section, math.max(1, section.bars - (section.bars > 4 and 4 or 1))) end) end
    colour(236, 238, 243) font(14, true)
    text(first.bars .. (first.bars == 1 and " bar" or " bars"), x + 28 * s, y, 66 * s, bh)
    if button("more", "+", x + 94 * s, y, 28 * s, bh) then edit("Drum section length", function(section) resize(section, section.bars + (section.bars >= 4 and 4 or 1)) end) end
    x = x + 136 * s
    local no_fill = first.kind == "Stop" or first.kind == "Build"
    if button("fill", first.fill == 0 and "No fill" or "Fill " .. first.fill, x, y, 80 * s, bh, nil, no_fill) then
      local to = (first.fill + 1) % 3
      edit("Drum fill", function(section) section.fill = to end)
    end
    if button("level", first.level, x + 85 * s, y, 80 * s, bh) then
      local to = LEVELS[1]
      for i, level in ipairs(LEVELS) do if level == first.level then to = LEVELS[i % #LEVELS + 1] end end
      edit("Drum loudness", function(section) section.level = to end)
    end
    y = y + bh + gap
  end

  -- Families on the left, beats on the right.
  y = y + gap
  local bottom = h - 26 * s
  local side = 118 * s
  local line = math.min(28 * s, (bottom - y) / #families)
  for i, name in ipairs(families) do
    local at = y + (i - 1) * line
    if name == family then colour(table.unpack(TEAL)) gfx.rect(pad, at, side, line - 2) elseif inside(pad, at, side, line - 2) then colour(46, 50, 61) gfx.rect(pad, at, side, line - 2) end
    colour(236, 238, 243) font(14)
    text(name, pad + 8 * s, at, side - 8 * s, line - 2, 4)
    if area("family " .. name, pad, at, side, line - 2) then family, scroll = name, 0 reaper.SetExtState(EXT, "family", name, true) end
  end
  local list = listed(family)
  local left, right = pad + side + gap, w - pad
  local columns = math.max(1, math.min(5, math.floor((right - left) / (160 * s))))
  local cw, ch = (right - left - gap * (columns - 1)) / columns, 42 * s
  local full = math.ceil(#list / columns) * (ch + gap) - gap
  local limit = math.max(0, full - (bottom - y))
  if gfx.mouse_wheel ~= 0 then
    scroll = scroll - gfx.mouse_wheel / 120 * (ch + gap)
    gfx.mouse_wheel = 0
  end
  -- Whole rows, so that nothing is drawn over the buttons above.
  scroll = math.max(0, math.min(math.ceil(limit / (ch + gap)) * (ch + gap), math.floor(scroll / (ch + gap) + 0.5) * (ch + gap)))
  local in_view = gfx.mouse_y >= y and gfx.mouse_y < bottom
  local pick
  for i, beat in ipairs(list) do
    local bx = left + ((i - 1) % columns) * (cw + gap)
    local by = y + ((i - 1) // columns) * (ch + gap) - scroll
    if by > y - 1 and by < bottom then
      local over = in_view and inside(bx, by, cw, ch)
      if beat == playing_beat then colour(table.unpack(TEAL)) elseif over then colour(62, 68, 82) else colour(40, 44, 54) end
      gfx.rect(bx, by, cw, ch)
      -- Beats made for a tempo near the song's stay bright; stretched ones are dimmer.
      colour(236, 238, 243, (beat == playing_beat or over or distance(beat, bpm) < math.log(1.2)) and 1 or 0.6)
      font(14, true) text(beat.name, bx + 8 * s, by + 3 * s, cw - 10 * s, ch / 2 - 2 * s, 4)
      font(12) text(beat.style .. ", " .. beat.bpm, bx + 8 * s, by + ch / 2, cw - 10 * s, ch / 2 - 4 * s, 4)
      if in_view and area(beat.id, bx, by, cw, ch) then pick = beat end
    end
  end
  -- Covers what the list draws past its ends.
  colour(27, 29, 36) gfx.rect(left, bottom, right - left + pad, h - bottom)
  if limit > 0 then
    colour(90, 96, 112)
    local part = (bottom - y) / (full + ch)
    gfx.rect(w - 6 * s, y + scroll * part, 3 * s, (bottom - y) * part)
  end
  colour(150, 155, 168) font(12)
  text("Arrows step through beats, Space plays. No sound? Click START in the drum kit.", pad, bottom + 4 * s, w - 2 * pad, 18 * s, 4)
  if pick then choose(pick, true) end
  return list, playing_beat
end

local function step(list, beat, by)
  local at = 0
  for i, other in ipairs(list) do if other == beat then at = i end end
  if at == 0 then at = by > 0 and 0 or 1 end
  choose(list[(at - 1 + by) % #list + 1], true)
end

local function save_window()
  reaper.SetExtState(EXT, "window2", string.format("%d %d %d %d %d", gfx.dock(-1, 0, 0, 0, 0)), true)
end

local function loop()
  scale = math.max(1, gfx.ext_retina)
  local held = gfx.mouse_cap & 1 == 1
  clicked = held and not down and "down" or not held and down and "up" or nil
  if clicked == "down" then pressed_on = nil end
  down = held
  local project, state = reaper.EnumProjects(-1), reaper.GetProjectStateChangeCount(0)
  if state ~= state_seen or project ~= project_seen then
    read_song()
    follow()
    state_seen, project_seen = reaper.GetProjectStateChangeCount(0), project
  end
  for _, section in ipairs(song.sections) do
    if not reaper.ValidatePtr2(0, section.item, "MediaItem*") then read_song() break end
  end
  if song.track and not reaper.ValidatePtr2(0, song.track, "MediaTrack*") then read_song() end
  local list, beat = draw()
  gfx.update()
  local key = gfx.getchar()
  if key == -1 or key == 27 or reaper.GetExtState(EXT, "owner") ~= me then return end
  if key == 32 then
    if not recording() then if reaper.GetPlayState() & 1 == 1 then reaper.OnStopButton() else reaper.OnPlayButton() end end
  elseif key == 26 then reaper.Undo_DoUndo2(0)
  elseif #list > 0 and (key == 30064 or key == 1818584692) then step(list, beat, -1)
  elseif #list > 0 and (key == 1685026670 or key == 1919379572) then step(list, beat, 1)
  end
  reaper.defer(loop)
end

local _, _, action_section, command = reaper.get_action_context()
local function light(on)
  reaper.SetToggleCommandState(action_section, command, on)
  reaper.RefreshToolbar2(action_section, command)
end

local function open()
  local dock, x, y, w, h = reaper.GetExtState(EXT, "window2"):match("(%-?%d+) (%-?%d+) (%-?%d+) (%d+) (%d+)")
  gfx.ext_retina = 1
  gfx.init(TRACK, tonumber(w) or 760, tonumber(h) or 620, tonumber(dock) or 0, tonumber(x) or 200, tonumber(y) or 120)
  reaper.SetExtState(EXT, "open", me, false)
  light(1)
  reaper.atexit(function()
    save_window()
    gfx.quit()
    reaper.SetExtState(EXT, "open", "", false)
    if reaper.GetExtState(EXT, "owner") == me then light(0) end
  end)
  loop()
end

-- Running the script again replaces the open window, which brings it to the front. The open one
-- saves its place and closes first.
reaper.SetExtState(EXT, "owner", me, false)
local asked = reaper.time_precise()
local function wait()
  if reaper.GetExtState(EXT, "open") == "" or reaper.time_precise() - asked > 0.5 then open() else reaper.defer(wait) end
end
wait()
