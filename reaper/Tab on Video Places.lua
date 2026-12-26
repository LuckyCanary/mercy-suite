-- Finds where in a recording some bars of a tab are played: at any speed that suits practice or
-- teaching, in any order, as often as they come.
--
-- Two bars at a time are laid over what was heard, at every speed. The pitch and the order of many
-- notes together leave little doubt, although single notes may be missed or misheard. Places that
-- continue each other become one. In the end each note gets the time at which it was played.

local M = {}

local WINDOW, FEWEST, ENOUGH, LEAST = 2, 8, 0.6, 7
local SLOWEST, FASTEST, STEP = 0.35, 1.3, 1.02
local BIN, CLOSE = 0.06, 0.09

local function by_pitch(heard)
  local sounds = {}
  for _, sound in ipairs(heard) do
    sounds[sound[3]] = sounds[sound[3]] or {}
    table.insert(sounds[sound[3]], sound[1])
  end
  for _, times in pairs(sounds) do table.sort(times) end
  return sounds
end

-- The time in a sorted list that is nearest to another.
local function nearest(times, at)
  if not times then return nil end
  local low, high = 1, #times
  while low < high do
    local mid = (low + high) // 2
    if times[mid] < at then low = mid + 1 else high = mid end
  end
  local after, before = times[low], times[low - 1]
  return before and at - before < after - at and before or after
end

-- Which notes are there if the bars start at `start`, and the start and speed that fit them best.
local function fit(notes, sounds, start, speed)
  local n, sx, sy, sxx, sxy = 0, 0, 0, 0, 0
  for _, note in ipairs(notes) do
    local wanted = start + note.at / speed
    local found = nearest(sounds[note.pitch], wanted)
    if found and math.abs(found - wanted) <= CLOSE then
      n, sx, sy, sxx, sxy = n + 1, sx + note.at, sy + found, sxx + note.at * note.at, sxy + note.at * found
    end
  end
  local spread = n * sxx - sx * sx
  if n < 3 or spread < 1e-6 then return n / #notes, start, speed end
  local slope = (n * sxy - sx * sy) / spread
  if slope <= 0 then return n / #notes, start, speed end
  return n / #notes, (sy - slope * sx) / n, 1 / slope
end

