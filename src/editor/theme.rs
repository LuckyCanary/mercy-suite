use egui::{Color32, Context, CornerRadius, FontId, Stroke, Visuals};

pub const BACKGROUND: Color32 = Color32::from_rgb(0x11, 0x13, 0x18);
pub const CARD: Color32 = Color32::from_rgb(0x1c, 0x1f, 0x27);
pub const RAISED: Color32 = Color32::from_rgb(0x28, 0x2c, 0x36);
pub const TRACK: Color32 = Color32::from_rgb(0x3b, 0x41, 0x4e);
pub const ACCENT: Color32 = Color32::from_rgb(0x4f, 0xc8, 0xcc);
/// Whatever moves knobs by itself.
pub const MOTION: Color32 = Color32::from_rgb(0xf0, 0x82, 0xb8);
pub const WARNING: Color32 = Color32::from_rgb(0xf4, 0x5d, 0x5d);
pub const TEXT: Color32 = Color32::from_rgb(0xee, 0xf0, 0xf4);
pub const TEXT_WEAK: Color32 = Color32::from_rgb(0xa3, 0xaa, 0xb8);

pub const CORNER: f32 = 8.0;

pub fn title() -> FontId {
    FontId::proportional(19.0)
}

pub fn heading() -> FontId {
    FontId::proportional(14.5)
}

pub fn value() -> FontId {
    FontId::proportional(13.0)
}

pub fn small() -> FontId {
    FontId::proportional(12.0)
}

pub fn scaled(font: FontId, scale: f32) -> FontId {
    FontId { size: scale * font.size, ..font }
}

/// Everything in an effect that is switched off stays usable but steps back.
pub fn dim_unless(on: bool, color: Color32) -> Color32 {
    if on { color } else { color.gamma_multiply(0.45) }
}

/// Gives menus, fields and buttons the colours of the rest of the window.
pub fn apply(context: &Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = CARD;
    visuals.panel_fill = BACKGROUND;
    visuals.text_edit_bg_color = Some(BACKGROUND);
    visuals.window_stroke = Stroke::new(1.0, TRACK);
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.0, TEXT);
    let widgets = &mut visuals.widgets;
    for (state, body, text) in [
        (&mut widgets.noninteractive, CARD, TEXT_WEAK),
        (&mut widgets.inactive, RAISED, TEXT_WEAK),
        (&mut widgets.hovered, TRACK, TEXT),
        (&mut widgets.active, TRACK, TEXT),
        (&mut widgets.open, TRACK, TEXT),
    ] {
        state.weak_bg_fill = body;
        state.bg_fill = body;
        state.fg_stroke = Stroke::new(1.0, text);
        state.corner_radius = CornerRadius::same(5);
        state.expansion = 0.0;
    }
    // Fields would be hard to find on the background without an edge.
    widgets.inactive.bg_stroke = Stroke::new(1.0, TRACK);
    widgets.hovered.bg_stroke = Stroke::new(1.0, TEXT_WEAK);
    context.set_visuals(visuals);
}
