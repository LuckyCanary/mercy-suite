-- Draws a tab over a video: writes the code that Reaper's video processor runs for each picture.
--
-- A card has `length` in seconds, `strings` from the lowest, `title`, `bars` with `at` in seconds and
-- `quarter` from the card's start and `number`, and `notes` with `at` in seconds, `quarter`, how many
-- `quarters` they last, `string` with 1 as the highest, `fret` and `marks`. Seconds are the player's,
-- quarters are the tab's, so that the tab looks the same however freely it was played.

local M = {}

-- What is written beside a fret, by bits.
local MARKS = {
  { 1, "hammer_pull" }, { 2, "slide" }, { 4, "bend" }, { 8, "vibrato" },
  { 16, "palm_mute" }, { 32, "dead" }, { 64, "harmonic" }, { 128, "tie" },
}

local function bits_of(marks)
  local bits = 0
  for _, group in ipairs(MARKS) do
    for i = 2, #group do if marks[group[i]] then bits = bits | group[1] end end
  end
  return bits
end

local function whole(number, most) return math.max(0, math.min(most, math.floor(number + 0.5))) end

-- Numbers go into the code as text of a fixed width, as thousands of assignments would be slow.
local function lines_of(card)
  local out = {}
  for _, bar in ipairs(card.bars) do
    out[#out + 1] = string.format('add_bar("%06x%05x%04x");', whole(bar.at * 1000, 0xffffff), whole(bar.quarter * 960, 0xfffff), whole(bar.number, 0xffff))
  end
  for _, note in ipairs(card.notes) do
    out[#out + 1] = string.format('add_note("%06x%05x%05x%x%02x%02x");', whole(note.at * 1000, 0xffffff), whole(note.quarter * 960, 0xfffff),
      whole(note.quarters * 960, 0xfffff), whole(note.string, 15), whole(note.fret, 99), bits_of(note.marks or {}))
  end
  return table.concat(out, "\n  ")
end

local NAMES = { "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B" }

local CODE = [==[
// $title
//@param1:style 'Bars, or scrolling' $style 0 1 0.5 1
//@param2:size 'Size' $size 0.12 0.7 0.3 0.01
//@param3:place 'Place, from the top' $place 0 1 0.5 0.01
//@param4:shade 'Background' $shade 0 1 0.5 0.01
//@param5:per_page 'Bars at once' $per_page 1 8 4 1
//@param6:shift 'Earlier or later (s)' 0 -2 2 0 0.01
//@param7:hue 'Colour' $hue 0 1 0.5 0.01
//@param8:words 'Names of strings and bars' 1 0 1 0.5 1

function hex(s, from, n) local(v, c) (
  v = 0;
  loop(n, c = str_getchar(s, from); v = v * 16 + (c >= 97 ? c - 87 : c - 48); from += 1);
  v;
);
function add_bar(s) (
  bar_t[bars] = hex(s, 0, 6) / 1000; bar_q[bars] = hex(s, 6, 5) / 960; bar_n[bars] = hex(s, 11, 4); bars += 1;
);
function add_note(s) (
  note_t[notes] = hex(s, 0, 6) / 1000; note_q[notes] = hex(s, 6, 5) / 960; note_l[notes] = hex(s, 11, 5) / 960;
  note_s[notes] = hex(s, 16, 1); note_f[notes] = hex(s, 17, 2); note_m[notes] = hex(s, 19, 2); notes += 1;
);

ready != 1 ? (
  bar_t = 0; bar_q = 2000; bar_n = 4000; note_t = 10000; note_q = 40000; note_l = 70000; note_s = 100000; note_f = 130000; note_m = 160000;
  bars = notes = 0;
  $data
  bar_t[bars] = $length; bar_q[bars] = $quarters;
  ready = 1;
);

function color(h, light) local(r, g, b) (
  r = 0.5 + 0.5 * cos(6.283 * h); g = 0.5 + 0.5 * cos(6.283 * (h - 0.333)); b = 0.5 + 0.5 * cos(6.283 * (h - 0.667));
  gfx_r = light + (1 - light) * r; gfx_g = light + (1 - light) * g; gfx_b = light + (1 - light) * b;
);
function grey(v, a) ( gfx_r = gfx_g = gfx_b = v; gfx_a = a; );

// Where in the tab the player is, between the notes and bar lines around this moment.
function quarter_at(t) local(i, t0, q0, t1, q1) (
  t0 = 0; q0 = 0; t1 = $length; q1 = $quarters;
  i = 0;
  loop(bars, bar_t[i] <= t ? (t0 = bar_t[i]; q0 = bar_q[i];) : bar_t[i] < t1 ? (t1 = bar_t[i]; q1 = bar_q[i];); i += 1);
  i = 0;
  loop(notes,
    note_t[i] <= t && note_t[i] >= t0 ? (t0 = note_t[i]; q0 = note_q[i];) : note_t[i] > t && note_t[i] < t1 ? (t1 = note_t[i]; q1 = note_q[i];);
    i += 1);
  t1 > t0 ? q0 + (q1 - q0) * min(max((t - t0) / (t1 - t0), 0), 1) : q0;
);

under = input_track(0);
gfx_mode = 0; gfx_a = 1;
under >= 0 ? gfx_blit(under, 1) : (gfx_set(0, 0, 0, 1); gfx_fillrect(0, 0, project_w, project_h););

now = time - shift;
q_now = quarter_at(now);
high = floor(project_h * size); wide = project_w;
top = floor((project_h - high) * place);
strings = $strings;
gap = high / (strings + $room);
first_line = top + gap * ($room - 0.4);
grey(0.04, shade); gfx_fillrect(0, top, wide, high);

left = words > 0.5 ? gap * 1.9 : gap * 0.8;
right = wide - gap * 0.8;
page = 0;
style < 0.5 ? (
  // The page with this moment stays until its last bar is over.
  i = 0; at = 0;
  loop(bars, bar_q[i] <= q_now + 0.0001 ? at = i; i += 1);
  page = floor(at / per_page) * per_page;
  from = bar_q[page]; till = bar_q[min(page + per_page, bars)];
  // The last page may have fewer bars, which keep their width.
  page + per_page > bars && bars > 0 ? till = max(till, from + (bar_q[1] - bar_q[0]) * per_page);
) : (
  span = max((bar_q[1] - bar_q[0]) * per_page, 1);
  from = q_now - span * 0.25; till = from + span;
);
// Room for the first note beside the bar line.
pad = gap * 0.7;
scale = (right - left) / (till - from);
function x_of(q) ( left + pad + (q - from) * (right - left - pad) / (till - from) );

i = 0;
grey(1, 0.45);
loop(strings, gfx_fillrect(left, floor(first_line + i * gap), right - left, max(1, floor(gap * 0.05))); i += 1);

gfx_setfont(gap * 0.62, "Arial");
i = 0;
loop(bars + 1,
  bar_q[i] >= from - 0.001 && bar_q[i] <= till + 0.001 ? (
    x = bar_q[i] >= till - 0.001 && style < 0.5 ? right : x_of(bar_q[i]) - pad;
    grey(1, 0.6); gfx_fillrect(x, first_line, max(1, floor(gap * 0.06)), gap * (strings - 1));
    words > 0.5 && i < bars && x < right - gap ? (sprintf(#n, "%d", bar_n[i]); gfx_a = 0.6; gfx_str_draw(#n, x + gap * 0.15, top + gap * 0.1));
  );
  i += 1);
words > 0.5 ? (
$tuning
);

// What is written over the tab, such as chords. The one that is played stands out.
function written(q, next, text) local(lit, w, h) (
  q >= from - 0.001 && q < till - 0.001 ? (
    lit = q_now >= q - 0.001 && q_now < next - 0.001;
    gfx_setfont(gap * 0.8, "Arial", 'B'); gfx_str_measure(text, w, h);
    lit ? (color(hue, 0.45); gfx_a = 1;) : grey(1, 0.75);
    gfx_str_draw(text, x_of(q) - min(w * 0.5, gap * 0.45), first_line - gap * 1.4);
  );
);
$words

// The line that moves through the bar.
x = x_of(q_now);
now >= 0 && x >= left && x <= right ? (
  color(hue, 0.35); gfx_a = 0.9;
  gfx_fillrect(x - max(1, gap * 0.05), first_line - gap * 0.5, max(2, gap * 0.1), gap * strings);
);

i = 0;
loop(notes,
  q = note_q[i];
  q >= from - 0.001 && q < till - 0.001 ? (
    x = x_of(q); y = first_line + (note_s[i] - 1) * gap; m = note_m[i];
    sounding = q <= q_now + 0.001 && q_now < q + max(note_l[i], 0.12);
    m & 32 ? strcpy(#f, "x") : m & 64 ? sprintf(#f, "<%d>", note_f[i]) : m & 128 ? sprintf(#f, "(%d)", note_f[i]) : sprintf(#f, "%d", note_f[i]);
    gfx_setfont(gap * (sounding ? 1.08 : 0.95), "Arial", 'B');
    gfx_str_measure(#f, w, h);
    // The string doesn't run through the number.
    grey(0.04, max(shade, 0.55)); gfx_fillrect(x - w * 0.5 - gap * 0.08, y - gap * 0.45, w + gap * 0.16, gap * 0.9);
    sounding ? (color(hue, 0.45); gfx_a = 1;) : grey(1, q < q_now ? 0.6 : 1);
    gfx_str_draw(#f, x - w * 0.5, y - h * 0.5);
    m & 31 ? (
      strcpy(#f, "");
      m & 1 ? strcat(#f, "h"); m & 2 ? strcat(#f, "/"); m & 4 ? strcat(#f, "b"); m & 8 ? strcat(#f, "~"); m & 16 ? strcat(#f, "m");
      gfx_setfont(gap * 0.55, "Arial"); gfx_a *= 0.85;
      gfx_str_draw(#f, x + w * 0.5 + gap * 0.08, y - gap * 0.62);
    );
  );
  i += 1);
]==]

-- A card of some bars of a part, played at a speed.
function M.card(part, section, title)
  local start = part.bars[section.first].at
  local card = { title = title, strings = section.strings, length = section.length, bars = {}, notes = {} }
  for i, bar in ipairs(section.bars) do card.bars[i] = { at = bar.from, quarter = part.bars[bar.number].at - start, number = bar.number } end
  card.quarters = part.bars[section.last].at + part.bars[section.last].length - start
  local index = 0
  for _, note in ipairs(part.notes) do
    if note.bar >= section.first and note.bar <= section.last then
      index = index + 1
      card.notes[index] = {
        at = section.notes[index].from, quarter = note.at - start, quarters = note.till - note.at,
        string = note.string, fret = note.fret, marks = note.marks,
      }
    end
  end
  card.words = {}
  for _, text in ipairs(part.texts) do
    local quarter = text.at - start
    -- A bare number, such as the degree of a scale, would look like a fret.
    local is_number = text.words:find("^%s*[b#]?%d+%s*$")
    if quarter >= 0 and quarter < card.quarters and not is_number then card.words[#card.words + 1] = { quarter = quarter, text = text.words } end
  end
  return card
end

-- Text that can stand in the code.
local function clean(text) return (text:gsub('[%c\\"]', " ")) end

-- `look` can have `style`, `size`, `place`, `shade`, `per_page` and `hue`.
function M.code(card, look)
  look = look or {}
  local tuning = {}
  for i = #card.strings, 1, -1 do
    local row = #card.strings - i
    tuning[#tuning + 1] = string.format('  grey(1, 0.6); gfx_str_draw("%s", gap * 0.6, first_line + %d * gap - gap * 0.36);', NAMES[card.strings[i] % 12 + 1], row)
  end
  local words = {}
  for i, one in ipairs(card.words or {}) do
    local next = card.words[i + 1]
    words[i] = string.format('written(%.4f, %.4f, "%s");', one.quarter, next and next.quarter or card.quarters, clean(one.text))
  end
  local values = {
    words = table.concat(words, "\n"), room = #words > 0 and 3 or 2,
    title = clean(card.title), data = lines_of(card), length = string.format("%.4f", card.length),
    quarters = string.format("%.4f", card.quarters), strings = tostring(#card.strings), tuning = table.concat(tuning, "\n"),
    style = look.style or 0, size = look.size or 0.3, place = look.place or 1, shade = look.shade or 0.65,
    per_page = look.per_page or 2, hue = look.hue or 0.12,
  }
  return (CODE:gsub("%$([%a_]+)", function(name) return values[name] and tostring(values[name]) end))
end

-- Two lines of text at the top, over what is below.
-- To get ready in the `lead` seconds before a card: its first page, and the last `beats` counted down
-- in `beat` seconds each.
function M.count_in_code(card, look, lead, beats, beat)
  local code, found = M.code(card, look):gsub("now = time %- shift;", string.format("now = time - %.6f;", lead))
  assert(found == 1)
  return code .. string.format([==[
left_over = %.6f - time;
number = ceil(left_over / %.6f);
number >= 1 && number <= %d ? (
  px = min(project_w, project_h) * 0.45;
  gfx_setfont(px, "Arial", 'B'); gfx_str_measure(sprintf(#count, "%%d", number), w, h);
  x = (project_w - w) * 0.5; y = project_h * 0.4 - h * 0.5;
  gfx_set(0, 0, 0, 0.7); gfx_str_draw(#count, x + px * 0.03, y + px * 0.03);
  gfx_set(1, 1, 1, 1); gfx_str_draw(#count, x, y);
);
]==], lead, beat, beats)
end

function M.title_code(large, small)
  return string.format([==[
//@param1:size 'Size' 0.09 0.02 0.3 0.1 0.005
//@param2:place 'Place, from the top' 0.055 0 1 0.5 0.005
under = input_track(0);
gfx_mode = 0; gfx_a = 1;
under >= 0 ? gfx_blit(under, 1) : (gfx_set(0, 0, 0, 1); gfx_fillrect(0, 0, project_w, project_h););
px = size * min(project_w, project_h); y = place * project_h;
// Fades in, so that it doesn't jump.
seen = min(max(time * 3, 0), 1);
function line(text, px, y, light) local(w, h) (
  gfx_setfont(px, "Arial", 'B'); gfx_str_measure(text, w, h);
  gfx_set(0, 0, 0, 0.7 * seen); gfx_str_draw(text, (project_w - w) * 0.5 + px * 0.05, y + px * 0.05);
  gfx_set(light, light, light, seen); gfx_str_draw(text, (project_w - w) * 0.5, y);
);
line("%s", px, y, 1); line("%s", px * 0.52, y + px * 1.12, 0.85);
]==], clean(large), clean(small))
end

return M
