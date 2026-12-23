//! The sounds to choose from: the built-in ones and those saved on this computer, whole or for a
//! single effect.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

use crate::dsp::Stage;
use crate::modulation::{Assignment, Target, source_prefix, write_assignments};
use crate::params::{
    CopyParams, EightfoldParams, LayerParams, Link, read_copies, stage_name, stage_prefix,
    write_copies,
};
use crate::presets::{Bank, EFFECT_PRESETS, PRESETS, Preset};

const EXTENSION: &str = "preset";
const LONGEST_NAME: usize = 60;
/// Where a layer is heard beside the others, which is no part of its sound.
const MIX_IDS: [&str; 4] = ["ly_on", "ly_pn", "ly_mt", "ly_so"];

/// What belongs to the instrument that is plugged in and not to any sound.
const INSTRUMENT_ID: &str = "tm_gn";

/// Settings and the normalized values they should get.
pub type Targets = Vec<(ParamPtr, f32)>;

/// Whatever a sound doesn't name is at its default.
pub struct Sound {
    pub name: String,
    /// None for those saved by the user or made for one effect.
    pub bank: Option<Bank>,
    /// In the units of the knobs, by the parameter ids of the first layer, and the amounts of
    /// assignments, by ids as [`Assignment::read`] takes them.
    values: BTreeMap<String, f32>,
    /// Its copies of effects, as [`read_copies`] takes them.
    copies: String,
}

impl From<&Preset> for Sound {
    fn from(preset: &Preset) -> Self {
        let values = preset.values.iter().map(|(id, value)| ((*id).to_owned(), *value)).collect();
        Self {
            name: preset.name.to_owned(),
            bank: Some(preset.bank),
            values,
            copies: String::new(),
        }
    }
}

impl Sound {
    fn target(&self, id: &str, param: ParamPtr) -> f32 {
        // SAFETY: callers pass settings of parameters they hold a reference to.
        unsafe {
            match self.values.get(id) {
                Some(value) => param.preview_normalized(*value),
                None => param.default_normalized_value(),
            }
        }
    }

    /// Everything the sound sets: one layer's effects, level and switch, but not where or whether
    /// it is heard beside the others. What the layers share is only set while no other layer is on.
    pub fn targets(&self, params: &EightfoldParams, layer: usize) -> Targets {
        let mut others = params.layers.iter().enumerate().filter(|(index, _)| *index != layer);
        let alone = others.all(|(_, other)| !other.mix.on.value());
        let mut targets: Targets = sound_params(params, layer, alone)
            .into_iter()
            .map(|(id, param)| (param, self.target(&id, param)))
            .collect();
        targets.push((params.layers[layer].mix.on.as_ptr(), 1.0));
        targets
    }

    /// The copies the sound brings, new each time.
    pub fn copies(&self) -> Vec<CopyParams> {
        read_copies(&self.copies)
    }

    /// What moves its knobs.
    pub fn assignments(&self) -> Vec<Assignment> {
        self.values.iter().filter_map(|(id, amount)| Assignment::read(id, *amount)).collect()
    }

    /// Whether a layer still is as the sound left it.
    pub fn is_set(&self, params: &EightfoldParams, layer: usize) -> bool {
        let (own, there) = (self.assignments(), params.assignments(layer));
        are_set(&self.targets(params, layer))
            && write_copies(&params.copies(layer)) == self.copies
            && own.len() == there.len()
            && own.iter().all(|assignment| there.contains(assignment))
    }

    /// Adds the copies and assignments to those a layer has. The copies get new numbers, and
    /// their assignments follow.
    pub fn add_chain(&self, params: &EightfoldParams, layer: usize) {
        let mut copies = params.copies(layer);
        let there = copies.len();
        let own = self.copies();
        let old: Vec<u32> = own.iter().map(CopyParams::number).collect();
        copies.extend(own.into_iter().map(|copy| CopyParams::new(copy.knobs, copy.after)));
        params.set_copies(layer, copies);
        let new: Vec<u32> = params.copies(layer)[there..].iter().map(CopyParams::number).collect();
        for Assignment { source, target, amount } in self.assignments() {
            let copy = match target.copy {
                None => None,
                Some(number) => match old.iter().position(|old| *old == number) {
                    Some(index) => Some(new[index]),
                    None => continue,
                },
            };
            params.assign(layer, Assignment { source, target: Target { copy, ..target }, amount });
        }
    }

