//! Buttons for the host to press. A host can only teach a pedal what is a parameter, so what a foot
//! should reach is one, too.

use nice_plug::prelude::*;

use crate::dsp::looper::Command;

/// Each does something as it goes on, and nothing as it goes off, like a pedal that only makes
/// contact while it is held.
#[derive(Params)]
pub struct PedalParams {
    #[id = "pd_rc"]
    record: BoolParam,
    #[id = "pd_sp"]
    stop: BoolParam,
    #[id = "pd_un"]
    undo: BoolParam,
    #[id = "pd_cl"]
    clear: BoolParam,
    #[id = "pd_nx"]
    next: BoolParam,
    #[id = "pd_pv"]
    previous: BoolParam,
    #[nested(array)]
    favourites: [FavouriteParams; FAVOURITES],
    // Behind the others, as hosts may know those by their number.
    #[id = "pd_ca"]
    catch: BoolParam,
}

/// How many of the favourites have a button of their own.
pub const FAVOURITES: usize = 8;
const BUTTONS: usize = 7 + FAVOURITES;

#[derive(Params)]
struct FavouriteParams {
    #[id = "pd_fv"]
    load: BoolParam,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Loop(Command),
    /// The sound after the present one, or before it.
    Sound {
        forward: bool,
    },
    /// One of the favourites, by its place among them.
    Favourite(usize),
    /// Saves what was just played.
    Catch,
}

impl Press {
    const ALL: [Self; BUTTONS] = [
        Self::Loop(Command::Record),
        Self::Loop(Command::Stop),
        Self::Loop(Command::Undo),
        Self::Loop(Command::Clear),
        Self::Sound { forward: true },
        Self::Sound { forward: false },
        Self::Favourite(0),
        Self::Favourite(1),
        Self::Favourite(2),
        Self::Favourite(3),
        Self::Favourite(4),
        Self::Favourite(5),
        Self::Favourite(6),
        Self::Favourite(7),
        Self::Catch,
    ];
}

impl Default for PedalParams {
    fn default() -> Self {
        let button = |name: &str| BoolParam::new(format!("Pedal {name}"), false);
        Self {
            record: button("Loop Record"),
            stop: button("Loop Stop"),
            undo: button("Loop Undo"),
            clear: button("Loop Clear"),
            next: button("Next Sound"),
            previous: button("Previous Sound"),
            favourites: std::array::from_fn(|index| FavouriteParams {
                load: button(&format!("Favourite {}", index + 1)),
            }),
            catch: button("Catch"),
        }
    }
}

impl PedalParams {
    /// In the order of [`Press::ALL`].
    fn all(&self) -> [&BoolParam; BUTTONS] {
        let first = [&self.record, &self.stop, &self.undo, &self.clear, &self.next, &self.previous];
        std::array::from_fn(|index| match index.checked_sub(first.len()) {
            None => first[index],
            Some(FAVOURITES) => &self.catch,
            Some(place) => &self.favourites[place].load,
        })
    }

    pub fn button(&self, press: Press) -> &BoolParam {
        let index = Press::ALL.iter().position(|other| *other == press).unwrap_or(0);
        self.all()[index]
    }
}

/// Notices when a button goes on.
#[derive(Default)]
pub struct Presses {
    /// None before the first look. A project may have been saved with one on.
    last: Option<[bool; BUTTONS]>,
}

impl Presses {
    pub fn look(&mut self, params: &PedalParams) -> impl Iterator<Item = Press> + use<> {
        let now = params.all().map(BoolParam::value);
        let last = self.last.replace(now).unwrap_or([true; BUTTONS]);
        let pressed: [bool; BUTTONS] = std::array::from_fn(|index| now[index] && !last[index]);
        Press::ALL.into_iter().zip(pressed).filter_map(|(press, pressed)| pressed.then_some(press))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_counts_once_as_it_goes_on() {
        let params = PedalParams::default();
        let set = |press: Press, on: bool| {
            let value = if on { 1.0 } else { 0.0 };
            // SAFETY: the parameter is alive.
            unsafe { params.button(press).as_ptr()._internal_set_normalized_value(value) };
        };
        let record = Press::Loop(Command::Record);
        let next = Press::Sound { forward: true };
        let mut presses = Presses::default();
        let mut look = || presses.look(&params).collect::<Vec<_>>();
        set(record, true);
        assert_eq!(look(), [], "it was saved like that");
        set(record, false);
        assert_eq!(look(), []);
        set(record, true);
        set(next, true);
        assert_eq!(look(), [record, next]);
        assert_eq!(look(), [], "still held");
        set(record, false);
        assert_eq!(look(), []);
        set(record, true);
        assert_eq!(look(), [record]);
        set(Press::Favourite(7), true);
        assert_eq!(look(), [Press::Favourite(7)]);
    }
}
