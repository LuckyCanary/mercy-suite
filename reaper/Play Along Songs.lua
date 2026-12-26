-- The list of songs for Play Along.lua: Guitar Pro files, which Mercy Suite reads when they are
-- chosen, and folders of converted tabs with a manifest.json. What was read stays in Reaper's Data
-- folder until the file changes, so that it opens at once the next time.

local HERE = debug.getinfo(1, "S").source:match("^@(.*[\\/])")
local tabs = dofile(HERE .. "Play Along Library.lua")
local listen = dofile(HERE .. "Mercy Listen.lua")

local M = {}

-- Part of the stamp of what was read. Another number has everything read again.
local VERSION = 1
local ENDINGS = { gp = true, gpx = true, gp3 = true, gp4 = true, gp5 = true }
local DEEPEST, MOST = 6, 20000
local DATA = reaper.GetResourcePath() .. [[\Data\Mercy Play Along\]]

local songs, hidden, by_path, reading = {}, {}, {}, {}

local function same_name(path) return path:gsub("/", "\\"):gsub("\\+$", ""):lower() end
local function name_of(path) return path:match("([^\\/]*)$") end

function M.is_tab(path) return ENDINGS[(path:match("%.(%w+)$") or ""):lower()] == true end
function M.is_folder(path) return (reaper.EnumerateFiles(path, 0) or reaper.EnumerateSubdirectories(path, 0)) ~= nil end

-- Finding ----------------------------------------------------------------------------------