    /// The settings of the sources the sound uses, except for those already moving something.
    /// Belongs before [`add_chain`](Self::add_chain).
    pub fn added_sources(&self, params: &EightfoldParams, layer: usize) -> Targets {
        let there = params.assignments(layer);
        let own = self.assignments();
        let added: Vec<&str> = own
            .iter()
            .filter(|own| !there.iter().any(|other| other.source == own.source))
            .filter_map(|own| source_prefix(own.source))
            .collect();
        let settings = params.layers[layer].sources.param_map().into_iter();
        settings
            .filter(|(id, ..)| added.iter().any(|prefix| id.starts_with(prefix)))
            .map(|(id, param, _)| (param, self.target(&id, param)))
            .collect()
    }

    /// Only the settings of one effect, which is switched on.
    pub fn effect_targets(&self, layer: &LayerParams, link: &Link) -> Targets {
        self.effect_values(&link.knobs(layer), link.switch(layer))
    }

    fn effect_values(&self, settings: &[(String, ParamPtr)], switch: &BoolParam) -> Targets {
        let mut targets: Targets =
            settings.iter().map(|(id, param)| (*param, self.target(id, *param))).collect();
        targets.push((switch.as_ptr(), 1.0));
        targets
    }

    /// The effects the sound switches on, for adding them to what a layer already plays.
    pub fn added_targets(&self, layer: &LayerParams) -> Targets {
        let mut targets: Targets = self
            .effects(layer)
            .into_iter()
            .flat_map(|stage| self.effect_targets(layer, &Link::First(stage)))
            .collect();
        targets.push((layer.mix.on.as_ptr(), 1.0));
        targets
    }

    pub fn effects(&self, layer: &LayerParams) -> Vec<Stage> {
        Stage::ALL.into_iter().filter(|stage| self.uses(layer, *stage)).collect()
    }

    fn uses(&self, layer: &LayerParams, stage: Stage) -> bool {
        self.target(&format!("{}on", stage_prefix(stage)), layer.switch(stage).as_ptr()) > 0.5
    }

    /// One setting per line, its id and its value. What can't be read is left out, as are
    /// settings only a later version knows once the sound is loaded.
    fn read(path: &Path) -> Option<Self> {
        let name = path.file_stem()?.to_str()?.to_owned();
        let text = std::fs::read_to_string(path).ok()?;
        let values = text
            .lines()
            .filter_map(|line| {
                let (id, value) = line.split_once(' ')?;
                let value: f32 = value.trim().parse().ok()?;
                value.is_finite().then(|| (id.to_owned(), value))
            })
            .collect();
        Some(Self { name, bank: None, values, copies: write_copies(&read_copies(&text)) })
    }
}

/// What a whole sound is made of, by the ids of the first layer.
fn sound_params(params: &EightfoldParams, layer: usize, shared: bool) -> Vec<(String, ParamPtr)> {
    let mut map = params.layers[layer].param_map();
    if shared {
        map.extend(params.trim.param_map());
        map.extend(params.limiter.param_map());
        map.extend(params.macros.param_map());
    }
    map.into_iter()
        .filter(|(id, ..)| !MIX_IDS.contains(&id.as_str()) && id != INSTRUMENT_ID)
        .map(|(id, param, _)| (id, param))
        .collect()
}

fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

pub fn are_set(targets: &Targets) -> bool {
    targets.iter().all(|(param, target)| {
        // SAFETY: targets are used up while the parameters they were made from are borrowed.
        same(unsafe { param.unmodulated_normalized_value() }, *target)
    })
}