-- All places where these notes are played.
local function places_of(notes, sounds)
  local votes = {}
  local speed = SLOWEST
  while speed <= FASTEST do
    local bins = {}
    for _, note in ipairs(notes) do
      local later, last = note.at / speed, nil
      for _, time in ipairs(sounds[note.pitch] or {}) do
        local bin = math.floor((time - later) / BIN)
        -- A note counts once in each place.
        if bin ~= last then bins[bin] = (bins[bin] or 0) + 1 last = bin end
      end
    end
    for bin, count in pairs(bins) do
      local both = count + (bins[bin + 1] or 0)
      if both >= #notes * 0.45 then votes[#votes + 1] = { start = (bin + 1) * BIN, speed = speed, count = both } end
    end
    speed = speed * STEP
  end
  table.sort(votes, function(a, b) return a.count > b.count end)
  local places = {}
  for i = 1, math.min(#votes, 400) do
    local share, start, speed = 0, votes[i].start, votes[i].speed
    for _ = 1, 3 do share, start, speed = fit(notes, sounds, start, speed) end
    share = fit(notes, sounds, start, speed)
    if share >= ENOUGH and share * #notes >= LEAST and speed > SLOWEST * 0.95 and speed < FASTEST * 1.05 then
      local known
      for _, place in ipairs(places) do
        if math.abs(place.start - start) < 0.15 then known = place end
      end
      if not known then places[#places + 1] = { start = start, speed = speed, share = share }
      elseif share > known.share then known.start, known.speed, known.share = start, speed, share end
    end
  end
  return places
end

-- When each note of a run of bars was played. Notes that weren't heard go between those that were.
local function timed(run, section, sounds)
  local moments, by_time = {}, {}
  for index, note in ipairs(section.notes) do
    local bar = note.bar + section.first - 1
    if bar >= run.first and bar <= run.last then
      local place = run.places[math.min(bar, run.last - WINDOW + 1)] or run.places[run.first]
      local wanted = place.start + (note.from - place.from) / place.speed
      local key = math.floor(note.from * 1000 + 0.5)
      local moment = by_time[key]
      if not moment then
        moment = { from = note.from, wanted = wanted, sum = 0, count = 0, notes = {} }
        by_time[key] = moment
        moments[#moments + 1] = moment
      end
      moment.notes[#moment.notes + 1] = index
      run.total = run.total + 1
      local found = nearest(sounds[note.pitch], wanted)
      if found and math.abs(found - wanted) <= CLOSE then
        moment.sum, moment.count, run.right = moment.sum + found, moment.count + 1, run.right + 1
      end
    end
  end
  table.sort(moments, function(a, b) return a.from < b.from end)
  local last = -math.huge
  for _, moment in ipairs(moments) do
    moment.at = moment.count > 0 and moment.sum / moment.count or moment.wanted
    moment.at = math.max(moment.at, last + 0.01)
    last = moment.at
    for _, index in ipairs(moment.notes) do run.times[index] = moment.at end
  end
end

-- The places where a section (see `section` in Play Along Library.lua) or parts of it are played.
-- `heard` has the start, end and pitch of each note in seconds. Each place has its `first` and `last`
-- bar, `from` and `to` in seconds, the `share` of its notes that was heard, `times` of the notes by
-- their number in the section, and `bars`, when each of its bars starts. `pause` is called now and
-- then, so that the caller can let others work.
function M.find(section, heard, pause)
  local sounds, window = by_pitch(heard), math.min(WINDOW, #section.bars)
  local found, by_bar = {}, {}
  for number = 1, #section.bars - window + 1 do
    local from, notes = section.bars[number].from, {}
    for _, note in ipairs(section.notes) do
      if note.bar >= number and note.bar < number + window and not note.marks.dead then
        notes[#notes + 1] = { at = note.from - from, pitch = note.pitch }
      end
    end
    by_bar[number] = {}
    if #notes >= FEWEST then
      for _, place in ipairs(places_of(notes, sounds)) do
        place.bar, place.from, place.count = number, from, #notes
        by_bar[number][#by_bar[number] + 1] = place
        found[#found + 1] = place
      end
    end
    if pause then pause(number / (#section.bars - window + 1)) end
  end

  -- A place goes on with the one of the next bar that starts when that bar should.
  for number = #section.bars - window + 1, 1, -1 do
    for _, place in ipairs(by_bar[number]) do
      place.worth, place.next = place.share * place.count, nil
      local own, best = place.worth, 0
      local bar = section.bars[number]
      local wanted = place.start + (bar.to - bar.from) / place.speed
      for _, other in ipairs(by_bar[number + 1] or {}) do
        if math.abs(other.start - wanted) < 0.25 and math.abs(math.log(other.speed / place.speed)) < 0.12 and other.worth > best then
          best, place.next = other.worth, other
        end
      end
      place.worth = own + best
    end
  end
  table.sort(found, function(a, b) return a.worth > b.worth or a.worth == b.worth and (a.bar < b.bar or a.bar == b.bar and a.start < b.start) end)

  local runs = {}
  for _, place in ipairs(found) do
    local run = { first = place.bar, last = place.bar, places = {}, times = {}, bars = {}, total = 0, right = 0 }
    local at, finish = place, 0
    while at do
      run.places[at.bar + section.first - 1] = at
      run.last = at.bar + window - 1
      finish = at.start + (section.bars[run.last].to - at.from) / at.speed
      at = at.next
    end
    run.from, run.to = place.start, finish
    local is_free = true
    for _, other in ipairs(runs) do
      if math.min(run.to, other.to) - math.max(run.from, other.from) > 0.3 then is_free = false end
    end
    if is_free then
      for number = run.first, run.last do
        local own = run.places[math.min(number, run.last - window + 1) + section.first - 1]
        run.bars[#run.bars + 1] = own.start + (section.bars[number].from - own.from) / own.speed
      end
      run.first, run.last = run.first + section.first - 1, run.last + section.first - 1
      timed(run, section, sounds)
      run.share = run.right / math.max(1, run.total)
      runs[#runs + 1] = run
    end
  end
  table.sort(runs, function(a, b) return a.from < b.from end)
  return runs
end

return M
