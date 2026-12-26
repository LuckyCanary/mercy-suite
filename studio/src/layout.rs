//! Where everything is in the picture, for each kind of video.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Webcam,
    /// A second camera, close to a hand.
    HandCam,
    /// The window of Mercy Suite.
    Suite,
    /// Only room for it: the tab is made from the take afterwards.
    Tab,
}

impl Part {
    pub const ALL: [Self; 4] = [Self::Webcam, Self::HandCam, Self::Suite, Self::Tab];

    pub fn name(self) -> &'static str {
        match self {
            Self::Webcam => "Webcam",
            Self::HandCam => "Second camera",
            Self::Suite => "Mercy Suite",
            Self::Tab => "Tab",
        }
    }
}

/// In pixels of the video.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Place {
    /// The upper part of so much of the height, and what is left below.
    fn split_down(self, share: f32) -> [Self; 2] {
        let height = share * self.height;
        let below = Self { y: self.y + height, height: self.height - height, ..self };
        [Self { height, ..self }, below]
    }

    /// The left part of so much of the width, and what is left beside it.
    fn split_across(self, share: f32) -> [Self; 2] {
        let width = share * self.width;
        let beside = Self { x: self.x + width, width: self.width - width, ..self };
        [Self { width, ..self }, beside]
    }

    /// A smaller picture of the same shape in the upper right corner.
    fn corner(self, share: f32) -> Self {
        let edge = 0.02 * self.width.min(self.height);
        let (width, height) = (share * self.width, share * self.height);
        Self { x: self.x + self.width - width - edge, y: self.y + edge, width, height }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Lesson,
    Tone,
    Playthrough,
    TabFocus,
    CloseUp,
    Short,
}

impl Layout {
    pub const ALL: [Self; 6] =
        [Self::Lesson, Self::Tone, Self::Playthrough, Self::TabFocus, Self::CloseUp, Self::Short];

    pub fn name(self) -> &'static str {
        match self {
            Self::Lesson => "Lesson",
            Self::Tone => "Tone",
            Self::Playthrough => "Playthrough",
            Self::TabFocus => "Tab focus",
            Self::CloseUp => "Close-up",
            Self::Short => "Short",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Lesson => "You, with the tab below. For teaching a riff.",
            Self::Tone => "Mercy Suite large, you in the corner. For showing a sound.",
            Self::Playthrough => "Only you, as large as it gets. For demos and covers.",
            Self::TabFocus => "A large tab with you above it. For going note by note.",
            Self::CloseUp => "Two cameras side by side. For technique.",
            Self::Short => "Tall, for Shorts, TikTok and Reels.",
        }
    }

    /// The others are about the tab, which can't be put into the video yet.
    pub fn is_ready(self) -> bool {
        !matches!(self, Self::Lesson | Self::TabFocus)
    }

    /// What is on when the layout is chosen for the first time.
    pub fn parts(self) -> &'static [Part] {
        match self {
            Self::Lesson | Self::TabFocus | Self::Short => &[Part::Webcam, Part::Tab],
            Self::Tone => &[Part::Webcam, Part::Suite],
            Self::Playthrough => &[Part::Webcam],
            Self::CloseUp => &[Part::Webcam, Part::HandCam, Part::Tab],
        }
    }

    /// The size of the video.
    pub fn canvas(self) -> [f32; 2] {
        match self {
            Self::Short => [1080.0, 1920.0],
            _ => [1920.0, 1080.0],
        }
    }

    /// Where the parts go that are on, from the back to the front. What is off leaves its room to
    /// the others.
    pub fn places(self, on: &[Part]) -> Vec<(Part, Place)> {
        let [width, height] = self.canvas();
        let mut room = Place { x: 0.0, y: 0.0, width, height };
        let mut places = Vec::new();
        let pictures: Vec<Part> =
            self.order().into_iter().filter(|part| on.contains(part)).collect();
        if on.contains(&Part::Tab) {
            let share = match self {
                _ if pictures.is_empty() => 1.0,
                Self::TabFocus => 0.6,
                Self::Short => 0.35,
                _ => 0.28,
            };
            let [above, tab] = room.split_down(1.0 - share);
            room = above;
            places.push((Part::Tab, tab));
        }
        match (self, pictures.as_slice()) {
            (_, []) => {}
            (_, [only]) => places.push((*only, room)),
            // On top of each other, as there is little width.
            (Self::Short, [first, rest @ ..]) => {
                let [top, mut below] = room.split_down(1.0 / pictures.len() as f32);
                places.push((*first, top));
                for (index, part) in rest.iter().enumerate() {
                    let [next, left] = below.split_down(1.0 / (rest.len() - index) as f32);
                    places.push((*part, next));
                    below = left;
                }
            }
            (Self::TabFocus | Self::CloseUp, [first, second, rest @ ..]) => {
                let [left, right] = room.split_across(0.5);
                places.extend([(*first, left), (*second, right)]);
                places.extend(rest.iter().map(|part| (*part, room.corner(0.3))));
            }
            (_, [main, rest @ ..]) => {
                places.push((*main, room));
                let mut corner = room.corner(0.3);
                for part in rest {
                    places.push((*part, corner));
                    corner.y += corner.height * 1.06;
                }
            }
        }
        places
    }

    /// The most important first.
    fn order(self) -> [Part; 3] {
        match self {
            Self::Tone => [Part::Suite, Part::Webcam, Part::HandCam],
            _ => [Part::Webcam, Part::HandCam, Part::Suite],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every choice of parts there is.
    fn choices() -> impl Iterator<Item = Vec<Part>> {
        (0..16).map(|bits| {
            let parts = Part::ALL.into_iter().enumerate();
            parts.filter(|(index, _)| bits >> index & 1 == 1).map(|(_, part)| part).collect()
        })
    }

    #[test]
    fn whatever_is_on_has_its_place_in_the_picture() {
        for layout in Layout::ALL {
            let [width, height] = layout.canvas();
            for on in choices() {
                let places = layout.places(&on);
                assert_eq!(places.len(), on.len(), "{layout:?} {on:?}");
                for (part, place) in &places {
                    assert!(on.contains(part));
                    assert!(place.width > 200.0 && place.height > 100.0, "{layout:?} {part:?}");
                    assert!(place.x >= 0.0 && place.y >= 0.0, "{layout:?} {on:?} {place:?}");
                    let (right, bottom) = (place.x + place.width, place.y + place.height);
                    assert!(right <= width + 0.5 && bottom <= height + 0.5, "{layout:?} {on:?}");
                }
                // Nothing is ever in front of the tab.
                if let Some((_, tab)) = places.iter().find(|(part, _)| *part == Part::Tab) {
                    for (part, place) in places.iter().filter(|(part, _)| *part != Part::Tab) {
                        assert!(place.y + place.height <= tab.y + 0.5, "{layout:?} {part:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_single_part_fills_the_picture() {
        for layout in Layout::ALL {
            let [width, height] = layout.canvas();
            for part in Part::ALL {
                let whole = Place { x: 0.0, y: 0.0, width, height };
                assert_eq!(layout.places(&[part]), [(part, whole)], "{layout:?}");
            }
        }
    }
}