pub fn apply(targets: &Targets, host: &GuiContext) {
    for (param, target) in targets {
        // SAFETY: as in `are_set`, and each change is wrapped in its own begin and end.
        unsafe {
            if param.unmodulated_normalized_value() != *target {
                host.raw_begin_set_parameter(*param);
                host.raw_set_parameter_normalized(*param, *target);
                host.raw_end_set_parameter(*param);
            }
        }
    }
}

/// What can be part of a file's name on every system.
pub fn clean_name(name: &str) -> String {
    let allowed = |c: &char| !c.is_control() && !"<>:\"/\\|?*".contains(*c);
    let name: String = name.trim().chars().filter(allowed).take(LONGEST_NAME).collect();
    name.trim_matches([' ', '.']).to_owned()
}

pub struct Library {
    /// None if the system names no place for it.
    folder: Option<PathBuf>,
    /// The user's own first, then the built-in ones bank by bank.
    pub sounds: Vec<Sound>,
    /// Those the user saved for one effect.
    effects: Vec<(Stage, Sound)>,
    built_in: Vec<(Stage, Sound)>,
}

impl Library {
    /// Reads the sounds saved in the folder, which need not exist yet.
    pub fn open(folder: Option<PathBuf>) -> Self {
        let built_in = EFFECT_PRESETS
            .iter()
            .map(|(stage, name, values)| {
                let values = values.iter().map(|(id, value)| ((*id).to_owned(), *value)).collect();
                (
                    *stage,
                    Sound { name: (*name).to_owned(), bank: None, values, copies: String::new() },
                )
            })
            .collect();
        let mut library = Self { folder, sounds: Vec::new(), effects: Vec::new(), built_in };
        library.refresh();
        library
    }

    /// Other windows of the plugin save sounds too.
    pub fn refresh(&mut self) {
        self.sounds = self.read_all(None);
        for bank in Bank::ALL {
            let presets = PRESETS.iter().filter(|preset| preset.bank == bank);
            self.sounds.extend(presets.map(Sound::from));
        }
        self.effects = Stage::ALL
            .into_iter()
            .flat_map(|stage| {
                self.read_all(Some(stage)).into_iter().map(move |sound| (stage, sound))
            })
            .collect();
    }

    fn folder_of(&self, stage: Option<Stage>) -> Option<PathBuf> {
        let folder = self.folder.as_ref()?;
        Some(match stage {
            Some(stage) => folder.join(stage_name(stage)),
            None => folder.clone(),
        })
    }

    fn read_all(&self, stage: Option<Stage>) -> Vec<Sound> {
        let files = self.folder_of(stage).and_then(|folder| std::fs::read_dir(folder).ok());
        let mut sounds: Vec<Sound> = files
            .into_iter()
            .flatten()
            .filter_map(|file| {
                let path = file.ok()?.path();
                (path.extension()? == EXTENSION).then(|| Sound::read(&path)).flatten()
            })
            .collect();
        sounds.sort_by_key(|sound| sound.name.to_lowercase());
        sounds
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.sounds.iter().position(|sound| sound.name == name)
    }

    /// Whether saving under this name replaces a sound of the user's. Some systems don't tell
    /// capitals apart in the names of files.
    pub fn replaces(&self, stage: Option<Stage>, name: &str) -> bool {
        let name = name.to_lowercase();
        let taken = |sound: &Sound| sound.bank.is_none() && sound.name.to_lowercase() == name;
        match stage {
            Some(stage) => self.effects.iter().any(|(of, sound)| *of == stage && taken(sound)),
            None => self.sounds.iter().any(taken),
        }
    }

    /// Whether a sound may be saved under this name: the built-in ones keep theirs, whatever the
    /// case, so a name always means one sound.
    pub fn is_free(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        !name.is_empty()
            && !self
                .sounds
                .iter()
                .any(|sound| sound.bank.is_some() && sound.name.to_lowercase() == name)
    }

