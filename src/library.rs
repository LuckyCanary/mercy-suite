//! The sounds to choose from: the built-in ones and those saved on this computer, whole or for a
//! single effect.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

use crate::cost;
use crate::dsp::Stage;
use crate::files::{self, FileSlot};
use crate::modulation::{Assignment, Target, source_prefix, write_assignments};
use crate::params::{
    CopyParams, LayerParams, Link, SuiteParams, read_copies, stage_name, stage_prefix, write_copies,
};
use crate::presets::{Bank, EFFECT_PRESETS, PRESETS, Preset};

const EXTENSION: &str = "preset";
const LONGEST_NAME: usize = 60;
/// What belongs to the instrument that is plugged in and not to any sound.
pub const INSTRUMENT_ID: &str = "tm_gn";

/// Where the gain found by playing is kept, for plugins and the tracks of Reaper scripts made later.
fn gain_file() -> Option<PathBuf> {
    // The tests must not depend on the computer.
    if cfg!(test) { None } else { Some(default_folder()?.with_file_name("gain")) }
}

/// The gain of the instrument played on this computer, in dB.
pub fn instrument_gain() -> f32 {
    let saved = gain_file().and_then(|file| std::fs::read_to_string(file).ok());
    let saved = saved.and_then(|text| text.trim().parse().ok());
    saved.filter(|gain: &f32| gain.abs() <= 48.0).unwrap_or(0.0)
}

/// Without a place to keep it the gain still works in this project, so errors don't matter.
pub fn keep_instrument_gain(gain_db: f32) {
    if let Some(file) = gain_file() {
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, format!("{gain_db:.2}"));
    }
}

/// What a sound sets.
pub struct Targets {
    /// Settings and the normalized values they should get.
    pub knobs: Vec<(ParamPtr, f32)>,
    /// The paths of the files, empty for none.
    files: Vec<(Arc<FileSlot>, String)>,
}

impl Targets {
    /// Whether a file isn't the one chosen now.
    pub fn changes_files(&self) -> bool {
        self.files.iter().any(|(slot, path)| slot.path() != *path)
    }

    /// Only chooses them: [`SuiteParams::load_files`] loads them.
    pub fn choose_files(&self) {
        for (slot, path) in &self.files {
            slot.choose(path);
        }
    }
}

/// How an effect of a sound joins those a layer already plays.
enum Joining {
    /// As the first of its kind.
    First,
    /// As a copy, since the first already plays something else.
    Copy,
    /// It is there already, with the same settings: this one.
    There(Link),
}

/// Whatever a sound doesn't name is at its default.
pub struct Sound {
    pub name: String,
    /// None for those saved by the user or made for one effect.
    pub bank: Option<Bank>,
    /// In the units of the knobs, by the parameter ids of the first layer, and the amounts of
    /// assignments, by ids as [`Assignment::read`] takes them.
    values: BTreeMap<String, f32>,
    /// The paths of its files, by the ids of their slots.
    files: BTreeMap<String, String>,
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
            files: BTreeMap::new(),
            copies: String::new(),
        }
    }
}

impl Sound {
    /// What a layer plays now, under the name it goes by.
    pub fn of_layer(params: &SuiteParams, layer: usize) -> Self {
        Self::parse(params.sound_name(layer), &write_sound(params, layer, None))
    }

