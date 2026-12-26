-- The beats for Drum Beats.lua, as rows of steps over one bar.
--
-- Rows: K kick, S snare, R side-stick, H/h/O hi-hat closed/half/open, P hi-hat pedal, C/L crash,
-- D ride, B ride bell, N china, T/M/F high/mid/floor tom.
-- Steps: X accent, x normal, - light, o ghost, m fast even kick, . nothing. A beat has 4 steps (or 8), 3 for
-- triplets or 5 for quintuplets; every row says which by its length.
--
-- add(family, style, name, tempo, verse, chorus, fill, more). The fill is a name from FILLS or a bar
-- of its own. In `more`: a2/b2 are the variations every fourth bar, alt a second bar the verse
-- alternates with, beats the quarter notes in a bar, swing the delay of every second step, and
-- soft a quieter crash.

local beats = {}
local S24, FOUR = "....X.......X...", "X...X...X...X..."

local function add(family, style, name, bpm, a, b, fill, more)
  more = more or {}
  local beat = {
    family = family, style = style, name = name, bpm = bpm, a = a, b = b, fill = fill,
    a2 = more.a2, b2 = more.b2 or b, alt = more.alt, beats = more.beats or 4,
    swing = more.swing or 0, soft = more.soft or false,
    id = style .. " - " .. name .. " - " .. bpm .. " BPM",
  }
  if beat.a2 == "a" then
    beat.a2 = a
  elseif not beat.a2 then
    beat.a2 = a
    -- The hi-hat opens at the end of the fourth bar.
    if a.H and #a.H == 16 and not a.O and a.H:sub(13, 13) ~= "." and not beat.soft then
      beat.a2 = { H = a.H:sub(1, 13) .. "...", O = "..............x." }
      for row, steps in pairs(a) do beat.a2[row] = beat.a2[row] or steps end
    end
  end
  beats[#beats + 1] = beat
end

-- The last two beats of a bar.
local FILLS = {
  toms = { S = "xxx.....", T = "...xx...", M = ".....x..", F = "......xX", K = "x...x..." },
  descent = { S = "xx......", T = "..xx....", M = "....xx..", F = "......xX", K = "x...x..." },
  snare = { S = "x.xxx.xX", K = "x...x..." },
  roll = { S = "o-o-xxXX", K = "x...x..." },
  light = { S = "....x.ox", K = "x......." },
  tap = { S = "..o.x...", T = "......x.", F = ".......x", K = "x......." },
  ["break"] = { S = "x.oxx.xx", K = "..x..x.." },
  chop = { S = "x..x..x.", K = ".xx.xx.x" },
  reggae = { S = "x..x....", T = "....xx..", F = "......X.", K = "x......." },
  metal = { S = "xx..xx..", T = "..x.....", F = "..xx..XX", K = "mmmmmmmm" },
  triplet = { S = "xxx...", T = "...x..", M = "....x.", F = ".....X", K = "x..x.." },
  shuffle = { S = "x.xx.X", K = "x..x.." },
  quintuplet = { S = "Xxxxx.....", T = ".....Xx...", M = ".......xx.", F = ".........X", K = "X....X...." },
  cascade = { S = "X..x......", T = "..xx......", M = ".....x.x..", F = "......x.XX", K = "X....X...." },
  heartbeat = { F = ".....-.-xx", K = "x..x......" },
}

-- The first 30 beats
add("World", "Afrobeat", "Afrobeat", 108, { H = "X.-xX.-.X.-xX.-.", S = "....x..o..o.x..o", K = "x.....x...x....." }, { D = "X.-xX.-.X.-xX.-.", S = "..o.x..o..o.x.o.", K = "x..x..x...x....." }, "light", { a2 = "a", soft = true })
add("Slow", "Ambient", "Slow Ballad", 72, { D = "x...-...x...-...", R = "........x.......", K = "x.........-....." }, { D = "x.-.x.-.x.-.x.-.", S = "........x.......", K = "x......-..x....." }, { D = "x...-...........", S = "........x.......", T = "..........--....", M = "............-x..", F = "..............xx", K = "x.........-....." }, { a2 = { D = "x...-...x...-...", R = "........x.....o.", K = "x......-..-....." }, soft = true })
add("Blues", "Blues", "Slow Blues", 60, { H = "X--x--X--x--", S = "...X.....X..", K = "x....xx....." }, { D = "X--x--X--x--", S = "...X.....X.o", K = "x....xx....x" }, { D = "X--x--......", S = "...X..x-xX..", T = ".........-x.", M = "...........x", K = "x....xx..x.." }, { a2 = { H = "X--x--X--x-.", O = "...........x", S = "...X.....X..", K = "x....xx.x..." }, soft = true })
add("Blues", "Blues", "Blues Shuffle", 115, { H = "X.-x.-X.-x.-", S = "o.oX.oo.oX.o", K = "x.....x....." }, { D = "X.-x.-X.-x.-", S = "o.oX.oo.oX.o", K = "x....xx....x" }, { D = "X.-x.-......", S = "o.oX.ox.xX..", T = "..........x.", F = "...........X", K = "x....xx..x.." }, { a2 = { H = "X.-x.-X.-x..", O = "...........x", S = "o.oX.oo.oX..", K = "x.....x....x" } })
add("Country & Folk", "Country", "Train Beat", 110, { S = "-oXo-oXo-oXo-oXo", K = "x...x...x...x...", P = "..-...-...-...-." }, { S = "-oXo-oXo-oXoxoXo", K = "x...x...x...x.x.", P = "..-...-...-...-." }, "snare", { a2 = "a", soft = true })
add("Electronic", "Drum & Bass", "Two-Step", 174, { H = "X.-.X.-.X.-.X.-.", S = "....X.......X...", K = "x.........x....." }, { D = "X.x.X.x.X.x.X.x.", S = "....X..o.o..X...", K = "x.........x....." }, "break", { a2 = { H = "X.-.X.-.X.-.X...", O = "..............x.", S = "....X..o....X...", K = "x.x.......x....." } })
add("Electronic", "Drum & Bass", "Jungle Break", 165, { D = "X.x.X.x.X.x.X.x.", S = "....X..o.o..X..o", K = "x.x.......xx...." }, { D = "X.x.X.x.X.x.X.x.", S = "....X..o.o....X.", K = "x.x.......x....." }, "break", { a2 = { D = "X.x.X.x.X.x.X.x.", S = "....X..o.o....X.", K = "x.x.......x....." }, b2 = { D = "X.x.X.x.X.....x.", L = "..........X.....", S = ".o..X..o.o....X.", K = "..xx......x....." } })
add("Electronic", "Dubstep", "Half-Time Dubstep", 140, { H = "x...-...x...-...", S = "........X.......", K = "x.....x........." }, { H = "x..x..x...x..x..", S = "........X.......", K = "x..x......x...x." }, "toms", { a2 = "a" })
add("Funk & Soul", "Funk", "Funk Pocket", 100, { H = "X-x-X-x-X-x-X-x-", S = "....X..o.o..X..o", K = "x.x....x..x....." }, { H = "X-x-X-x-X-x-X-..", O = "..............x.", S = "....X..o.o..X..o", K = "x.x....x..xx...." }, { H = "X-x-X-x-........", S = "....X..o.xoxX.xx", F = ".............x..", K = "x.x....x..x.x..." }, { a2 = { H = "X-x-X-x-X-x.X-x-", O = "...........x....", S = "....X..o.o..X.o.", K = "x.x....x..x..x.." }, swing = 0.1 })
add("Funk & Soul", "Funk", "Disco", 118, { K = "X...X...X...X...", S = "....X.......X...", H = "X-..X-..X-..X-..", O = "..x...x...x...x." }, { K = "X...X...X...X...", S = "....X..o....X.o.", H = "X-..X-..X-..X-..", O = "..X...X...X...X." }, "snare", { a2 = "a" })
add("Electronic", "Garage", "UK Garage", 132, { H = "..x-..x-..x-..x-", S = "....X.......X...", K = "x.........x....." }, { H = "..x-..x-..x-....", O = "..............x.", S = "....X..o....X..o", K = "x......x..x....." }, "light", { a2 = "a", swing = 0.24 })
add("Hip-Hop", "Hip-Hop", "Boom Bap", 85, { H = "X.-.x.-.X.-.x.-.", S = "....X.......X...", K = "x..x...x..x....." }, { H = "X.-.x.-.X.-.x.-o", S = "....X..o....X..o", K = "x..x...x..x...x." }, { H = "X.-.x.-.X.......", O = "..........x.....", S = "....X..o....X.xx", K = "x..x...x..x....." }, { a2 = { H = "X.-.x.-.X.-.x...", O = "..............-.", S = "....X.......X..o", K = "x..x...x..x..x.." }, swing = 0.22 })
add("Hip-Hop", "Hip-Hop", "Trap", 140, { H = "x...-...x...-...x...-.-.x.-.x-x-", S = "........X.......", K = "x.....x...x....." }, { H = "x...-...x.-.x.-.x---x...-...x---", S = "........X.......", K = "x..x......x..x.." }, "light", { a2 = { H = "x...-...x...-...x-x-x-x-x...-...", S = "........X.....o.", K = "x.....x...x....x" } })
add("Electronic", "House", "Classic House", 124, { K = "X...X...X...X...", O = "..x...x...x...x.", S = "....x.......x..." }, { K = "X...X...X...X...", O = "..x...x...x...x.", H = "-..--..--..--..-", S = "....X.......X..." }, "snare", { a2 = { K = "X...X...X...X...", O = "..x...x...x...x.", S = "....x.......x..o" } })
add("Electronic", "House", "Deep House", 120, { K = "X...X...X...X...", h = "..x...x...x...x.", H = "-..--..--..--..-", R = "....x..-....x..." }, { K = "X...X...X...X...", D = "..x...x...x...x.", H = "-..--..--..--..-", R = "...-x..-..-.x..." }, "light", { a2 = "a", swing = 0.16, soft = true })
add("Jazz", "Jazz", "Jazz Swing", 130, { D = "x..X.-x..X.-", P = "...x.....x..", K = "o.....o.....", R = ".........-.." }, { D = "x..X.-x..X.-", P = "...x.....x..", K = "o....-o.....", S = "..o.....o..o" }, { D = "x..X.-......", P = "...x.....x..", S = ".....o-o-x..", T = "..........-.", F = "...........x", K = "o.....-..-.." }, { a2 = { D = "x..X.-x..X.-", P = "...x.....x..", K = "o.......-...", S = ".....o.....o" }, soft = true })
add("Jazz", "Jazz", "Five Four Swing (Take Five)", 156, { D = "x..X.-x..x..X.-", P = "...x........x..", K = "-........-.....", S = "........o......" }, { D = "x..X.-x..x..X.-", P = "...x........x..", K = "-....o...-.....", S = "..o.....-.....o" }, { D = "x..X.-x........", P = "...x........x..", S = "........-x.x...", T = "............x.-", F = "..............x", K = "-........-....." }, { a2 = { D = "x..X.-x..x..X.-", P = "...x........x..", K = "-........-....o", S = ".....o..o......" }, beats = 5, soft = true })
add("Latin", "Latin", "Bossa Nova", 130, { H = "x.x.x.x.x.x.x.x.", R = "x.....x.....x...", K = "x.....x.......-." }, { D = "x.-.x.-.x.-.x.-.", R = "x.....x.....x...", K = "x.....x.x.....x." }, "light", { a2 = { H = "x.x.x.x.x.x.x.x.", R = "....x.....x.....", K = "x.....x.x.....x." }, soft = true })
add("Latin", "Latin", "Reggaeton", 95, { K = "X...X...X...X...", S = "...x..x....x..x.", H = "x.-.x.-.x.-.x.-." }, { K = "X...X...X...X...", S = "...X..X....X..X.", H = "x.-.x.-.x.-.x.-.", O = "..............-." }, "light", { a2 = "a" })
add("Metal", "Metal", "Metal Gallop", 160, { H = "X.-.X.-.X.-.X.-.", S = "....X.......X...", K = "x.xx..xxx.xx..xx" }, { D = "X.x.X.x.X.x.X.x.", S = "....X.......X...", K = "x.xxx.xxx.xxx.xx" }, { D = "X.x.X.x.........", S = "....X...XxxX....", T = "............xxx.", F = "...............X", K = "x.xx..xxx.x.x.x." }, { a2 = { H = "X.-.X.-.X.-.X...", O = "..............x.", S = "....X.......X...", K = "x.xx..xxx.xx..x." } })
add("Metal", "Metal", "Double Kick Metal", 140, { B = "X...X...X...X...", S = "....X.......X...", K = "mmmmmmmmmmmmmmmm" }, { N = "X...X...X...X...", S = "....X.......X...", K = "mmmmmmmmmmmmmmmm" }, { N = "X...X...........", S = "....X...XxXx....", T = "............xx..", F = "..............XX", K = "mmmmmmmmmmmmmmmm" }, { a2 = { B = "X...X...X...X...", S = "....X.......X.x.", K = "mmmmmmmmmmmmmmmm" } })
add("Metal", "Metal", "Half-Time Groove Metal", 110, { N = "X...x...X...x...", S = "........X.......", K = "x..x..x...x..x.." }, { L = "X...x...X...x...", S = "........X.......", K = "x..x..xx..x..xxx" }, { L = "X...x...........", S = "........X.xx....", T = "............xx..", F = "..............XX", K = "x..x..xx....x.x." }, { a2 = { N = "X...x...X...x...", S = "........X.......", K = "x..x..x...xx.xxx" } })
add("Pop", "Pop", "Modern Pop", 108, { H = "X.-.X.-.X.-.X.-.", S = "....X.......X...", K = "x..x......x..x.." }, { D = "X.x.X.x.X.x.X.x.", S = "....X.......X...", K = "x..x..x...x..x.." }, "light", { a2 = { H = "X.-.X.-.X.-.X...", O = "..............x.", S = "....X.......X...", K = "x..x......xx...." } })
add("Reggae & Ska", "Reggae", "One Drop", 75, { H = "X.-.x.-.X.-.x.-.", R = "........X.......", K = "........X......." }, { H = "X.-.x.-.X.-.x...", O = "..............x.", R = "...-..-.X....-..", K = "........X......." }, "reggae", { a2 = "a", swing = 0.2, soft = true })
add("Reggae & Ska", "Reggae", "Steppers", 72, { K = "X...X...X...X...", H = "X.-.x.-.X.-.x.-.", R = "........X......." }, { K = "X...X...X...X...", H = "X.--x.--X.--x...", O = "..............x.", S = "........X.....o." }, "reggae", { a2 = "a", swing = 0.2, soft = true })
add("Rock", "Rock", "Straight Rock", 120, { H = "X.-.X.-.X.-.X.-.", S = "....X.......X...", K = "x.......x.x....." }, { D = "X.x.X.x.X.x.X.x.", S = "....X.......X...", K = "x.....x.x.x....." }, { D = "X.x.X.x.........", S = "....X...xxxx....", T = "............xx..", F = "..............XX", K = "x.....x.x...x..." }, { a2 = { H = "X.-.X.-.X.-.X...", O = "..............x.", S = "....X.......X...", K = "x.....x.x.x....." } })
add("Rock", "Rock", "Slow Heavy Rock", 85, { h = "X...x...X...x...", S = "....X.......X...", K = "x.x.......x....x" }, { L = "X...x...X...x...", S = "....X.......X...", K = "x.x....x..x....x" }, { L = "X...x...........", S = "....X...X.x.....", T = "............x.x.", F = ".............x.X", K = "x.x....x....x..." }, { a2 = { h = "X...x...X...x...", S = "....X.......X.o.", K = "x.x....x..x....." } })
add("Punk", "Rock", "Punk", 180, { H = "X.x.X.x.X.x.X.x.", S = "....X.......X...", K = "x.....x.x.x....." }, { L = "X...X...X...X...", S = "....X.......X...", K = "x.x...x.x.x...x." }, "toms", { a2 = "a" })
add("Reggae & Ska", "Ska", "Upbeat Ska", 150, { H = "..X...X...X...X.", S = "....X.......X...", K = "x.......x......." }, { O = "..x...x...x...x.", S = "....X.......X...", K = "x.......x.x....." }, "snare", { a2 = "a" })
add("Electronic", "Techno", "Driving Techno", 132, { K = "X...X...X...X...", H = "-.x--.x--.x--.x-" }, { K = "X...X...X...X...", D = "..X...X...X...X.", H = "--.---.---.---.-", S = "....-.......-..." }, "snare", { a2 = { K = "X...X...X...X..-", H = "-.x--.x--.x--.x-" } })

-- Rock
add("Rock", "Rock", "Driving Eighths", 140, { H = "X.x.X.x.X.x.X.x.", S = S24, K = "x.x.....x.x....." }, { L = "X...X...X...X...", S = S24, K = "x.x...x.x.x...x." }, "toms")
add("Rock", "Rock", "Four on the Floor", 128, { K = FOUR, H = "X.x.X.x.X.x.X.x.", S = S24 }, { K = FOUR, O = "X...X...X...X...", S = S24 }, "snare")
add("Rock", "Rock", "Floor Tom Groove", 118, { F = "X.-.X.-.X.-.X.-.", S = S24, K = "x.....x.x......." }, { L = "X...X...X...X...", S = S24, K = "x..x..x.x......." }, "toms")
add("Rock", "Rock", "Half-Time Shuffle", 88, { H = "X.xX.xX.xX.x", S = ".o..o.Xo..o.", K = "x....x..x..." }, { D = "X.xX.xX.xX.x", S = ".o..o.Xo..o.", K = "x....x..xx.." }, "triplet")
add("Rock", "Rock", "Grunge", 112, { h = "X...X...X...X...", S = S24, K = "x..x..x.x.x....." }, { L = "X...X...X...X...", S = S24, K = "x.xx..x.x.x...x." }, "toms")
add("Rock", "Rock", "Indie Dance", 126, { K = FOUR, H = "X-x-X-x-X-x-X-x-", S = S24 }, { K = FOUR, O = "..X...X...X...X.", H = "X...X...X...X...", S = S24 }, "snare")
add("Rock", "Rock", "Arena Stomp", 82, { K = "x.x.....x.x.....", F = "x.x.....x.x.....", S = S24 }, { K = "x.x.....x.x.....", L = "X...X...X...X...", S = S24 }, "toms")
add("Rock", "Rock", "Surf", 160, { D = "X.x.X.x.X.x.X.x.", S = "....X.X.....X...", K = "x.......x.x....." }, { F = "x.x.x.x.x.x.x.x.", S = "....X.X.....X...", K = "x.......x.x....." }, "toms")
add("Rock", "Rock", "Rockabilly Shuffle", 170, { D = "X.xX.xX.xX.x", S = "...X.....X..", K = "x..x..x..x.." }, { D = "X.xX.xX.xX.x", S = "...X.xo..X.x", K = "x..x..x..x.." }, "triplet")
add("Rock", "Rock", "Bo Diddley", 108, { F = "x..x..x...x.x...", K = "x...x...x...x...", H = "..x...x...x...x." }, { F = "X.-X.-X.-.X.X.-.", K = "x...x...x...x...", S = "x..x..x...x.x..." }, "toms")

-- Metal: m is an even, fast kick
add("Metal", "Metal", "Blast Beat", 200, { D = "X.x.X.x.X.x.X.x.", K = "m.m.m.m.m.m.m.m.", S = ".x.x.x.x.x.x.x.x" }, { N = "X...X...X...X...", K = "mmmmmmmmmmmmmmmm", S = "..X...X...X...X." }, "metal")
add("Metal", "Metal", "Thrash", 190, { H = "X...X...X...X...", S = "..X...X...X...X.", K = "x...x...x...x..." }, { L = "X...X...X...X...", S = "..X...X...X...X.", K = "x..xx..xx..xx..x" }, "metal")
add("Metal", "Metal", "Metalcore Breakdown", 130, { N = "X...X...X...X...", S = "........X.......", K = "x.xx..x...xx.x.." }, { L = "X...X...X...X...", S = "........X.......", K = "x..x..xx..x.x.xx" }, "metal")
add("Metal", "Metal", "Djent", 120, { N = "X...X...X...X...", S = "........X.......", K = "x..x..x.x..x..x." }, { L = "X...X...X...X...", S = "........X.......", K = "x.xx.xx.x.xx.xx." }, "metal",
  { a2 = { N = "X...X...X...X...", S = "........X...o.o.", K = "x..x..x...xx.xx." } })
add("Metal", "Metal", "Doom", 68, { L = "X...X...X...X...", S = S24, K = "x.......x.x....." }, { N = "X...X...X...X...", S = S24, K = "x.....x.x.x...x." }, "toms")
add("Metal", "Metal", "Power Metal", 170, { H = "X.x.X.x.X.x.X.x.", S = S24, K = "mmmmmmmmmmmmmmmm" }, { L = "X...X...X...X...", S = S24, K = "mmmmmmmmmmmmmmmm" }, "metal")
add("Metal", "Metal", "Nu Metal", 100, { h = "X...X...X...X...", S = "....X..o....X..o", K = "x..x..x...x.x..." }, { L = "X...X...X...X...", S = S24, K = "x..x..xx..x..x.." }, "toms")
add("Metal", "Metal", "Triplet Stomp", 130, { N = "X..X..X..X..", S = "...X.....X..", K = "x.xx.xx.xx.x" }, { L = "X..X..X..X..", S = "...X.....X..", K = "mmmmmmmmmmmm" }, "triplet")

-- Punk
add("Punk", "Punk", "Pop Punk", 165, { H = "X.x.X.x.X.x.X.x.", S = S24, K = "x.....x.x.x....." }, { L = "X...X...X...X...", S = S24, K = "x..x..x.x.x...x." }, "toms")
add("Punk", "Punk", "D-Beat", 180, { H = "X.x.X.x.X.x.X.x.", S = S24, K = "x.....x...x....." }, { L = "X...X...X...X...", S = S24, K = "x.....x...x...x." }, "toms")
add("Punk", "Punk", "Skate Punk", 195, { H = "X...X...X...X...", S = "..X...X...X...X.", K = "x...xx..x...xx.." }, { D = "X...X...X...X...", S = "..X...X...X...X.", K = "x...xx..x..xxx.." }, "snare")

-- Pop
add("Pop", "Pop", "Synth Pop", 118, { K = FOUR, H = "x-x-x-x-x-x-x-x-", S = S24 }, { K = FOUR, O = "..x...x...x...x.", H = "x.........x.....", S = S24 }, "toms")
add("Pop", "Pop", "Dance Pop", 122, { K = FOUR, H = "..x...x...x...x.", S = S24 }, { K = FOUR, O = "..X...X...X...X.", H = "x-..x-..x-..x-..", S = "....X.......X..o" }, "snare")
add("Pop", "Pop", "Pop Shuffle", 104, { H = "X.xX.xX.xX.x", S = "...X.....X..", K = "x....xx....." }, { D = "X.xX.xX.xX.x", S = "...X.....X..", K = "x....xx.x..x" }, "triplet")
add("Pop", "Pop", "Soft Acoustic", 96, { H = "x.-.x.-.x.-.x.-.", R = "....x.......x...", K = "x.......x.x....." }, { D = "x.-.x.-.x.-.x.-.", S = "....x.......x...", K = "x.....x.x.x....." }, "light", { soft = true })
add("Pop", "Pop", "Half-Time Pop", 140, { H = "X.-.x.-.X.-.x.-.", S = "........X.......", K = "x.....x........." }, { L = "X...X...X...X...", S = "........X.......", K = "x.....x...x...x." }, "toms")
add("Pop", "Pop", "Wall of Sound", 122, { K = "x.....x.x.......", S = "............X...", H = "x.x.x.x.x.x.x.x." }, { K = "x.....x.x.......", S = "............X...", F = "x.....x.x.......", D = "X...X...X...X..." }, "toms")

-- Blues
add("Blues", "Blues", "Texas Shuffle", 126, { H = "X.xX.xX.xX.x", S = "o.xX.xo.xX.x", K = "x..x..x..x.." }, { D = "X.xX.xX.xX.x", S = "o.xX.xo.xX.x", K = "x..x..x..x.x" }, "triplet")
add("Blues", "Blues", "12/8 Minor Blues", 52, { H = "X-xx-xX-xx-x", S = "...X.....X..", K = "x.....x....x" }, { D = "X-xx-xX-xx-x", S = "...X..o..X.o", K = "x....xx....x" }, "triplet", { soft = true })
add("Blues", "Blues", "Blues Rock", 104, { H = "X.x.X.x.X.x.X.x.", S = "....X.......X..o", K = "x.....x.x.x....." }, { D = "X.x.X.x.X.x.X.x.", S = "....X..o....X..o", K = "x..x..x.x.x....." }, "toms")
add("Blues", "Blues", "Blues Rumba", 116, { R = "x..x..x...x.x...", F = "......x.......x.", K = "x.....x.x.....x.", P = "....x.......x..." }, { D = "X.x.X.x.X.x.X.x.", R = "x..x..x...x.x...", T = "..............x.", K = "x.....x.x.....x." }, "light")

-- Jazz
add("Jazz", "Jazz", "Up-Tempo Bop", 220, { D = "x..X.-x..X.-", P = "...x.....x..", S = ".....o......", K = "-.....-....." }, { D = "x..X.-x..X.-", P = "...x.....x..", S = "..o..o.....o", K = "-.......-..." }, "triplet", { soft = true, a2 = { D = "x..X.-x..X.-", P = "...x.....x..", S = "........o..o", K = "-....-......" } })
add("Jazz", "Jazz", "Jazz Waltz", 140, { D = "x..X.-x..", P = "...x.....", K = "o........", S = "........o" }, { D = "x..X.-x.-", P = "...x.....", K = "o....-...", S = "..o.....o" }, "triplet", { beats = 3, soft = true })
add("Jazz", "Jazz", "Brush Ballad", 64, { D = "x..-.-x..-.-", P = "...x.....x..", S = "-..o..-..o..", K = "o..........." }, { D = "x..X.-x..X.-", P = "...x.....x..", S = "-..o..-..o.o", K = "o.....-....." }, "triplet", { soft = true })

-- Funk and soul
add("Funk & Soul", "Funk", "Linear Funk", 96, { K = "x..x......x..x..", S = "....X..o.o..X..o", H = ".xx..xx.x..x..x." }, { K = "x..x..x...x..x..", S = "....X..o.o..X..o", D = "X...X...X...X...", H = "..x..x..x..x..x." }, "break")
add("Funk & Soul", "Funk", "On the One", 108, { H = "X.x.X.x.X.x.X.x.", S = "....X..o.o.oX..o", K = "x.x.......x..x.." }, { H = "x-x-x-x-x-x-x-..", O = "..............x.", S = "....X..o.o.oX..o", K = "x.x...x...x..x.." }, "break")
add("Funk & Soul", "Funk", "Sixteenth Hats", 102, { H = "X-x-X-x-X-x-X-x-", S = "....X.......X..o", K = "x..x..x.x.x....." }, { H = "X-x-X-x-X-x-X-..", O = "..............x.", S = "....X..o.o..X..o", K = "x..x..x.x.x..x.." }, "snare")
add("Funk & Soul", "Funk", "Second Line", 100, { S = "X-oX--X-ooX-X-oo", K = "x.....x.....x...", P = "....x.......x..." }, { S = "X-oX--X-ooX-X-oo", K = "x..x..x...x.x...", D = "x...x...x...x..." }, "snare", { swing = .2 })
add("Funk & Soul", "Funk", "Go-Go", 98, { H = "x.x.x.x.x.x.x.x.", S = "....X.......X..o", K = "x..x..x...xx...." }, { D = "X...X...X...X...", S = "....X..o....X..o", K = "x..x..x...xx..x." }, "light", { swing = .3 })
add("Funk & Soul", "Soul", "Motown", 120, { H = "X.x.X.x.X.x.X.x.", S = "X...X...X...X...", K = "x.....x.x.....x." }, { D = "X.x.X.x.X.x.X.x.", S = "X...X...X...X...", K = "x.x...x.x.x...x." }, "snare")
add("Funk & Soul", "Soul", "Soul Ballad", 66, { H = "X-xx-xX-xx-x", R = "...X.....X..", K = "x.....x....x" }, { D = "X-xx-xX-xx-x", S = "...X.....X..", K = "x....xx....x" }, "triplet", { soft = true })
add("Funk & Soul", "Soul", "Neo Soul", 84, { H = "x.x.x.x.x.x.x.x.", S = "....x..o....x..o", K = "x..x......xx...." }, { H = "x.x-x.x.x.x-x...", O = "..............-.", S = "....x..o.o..x..o", K = "x..x..x...xx...." }, "light", { swing = .3, soft = true })

-- Hip-hop
add("Hip-Hop", "Hip-Hop", "Lo-Fi", 78, { H = "x.x.x.x.x.x.x.x.", S = "....x.......x...", K = "x..x......x....." }, { H = "x.x.x.x-x.x.x.x-", S = "....x..o....x...", K = "x..x..x...x....." }, "light", { swing = .28, soft = true })
add("Hip-Hop", "Hip-Hop", "West Coast", 94, { H = "x.x.x.x.x.x.x.x.", S = S24, K = "x.....x.x..x...." }, { H = "x-x-x-x-x-x-x-..", O = "..............x.", S = S24, K = "x..x..x.x..x..x." }, "snare")
add("Hip-Hop", "Hip-Hop", "Drill", 142, { H = "x..x..x.x..x..x.", S = "........X.......", K = "x.........x....." }, { H = "x..x..x.x..x-xx.", S = "........X.......", K = "x..x......x..x.." }, "light",
  { alt = { H = "x..x..x.x..x..x.", S = "............X...", K = "..x...x.x......." } })
add("Hip-Hop", "Hip-Hop", "Old School", 102, { H = "x.x.x.x.x.x.x.x.", S = S24, K = "x.....x.x.x....." }, { H = "x.xxx.x.x.xxx.x.", S = "....X..X....X...", K = "x.....x...x....." }, "break")
add("Hip-Hop", "Hip-Hop", "Head Nod", 90, { H = "X.x.X.x.X.x.X.x.", S = "....X.......X...", K = "x.x....x..x....." }, { D = "X...x...X...x...", S = "....X..o.o..X...", K = "x.x....x..x..x.." }, "light", { swing = .24 })

-- Electronic
add("Electronic", "Electronic", "Breakbeat", 132, { H = "X.x.X.x.X.x.X.x.", S = "....X..o.o..X...", K = "x.x.......x....." }, { D = "X.x.X.x.X.x.X.x.", S = "....X..o.o..X..o", K = "x.x....x..x....." }, "break")
add("Electronic", "Electronic", "Big Beat", 114, { H = "X.x.X.x.X.x.X.x.", S = S24, K = "x..x..x...x..x.." }, { O = "X...X...X...X...", S = "....X..o....X..o", K = "x..x..x.x.x..x.." }, "break")
add("Electronic", "Electronic", "Electro", 122, { H = "x-x-x-x-x-x-x-x-", S = S24, K = "x.....x...x....." }, { H = "x-x-x-x-x-x-x-..", O = "..............x.", S = S24, K = "x..x..x...x..x.." }, "toms")
add("Electronic", "Electronic", "Synthwave", 100, { K = FOUR, H = "x-x-x-x-x-x-x-x-", S = S24 }, { K = "x...x...x...x.x.", H = "x-x-x-x-x-x-x-x-", O = "..............x.", S = S24, L = "X..............." }, "toms")
add("Electronic", "Trance", "Trance", 138, { K = FOUR, O = "..X...X...X...X.", S = "....x.......x..." }, { K = FOUR, O = "..X...X...X...X.", H = "x-.-x-.-x-.-x-.-", S = S24 }, "snare")
add("Electronic", "Techno", "Minimal", 126, { K = FOUR, H = "..x...x...x...x.", R = "...-......-....." }, { K = FOUR, H = "..x-..x-..x-..x-", R = "...x..-...x..-.." }, "light")
add("Electronic", "Techno", "Hard Techno", 150, { K = "X...X...X...X...", O = "..x...x...x...x.", F = "...-...-...-...-" }, { K = "X...X...X...X...", O = "..X...X...X...X.", S = S24, F = "...-...-...-...-" }, "snare")
add("Electronic", "Jersey Club", "Jersey Club", 138, { K = "x...x...x..x..x.", S = "....x.......x...", H = "..x...x...x...x." }, { K = "x...x...x..x..x.", S = "...x..x....x..x.", H = "x.x.x.x.x.x.x.x." }, "break")
add("Electronic", "Drum & Bass", "Liquid", 172, { H = "X-x-X-x-X-x-X-x-", S = "....X..o....X...", K = "x.........x....." }, { D = "X.x.X.x.X.x.X.x.", S = "....X..o.o..X..o", K = "x..x......x....." }, "break")
add("Electronic", "Drum & Bass", "Half-Time", 170, { H = "x...x...x...x...", S = "........X.......", K = "x.....x........." }, { D = "X...X...X...X...", S = "........X..o..o.", K = "x..x..x......x.." }, "break")

-- Latin
add("Latin", "Latin", "Samba", 104, { K = "x..-x..-x..-x..-", H = "x-xxx-xxx-xxx-xx", R = "x.x..x.x.x.x..x." }, { K = "x..-x..-x..-x..-", D = "x-xxx-xxx-xxx-xx", S = "x.x..x.x.x.x..x." }, "snare")
add("Latin", "Latin", "Salsa", 96, { D = "x.x-x.x-x.x-x.x-", R = "..x.x...x..x..x.", K = "...x..x....x..x.", T = "............x.x." }, { B = "x.x.x.x.x.x.x.x.", R = "x..x..x...x.x...", K = "...x..x....x..x.", T = "......x.....x.x." }, "light")
add("Latin", "Latin", "Cha-Cha", 122, { B = "X...X...X...X...", K = "x.......x.......", R = "....x...........", T = "............x.x." }, { B = "X.x.X.x.X.x.X.x.", K = "x.....x.x.......", S = "....x...........", T = "............x.x." }, "light")
add("Latin", "Latin", "Cumbia", 92, { H = "x.xxx.xxx.xxx.xx", K = "x...x...x...x...", R = "......x.......x." }, { D = "x.xxx.xxx.xxx.xx", K = "x...x...x...x...", S = "......x.......x.", T = "............x..." }, "light")
add("Latin", "Latin", "Songo", 100, { D = "X...X...X...X...", K = "...x..x....x..x.", S = "..x..o.o.o.x.o.o" }, { B = "X...X...X...X...", K = "...x..x....x..x.", S = "..x.xo.o.o.x.o.o", F = "..............x." }, "break")
add("Latin", "Latin", "Baião", 110, { K = "x..x....x..x....", H = "x-x-x-x-x-x-x-x-", S = "......x.......x." }, { K = "x..x....x..x....", D = "x.x.x.x.x.x.x.x.", S = "...o..x....o..x." }, "snare")

-- Reggae and ska
add("Reggae & Ska", "Reggae", "Rockers", 78, { H = "X.x.X.x.X.x.X.x.", S = "........X.......", K = "x.x...x.x.x...x." }, { H = "X.x.X.x.X.x.X...", O = "..............x.", S = "...o..o.X......o", K = "x.x...x.x.x...x." }, "reggae", { swing = .15 })
add("Reggae & Ska", "Reggae", "Dub", 70, { H = "x.-.x.-.x.-.x.-.", R = "........X..-....", K = "........X......." }, { H = "x..-x..-x..-x...", O = "..............x.", S = "........X.......", R = "..-..-......-...", K = "x.......X......." }, "reggae", { swing = .2, soft = true })
add("Reggae & Ska", "Dancehall", "Dancehall", 96, { K = "x..x..x.x..x..x.", H = "x.x.x.x.x.x.x.x.", S = "......x.......x." }, { K = "x..x....x..x....", H = "x-x-x-x-x-x-x-x-", S = "......X.......X." }, "break")
add("Reggae & Ska", "Ska", "Ska Punk", 178, { H = "..X...X...X...X.", S = S24, K = "x.....x.x......." }, { L = "X...X...X...X...", S = S24, K = "x.x...x.x.x...x." }, "snare")

-- Country and folk
add("Country & Folk", "Country", "Country Two-Step", 118, { H = "x.x.x.x.x.x.x.x.", R = S24, K = "x.......x......." }, { D = "x.x.x.x.x.x.x.x.", S = S24, K = "x.......x.x....." }, "snare")
add("Country & Folk", "Country", "Country Rock", 124, { H = "X.x.X.x.X.x.X.x.", S = S24, K = "x.....x.x......." }, { D = "X.x.X.x.X.x.X.x.", S = S24, K = "x.....x.x.x....." }, "toms")
add("Country & Folk", "Country", "Country Waltz", 108, { K = "x...........", R = "....x...x...", H = "x.x.x.x.x.x." }, { K = "x...........", S = "....x...x...", D = "x.x.x.x.x.x." }, "light", { beats = 3, soft = true })
add("Country & Folk", "Folk", "Folk Stomp", 104, { K = "x...x...x...x...", P = "..x...x...x...x." }, { K = "X...X...X...X...", S = "....x..o....x..o", P = "..x...x...x...x." }, "toms")
add("Country & Folk", "Folk", "Irish Jig", 170, { K = "x.....x.....", S = "x.o.o.x.o.o.", P = "......x....." }, { K = "x.....x.....", D = "X.x.x.X.x.x.", S = "......x...o." }, "snare", { beats = 3 })

-- World
add("World", "World", "Afrobeats", 104, { K = "x...x...x...x...", R = "x..x..x...x.x...", H = "..x...x...x...x." }, { K = "x...x...x...x...", S = "x..x..x...x.x...", H = "x-x-x-x-x-x-x-x-" }, "light", { swing = .12 })
add("World", "World", "Highlife", 118, { B = "x.x.xx.x.x.xx.x.", K = "x.......x.......", R = "....x.......x..." }, { B = "x.x.xx.x.x.xx.x.", K = "x.....x.x.....x.", S = "....x.......x..." }, "light")
add("World", "World", "Baladi", 96, { K = "x.x.....x.......", R = "......x.....x...", H = "...-x-....-...-." }, { K = "x.x.....x.......", S = "......x.....x...", R = "...-..-...-...-.", T = "..............x." }, "light")
add("World", "World", "March", 112, { S = "X.ooX.ooX.ooXoXo", K = "x...x...x...x..." }, { S = "X.ooX.ooXoooXoXo", K = "x...x...x...x...", L = "X..............." }, "snare")

-- Slow
add("Slow", "Slow", "6/8 Ballad", 76, { H = "X.x.x.X.x.x.", S = "......X.....", K = "x.........x." }, { D = "X.x.x.X.x.x.", S = "......X.....", K = "x...x.....x." }, "toms", { beats = 3 })
add("Slow", "Slow", "Post-Rock", 84, { F = "x.-.x.-.x.-.x.-.", K = "x.......x......." }, { L = "X...X...X...X...", F = "x.-.x.-.x.-.x.-.", S = "........X.......", K = "x.....x...x....." }, "toms")
add("Slow", "Slow", "Cinematic Toms", 76, { F = "X..x..x.X.......", M = "..........x.x...", K = "X.......X......." }, { F = "X..x..x.X..x....", M = "..........x.x.x.", K = "X...X...X...X...", S = "............X..." }, "toms")
add("Slow", "Slow", "Dream Pop", 92, { D = "x.x.x.x.x.x.x.x.", S = S24, K = "x.....x.x......." }, { L = "x...x...x...x...", S = S24, K = "x.....x.x.x....." }, "light", { soft = true })

-- Odd time
add("Odd Time", "Odd Time", "7/8 Prog", 140, { H = "X.x.X.x.X.x.x.", S = "....X.....X...", K = "x.....x.x....." }, { D = "X.x.X.x.X.x.x.", S = "....X.....X...", K = "x.x...x.x...x." }, "toms", { beats = 3.5 })
add("Odd Time", "Odd Time", "7/4 Rock", 124, { H = "X.x.X.x.X.x.X.x.X.x.X.x.X.x.", S = "....X.......X.......X.......", K = "x.....x.x.......x.......x.x." }, { D = "X.x.X.x.X.x.X.x.X.x.X.x.X.x.", S = "....X.......X.......X...X...", K = "x.....x.x.....x.x.....x.x.x." }, "toms", { beats = 7 })
add("Odd Time", "Odd Time", "5/4 Rock", 126, { H = "X.x.X.x.X.x.X.x.X.x.", S = "....X.......X.......", K = "x.....x.x.....x.x..." }, { L = "X...X...X...X...X...", S = "....X.......X...X...", K = "x.....x.x.....x...x." }, "toms", { beats = 5 })
add("Odd Time", "Odd Time", "3/4 Rock", 120, { H = "X.x.X.x.X.x.", S = "....X...X...", K = "x.x.......x." }, { L = "X...X...X...", S = "....X...X...", K = "x.x...x...x." }, "toms", { beats = 3 })
add("Odd Time", "Odd Time", "6/4 Groove", 100, { H = "X.x.X.x.X.x.X.x.X.x.X.x.", S = "....X.......X.......X...", K = "x.....x.x.....x.x......." }, { D = "X.x.X.x.X.x.X.x.X.x.X.x.", S = "....X..o....X..o....X..o", K = "x.....x.x..x..x.x.x....." }, "toms", { beats = 6 })

-- Cinematic, in quintuplets: five steps to a beat
add("Cinematic", "Quintuplet", "Quintuplet Toms 3+2", 120, { F = "X..x.X..x.X..x.X..x.", K = "X.........X.........", M = "..-....-....-....-.." }, { F = "X-oX-x-oX-X-oX-x-oX-", K = "X..x.X..x.X..x.X..x.", S = "..........X.........", L = "X.........X........." }, "quintuplet",
  { a2 = { F = "X..x.X..x.X..x......", K = "X.........X.........", M = "..-....-....-....xx.", T = "...............Xx..." } })
add("Cinematic", "Quintuplet", "Quintuplet Toms 2+3", 120, { F = "X.x..X.x..X.x..X.x..", K = "X.........X.........", M = "...-....-....-....-." }, { F = "X-X-oX-X-oX-X-oX-X-o", K = "X.x..X.x..X.x..X.x..", S = "..........X.........", N = "X.........X........." }, "quintuplet",
  { a2 = { F = "X.x..X.x..X.x..X....", K = "X.........X.........", M = "...-....-....-....xx", T = "................xx.." } })
add("Cinematic", "Quintuplet", "Quintuplet Half-Time", 120, { H = "X..x.X..x.X..x.X..x.", S = "..........X.........", K = "X..x...........x..x." }, { L = "X....X....X....X....", F = "...x....x....x....x.", S = "..........X.........", K = "X..x.x.......x.X..x." }, "quintuplet",
  { a2 = { H = "X..x.X..x.X..x.X....", O = "..................x.", S = "..........X......o.o", K = "X..x.....x.....x...." } })
add("Cinematic", "Quintuplet", "Quintuplet Drive", 120, { D = "X..x.X..x.X..x.X..x.", S = ".....X.........X....", K = "X..x......X..x......" }, { L = "X....X....X....X....", H = "...x....x....x....x.", S = ".....X.........X..o.", K = "X..x...x..X..x...x.." }, "quintuplet",
  { a2 = { D = "X..x.X..x.X..x.X..x.", S = ".....X..o......X..oo", K = "X..x......X..xx....." } })
add("Cinematic", "Quintuplet", "Quintuplet Pulse", 120, { H = "x-o-ox-o-ox-o-ox-o-o", K = "x..x................", R = "...............-...." }, { H = "X-x--X-x--X-x--X-x--", K = "x..x......x..x......", F = "...............x..x.", R = "..........x........." }, "heartbeat", { soft = true })
add("Cinematic", "Quintuplet", "Quintuplet Trailer Hits", 120, { K = "X.........X..x......", F = "X.........X..x......", M = "...............-.-.-" }, { K = "X..x.X....X..x.X.x.x", F = "X..x.X....X..x.X.x.x", N = "X.........X.........", S = "..........X........." }, "quintuplet",
  { alt = { K = "X..............x..x.", F = "X..............x..x.", M = "..........-.-.-....." } })

return { beats = beats, fills = FILLS }