    /// The presets for one effect: those saved for it, the built-in ones, then what each whole sound does with it,
    /// leaving out repeats and the defaults.
    pub fn for_effect(&self, layer: &LayerParams, link: &Link) -> Vec<(&Sound, Targets)> {
        let stage = link.stage();
        let (settings, switch) = (link.knobs(layer), link.switch(layer));
        let mut found: Vec<(&Sound, Targets)> = self
            .effects
            .iter()
            .filter(|(of, _)| *of == stage)
            .map(|(_, sound)| (sound, sound.effect_values(&settings, switch)))
            .collect();
        let own = found.len();
        let plain = default_effect(layer, link);
        let equal = |a: &Targets, b: &Targets| a.iter().zip(b).all(|(a, b)| same(a.1, b.1));
        let built_in = self.built_in.iter().filter(|(of, _)| *of == stage).map(|(_, sound)| sound);
        let whole = self.sounds.iter().filter(|sound| sound.uses(layer, stage));
        for sound in built_in.chain(whole) {
            let targets = sound.effect_values(&settings, switch);
            let known = found[own..].iter().any(|(_, other)| equal(other, &targets));
            if !known && !equal(&plain, &targets) {
                found.push((sound, targets));
            }
        }
        found
    }

    pub fn is_saved(&self, stage: Stage, sound: &Sound) -> bool {
        self.effects.iter().any(|(of, saved)| *of == stage && std::ptr::eq(saved, sound))
    }

    /// Saves a layer's whole sound, or one of its effects, over any of the same name.
    pub fn save(
        &mut self,
        params: &EightfoldParams,
        layer: usize,
        link: Option<&Link>,
        name: &str,
    ) -> io::Result<()> {
        let settings = match link {
            Some(link) => link.knobs(&params.layers[layer]),
            None => sound_params(params, layer, true),
        };
        let mut text = String::new();
        for (id, param) in settings {
            // SAFETY: `params` is borrowed for the whole call.
            let (now, default, value) = unsafe {
                (
                    param.unmodulated_normalized_value(),
                    param.default_normalized_value(),
                    param.unmodulated_plain_value(),
                )
            };
            if now != default {
                text += &format!("{id} {value}\n");
            }
        }
        if link.is_none() {
            text += &write_copies(&params.copies(layer));
            text += &write_assignments(&params.assignments(layer));
        }
        let path = self.path(link.map(Link::stage), name)?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // Written beside the old file first, so a full disk doesn't cost the old sound.
        let unfinished = path.with_extension("tmp");
        std::fs::write(&unfinished, text)?;
        std::fs::rename(&unfinished, &path)?;
        self.refresh();
        Ok(())
    }

    pub fn delete(&mut self, stage: Option<Stage>, name: &str) -> io::Result<()> {
        std::fs::remove_file(self.path(stage, name)?)?;
        self.refresh();
        Ok(())
    }

    fn path(&self, stage: Option<Stage>, name: &str) -> io::Result<PathBuf> {
        let folder = self.folder_of(stage).ok_or_else(|| io::Error::other("no folder for it"))?;
        Ok(folder.join(format!("{name}.{EXTENSION}")))
    }
}

/// The effect switched on with all its knobs at their defaults.
pub fn default_effect(layer: &LayerParams, link: &Link) -> Targets {
    let sound =
        Sound { name: String::new(), bank: None, values: BTreeMap::new(), copies: String::new() };
    sound.effect_targets(layer, link)
}

