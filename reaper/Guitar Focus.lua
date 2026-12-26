-- Guitar Focus: zooms a video in on the guitar and blurs what is around it.
--
-- Select the video item and run it. It puts a video processor on the item, whose knobs say where the
-- guitar is: the middle of the area, how it leans, how long and how thick it is. All can be
-- automated, for a guitar that moves. Running it again shows them again.

local NAME = "Guitar Focus"
local test = guitar_focus_test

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

// As videos come, so that nothing has to be converted.
colorspace = 'YV12';
wide = project_w; high = project_h;
input_info(0, in_w, in_h) ? (
  // The whole video, as large as it fits.
  fit = min(wide / in_w, high / in_h);
  a = lean * 0.0174533; ca = cos(a); sa = sin(a);
  half_l = long * wide * 0.5; half_t = thick * high * 0.5;
  // How much of the picture the area needs in both directions, and so how far to zoom.
  need_w = 2 * (abs(ca) * max(half_l - half_t, 0) + half_t); need_h = 2 * (abs(sa) * max(half_l - half_t, 0) + half_t);
  closest = max(1, min(wide / need_w, high / need_h));
  scale = exp(log(closest) * zoom);
  // The picture never shows what is outside of the video.
  see_w = wide / scale; see_h = high / scale;
  see_x = min(max(mid_x * wide - see_w * 0.5, 0), wide - see_w);
  see_y = min(max(mid_y * high - see_h * 0.5, 0), high - see_h);

  sharp = gfx_img_resize(sharp, wide, high);
  SMOOTH = 256;
  gfx_dest = sharp; gfx_set(0, 0, 0, 1); gfx_fillrect(0, 0, wide, high);
  // After gfx_set, which resets it.
  gfx_mode = SMOOTH;
  gfx_blit(0, 0, ((wide - in_w * fit) * 0.5 - see_x) * scale, ((high - in_h * fit) * 0.5 - see_y) * scale, in_w * fit * scale, in_h * fit * scale);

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
  key = mid_x + mid_y * 3 + lean * 7 + long * 1009 + thick * 2003 + soft * 4001 + zoom * 8009 + wide * 0.37 + high * 0.73;
  key != last_key ? (
    last_key = key;
    mask = gfx_img_resize(mask, mask_w, mask_h);
    gfx_dest = mask; gfx_a = 1;
    edge = max(half_t * soft, 1); core = max(half_l - half_t, 0);
    y = 0;
    loop(mask_h,
      x = 0;
      loop(mask_w,
        px = see_x + (x + 0.5) * see_w / mask_w - mid_x * wide; py = see_y + (y + 0.5) * see_h / mask_h - mid_y * high;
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

local function add_to(item)
  local take = reaper.GetActiveTake(item)
  local source = take and not reaper.TakeIsMIDI(take) and reaper.GetMediaItemTake_Source(take)
  if not source or reaper.GetMediaSourceType(source) ~= "VIDEO" then return end
  for fx = 0, reaper.TakeFX_GetCount(take) - 1 do
    if select(2, reaper.TakeFX_GetNamedConfigParm(take, fx, "renamed_name")) == NAME then return take, fx end
  end
  local fx = reaper.TakeFX_AddByName(take, "Video processor", -1)
  reaper.TakeFX_SetNamedConfigParm(take, fx, "VIDEO_CODE", CODE)
  reaper.TakeFX_SetNamedConfigParm(take, fx, "renamed_name", NAME)
  return take, fx
end

if test then test.add_to = add_to return end

reaper.Undo_BeginBlock()
local take, fx
for i = 0, reaper.CountSelectedMediaItems(0) - 1 do
  local one, own = add_to(reaper.GetSelectedMediaItem(0, i))
  if one then take, fx = one, own end
end
reaper.Undo_EndBlock(NAME, -1)
if take then
  reaper.TakeFX_Show(take, fx, 3)
  reaper.Main_OnCommand(50125, 0) -- the video window
else reaper.MB("Select the video first: click its item in the project.", NAME, 0) end
