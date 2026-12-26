-- The part of Play Along.lua that needs no window and no project: reading tabs, and comparing what
-- was heard with what the tab says.

local M = {}

-- Reading ----------------------------------------------------------------------------------

local ESCAPES = { n = "\n", t = "\t", r = "", b = "", f = "" }

local function from_json(text)
  local value
  local function after(at) return text:find("[^%s,:]", at) end
  local function string_at(at)
    local finish = at
    repeat finish = text:find('"', finish + 1, true) until #text:sub(at, finish - 1):match("\\*$") % 2 == 0
    local found = text:sub(at + 1, finish - 1)
    if found:find("\\", 1, true) then
      found = found:gsub("\\u(%x%x%x%x)", function(hex) return utf8.char(tonumber(hex, 16)) end)
        :gsub("\\(.)", function(letter) return ESCAPES[letter] or letter end)
    end
    return found, finish + 1
  end
  function value(at)
    at = after(at)
    local first = text:sub(at, at)
    if first == '"' then return string_at(at) end
    if first == "{" or first == "[" then
      local all, closing = {}, first == "{" and "}" or "]"
      at = after(at + 1)
      while text:sub(at, at) ~= closing do
        local key = #all + 1
        if first == "{" then key, at = string_at(at) end
        all[key], at = value(at)
        at = after(at)
      end
      return all, at + 1
    end
    local word = text:match("^[%w%+%-%.]+", at)
    return tonumber(word) or word == "true", at + #word
  end
  return (value(1))
end

local function read(path)
  local file = io.open(path, "rb")
  if not file then return nil end
  local text = file:read("a")
  file:close()
  return text
end