/// Where this system keeps the files of programs for each user.
pub fn default_folder() -> Option<PathBuf> {
    let from = |name: &str| std::env::var_os(name).filter(|path| !path.is_empty());
    let base = if cfg!(windows) {
        PathBuf::from(from("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        Path::new(&from("HOME")?).join("Library/Application Support")
    } else {
        from("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(Path::new(&from("HOME")?).join(".local/share")))?
    };
    Some(base.join("Eightfold").join("Presets"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for each test, removed at the end.
    pub(crate) struct Folder(pub PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("eightfold-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn set(targets: &Targets) {
        for (param, target) in targets {
            // SAFETY: the tests keep the parameters alive and use them on one thread.
            unsafe { param._internal_set_normalized_value(*target) };
        }
    }

    fn sound<'a>(library: &'a Library, name: &str) -> &'a Sound {
        &library.sounds[library.find(name).expect(name)]
    }

    #[test]
    fn a_saved_sound_comes_back_as_it_was() {
        let folder = Folder::new("whole");
        let mut library = Library::open(Some(folder.0.clone()));
        for index in 0..library.sounds.len() {
            let params = EightfoldParams::default();
            set(&library.sounds[index].targets(&params, 0));
            let name = format!("Copy {index}");
            library.save(&params, 0, None, &name).unwrap();
            let copy = sound(&library, &name).targets(&params, 0);
            assert!(are_set(&copy), "{name} differs");
            library.delete(None, &name).unwrap();
            assert_eq!(library.find(&name), None);
        }
    }

    #[test]
    fn sounds_neither_change_nor_keep_the_input_gain() {
        let folder = Folder::new("gain");
        let mut library = Library::open(Some(folder.0.clone()));
        let params = EightfoldParams::default();
        let gain = &params.trim.gain;
        set(&vec![(gain.as_ptr(), gain.preview_normalized(30.0))]);
        library.save(&params, 0, None, "Mine").unwrap();
        let text = std::fs::read_to_string(folder.0.join("Mine.preset")).unwrap();
        assert!(!text.contains(INSTRUMENT_ID), "{text}");
        for name in ["Default", "Jet Flanger", "Mine"] {
            set(&sound(&library, name).targets(&params, 0));
            assert!((gain.value() - 30.0).abs() < 0.01, "{name} set it to {}", gain.value());
            assert!(sound(&library, name).is_set(&params, 0), "{name} counts it as a change");
        }
    }

    #[test]
    fn a_saved_effect_changes_only_that_effect() {
        let folder = Folder::new("effect");
        let mut library = Library::open(Some(folder.0.clone()));
        let params = EightfoldParams::default();
        let layer = &params.layers[0];
        set(&vec![(layer.drive.drive.as_ptr(), 0.9), (layer.delay.mix.as_ptr(), 0.8)]);
        library.save(&params, 0, Some(&Link::First(Stage::Drive)), "Hot").unwrap();

        assert!(library.replaces(Some(Stage::Drive), "hot"));
        assert!(!library.replaces(Some(Stage::Delay), "hot") && !library.replaces(None, "hot"));

        let library = Library::open(Some(folder.0.clone()));
        let other = EightfoldParams::default();
        let (hot, targets) = &library.for_effect(&other.layers[0], &Link::First(Stage::Drive))[0];
        assert!(hot.name == "Hot" && library.is_saved(Stage::Drive, hot));
        set(targets);
        assert!(other.layers[0].drive.on.value());
        assert!(same(other.layers[0].drive.drive.unmodulated_normalized_value(), 0.9));
        assert!(!same(other.layers[0].delay.mix.unmodulated_normalized_value(), 0.8));
    }

    #[test]
    fn adding_a_sound_brings_its_effects_and_leaves_the_rest() {
        let library = Library::open(None);
        let params = EightfoldParams::default();
        let layer = &params.layers[0];
        set(&vec![(layer.gate.on.as_ptr(), 1.0), (layer.gate.threshold.as_ptr(), 0.3)]);
        let added = library
            .sounds
            .iter()
            .find(|sound| sound.uses(layer, Stage::Drive) && !sound.uses(layer, Stage::Gate))
            .unwrap();
        set(&added.added_targets(layer));
        assert!(layer.drive.on.value() && layer.gate.on.value());
        assert!(same(layer.gate.threshold.unmodulated_normalized_value(), 0.3));
    }

    #[test]
    fn every_effect_has_presets_to_choose_from() {
        let library = Library::open(None);
        let params = EightfoldParams::default();
        for stage in Stage::ALL {
            let count = library.for_effect(&params.layers[0], &Link::First(stage)).len();
            assert!(count >= 3, "{}: {count}", stage_name(stage));
        }
    }

    #[test]
    fn names_stay_inside_the_folder_and_clear_of_the_built_in_ones() {
        assert_eq!(clean_name(" ../My: \"Lead\"?. "), "My Lead");
        assert_eq!(clean_name(".."), "");
        let library = Library::open(None);
        assert!(!library.is_free("slapback") && !library.is_free("") && library.is_free("Mine"));
    }

    #[test]
    fn unreadable_lines_are_left_out() {
        let folder = Folder::new("broken");
        std::fs::create_dir_all(&folder.0).unwrap();
        let text = "dr_on 1\nfuture_id 3\nnonsense\ndr_dr NaN\ndr_tn 1e9\n";
        std::fs::write(folder.0.join("Odd.preset"), text).unwrap();
        let library = Library::open(Some(folder.0.clone()));
        let params = EightfoldParams::default();
        set(&sound(&library, "Odd").targets(&params, 0));
        assert!(params.layers[0].drive.on.value());
        assert!(params.settings(120.0).layers[0].drive.1.tone_hz <= 12_000.0);
    }

    #[test]
    fn a_saved_sound_keeps_its_copies() {
        let folder = Folder::new("copies");
        let mut library = Library::open(Some(folder.0.clone()));
        let params = EightfoldParams::default();
        params.set_copies(0, read_copies("c0 dr_ am_\nc0_dr_on 1\nc0_dr_dr 31\nc1 dr_ -\n"));
        library.save(&params, 0, None, "Two drives").unwrap();

        let library = Library::open(Some(folder.0.clone()));
        let two = sound(&library, "Two drives");
        let other = EightfoldParams::default();
        set(&two.targets(&other, 0));
        assert!(!two.is_set(&other, 0), "the copies are still missing");
        other.set_copies(0, two.copies());
        assert!(two.is_set(&other, 0));
        assert_eq!(write_copies(&other.copies(0)), write_copies(&params.copies(0)));
        assert!(!other.layers[0].drive.on.value(), "the first drive stays as it was");
    }

    #[test]
    fn a_saved_sound_keeps_its_assignments_and_takes_them_along() {
        let folder = Folder::new("moves");
        let mut library = Library::open(Some(folder.0.clone()));
        let params = EightfoldParams::default();
        params.set_copies(0, read_copies("c3 dr_ -\n"));
        set(&vec![(params.layers[0].sources.lfo1.rate.as_ptr(), 0.9)]);
        for (id, amount) in [("lfo1>c3_dr_dr", 0.3), ("m1>dl_mx", -0.4)] {
            params.assign(0, Assignment::read(id, amount).unwrap());
        }
        library.save(&params, 0, None, "Moving").unwrap();

        let library = Library::open(Some(folder.0.clone()));
        let moving = sound(&library, "Moving");
        let other = EightfoldParams::default();
        set(&moving.targets(&other, 0));
        assert!(!moving.is_set(&other, 0), "nothing moves yet");
        other.set_chain(0, moving.copies(), moving.assignments());
        assert!(moving.is_set(&other, 0));

        // Added to a layer that has a copy with the same number.
        let other = EightfoldParams::default();
        other.set_copies(1, read_copies("c3 eq_ -\n"));
        set(&moving.added_sources(&other, 1));
        moving.add_chain(&other, 1);
        let lfo = |layer: usize| other.layers[layer].sources.lfo1.rate.as_ptr();
        // SAFETY: `other` is still alive.
        assert!(same(unsafe { lfo(1).unmodulated_normalized_value() }, 0.9));
        let target = other.assignments(1).into_iter().find_map(|it| it.target.copy).unwrap();
        let copies = other.copies(1);
        let copy = copies.iter().find(|copy| copy.number() == target).unwrap();
        assert_eq!((copies.len(), copy.stage()), (2, Stage::Drive));
        set(&vec![(lfo(1), 0.2)]);
        assert!(moving.added_sources(&other, 1).is_empty(), "it already moves something");
    }
}
