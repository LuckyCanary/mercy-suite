//! The tour and the tutorials: what each step says, points at and waits for.

use super::controls::Kind;
use super::{EightfoldEditor, Page};
use crate::dsp::Stage;
use crate::params::Link;

pub struct Lesson {
    pub name: &'static str,
    pub about: &'static str,
    pub steps: &'static [Step],
}

pub struct Step {
    pub title: &'static str,
    pub text: &'static str,
    /// Shown when the step starts, if it takes a certain page.
    pub page: Option<Page>,
    /// What to look at.
    pub spot: Option<(Kind, &'static str)>,
    /// Goes on by itself once this turns true. Next always works too.
    pub done: Option<fn(&EightfoldEditor) -> bool>,
}

const fn show(title: &'static str, text: &'static str) -> Step {
    Step { title, text, page: None, spot: None, done: None }
}

impl Step {
    const fn on(self, page: Page) -> Self {
        Self { page: Some(page), ..self }
    }

    const fn at(self, kind: Kind, name: &'static str) -> Self {
        Self { spot: Some((kind, name)), ..self }
    }

    const fn until(self, done: fn(&EightfoldEditor) -> bool) -> Self {
        Self { done: Some(done), ..self }
    }
}

/// Whether the layer shown has such an effect switched on, the first of its kind or a copy.
fn plays(editor: &EightfoldEditor, stage: Stage) -> bool {
    count(editor, stage) > 0
}

fn count(editor: &EightfoldEditor, stage: Stage) -> usize {
    let layer = editor.shown();
    let links = editor.params.links(editor.layer).into_iter();
    links.filter(|link| link.stage() == stage && link.switch(layer).value()).count()
}

/// Whether an effect of this kind holds others.
fn holds(editor: &EightfoldEditor, stage: Stage) -> bool {
    let copies = editor.params.copies(editor.layer);
    let mut within = copies.iter().filter_map(|copy| copy.within.as_ref());
    within.any(|within| within.holder.stage() == stage)
}

fn is_moved(editor: &EightfoldEditor, trigger: bool) -> bool {
    let assignments = editor.params.assignments(editor.layer);
    assignments.iter().any(|assignment| assignment.source.is_trigger() == trigger)
}

fn knob(editor: &EightfoldEditor, stage: Stage, label: &str) -> f32 {
    let link = Link::First(stage);
    let face = link.face(editor.shown());
    let knob = face.knobs.iter().find(|knob| knob.label == label);
    knob.map_or(0.0, |knob| knob.setting.value())
}

/// The first is the tour.
pub const LESSONS: &[Lesson] = &[
    Lesson {
        name: "Welcome tour",
        about: "A quick look at every part of the window. Two minutes, and nothing is changed.",
        steps: &[
            show(
                "Welcome",
                "This is a quick look around. Nothing in it changes your sound, and the sound keeps \
                 playing. Leave whenever you like with End, and find the tour again under Help.",
            ),
            show(
                "Your chain",
                "These tiles are your effects, in the order the sound runs through them. Click one \
                 to see its knobs, drag it to move it, and click its light to switch it.",
            )
            .on(Page::Chain)
            .at(Kind::Area, "Tiles"),
            show(
                "Every effect there is",
                "Click one to add it behind the selected tile, or drag it to its place. You can add \
                 each as often as you like.",
            )
            .on(Page::Chain)
            .at(Kind::Area, "Effects"),
            show(
                "The selected effect",
                "Its knobs are here. Drag up or down to turn them, double-click to reset, click a \
                 value to type one. Presets at the right are for this effect alone.",
            )
            .on(Page::Chain)
            .at(Kind::Area, "Card"),
            show(
                "Layers",
                "Three whole chains can play side by side. Click one to see it, and its light to \
                 hear it.",
            )
            .at(Kind::Area, "Layers"),
            show(
                "Sounds",
                "Click here to browse all sounds and save your own. The arrows beside it step \
                 through them.",
            )
            .at(Kind::Button, "Presets"),
            show(
                "Levels",
                "Set gain by playing finds the right input level. Do this once for your guitar, as \
                 every drive and amp depends on it.",
            )
            .on(Page::Levels)
            .at(Kind::Button, "Set gain by playing"),
            show(
                "Motion",
                "Waves, your playing and macros can turn knobs for you. Right-click any knob to \
                 connect one.",
            )
            .on(Page::Motion)
            .at(Kind::Tab, "Motion"),
            show(
                "Triggers",
                "These switch effects by what you play, such as a hard pick or a high note.",
            )
            .on(Page::Triggers)
            .at(Kind::Tab, "Triggers"),
            show(
                "Help is always here",
                "Tutorials, a manual you can search, and Explain a control, which lets you click \
                 anything to learn what it does. Have fun.",
            )
            .on(Page::Chain)
            .at(Kind::Button, "Help"),
        ],
    },
    Lesson {
        name: "Set your input level",
        about: "Do this first. Every drive, amp and gate depends on how loud you come in.",
        steps: &[
            show("Start listening", "Click Set gain by playing.")
                .on(Page::Levels)
                .at(Kind::Button, "Set gain by playing")
                .until(|editor| editor.meters.is_listening()),
            show(
                "Play hard",
                "Play as hard as you ever do for a few seconds, then click Apply. The gain is \
                 chosen so that your hardest pick still has room.",
            )
            .on(Page::Levels)
            .at(Kind::Knob, "Input gain")
            .until(|editor| !editor.meters.is_listening()),
            show(
                "Done",
                "Presets never touch this knob, so you only do it again for another guitar or \
                 interface.",
            )
            .at(Kind::Knob, "Input gain"),
        ],
    },
    Lesson {
        name: "Build an amp sound",
        about: "Amp, cabinet and room from scratch. It adds effects to the layer you have selected.",
        steps: &[
            show("Add an amp", "Click Amp in the list.")
                .on(Page::Chain)
                .at(Kind::Entry, "Amp")
                .until(|editor| plays(editor, Stage::Amp)),
            show(
                "Add a cabinet",
                "An amp without a speaker is harsh and fizzy. Click Cabinet, so it comes right \
                 behind the amp.",
            )
            .on(Page::Chain)
            .at(Kind::Entry, "Cabinet")
            .until(|editor| plays(editor, Stage::Cabinet)),
            show(
                "Move the microphone",
                "Turn Mic. To the left it points at the bright middle of the speaker, to the right \
                 at its dark edge.",
            )
            .on(Page::Chain)
            .at(Kind::Knob, "Mic"),
            show("Back to the amp", "Click the Amp tile to see its knobs.")
                .on(Page::Chain)
                .at(Kind::Tile, "Amp"),
            show(
                "Set the gain",
                "Turn Gain while you play. Low cleans up when you pick softly, high stays dirty. \
                 The loudness stays about the same, so trust your ears.",
            )
            .on(Page::Chain)
            .at(Kind::Knob, "Gain"),
            show(
                "Give it a room",
                "Click Reverb if there is none yet, and keep its Mix low for rhythm playing. That's \
                 a full rig.",
            )
            .on(Page::Chain)
            .at(Kind::Entry, "Reverb")
            .until(|editor| plays(editor, Stage::Reverb)),
        ],
    },
    Lesson {
        name: "Blend clean and dirty",
        about: "Split the sound in two, distort one path, and bring them back together.",
        steps: &[
            show("Split the sound", "Click Split. It goes behind the selected tile.")
                .on(Page::Chain)
                .at(Kind::Entry, "Split")
                .until(|editor| plays(editor, Stage::Split)),
            show("Dirt on the chain", "Click Drive. It works on the path that goes on.")
                .on(Page::Chain)
                .at(Kind::Entry, "Drive")
                .until(|editor| plays(editor, Stage::Drive)),
            show(
                "Bring them together",
                "Click Return. The clean path is added again right here. The line below the tiles \
                 shows where it runs.",
            )
            .on(Page::Chain)
            .at(Kind::Entry, "Return")
            .until(|editor| plays(editor, Stage::Return)),
            show("Select the split", "Click the Split tile.").on(Page::Chain).at(Kind::Tile, "Split"),
            show(
                "Balance them",
                "Turn Mix: left is only the dirty chain, right only the clean path. Spread moves \
                 them apart in stereo.",
            )
            .on(Page::Chain)
            .at(Kind::Knob, "Mix"),
            show(
                "Effects on the other path",
                "Click Other path and add an effect there, such as Modulation. It only touches the \
                 clean side.",
            )
            .on(Page::Chain)
            .at(Kind::Button, "Other path")
            .until(|editor| holds(editor, Stage::Split)),
            show("More paths", "Every further Split adds one more path, up to your CPU."),
        ],
    },
    Lesson {
        name: "Let your playing move a knob",
        about: "Make an effect answer to how hard you pick.",
        steps: &[
            show("Pick an effect", "Click Drive, or any tile that has a knob you like.")
                .on(Page::Chain)
                .at(Kind::Entry, "Drive")
                .until(|editor| plays(editor, Stage::Drive)),
            show(
                "Connect the envelope",
                "Right-click the Drive knob and choose Envelope. A slider appears for how far it \
                 moves the knob.",
            )
            .on(Page::Chain)
            .at(Kind::Knob, "Drive")
            .until(|editor| is_moved(editor, false)),
            show(
                "Play",
                "Pick softly, then dig in. The dot on the ring shows where the knob is right now. \
                 Drag the amount to the left to turn it down instead.",
            )
            .on(Page::Chain)
            .at(Kind::Knob, "Drive"),
            show("Fine-tune", "Sensitivity sets how softly you can play and still move it.")
                .on(Page::Motion)
                .at(Kind::Knob, "Sensitivity"),
        ],
    },
    Lesson {
        name: "Switch an effect with a trigger",
        about: "Bring in an effect only when you want it, hands on the guitar.",
        steps: &[
            show(
                "Choose what to wait for",
                "Trigger 1 waits for what When says. Louder is a good start: play at the level that \
                 should set it off, then click Set to last pick.",
            )
            .on(Page::Triggers)
            .at(Kind::Knob, "When"),
            show("Pick the effect", "Click Delay in the list if it isn't in the chain.")
                .on(Page::Chain)
                .at(Kind::Entry, "Delay")
                .until(|editor| count(editor, Stage::Delay) > 0),
            show(
                "Connect it",
                "Right-click the effect's name on the card and choose Trigger 1. The effect now \
                 switches over whenever the trigger is on.",
            )
            .on(Page::Chain)
            .at(Kind::Area, "Card")
            .until(|editor| is_moved(editor, true)),
            show("Try it", "Play softly, then hard. The Motion page lists everything connected."),
        ],
    },
    Lesson {
        name: "Tune a voice",
        about: "Autotune on a mic track, from natural to robot.",
        steps: &[
            show("Add Autotune", "Put the plugin on the voice track and click Autotune.")
                .on(Page::Chain)
                .at(Kind::Entry, "Autotune")
                .until(|editor| plays(editor, Stage::Autotune)),
            show("Set the key", "Click the value under Key and choose the key of the song.")
                .on(Page::Chain)
                .at(Kind::Knob, "Key"),
            show("Set the scale", "Choose Major or Minor. Off pulls to the nearest of all notes.")
                .on(Page::Chain)
                .at(Kind::Knob, "Scale")
                .until(|editor| knob(editor, Stage::Autotune, "Scale") > 0.0),
            show(
                "Set the speed",
                "0 ms snaps like a robot. From about 100 ms on it sounds natural and keeps vibrato.",
            )
            .on(Page::Chain)
            .at(Kind::Knob, "Speed"),
        ],
    },
    Lesson {
        name: "Save your sound",
        about: "Keep a sound for every project.",
        steps: &[
            show("Open the sounds", "Click the name at the top.")
                .at(Kind::Button, "Presets")
                .until(|editor| editor.browser.is_open),
            show("Name it", "Type a name here.")
                .at(Kind::Button, "Name")
                .until(|editor| editor.browser.name.trim().len() > 2),
            show("Save it", "Click Save. It is under Yours from now on, in every project.")
                .at(Kind::Button, "Save")
                .until(|editor| editor.browser.name.is_empty()),
        ],
    },
];
