use egui::{Color32, FontId};

pub const BACKGROUND: Color32 = Color32::from_rgb(0x15, 0x17, 0x1c);
pub const CARD: Color32 = Color32::from_rgb(0x1f, 0x22, 0x29);
pub const TRACK: Color32 = Color32::from_rgb(0x3a, 0x3f, 0x4a);
pub const KNOB: Color32 = Color32::from_rgb(0x2c, 0x30, 0x39);
pub const ACCENT: Color32 = Color32::from_rgb(0x4f, 0xc3, 0xc7);
pub const WARNING: Color32 = Color32::from_rgb(0xf2, 0x7a, 0x5e);
pub const TEXT: Color32 = Color32::from_rgb(0xe8, 0xea, 0xee);
pub const TEXT_WEAK: Color32 = Color32::from_rgb(0x9a, 0xa1, 0xae);

pub fn title() -> FontId {
    FontId::proportional(18.0)
}

pub fn heading() -> FontId {
    FontId::proportional(14.0)
}

pub fn small() -> FontId {
    FontId::proportional(11.0)
}

/// Everything in an effect that is switched off stays usable but steps back.
pub fn dim_unless(on: bool, color: Color32) -> Color32 {
    if on { color } else { color.gamma_multiply(0.45) }
}