    /// What a built-in sound is for.
    pub fn about(&self) -> Option<&'static str> {
        self.bank?;
        PRESETS.iter().find(|preset| preset.name == self.name).map(|preset| preset.about)
    }

    fn target(&self, id: &str, param: ParamPtr) -> f32 {
        // SAFETY: callers pass settings of parameters they hold a reference to.
        unsafe {
            match self.values.get(id) {
                Some(value) => param.preview_normalized(*value),
                None => param.default_normalized_value(),
            }
        }
    }

    fn file_targets(&self, slots: Vec<Arc<FileSlot>>) -> Vec<(Arc<FileSlot>, String)> {
        let path = |slot: &FileSlot| self.files.get(slot.id).cloned().unwrap_or_default();
        slots.into_iter().map(|slot| (slot.clone(), path(&slot))).collect()
    }

    /// Everything the sound sets.
    pub fn targets(&self, params: &SuiteParams, layer: usize) -> Targets {
        let knobs = sound_params(params, layer)
            .into_iter()
            .map(|(id, param)| (param, self.target(&id, param)))
            .collect();
        Targets { knobs, files: self.file_targets(params.layers[layer].files()) }
    }

    /// The copies the sound brings, new each time.
    pub fn copies(&self) -> Vec<CopyParams> {
        read_copies(&self.copies)
    }

    /// How much later than played it comes out, in milliseconds.
    pub fn late_ms(&self) -> u32 {
        let own = self.values.iter().map(|(id, value)| (id.as_str(), *value));
        let copies = self.copies.lines().filter_map(|line| line.split_once(' '));
        let copies = copies.filter_map(|(id, value)| Some((id, value.trim().parse().ok()?)));
        let all: BTreeMap<&str, f32> = own.chain(copies).collect();
        let late = all.iter().filter(|(_, value)| **value > 0.5).map(|(id, _)| {
            if id.ends_with("sw_on") {
                return 5;
            }
            let Some(prefix) = id.strip_suffix("ps_on") else { return 0 };
            let is = |id: &str| all.get(format!("{prefix}{id}").as_str()).copied().unwrap_or(0.0);
            // Only the first type shifts by frames.
            match (is("ps_ty") < 0.5 && is("ps_py") > 0.5, is("ps_qk") > 0.5) {
                (true, true) => 21,
                (true, false) => 85,
                (false, _) => 0,
            }
        });
        late.sum()
    }

    /// What moves its knobs.
    pub fn assignments(&self) -> Vec<Assignment> {
        self.values.iter().filter_map(|(id, amount)| Assignment::read(id, *amount)).collect()
    }

    /// Whether a layer still is as the sound left it.
    pub fn is_set(&self, params: &SuiteParams, layer: usize) -> bool {
        let (own, there) = (self.assignments(), params.assignments(layer));
        are_set(&self.targets(params, layer))
            && write_copies(&params.copies(layer)) == self.copies
            && own.len() == there.len()
            && own.iter().all(|assignment| there.contains(assignment))
    }

    fn joining(&self, params: &SuiteParams, layer: usize, stage: Stage) -> Joining {
        let own = &params.layers[layer];
        let first = Link::First(stage);
        // A guitar goes through one amp and one cabinet, and through two of them it only gets dull.
        if !own.switch(stage).value() || matches!(stage, Stage::Amp | Stage::Cabinet) {
            return Joining::First;
        }
        let is_same = |link: &Link| are_set(&self.effect_targets(own, link));
        let copies = params.copies(layer).into_iter();
        let copies = copies.filter(|copy| copy.stage() == stage && copy.within.is_none());
        let mut links = std::iter::once(first).chain(copies.map(|copy| Link::Copy(copy.knobs)));
        links.find(is_same).map_or(Joining::Copy, Joining::There)
    }

    /// Adds the copies and assignments to those a layer has, and copies for effects whose first
    /// already plays something else. The copies get new numbers, and their assignments follow.
    pub fn add_chain(&self, params: &SuiteParams, layer: usize) {
        let mut copies = params.copies(layer);
        let there = copies.len();
        let own = self.copies();
        let old: Vec<u32> = own.iter().map(CopyParams::number).collect();
        copies.extend(own.into_iter().map(CopyParams::unnumbered));
        // Which effect plays each of the sound's own first ones.
        let mut players: Vec<(Stage, Link)> = Vec::new();
        for stage in self.effects(&params.layers[layer]) {
            let link = match self.joining(params, layer, stage) {
                Joining::First => Link::First(stage),
                Joining::There(link) => link,
                Joining::Copy => {
                    let link = Link::new_copy(stage);
                    for (param, value) in self.effect_targets(&params.layers[layer], &link).knobs {
                        // SAFETY: the copy is alive, and nothing else uses it yet.
                        unsafe { param._internal_set_normalized_value(value) };
                    }
                    if let Link::Copy(knobs) = &link {
                        copies.push(CopyParams::new(knobs.clone(), Some(stage)));
                    }
                    link
                }
            };
            players.push((stage, link));
        }
        // What the sound holds in a subchain goes along with the holder.
        for copy in &mut copies[there..] {
            if let Some(within) = &mut copy.within
                && let Link::First(stage) = within.holder
                && let Some((_, link)) = players.iter().find(|(of, _)| *of == stage)
            {
                within.holder = link.clone();
            }
        }
        params.set_copies(layer, copies);
        let numbers = params.copies(layer);
        let number_of = |link: &Link| {
            let copy = numbers.iter().find(|copy| Link::Copy(copy.knobs.clone()) == *link);
            copy.map(CopyParams::number)
        };
        let new: Vec<u32> = params.copies(layer)[there..].iter().map(CopyParams::number).collect();
        for Assignment { source, target, amount } in self.assignments() {
            let copy = match target.copy {
                None => target
                    .stage()
                    .and_then(|stage| number_of(&players.iter().find(|(of, _)| *of == stage)?.1)),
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
    pub fn added_sources(&self, params: &SuiteParams, layer: usize) -> Targets {
        let there = params.assignments(layer);
        let own = self.assignments();
        let added: Vec<&str> = own
            .iter()
            .filter(|own| !there.iter().any(|other| other.source == own.source))
            .filter_map(|own| source_prefix(own.source))
            .collect();
        let layer = &params.layers[layer];
        let settings = [layer.sources.param_map(), layer.triggers.param_map()];
        let knobs = settings
            .into_iter()
            .flatten()
            .filter(|(id, ..)| added.iter().any(|prefix| id.starts_with(prefix)))
            .map(|(id, param, _)| (param, self.target(&id, param)))
            .collect();
        Targets { knobs, files: Vec::new() }
    }

    /// Only the settings of one effect, which is switched on.
    pub fn effect_targets(&self, layer: &LayerParams, link: &Link) -> Targets {
        self.effect_values(&link.knobs(layer), link.switch(layer), link.files(layer))
    }

    fn effect_values(
        &self,
        settings: &[(String, ParamPtr)],
        switch: &BoolParam,
        files: Vec<Arc<FileSlot>>,
    ) -> Targets {
        let mut knobs: Vec<_> =
            settings.iter().map(|(id, param)| (*param, self.target(id, *param))).collect();
        knobs.push((switch.as_ptr(), 1.0));
        Targets { knobs, files: self.file_targets(files) }
    }

    /// What changes in a layer when the effects the sound switches on are added to those it already
    /// plays. Belongs before [`add_chain`](Self::add_chain), which adds the rest.
    pub fn added_targets(&self, params: &SuiteParams, index: usize) -> Targets {
        let layer = &params.layers[index];
        let level = &layer.mix.level;
        // Sounds bring their loudness down to that of the others. Both at once would be too much.
        let lower = self.target("ly_lv", level.as_ptr()).min(level.unmodulated_normalized_value());
        let knobs = vec![(level.as_ptr(), lower)];
        let mut targets = Targets { knobs, files: Vec::new() };
        for stage in self.effects(layer) {
            if !matches!(self.joining(params, index, stage), Joining::First) {
                continue;
            }
            let effect = self.effect_targets(layer, &Link::First(stage));
            targets.knobs.extend(effect.knobs);
            targets.files.extend(effect.files);
        }
        targets
    }

    /// Roughly what adding it costs, as in [`cost`].
    pub fn cost(&self, layer: &LayerParams) -> f32 {
        let copies = self.copies().into_iter().map(|copy| Link::Copy(copy.knobs));
        let copies = copies.filter(|link| link.switch(layer).value());
        let copied: f32 = copies.map(|link| cost::of(&link, layer)).sum();
        let first = |stage| match stage {
            Stage::Amp
                if layer.files_of(stage).iter().any(|file| self.files.contains_key(file.id)) =>
            {
                cost::CAPTURE
            }
            stage => cost::of_stage(stage),
        };
        copied + self.effects(layer).into_iter().map(first).sum::<f32>()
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
        Some(Self::parse(name, &std::fs::read_to_string(path).ok()?))
    }

    pub(crate) fn parse(name: String, text: &str) -> Self {
        let values = text
            .lines()
            .filter_map(|line| {
                let (id, value) = line.split_once(' ')?;
                let value: f32 = value.trim().parse().ok()?;
                value.is_finite().then(|| (id.to_owned(), value))
            })
            .collect();
        let copies = write_copies(&read_copies(text));
        Self { name, bank: None, values, files: files::parse(text), copies }
    }
}

/// A layer's whole sound, or one of its effects, as [`Sound::read`] takes it.
fn write_sound(params: &SuiteParams, layer: usize, link: Option<&Link>) -> String {
    let shown = &params.layers[layer];
    let (settings, files) = match link {
        Some(link) => (link.knobs(shown), link.files(shown)),
        None => (sound_params(params, layer), shown.files()),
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
    text += &files::write(files.iter().map(Arc::as_ref));
    if link.is_none() {
        text += &write_copies(&params.copies(layer));
        text += &write_assignments(&params.assignments(layer));
    }
    text
}

/// What a whole sound is made of, by the ids of the first layer.
fn sound_params(params: &SuiteParams, layer: usize) -> Vec<(String, ParamPtr)> {
    let mut map = params.layers[layer].param_map();
    map.extend(params.trim.param_map());
    map.extend(params.limiter.param_map());
    map.extend(params.macros.param_map());
    map.into_iter()
        .filter(|(id, ..)| id != INSTRUMENT_ID)
        .map(|(id, param, _)| (id, param))
        .collect()
}

fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

pub fn are_set(targets: &Targets) -> bool {
    targets.knobs.iter().all(|(param, target)| {
        // SAFETY: targets are used up while the parameters they were made from are borrowed.
        same(unsafe { param.unmodulated_normalized_value() }, *target)
    }) && !targets.changes_files()
}

pub fn apply(targets: &Targets, host: &GuiContext) {
    targets.choose_files();
    for (param, target) in &targets.knobs {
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
            .map(|(stage, _, name, values)| {
                let values = values.iter().map(|(id, value)| ((*id).to_owned(), *value)).collect();
                (
                    *stage,
                    Sound {
                        name: (*name).to_owned(),
                        bank: None,
                        values,
                        files: BTreeMap::new(),
                        copies: String::new(),
                    },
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

    /// The presets made for one effect: those saved for it, then the built-in ones.
    pub fn for_effect(&self, layer: &LayerParams, link: &Link) -> Vec<(&Sound, Targets)> {
        let (settings, switch, files) = (link.knobs(layer), link.switch(layer), link.files(layer));
        let own = self.effects.iter().chain(&self.built_in);
        own.filter(|(of, _)| *of == link.stage())
            .map(|(_, sound)| (sound, sound.effect_values(&settings, switch, files.clone())))
            .collect()
    }

    pub fn is_saved(&self, stage: Stage, sound: &Sound) -> bool {
        self.effects.iter().any(|(of, saved)| *of == stage && std::ptr::eq(saved, sound))
    }

    /// Saves a layer's whole sound, or one of its effects, over any of the same name.
    pub fn save(
        &mut self,
        params: &SuiteParams,
        layer: usize,
        link: Option<&Link>,
        name: &str,
    ) -> io::Result<()> {
        let text = write_sound(params, layer, link);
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
    let sound = Sound {
        name: String::new(),
        bank: None,
        values: BTreeMap::new(),
        files: BTreeMap::new(),
        copies: String::new(),
    };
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
    Some(base.join("Mercy Suite").join("Presets"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A folder of its own for each test, removed at the end.
    pub(crate) struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("mercy-suite-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn set(knobs: &[(ParamPtr, f32)]) {
        for (param, target) in knobs {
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
            let params = SuiteParams::default();
            set(&library.sounds[index].targets(&params, 0).knobs);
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
        let params = SuiteParams::default();
        let gain = &params.trim.gain;
        set(&[(gain.as_ptr(), gain.preview_normalized(30.0))]);
        library.save(&params, 0, None, "Mine").unwrap();
        let text = std::fs::read_to_string(folder.0.join("Mine.preset")).unwrap();
        assert!(!text.contains(INSTRUMENT_ID), "{text}");
        for name in ["Default", "Modern Metal", "Mine"] {
            set(&sound(&library, name).targets(&params, 0).knobs);
            assert!((gain.value() - 30.0).abs() < 0.01, "{name} set it to {}", gain.value());
            assert!(sound(&library, name).is_set(&params, 0), "{name} counts it as a change");
        }
    }

    #[test]
    fn a_saved_effect_changes_only_that_effect() {
        let folder = Folder::new("effect");
        let mut library = Library::open(Some(folder.0.clone()));
        let params = SuiteParams::default();
        let layer = &params.layers[0];
        set(&[(layer.drive.drive.as_ptr(), 0.9), (layer.delay.mix.as_ptr(), 0.8)]);
        library.save(&params, 0, Some(&Link::First(Stage::Drive)), "Hot").unwrap();

        assert!(library.replaces(Some(Stage::Drive), "hot"));
        assert!(!library.replaces(Some(Stage::Delay), "hot") && !library.replaces(None, "hot"));

        let library = Library::open(Some(folder.0.clone()));
        let other = SuiteParams::default();
        let (hot, targets) = &library.for_effect(&other.layers[0], &Link::First(Stage::Drive))[0];
        assert!(hot.name == "Hot" && library.is_saved(Stage::Drive, hot));
        set(&targets.knobs);
        assert!(other.layers[0].drive.on.value());
        assert!(same(other.layers[0].drive.drive.unmodulated_normalized_value(), 0.9));
        assert!(!same(other.layers[0].delay.mix.unmodulated_normalized_value(), 0.8));
    }

    #[test]
    fn adding_a_sound_brings_its_effects_and_leaves_the_rest() {
        let library = Library::open(None);
        let params = SuiteParams::default();
        let layer = &params.layers[0];
        set(&[(layer.gate.on.as_ptr(), 1.0), (layer.gate.threshold.as_ptr(), 0.3)]);
        let added = library
            .sounds
            .iter()
            .find(|sound| sound.uses(layer, Stage::Drive) && !sound.uses(layer, Stage::Gate))
            .unwrap();
        set(&added.added_targets(&params, 0).knobs);
        assert!(layer.drive.on.value() && layer.gate.on.value());
        assert!(same(layer.gate.threshold.unmodulated_normalized_value(), 0.3));
    }

    #[test]
    fn every_effect_has_presets_made_for_it() {
        let library = Library::open(None);
        let params = SuiteParams::default();
        for stage in Stage::ALL {
            let found = library.for_effect(&params.layers[0], &Link::First(stage));
            assert!(found.len() >= 3, "{}: {}", stage_name(stage), found.len());
            for (index, (sound, _)) in found.iter().enumerate() {
                assert!(sound.bank.is_none(), "{} is a whole sound", sound.name);
                assert!(found[..index].iter().all(|(other, _)| other.name != sound.name));
            }
        }
    }

    #[test]
    fn names_stay_inside_the_folder_and_clear_of_the_built_in_ones() {
        assert_eq!(clean_name(" ../My: \"Lead\"?. "), "My Lead");
        assert_eq!(clean_name(".."), "");
        let library = Library::open(None);
        assert!(
            !library.is_free("modern metal") && !library.is_free("") && library.is_free("Mine")
        );
    }

    #[test]
    fn unreadable_lines_are_left_out() {
        let folder = Folder::new("broken");
        std::fs::create_dir_all(&folder.0).unwrap();
        let text = "dr_on 1\nfuture_id 3\nnonsense\ndr_dr NaN\ndr_tn 1e9\n";
        std::fs::write(folder.0.join("Odd.preset"), text).unwrap();
        let library = Library::open(Some(folder.0.clone()));
        let params = SuiteParams::default();
        set(&sound(&library, "Odd").targets(&params, 0).knobs);
        assert!(params.layers[0].drive.on.value());
        assert!(params.settings(120.0).layers[0].drive.1.tone_hz <= 12_000.0);
    }

    #[test]
    fn a_saved_sound_keeps_its_copies() {
        let folder = Folder::new("copies");
        let mut library = Library::open(Some(folder.0.clone()));
        let params = SuiteParams::default();
        params.set_copies(0, read_copies("c0 dr_ am_\nc0_dr_on 1\nc0_dr_dr 31\nc1 dr_ -\n"));
        library.save(&params, 0, None, "Two drives").unwrap();

        let library = Library::open(Some(folder.0.clone()));
        let two = sound(&library, "Two drives");
        let other = SuiteParams::default();
        set(&two.targets(&other, 0).knobs);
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
        let params = SuiteParams::default();
        params.set_copies(0, read_copies("c3 dr_ -\n"));
        set(&[(params.layers[0].sources.lfo1.rate.as_ptr(), 0.9)]);
        for (id, amount) in [("lfo1>c3_dr_dr", 0.3), ("m1>dl_mx", -0.4)] {
            params.assign(0, Assignment::read(id, amount).unwrap());
        }
        library.save(&params, 0, None, "Moving").unwrap();

        let library = Library::open(Some(folder.0.clone()));
        let moving = sound(&library, "Moving");
        let other = SuiteParams::default();
        set(&moving.targets(&other, 0).knobs);
        assert!(!moving.is_set(&other, 0), "nothing moves yet");
        other.set_chain(0, moving.copies(), moving.assignments());
        assert!(moving.is_set(&other, 0));

        // Added to a chain that has a copy with the same number.
        let other = SuiteParams::default();
        other.set_copies(0, read_copies("c3 eq_ -\n"));
        set(&moving.added_sources(&other, 0).knobs);
        moving.add_chain(&other, 0);
        let lfo = |layer: usize| other.layers[layer].sources.lfo1.rate.as_ptr();
        // SAFETY: `other` is still alive.
        assert!(same(unsafe { lfo(0).unmodulated_normalized_value() }, 0.9));
        let target = other.assignments(0).into_iter().find_map(|it| it.target.copy).unwrap();
        let copies = other.copies(0);
        let copy = copies.iter().find(|copy| copy.number() == target).unwrap();
        assert_eq!((copies.len(), copy.stage()), (2, Stage::Drive));
        set(&[(lfo(0), 0.2)]);
        assert!(moving.added_sources(&other, 0).knobs.is_empty(), "it already moves something");
    }

    #[test]
    fn copies_count_towards_how_late_a_sound_is() {
        let sound = |values: &[(&str, f32)], copies: &str| Sound {
            name: String::new(),
            bank: None,
            values: values.iter().map(|(id, value)| ((*id).to_owned(), *value)).collect(),
            files: BTreeMap::new(),
            copies: copies.to_owned(),
        };
        let poly = [("ps_on", 1.0), ("ps_py", 1.0)];
        assert_eq!(sound(&poly, "").late_ms(), 85);
        assert_eq!(sound(&poly, "c0 ps_ -\nc0_ps_on 1\nc0_ps_py 1\nc0_ps_qk 1\n").late_ms(), 106);
        assert_eq!(sound(&[("ps_py", 1.0)], "c0 sw_ -\nc0_sw_on 1\n").late_ms(), 5);
    }

    #[test]
    fn a_stacked_sound_leaves_what_the_layer_plays() {
        let sound = |values: &[(&str, f32)], copies: &str| Sound {
            name: String::new(),
            bank: None,
            values: values.iter().map(|(id, value)| ((*id).to_owned(), *value)).collect(),
            files: BTreeMap::new(),
            copies: copies.to_owned(),
        };
        let params = SuiteParams::default();
        let stack = |sound: &Sound| {
            let sources = sound.added_sources(&params, 0);
            let targets = sound.added_targets(&params, 0);
            sound.add_chain(&params, 0);
            set(&targets.knobs);
            set(&sources.knobs);
        };
        let quiet = [("dl_on", 0.0), ("rv_on", 0.0)];
        let with = |more: &[(&'static str, f32)]| [&quiet[..], more].concat();
        let first = sound(
            &with(&[
                ("dr_on", 1.0),
                ("dr_dr", 10.0),
                ("am_on", 1.0),
                ("am_gn", 5.0),
                ("ly_lv", -4.0),
            ]),
            "",
        );
        set(&first.targets(&params, 0).knobs);

        let second = sound(
            &with(&[
                ("dr_on", 1.0),
                ("dr_dr", 30.0),
                ("ch_on", 1.0),
                ("am_on", 1.0),
                ("am_gn", 25.0),
                ("ly_lv", -9.0),
                ("env>dr_dr", 0.5),
                ("env>ch_mx", 0.2),
            ]),
            "c0 eq_ in dr_ 1\n",
        );
        stack(&second);
        let layer = &params.layers[0];
        assert_eq!(layer.drive.drive.value(), 10.0, "the first drive plays on");
        assert!((layer.amp.gain.value() - 25.0).abs() < 0.01, "the amp makes way");
        assert!((layer.mix.level.value() + 9.0).abs() < 0.01, "as low as the lower");
        assert!(layer.modulator.on.value());
        let copies = params.copies(0);
        let drive = copies.iter().find(|copy| copy.stage() == Stage::Drive).unwrap();
        assert_eq!((copies.len(), drive.after), (2, Some(Stage::Drive)));
        let link = Link::Copy(drive.knobs.clone());
        assert!(are_set(&second.effect_targets(layer, &link)));
        assert_eq!(params.members(0, &link).len(), 1, "with its subchain");
        let moved: Vec<_> = params.assignments(0).into_iter().map(|own| own.target).collect();
        assert_eq!(moved[0], Target { copy: None, id: "ch_mx".to_owned() });
        assert_eq!(moved[1], Target { copy: Some(drive.number()), id: "dr_dr".to_owned() });

        // What is there already doesn't come twice.
        let third = sound(&with(&[("dr_on", 1.0), ("dr_dr", 30.0), ("ch_on", 1.0)]), "");
        stack(&third);
        assert_eq!(params.copies(0).len(), 2);
        assert_eq!(layer.drive.drive.value(), 10.0);
    }

    #[test]
    fn a_saved_sound_keeps_its_files_where_older_versions_skip_them() {
        let folder = Folder::new("files");
        let mut library = Library::open(Some(folder.0.clone()));
        let params = SuiteParams::default();
        let paths = [r"D:\My speakers\dr_ 4x12.wav", "/home/me/2.wav"];
        for (slot, path) in params.layers[0].files_of(Stage::Cabinet).iter().zip(paths) {
            slot.choose(path);
        }
        let copy = format!("c0 cb_ -\nc0_cb_on 1\nc0_cb_f2 {}\n", paths[0]);
        params.set_copies(0, read_copies(&copy));
        library.save(&params, 0, None, "Mine").unwrap();
        library.save(&params, 0, Some(&Link::First(Stage::Cabinet)), "Speakers").unwrap();

        let library = Library::open(Some(folder.0.clone()));
        let other = SuiteParams::default();
        let mine = sound(&library, "Mine");
        assert!(!are_set(&mine.targets(&other, 0)));
        mine.targets(&other, 0).choose_files();
        assert!(are_set(&mine.targets(&other, 0)));
        assert_eq!(other.layers[0].files_of(Stage::Cabinet)[1].path(), paths[1]);
        assert_eq!(write_copies(&mine.copies()), copy);
        let (speakers, targets) =
            &library.for_effect(&other.layers[0], &Link::First(Stage::Cabinet))[0];
        assert!(speakers.name == "Speakers" && !targets.changes_files());
        let plain = default_effect(&other.layers[0], &Link::First(Stage::Cabinet));
        assert!(plain.files.len() == 2 && plain.changes_files(), "it takes the files away");

        // Older versions take the part behind the first space for a number, or for a copy's place.
        let text = std::fs::read_to_string(folder.0.join("Mine.preset")).unwrap();
        for line in text.lines().filter(|line| line.contains("_f")) {
            let (_, value) = line.split_once(' ').unwrap();
            let place = value.split_once(' ').map(|(effect, _)| effect);
            assert!(value.parse::<f32>().is_err(), "{line}");
            assert!(Stage::ALL.iter().all(|stage| Some(stage_prefix(*stage)) != place), "{line}");
        }
    }
}