-- What was known before stays the same song, with what was read of it.
local function add_file(path, old)
  local key = same_name(path)
  if by_path[key] then return end
  local song = old[key] or { name = name_of(path):gsub("%.%w+$", ""), ending = path:match("%w+$"):lower(), path = path }
  song.name = name_of(path):gsub("%.%w+$", "")
  by_path[key], songs[#songs + 1] = song, song
end

local function add_folder(folder, depth, old)
  -- Reaper remembers what is in a folder unless told to look again.
  reaper.EnumerateFiles(folder, -1)
  reaper.EnumerateSubdirectories(folder, -1)
  local index = 0
  while #songs < MOST do
    local name = reaper.EnumerateFiles(folder, index)
    if not name then break end
    if M.is_tab(name) then add_file(folder .. "\\" .. name, old) end
    index = index + 1
  end
  index = 0
  while depth < DEEPEST do
    local name = reaper.EnumerateSubdirectories(folder, index)
    if not name then break end
    add_folder(folder .. "\\" .. name, depth + 1, old)
    index = index + 1
  end
end

-- The songs of all places, by name. A place is a file or a folder. A converted tab whose file is
-- there too is left out, but still found for what was set up with it.
function M.look(places)
  local old = by_path
  songs, hidden, by_path = {}, {}, {}
  local files = {}
  for _, place in ipairs(places) do
    if M.is_tab(place) then
      if reaper.file_exists(place) then add_file(place, old) end
    else add_folder(place:gsub("[\\/]+$", ""), 1, old) end
  end
  for _, song in ipairs(songs) do files[name_of(song.path):lower()] = true end
  for _, place in ipairs(places) do
    for _, song in ipairs(not M.is_tab(place) and tabs.songs(place) or {}) do
      local list = files[song.file:lower()] and hidden or songs
      list[#list + 1] = song
    end
  end
  -- Songs of the same name say which kind of file they are, or else which folder they are in.
  for _, more in ipairs{ function(song) return song.ending end, function(song) return song.path:match("([^\\/]+)[\\/][^\\/]*$") end } do
    local count = {}
    for _, song in ipairs(songs) do count[song.name:lower()] = (count[song.name:lower()] or 0) + 1 end
    for _, song in ipairs(songs) do
      if song.path and count[song.name:lower()] > 1 then
        local plain = name_of(song.path):gsub("%.%w+$", "")
        song.name = plain .. " (" .. (more(song) or song.ending) .. ")"
      end
    end
  end
  table.sort(songs, function(a, b)
    local one, other = a.name:lower(), b.name:lower()
    return one < other or one == other and (a.path or "") < (b.path or "")
  end)
  return songs
end

-- The song and the part that were set up as `target`, as far as they are known by now: a file's
-- parts only are once it was read.
function M.find(target)
  local path, index = target:match("^(.+)#(%d+)$")
  if path then
    local song = by_path[same_name(path)]
    if not song and reaper.file_exists(path) then
      song = { name = name_of(path):gsub("%.%w+$", ""), ending = path:match("%w+$"):lower(), path = path }
      by_path[same_name(path)] = song
    end
    for _, part in ipairs(song and song.parts or {}) do if part.index == tonumber(index) then return song, part end end
    return song
  end
  for _, list in ipairs{ songs, hidden } do
    for _, song in ipairs(list) do
      for _, part in ipairs(song.parts or {}) do if part.target == target then return song, part end end
    end
  end
end

-- Reading ----------------------------------------------------------------------------------

-- Changes with the path's name, not with its case.
local function number_of(path)
  local sum = 0xcbf29ce484222325
  for i = 1, #path do sum = (sum ~ path:byte(i)) * 0x100000001b3 end
  return string.format("%016x", sum)
end

-- The size and a sum of all that is in the file. Scripts can't see its date.
local function stamp_of(path)
  local file = io.open(path, "rb")
  if not file then return nil end
  local text = file:read("a")
  file:close()
  local sum = #text
  for at = 1, #text - 7, 8 do sum = (sum ~ string.unpack("<i8", text, at)) * 0x100000001b3 end
  for at = #text - #text % 8 + 1, #text do sum = (sum ~ text:byte(at)) * 0x100000001b3 end
  return string.format("%d %d %016x", VERSION, #text, sum)
end

local function read_all(path)
  local file = io.open(path, "rb")
  if not file then return nil end
  local text = file:read("a")
  file:close()
  return text
end

local function take_in(song, text, stamp)
  local ok, parts = pcall(tabs.parts, text, song.path)
  if not ok or #parts == 0 then return "There is nothing in this file for a guitar or a bass." end
  song.parts, song.stamp = parts, stamp
end

-- Reads a song's file and calls `done` with the song, and with why if it can't be read: right away
-- if it was read before, else once Mercy Suite has answered.
function M.open(song, done)
  if not song.path then return done(song) end
  local stamp = stamp_of(song.path)
  if not stamp then return done(song, "This file isn't there any more, or can't be opened.") end
  if song.parts and song.stamp == stamp then return done(song) end
  song.parts = nil
  local base = DATA .. number_of(same_name(song.path))
  local before = read_all(base .. ".txt")
  if before and before:match("^ok\t([^\n]*)") == stamp and not take_in(song, before, stamp) then return done(song) end
  for _, job in ipairs(reading) do
    if job.song == song and job.stamp == stamp then job.done[#job.done + 1] = done return end
  end
  reaper.RecursiveCreateDirectory(DATA, 0)
  os.remove(base .. ".txt")
  local file = io.open(base .. ".request", "wb")
  if not file then return done(song, "Reaper's Data folder can't be written to.") end
  file:write("tab=", song.path, "\nstamp=", stamp, "\nreply=", base, ".txt\n")
  file:close()
  if not listen.run("read_tab", base .. ".request") then return done(song, "Mercy Suite isn't installed.") end
  reading[#reading + 1] = { song = song, stamp = stamp, base = base, done = { done }, since = reaper.time_precise() }
end

-- To be called again and again, for what is being read.
function M.keep_reading()
  for i = #reading, 1, -1 do
    local job = reading[i]
    local text, problem = read_all(job.base .. ".txt"), nil
    if text and text:find("^ok") then problem = take_in(job.song, text, job.stamp)
    elseif text then problem = text:gsub("^error ", ""):gsub("%s+$", "")
    elseif reaper.time_precise() - job.since > 30 then problem = "Mercy Suite gave no answer." end
    if text or problem then
      table.remove(reading, i)
      os.remove(job.base .. ".request")
      if problem then os.remove(job.base .. ".txt") end
      for _, done in ipairs(job.done) do done(job.song, problem) end
    end
  end
end

return M