-- The songs of a folder, by name, each with its parts. Nothing if the folder has no list.
function M.songs(folder)
  local text = read(folder .. "/manifest.json")
  local ok, list = pcall(from_json, text or "")
  if not ok or type(list) ~= "table" or not list.items then return nil end
  local songs, by_file = {}, {}
  for _, item in ipairs(list.items) do
    local song = by_file[item.source_file]
    if not song then
      local file = item.source_file:match("([^\\/]*)$")
      song = { name = file:gsub("%.%w+$", ""), file = file, parts = {} }
      by_file[item.source_file] = song
      songs[#songs + 1] = song
    end
    song.parts[#song.parts + 1] = { name = item.track_name, target = item.target, path = folder .. "/" .. item.target }
  end
  table.sort(songs, function(a, b) return a.name:lower() < b.name:lower() end)
  return songs
end

-- The parts of a Guitar Pro file as the plugin's `read_tab` writes it, guitars first. Their notes stay
-- in the text until they are needed. Drums, and parts without notes, are left out.
function M.parts(text, path)
  local file, parts = { text = text, tempos = {}, bars = {} }, {}
  for at, bpm in text:gmatch("\ntempo\t([%d%.]+)\t([%d%.]+)") do file.tempos[#file.tempos + 1] = { at = tonumber(at), bpm = tonumber(bpm) } end
  for at, count, unit in text:gmatch("\nbar\t([%d%.]+)\t(%d+)\t(%d+)") do
    file.bars[#file.bars + 1] = { at = tonumber(at), length = count * 4 / unit, count = tonumber(count), unit = tonumber(unit) }
  end
  file.sections = {}
  for at, words in text:gmatch("\nsection\t([%d%.]+)\t([^\n]*)") do file.sections[#file.sections + 1] = { at = tonumber(at), words = words } end
  local index = 0
  for kind, capo, notes, strings, name, at in text:gmatch("\ntrack\t(%a+)\t%-?%d+\t(%d+)\t(%d+)\t([%d ]*)\t([^\n]*)()") do
    index = index + 1
    if kind ~= "drums" and tonumber(notes) > 0 then
      parts[#parts + 1] = {
        name = name ~= "" and name or "Track " .. index, kind = kind, capo = tonumber(capo), index = index,
        tuning = strings, target = path .. "#" .. index, file = file, at = at + 1, count = tonumber(notes),
      }
    end
  end
  local order = { guitar = 1, bass = 2, other = 3 }
  table.sort(parts, function(a, b)
    local one, other = order[a.kind], order[b.kind]
    return one < other or one == other and a.index < b.index
  end)
  return parts
end

local function load_from_file(from)
  local part = { strings = {}, capo = from.capo, tempos = from.file.tempos, bars = {}, notes = {}, graces = {}, sections = from.file.sections, texts = {} }
  for open in from.tuning:gmatch("%d+") do part.strings[#part.strings + 1] = tonumber(open) + from.capo end
  for i, bar in ipairs(from.file.bars) do
    part.bars[i] = { at = bar.at, length = bar.length, count = bar.count, unit = bar.unit, notes = 0 }
  end
  local seen, left = {}, from.count
  local line = "([%d%.]+)\t([%d%.]+)\t(%d+)\t(%d+)\t(%d+)\t(%d+)\t([^\n]*)\n"
  for at, till, bar, string, fret, pitch, names in from.file.text:gmatch(line, from.at) do
    if left == 0 then break end
    left = left - 1
    local marks = {}
    for name in names:gmatch("%S+") do marks[name] = true end
    local note = {
      at = tonumber(at), till = tonumber(till), bar = tonumber(bar), pitch = tonumber(pitch),
      string = tonumber(string), fret = tonumber(fret), marks = marks,
    }
    -- Two voices can write the same note.
    local key = at .. " " .. string
    if marks.grace then part.graces[#part.graces + 1] = note
    elseif not seen[key] then
      seen[key] = true
      part.bars[note.bar].notes = part.bars[note.bar].notes + 1
      part.notes[#part.notes + 1] = note
    end
  end
  -- What is written over the tab comes after the notes.
  local ends = from.file.text:find("\ntrack\t", from.at, true) or #from.file.text
  for at, words in from.file.text:sub(from.at, ends):gmatch("\ntext\t([%d%.]+)\t([^\n]*)") do
    part.texts[#part.texts + 1] = { at = tonumber(at), words = words }
  end
  return #part.notes > 0 and part or nil
end

-- The one place that knows the files. A part has `strings` from the lowest, as they sound with the
-- `capo`, `tempos` and `bars` in quarters from the start of the song, `notes` with string 1 as the
-- highest, `graces`, short notes before others, which aren't compared, and `sections` and `texts` with
-- their `words`, which only files have.
function M.load(from)
  if from.file then return load_from_file(from) end
  local ok, tab = pcall(from_json, read(from.path) or "")
  if not ok or type(tab) ~= "table" or not tab.notes or #tab.notes == 0 then return nil end
  local part = { strings = {}, capo = 0, tempos = {}, bars = {}, notes = {}, graces = {}, sections = {}, texts = {} }
  for i = #tab.tuning, 1, -1 do part.strings[#part.strings + 1] = tab.tuning[i] end
  -- The files count quarters from one.
  for i, tempo in ipairs(tab.tempos) do part.tempos[i] = { at = math.max(0, tempo.quarter - 1), bpm = tempo.bpm } end
  local signatures, last = {}, 0
  for _, signature in ipairs(tab.time_signatures) do signatures[signature.measure] = signature end
  for _, note in ipairs(tab.notes) do last = math.max(last, note.metadata.measure) end
  local at, now = 0, tab.time_signatures[1]
  for number = 1, last do
    now = signatures[number] or now
    local length = now.numerator * 4 / now.denominator
    part.bars[number] = { at = at, length = length, count = now.numerator, unit = now.denominator, notes = 0 }
    at = at + length
  end
  local seen = {}
  for _, note in ipairs(tab.notes) do
    local from, bar = note.metadata.onset_quarter - 1, part.bars[note.metadata.measure]
    local key = string.format("%.3f %d", from, note.string)
    -- Two voices can write the same note, and a few notes are written past the end of their bar.
    if not seen[key] and from < bar.at + bar.length - 0.001 then
      seen[key] = true
      bar.notes = bar.notes + 1
      local marks = {}
      for _, name in ipairs(note.metadata.techniques) do marks[name] = true end
      part.notes[#part.notes + 1] = {
        at = from, till = note.metadata.offset_quarter - 1, bar = note.metadata.measure,
        pitch = note.midi_pitch, string = note.string, fret = note.fret, marks = marks,
      }
    end
  end
  table.sort(part.notes, function(a, b) return a.at < b.at or a.at == b.at and a.string > b.string end)
  return part
end

-- Seconds from the start of the song, at a speed of 1.
local function seconds(part, quarter)
  local sum = 0
  for i, tempo in ipairs(part.tempos) do
    local till = part.tempos[i + 1] and part.tempos[i + 1].at or math.huge
    if quarter > tempo.at then sum = sum + (math.min(quarter, till) - tempo.at) * 60 / tempo.bpm end
  end
  return sum
end

local function bpm_at(part, quarter)
  local bpm = part.tempos[1].bpm
  for _, tempo in ipairs(part.tempos) do if tempo.at <= quarter + 0.001 then bpm = tempo.bpm end end
  return bpm
end

-- Some bars of a part, in seconds from the start of the first one, at the speed to play them.
function M.section(part, first, last, speed)
  local start = seconds(part, part.bars[first].at)
  local function time(quarter) return (seconds(part, quarter) - start) / speed end
  local section = { first = first, last = last, speed = speed, strings = part.strings, capo = part.capo, bars = {}, notes = {}, graces = {}, tempos = {} }
  for number = first, last do
    local bar = part.bars[number]
    local new = { number = number, from = time(bar.at), to = time(bar.at + bar.length), count = bar.count, unit = bar.unit, length = bar.length }
    section.bars[#section.bars + 1] = new
    local bpm = bpm_at(part, bar.at)
    section.tempos[#section.tempos + 1] = { bar = #section.bars, quarter = 0, bpm = bpm * speed, count = bar.count, unit = bar.unit }
    for _, tempo in ipairs(part.tempos) do
      if tempo.at > bar.at + 0.001 and tempo.at < bar.at + bar.length - 0.001 then
        section.tempos[#section.tempos + 1] = { bar = #section.bars, quarter = tempo.at - bar.at, bpm = tempo.bpm * speed }
      end
    end
  end
  section.length = section.bars[#section.bars].to
  -- A bar to get ready in, before each pass.
  section.lead = section.bars[1].length * 60 / section.tempos[1].bpm
  local function add(notes, to)
    for _, note in ipairs(notes) do
      if note.bar >= first and note.bar <= last then
        to[#to + 1] = {
          from = time(note.at), to = math.min(time(note.till), section.length), bar = note.bar - first + 1,
          pitch = note.pitch, string = note.string, fret = note.fret, marks = note.marks,
        }
      end
    end
  end
  add(part.notes, section.notes)
  add(part.graces, section.graces)
  return section
end

-- Comparing --------------------------------------------------------------------------------

local CLOSE, SHIFT = 0.08, 0.2
local OPEN_COST, GUESS_COST, SWITCH_COST = 1, 0.1, 1.5
-- Semitones from a note to its overtones, with which another note can be hidden or made up.
local OVERTONES = { [12] = true, [19] = true, [24] = true, [28] = true, [31] = true }

-- How much later than the tab the whole pass was played.
local function shift_of(notes, heard, speed)
  local width, votes = 0.03 / speed, {}
  for _, note in ipairs(notes) do
    for _, sound in ipairs(heard) do
      local late = sound.from - note.from
      if sound.pitch == note.pitch and math.abs(late) <= SHIFT / speed then votes[#votes + 1] = late end
    end
  end
  local best, best_score = 0, 0
  for step = -40, 40 do
    local shift, score = step / 40 * SHIFT / speed, 0
    for _, late in ipairs(votes) do score = score + math.max(0, 1 - math.abs(late - shift) / width) end
    -- Repeated notes fit at several places, so the nearest one wins.
    score = score * (1 - 0.3 * math.abs(step) / 40)
    if score > best_score then best, best_score = shift, score end
  end
  return best
end

-- Pairs as many notes of one pitch as possible, in their order, the closest ones first.
local function pair_in_order(notes, sounds, close)
  local score = {}
  for i = 0, #notes do score[i] = { [0] = 0 } end
  for k = 0, #sounds do score[0][k] = 0 end
  local function gain(i, k)
    local off = math.abs(sounds[k].at - notes[i].from)
    return off <= close and 1 - 0.4 * off / close or nil
  end
  for i = 1, #notes do
    for k = 1, #sounds do
      local fits = gain(i, k)
      score[i][k] = math.max(score[i - 1][k], score[i][k - 1], fits and score[i - 1][k - 1] + fits or 0)
    end
  end
  local i, k = #notes, #sounds
  while i > 0 and k > 0 do
    if score[i][k] == score[i - 1][k] then i = i - 1
    elseif score[i][k] == score[i][k - 1] then k = k - 1
    else
      notes[i].sound, sounds[k].note = sounds[k], notes[i]
      i, k = i - 1, k - 1
    end
  end
end

-- Whether a technique explains another pitch: a bend is heard where it goes, a harmonic above.
local function explained(note, pitch)
  local up = pitch - note.pitch
  return (note.marks.bend or note.marks.slide or note.marks.vibrato) and math.abs(up) <= 3
    or note.marks.trill and math.abs(up) <= 4
    or note.marks.harmonic and up > 0 and up <= 36
end

local function pair_nearest(notes, sounds, close, fits)
  local pairs_found = {}
  for _, note in ipairs(notes) do
    for _, sound in ipairs(sounds) do
      local off = math.abs(sound.at - note.from)
      if not note.sound and not sound.note and off <= close and fits(note, sound) then
        pairs_found[#pairs_found + 1] = { note, sound, off + math.abs(sound.pitch - note.pitch) * 0.001 }
      end
    end
  end
  table.sort(pairs_found, function(a, b) return a[3] < b[3] end)
  for _, pair in ipairs(pairs_found) do
    if not pair[1].sound and not pair[2].note then pair[1].sound, pair[2].note = pair[2], pair[1] end
  end
end

local function median(list, default)
  if #list == 0 then return default end
  table.sort(list)
  return list[(#list + 1) // 2]
end

-- A string and fret for a sound the tab doesn't have: near the hand, on a string that is free. In
-- place of a note of the tab, that one's string if possible.
local function place_on_neck(section, pitch, near, instead)
  local busy = {}
  for _, note in ipairs(near) do if math.abs(note.from - instead.at) < 0.03 then busy[note.string] = true end end
  local frets = {}
  for _, note in ipairs(near) do if note.fret > 0 then frets[#frets + 1] = note.fret end end
  local hand, best, best_cost = median(frets, 3), nil, math.huge
  for i, open in ipairs(section.strings) do
    local string, fret = #section.strings - i + 1, pitch - open
    if fret >= 0 and fret <= 24 then
      local cost = (fret == 0 and 1 or math.abs(fret - hand)) + (busy[string] and 30 or 0) - (instead.note and instead.note.string == string and 5 or 0)
      if cost < best_cost then best, best_cost = { string = string, fret = fret }, cost end
    end
  end
  return best
end

-- What a pass has in common with the tab. `heard` has the start, end and pitch of each note in
-- seconds from the section's start. Each bar gets its right notes and its differences: "missing"
-- with a note of the tab, "extra" with a sound, or "other" pitch with both. A sound's `spot` is
-- where on the neck it was probably played. What the ear often gets wrong, notes that hide in or
-- come from the overtones of a right one, has the tab as its `answer` already, marked as a `guess`.
function M.compare(section, heard)
  local notes, sounds, bars = {}, {}, {}
  for i, note in ipairs(section.notes) do notes[i] = setmetatable({}, { __index = note }) end
  for i, sound in ipairs(heard) do sounds[i] = { from = sound[1], to = sound[2], pitch = sound[3] } end
  table.sort(sounds, function(a, b) return a.from < b.from end)
  local close, shift = CLOSE / section.speed, shift_of(notes, sounds, section.speed)
  local by_pitch = {}
  local function of(pitch)
    by_pitch[pitch] = by_pitch[pitch] or { {}, {} }
    return by_pitch[pitch]
  end
  for _, note in ipairs(notes) do table.insert(of(note.pitch)[1], note) end
  for _, sound in ipairs(sounds) do
    sound.at = sound.from - shift
    table.insert(of(sound.pitch)[2], sound)
  end
  for _, both in pairs(by_pitch) do pair_in_order(both[1], both[2], close) end
  -- The same pitch on two strings at once sounds like one note.
  for _, note in ipairs(notes) do
    if not note.sound then
      for _, other in ipairs(of(note.pitch)[1]) do
        if other.sound and other.string ~= note.string and math.abs(other.from - note.from) < 0.02 then note.sound = other.sound end
      end
    end
  end
  pair_nearest(notes, sounds, close, function(note, sound) return explained(note, sound.pitch) end)
  for _, note in ipairs(notes) do
    note.right = note.sound ~= nil
    -- A muted string has no pitch to be heard.
    if note.marks.dead and not note.right then note.guess = true end
  end
  for _, note in ipairs(notes) do
    if note.right then
      for _, sound in ipairs(sounds) do
        local during = sound.from > note.sound.from - 0.03 and sound.from < note.sound.to
        if not sound.note and during and OVERTONES[sound.pitch - note.pitch] then sound.guess = true end
      end
      for _, other in ipairs(notes) do
        if not other.right and math.abs(other.from - note.from) < 0.005 and OVERTONES[other.pitch - note.pitch] then other.guess = true end
      end
    end
  end
  pair_nearest(notes, sounds, close, function(note, sound)
    return not note.guess and not sound.guess and math.abs(note.pitch - sound.pitch) <= 7
  end)

  for i, bar in ipairs(section.bars) do bars[i] = { from = bar.from, to = bar.to, right = {}, differences = {} } end
  for _, note in ipairs(notes) do
    local bar = bars[note.bar]
    if note.right then bar.right[#bar.right + 1] = note
    else table.insert(bar.differences, { kind = note.sound and "other" or "missing", note = note, sound = note.sound, at = note.from, guess = note.guess, answer = note.guess and "tab" }) end
  end
  for _, sound in ipairs(sounds) do
    if not sound.note then
      for _, bar in ipairs(bars) do
        if sound.at >= bar.from and sound.at < bar.to then table.insert(bar.differences, { kind = "extra", sound = sound, at = sound.at, guess = sound.guess, answer = sound.guess and "tab" }) end
      end
    end
  end
  for _, bar in ipairs(bars) do
    table.sort(bar.differences, function(a, b) return a.at < b.at end)
    for _, one in ipairs(bar.differences) do if one.sound then one.spot = place_on_neck(section, one.sound.pitch, bar.right, one) end end
    bar.cost = 0
    for _, one in ipairs(bar.differences) do bar.cost = bar.cost + (one.guess and GUESS_COST or OPEN_COST) end
    bar.score = 1 - bar.cost / math.max(1, #bar.right + #bar.differences)
  end
  return { shift = shift, bars = bars, notes = notes }
end

-- Judging ----------------------------------------------------------------------------------

local function hertz(pitch) return 440 * 2 ^ ((pitch - 69) / 12) end

-- Whether a pitch is in a piece of sound: how far its overtones stand out from what is a semitone
-- beside them, as a power of two, and how much stronger they are than in the piece before. Only
-- overtones that no other note of the tab explains count, so the last value, their number, is 0
-- for an octave in a chord.
local function evidence(pitch, others, now, before, bin, length)
  local base, sum, count, strong, earlier = hertz(pitch), 0, 0, 0, 0
  local function most(list, from, to)
    local best = 0
    for i = math.max(1, math.floor(from / bin + 0.5)), math.min(#list, math.floor(to / bin + 0.5)) do best = math.max(best, list[i]) end
    return best
  end
  for h = 1, 10 do
    local f, own = base * h, true
    for _, other in ipairs(others) do
      local ratio = f / hertz(other)
      if ratio > 0.9 and math.abs(ratio / math.max(1, math.floor(ratio + 0.5)) - 1) < 0.035 then own = false end
    end
    -- In a short piece, low pitches are too blurred to tell a semitone.
    if own and f < 4500 and f * 0.06 > 1.6 / length then
      local peak = most(now, f * 0.98, f * 1.02)
      local beside = math.max(most(now, f * 0.93, f * 0.957), most(now, f * 1.043, f * 1.07))
      sum = sum + math.max(-2, math.min(3, math.log((peak + 1e-9) / (beside + 1e-9), 2)))
      count = count + 1
      strong, earlier = strong + peak, earlier + most(before, f * 0.98, f * 1.02)
    end
  end
  return count > 0 and sum / count or 0, strong / (earlier + 1e-9), count
end

-- Limits measured with the rendered sound of tabs: notes that were played, against pitches and
-- times that weren't.
local THERE, NOT_THERE, STRUCK, NOT_STRUCK = 0.3, -0.5, 1.1, 0.6
-- Below this part of the loudest note, nothing was played.
local SILENT = 0.01

-- How well a pass was played. Every note of the tab gets a `verdict`: "hit", "missed", or "unsure"
-- if the sound can't tell. What the ear found is a hit. For the rest, the sound itself is asked
-- whether this one note is there, as the ear leaves out more than a player does. `look` comes from
-- Mercy Listen.lua, `lead` is where the section starts in its sound, and `finish` how far it goes.
function M.judge(section, result, look, lead, finish)
  local notes, all, by_bar = result.notes, { hit = 0, missed = 0, unsure = 0, late = {} }, {}
  for i in ipairs(section.bars) do by_bar[i] = { hit = 0, missed = 0, unsure = 0, late = {} } end
  local loudest = 0
  local function level(piece, length)
    local most = 0
    for _, strength in ipairs(piece) do most = math.max(most, strength) end
    return most / length
  end
  for i = 1, #notes, math.max(1, #notes // 20) do
    loudest = math.max(loudest, level(look(lead + notes[i].from + result.shift, 0.1), 0.1))
  end
  local function verdict_of(note)
    if note.right then return "hit" end
    local at, gap, others, ringing = note.from, 0.25, {}, false
    for _, other in ipairs(notes) do
      if other.from > at + 0.03 then gap = math.min(gap, other.from - at) end
      if other.from < at + 0.02 and other.to > at - 0.05 then
        if other.pitch ~= note.pitch then others[#others + 1] = other.pitch
        elseif other.from < at - 0.02 then ringing = true end
      end
    end
    local length = math.max(0.06, gap - 0.03)
    local start = lead + at + result.shift
    local now, bin = look(start, length)
    if level(now, length) < loudest * SILENT then return "missed" end
    if note.marks.dead or note.marks.ghost_note or note.marks.palm_mute and note.pitch < 48 and length < 0.15 then return "unsure" end
    local before = look(math.max(0, start - length - 0.03), length)
    local there, rise, count = evidence(note.pitch, others, now, before, bin, length)
    if count == 0 then return "unsure" end
    if there < NOT_THERE then return explained(note, note.pitch + 1) and "unsure" or "missed" end
    if there < THERE then return note.sound and "missed" or "unsure" end
    if ringing and rise < STRUCK then return rise < NOT_STRUCK and "missed" or "unsure" end
    return "hit"
  end
  for _, note in ipairs(notes) do
    -- Not judged if the recording ended before.
    if note.from + result.shift < finish - 0.1 then note.verdict = verdict_of(note) end
  end
  for _, note in ipairs(notes) do
    if note.verdict then
      local sum = by_bar[note.bar]
      sum[note.verdict] = sum[note.verdict] + 1
      if note.right then sum.late[#sum.late + 1] = note.sound.at - note.from end
    end
  end
  local function finish_sum(sum)
    local judged, total, square = sum.hit + sum.missed, 0, 0
    sum.percent = judged > 0 and 100 * sum.hit / judged or nil
    for _, late in ipairs(sum.late) do total = total + late end
    sum.average = #sum.late > 0 and total / #sum.late or nil
    for _, late in ipairs(sum.late) do square = square + (late - sum.average) ^ 2 end
    sum.wander = #sum.late > 1 and math.sqrt(square / #sum.late) or nil
    return sum
  end
  for _, sum in ipairs(by_bar) do
    -- A bar that is mostly unsure says nothing about the player.
    if sum.unsure > sum.hit + sum.missed then sum.hit, sum.missed, sum.unsure = 0, 0, sum.hit + sum.missed + sum.unsure end
    finish_sum(sum)
    all.hit, all.missed, all.unsure = all.hit + sum.hit, all.missed + sum.missed, all.unsure + sum.unsure
    table.move(sum.late, 1, #sum.late, #all.late + 1, all.late)
  end
  all.bars = by_bar
  local last = notes[#notes]
  all.complete = last ~= nil and last.verdict ~= nil
  return finish_sum(all)
end

-- The weakest one to four neighbouring bars, over all the passes: the worst one, and those beside
-- it that didn't go well either. Nothing if every bar went well.
function M.worst(judged, bars)
  local percent, worst = {}, nil
  for bar = 1, bars do
    local sum, count = 0, 0
    for _, pass in ipairs(judged) do
      if pass.bars[bar].percent then sum, count = sum + pass.bars[bar].percent, count + 1 end
    end
    percent[bar] = count > 0 and sum / count or 100
    if percent[bar] < 100 and (not worst or percent[bar] < percent[worst]) then worst = bar end
  end
  if not worst then return nil end
  local first, last = worst, worst
  while last - first < 3 do
    local before, after = percent[first - 1] or 100, percent[last + 1] or 100
    if math.min(before, after) >= 90 then break end
    if before < after then first = first - 1 else last = last + 1 end
  end
  return first, last
end

-- Practice history: a line for each pass, with tabs between the date, song, part, bars, speed and
-- percent.
function M.read_history(path, song, part, bars)
  local found, best = {}, nil
  for line in (read(path) or ""):gmatch("[^\r\n]+") do
    local date, s, p, b, speed, percent = line:match("^([^\t]*)\t([^\t]*)\t([^\t]*)\t([^\t]*)\t(%d+)\t([%d%.]+)$")
    if s == song and p == part and b == bars then
      local one = { date = date, speed = tonumber(speed), percent = tonumber(percent) }
      found[#found + 1] = one
      -- The same percent counts for more at a higher speed.
      if not best or one.percent * one.speed > best.percent * best.speed then best = one end
    end
  end
  return found, best
end

-- The pass to use for each bar: few differences, but no change of pass for a small gain, as each
-- change starts another clip. `pinned` has the user's own choices.
function M.choose(passes, bars, pinned)
  local cost, from = {}, {}
  for bar = 1, bars do
    cost[bar], from[bar] = {}, {}
    for p, pass in ipairs(passes) do
      local own = pass.bars[bar].cost
      if pinned[bar] and pinned[bar] ~= p then own = math.huge end
      local best, best_from = bar == 1 and 0 or math.huge, p
      if bar > 1 then
        for other = 1, #passes do
          local sum = cost[bar - 1][other] + (other == p and 0 or SWITCH_COST)
          if sum < best then best, best_from = sum, other end
        end
      end
      cost[bar][p], from[bar][p] = best + own, best_from
    end
  end
  local chosen, now = {}, 1
  for p = 2, #passes do if cost[bars][p] < cost[bars][now] then now = p end end
  for bar = bars, 1, -1 do
    chosen[bar] = now
    now = from[bar][now]
  end
  return chosen
end

-- Clips ------------------------------------------------------------------------------------

-- The notes really played in a bar of a pass, once each difference has its `answer`: "tab" or
-- "heard". Times are as played.
function M.played(bar)
  local notes, late = {}, {}
  for _, note in ipairs(bar.right) do late[#late + 1] = note.sound.from - note.from end
  late = median(late, 0)
  local function add(from, to, pitch, string, fret) notes[#notes + 1] = { from = from, to = to, pitch = pitch, string = string, fret = fret } end
  for _, note in ipairs(bar.right) do add(note.sound.from, note.sound.to, note.pitch, note.string, note.fret) end
  for _, one in ipairs(bar.differences) do
    local note, sound = one.note, one.sound
    if one.answer == "tab" and note then
      if sound then add(sound.from, sound.to, note.pitch, note.string, note.fret)
      else
        -- Played, but not heard: with its chord if there is one, else as late as the rest of the bar.
        local from = note.from + late
        for _, other in ipairs(bar.right) do if math.abs(other.from - note.from) < 0.005 then from = other.sound.from end end
        add(from, from + note.to - note.from, note.pitch, note.string, note.fret)
      end
    elseif one.answer == "heard" and one.spot then
      add(sound.from, sound.to, sound.pitch, one.spot.string, one.spot.fret)
    end
  end
  table.sort(notes, function(a, b) return a.from < b.from end)
  return notes
end

-- Where to cut a pass before a bar: at the bar line, or a bit before its first note if that one
-- was played early or the last bar's end came late.
local function cut(passes, section, p, bar)
  local pass = passes[p]
  if bar > #section.bars then return section.length + pass.shift end
  local line, first = section.bars[bar].from + pass.shift, math.huge
  for _, note in ipairs(pass.bars[bar].right) do first = math.min(first, note.sound.from) end
  for _, one in ipairs(pass.bars[bar].differences) do if one.sound then first = math.min(first, one.sound.from) end end
  return math.abs(first - line) < 0.15 / section.speed and first - 0.02 or line
end

-- The clips to keep: each run of neighbouring bars that come from one pass and have no open
-- question. Bars without notes at either end are left off.
function M.clips(section, passes, chosen, left_out)
  local clips, run = {}, nil
  local function close()
    if not run then return end
    while run.last > run.first and #run.notes[run.last] == 0 do run.last = run.last - 1 end
    if #run.notes[run.last] > 0 then
      local clip = { pass = run.pass, first = run.first, last = run.last, notes = {} }
      clip.from = cut(passes, section, run.pass, run.first)
      clip.to = cut(passes, section, run.pass, run.last + 1)
      for bar = run.first, run.last do
        for _, note in ipairs(run.notes[bar]) do
          if note.from < clip.to - 0.01 then
            clip.notes[#clip.notes + 1] = {
              from = math.max(0, note.from - clip.from), to = math.min(note.to, clip.to) - clip.from,
              pitch = note.pitch, string = note.string, fret = note.fret,
            }
          end
        end
      end
      table.sort(clip.notes, function(a, b) return a.from < b.from end)
      -- A string sounds one note at a time.
      local on = {}
      for _, note in ipairs(clip.notes) do
        if on[note.string] then on[note.string].to = math.max(on[note.string].from + 0.01, math.min(on[note.string].to, note.from)) end
        on[note.string] = note
      end
      clips[#clips + 1] = clip
    end
    run = nil
  end
  for bar, p in ipairs(chosen) do
    local open = left_out[bar]
    for _, one in ipairs(passes[p].bars[bar].differences) do open = open or not one.answer end
    if open or run and run.pass ~= p then close() end
    if not open then
      local notes = M.played(passes[p].bars[bar])
      if not run and #notes > 0 then run = { pass = p, first = bar, last = bar, notes = {} } end
      if run then run.last, run.notes[bar] = bar, notes end
    end
  end
  close()
  return clips
end

-- The strings from the lowest, then `seconds pitch string(0 = lowest) fret end` for each note.
function M.clip_text(section, clip)
  local lines = { table.concat(section.strings, " ") }
  for _, note in ipairs(clip.notes) do
    lines[#lines + 1] = string.format("%.4f %d %d %d %.4f", note.from, note.pitch, #section.strings - note.string, note.fret, note.to)
  end
  return table.concat(lines, "\n") .. "\n"
end

return M
