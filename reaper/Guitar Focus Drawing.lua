-- Zooms a video in on the guitar and blurs what is around it: the video processor for Guitar Focus.lua
-- and Lesson Video.lua.

local M = {}
local NAME, EXT, KNOBS = "Guitar Focus", "MercyGuitarFocus", 11

local CODE = [==[
// Guitar Focus
//@param1:mid_x 'Middle, across' 0.5 0 1 0.5 0.001
//@param2:mid_y 'Middle, down' 0.55 0 1 0.5 0.001
//@param3:lean 'Lean (degrees)' -12 -90 90 0 0.5
//@param4:long 'Length' 0.8 0.1 1.5 0.8 0.005
//@param5:thick 'Thickness' 0.35 0.05 1 0.35 0.005
//@param6:soft 'Soft edge' 0.35 0.02 1 0.35 0.01
//@param7:blur 'Blur' 0.6 0 1 0.6 0.01
//@param8:zoom 'Zoom in on it' 0.6 0 1 0.5 0.01
//@param9:dim 'Darken around it' 0.15 0 0.9 0.2 0.01
//@param10:show 'Show the area' 0 0 1 0.5 1
//@param11:stand 'Height of the guitar in tall videos' 0.36 0.1 0.9 0.5 0.01

// As videos come, so that nothing has to be converted.
colorspace = 'YV12';
wide = project_w; high = project_h;
input_info(0, in_w, in_h) ? (
  // The area in points of the video itself.
  a = lean * 0.0174533; ca = cos(a); sa = sin(a);
  half_l = long * in_w * 0.5; half_t = thick * in_h * 0.5;
  need_w = 2 * (abs(ca) * max(half_l - half_t, 0) + half_t); need_h = 2 * (abs(sa) * max(half_l - half_t, 0) + half_t);
  // From the whole video to where the area fills the picture, or the width of a tall one.
  tall = high > wide;
  fit = min(wide / in_w, high / in_h);
  closest = max(fit, min(wide / need_w, high * (tall ? 0.5 : 1) / need_h));
  scale = fit * exp(log(closest / fit) * zoom);
  new_w = in_w * scale; new_h = in_h * scale;
  // The middle of the area in the middle, but no further than the video goes.
  left = wide * 0.5 - mid_x * in_w * scale;
  left = new_w >= wide ? min(max(left, wide - new_w), 0) : (wide - new_w) * 0.5;
  tall ? (upper = high * stand - mid_y * in_h * scale; new_h >= high ? upper = min(upper, 0);)
    : (upper = high * 0.5 - mid_y * in_h * scale; upper = new_h >= high ? min(max(upper, high - new_h), 0) : (high - new_h) * 0.5;);
  // What the whole picture shows, in points of the video.
  see_x = -left / scale; see_y = -upper / scale; see_w = wide / scale; see_h = high / scale;

  sharp = gfx_img_resize(sharp, wide, high);
  gfx_dest = sharp; gfx_set(0, 0, 0, 1); gfx_fillrect(0, 0, wide, high);
  // After gfx_set, which resets it.
  SMOOTH = 256; gfx_mode = SMOOTH;
  // Behind it the video again, large enough to leave nothing empty.
  tall && new_h < high ? (
    cover = max(wide / in_w, high / in_h);
    gfx_blit(0, 0, (wide - in_w * cover) * 0.5, (high - in_h * cover) * 0.5, in_w * cover, in_h * cover);
  );
  gfx_blit(0, 0, left, upper, new_w, new_h);
  // Moved up, a tall video ends above the bottom. What is below the guitar is stretched down to it then,
  // which mostly happens behind the tab.
  tall && new_h >= high && upper + new_h < high ? (
    seam = min(high * 0.62, upper + new_h * 0.9); seam_y = (seam - upper) / scale;
    gfx_blit(0, 0, left, seam, new_w, high - seam, 0, seam_y, in_w, in_h - seam_y);
  );

  // Smaller and larger again a few times blurs well and quickly. The first step skips the large sizes.
  steps = 1 + floor(blur * 4.99);
  from = sharp; w = wide * 0.5; h = high * 0.5; i = 0;
  blur > 0 ? (
    loop(steps,
      w = max(8, floor(w * 0.25) * 2); h = max(8, floor(h * 0.25) * 2);
      small[i] = gfx_img_resize(small[i], w, h);
      gfx_dest = small[i]; gfx_a = 1; gfx_blit(from, 0, 0, 0, w, h);
      from = small[i]; i += 1);
    i -= 2;
    while(i >= 0) (
      gfx_img_info(small[i], w, h);
      gfx_dest = small[i]; gfx_a = 1; gfx_blit(from, 0, 0, 0, w, h);
      from = small[i]; i -= 1;
    );
  );

  // Where it is sharp: white inside of the area, black outside, only worked out when a knob moves.
  mask_w = 192; mask_h = 108;
  key = mid_x + mid_y * 3 + lean * 7 + long * 1009 + thick * 2003 + soft * 4001 + zoom * 8009 + stand * 16001 + wide * 0.37 + high * 0.73 + in_w * 0.11;
  key != last_key ? (
    last_key = key;
    mask = gfx_img_resize(mask, mask_w, mask_h);
    gfx_dest = mask; gfx_a = 1;
    edge = max(half_t * soft, 1); core = max(half_l - half_t, 0);
    y = 0;
    loop(mask_h,
      x = 0;
      loop(mask_w,
        px = see_x + (x + 0.5) * see_w / mask_w - mid_x * in_w; py = see_y + (y + 0.5) * see_h / mask_h - mid_y * in_h;
        along = px * ca + py * sa; off = py * ca - px * sa;
        along = max(abs(along) - core, 0);
        v = min(max((half_t - sqrt(along * along + off * off)) / edge + 0.5, 0), 1);
        v = v * v * (3 - 2 * v);
        gfx_r = gfx_g = gfx_b = v; gfx_fillrect(x, y, 1, 1);
        x += 1);
      y += 1);
    full = gfx_img_resize(full, wide, high);
    gfx_dest = full; gfx_blit(mask, 0, 0, 0, wide, high);
  );

  gfx_dest = -1; gfx_a = 1; gfx_blit(from, 0, 0, 0, wide, high);
  keep = 1 - dim;
  // Four points share their colour. Black is 16 and white 235, for the mask too.
  gfx_evalrect(0, 0, wide, high, "
    a1=min(max((s2y1-16)*0.00457,0),1); a2=min(max((s2y2-16)*0.00457,0),1); a3=min(max((s2y3-16)*0.00457,0),1); a4=min(max((s2y4-16)*0.00457,0),1);
    y1=16+(y1-16)*keep; y2=16+(y2-16)*keep; y3=16+(y3-16)*keep; y4=16+(y4-16)*keep; u=128+(u-128)*keep; v=128+(v-128)*keep;
    y1+=(sy1-y1)*a1; y2+=(sy2-y2)*a2; y3+=(sy3-y3)*a3; y4+=(sy4-y4)*a4; u+=(su-u)*a1; v+=(sv-v)*a1;", 0, sharp, "", full);
  show > 0.5 ? (gfx_mode = SMOOTH | 1; gfx_a = 0.25; gfx_blit(full, 0, 0, 0, wide, high); gfx_mode = SMOOTH;);
  gfx_a = 1; gfx_mode = 0;
);
]==]

-- The video processor of a video's item, and the take it is on. Nothing if it isn't a video. A new
-- one starts with the knobs that were remembered last, as the camera often stays where it is.
function M.add_to(item)
  local take = reaper.GetActiveTake(item)
  local source = take and not reaper.TakeIsMIDI(take) and reaper.GetMediaItemTake_Source(take)
  if not source or reaper.GetMediaSourceType(source) ~= "VIDEO" then return end
  local own = M.find(take)
  if own then return take, own end
  local fx = reaper.TakeFX_AddByName(take, "Video processor", -1)
  reaper.TakeFX_SetNamedConfigParm(take, fx, "VIDEO_CODE", CODE)
  reaper.TakeFX_SetNamedConfigParm(take, fx, "renamed_name", NAME)
  local knob = 0
  for value in reaper.GetExtState(EXT, "knobs"):gmatch("%S+") do
    reaper.TakeFX_SetParam(take, fx, knob, tonumber(value))
    knob = knob + 1
  end
  return take, fx
end

function M.find(take)
  for fx = 0, reaper.TakeFX_GetCount(take) - 1 do
    if select(2, reaper.TakeFX_GetNamedConfigParm(take, fx, "renamed_name")) == NAME then return fx end
  end
end

-- Keeps the knobs of the first focus in the project for the next video.
function M.remember()
  for i = 0, reaper.CountMediaItems(0) - 1 do
    local take = reaper.GetActiveTake(reaper.GetMediaItem(0, i))
    local fx = take and M.find(take)
    if fx then
      local values = {}
      for knob = 1, KNOBS do values[knob] = string.format("%.4f", (reaper.TakeFX_GetParam(take, fx, knob - 1))) end
      -- "Show the area" is only for setting it.
      values[10] = "0"
      reaper.SetExtState(EXT, "knobs", table.concat(values, " "), true)
      return true
    end
  end
end

return M
