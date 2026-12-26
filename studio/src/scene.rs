//! Sets OBS up for a layout, in scenes of its own, so that nothing of the player's changes.

use serde_json::{Value, json};

use crate::layout::{Layout, Part, Place};
use crate::obs::{Obs, Trouble};

/// The name of both the scene collection and its one scene.
const STUDIO: &str = "Mercy Studio";
const GUITAR: &str = "Guitar";
const VOICE: &str = "Voice";
const CAMERA_KIND: &str = "dshow_input";
const SOUND_KIND: &str = "wasapi_input_capture";
const WINDOW_KIND: &str = "window_capture";
/// The mix, the guitar and the voice each get a track, so that they can be told apart later.
const TRACKS: &str = "7";

#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub layout: Layout,
    pub on: Vec<Part>,
    pub live_mic: bool,
    /// Take after take, until it is stopped. Only a lesson in Reaper has an end to go on from.
    pub goes_on: bool,
}

/// What was there before, to be put back.
#[derive(Debug, PartialEq)]
pub struct Before {
    collection: String,
    video: Value,
    tracks: Value,
}

impl Before {
    pub fn to_json(&self) -> Value {
        json!({ "collection": self.collection, "video": self.video, "tracks": self.tracks })
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let collection = value["collection"].as_str()?.to_owned();
        Some(Self { collection, video: value["video"].clone(), tracks: value["tracks"].clone() })
    }
}

/// What the player's own scenes already know: the cameras and the sound of the guitar.
#[derive(Default)]
struct Borrowed {
    cameras: Vec<Value>,
    guitar: Option<Value>,
}

fn list<'a>(reply: &'a Value, name: &str) -> &'a [Value] {
    reply[name].as_array().map_or(&[], Vec::as_slice)
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn borrow(obs: &mut Obs) -> Result<Borrowed, Trouble> {
    let inputs = obs.ask("GetInputList", json!({}))?;
    let mut borrowed = Borrowed::default();
    for input in list(&inputs, "inputs") {
        let (name, kind) = (text(&input["inputName"]), text(&input["inputKind"]));
        if kind != CAMERA_KIND && kind != SOUND_KIND {
            continue;
        }
        let reply = obs.ask("GetInputSettings", json!({ "inputName": name }))?;
        let settings = reply["inputSettings"].clone();
        if kind == CAMERA_KIND {
            borrowed.cameras.push(settings);
        } else if name.to_lowercase().contains("reaper") || name.to_lowercase().contains("guitar") {
            borrowed.guitar.get_or_insert(settings);
        }
    }
    Ok(borrowed)
}

/// What an input can be set to, by the name and the value of each choice.
fn choices(obs: &mut Obs, input: &str, property: &str) -> Result<Vec<(String, Value)>, Trouble> {
    let data = json!({ "inputName": input, "propertyName": property });
    let reply = obs.ask("GetInputPropertiesListPropertyItems", data)?;
    let items = list(&reply, "propertyItems").iter();
    Ok(items.map(|item| (text(&item["itemName"]).to_owned(), item["itemValue"].clone())).collect())
}

pub struct Prepared {
    /// Only the first time.
    pub before: Option<Before>,
    /// What is missing, for the player to mend.
    pub notices: Vec<String>,
}

pub fn prepare(obs: &mut Obs, wish: &Wish) -> Result<Prepared, Trouble> {
    let collections = obs.ask("GetSceneCollectionList", json!({}))?;
    let current = text(&collections["currentSceneCollectionName"]).to_owned();
    let is_recording = obs.ask("GetRecordStatus", json!({}))?["outputActive"] == true;
    let (mut before, mut borrowed) = (None, Borrowed::default());
    let is_known = list(&collections, "sceneCollections").iter().any(|name| *name == STUDIO);
    if current != STUDIO {
        if is_recording {
            let why = "it is recording already. Stop that first".to_owned();
            return Err(Trouble::Refused {
                request: "to change scenes".to_owned(),
                code: 500,
                why,
            });
        }
        borrowed = borrow(obs)?;
        let video = obs.ask("GetVideoSettings", json!({}))?;
        let of_tracks =
            json!({ "parameterCategory": "SimpleOutput", "parameterName": "RecTracks" });
        let tracks = obs.ask("GetProfileParameter", of_tracks)?["parameterValue"].clone();
        before = Some(Before { collection: current, video, tracks });
    }
    let entered = if before.is_some() { enter(obs, is_known) } else { Ok(()) };
    let result = entered.and_then(|()| set_up(obs, wish, borrowed, is_recording));
    if let (Err(_), Some(before)) = (&result, &before) {
        // What went wrong first is what the player has to know.
        let _ = put_back(obs, before);
    }
    Ok(Prepared { before, notices: result? })
}

/// Changes to the scenes of this program.
fn enter(obs: &mut Obs, is_known: bool) -> Result<(), Trouble> {
    let request = if is_known { "SetCurrentSceneCollection" } else { "CreateSceneCollection" };
    obs.ask(request, json!({ "sceneCollectionName": STUDIO }))?;
    set_tracks(obs, &TRACKS.into())
}

/// Tells what is missing, for the player to mend.
fn set_up(
    obs: &mut Obs,
    wish: &Wish,
    borrowed: Borrowed,
    is_recording: bool,
) -> Result<Vec<String>, Trouble> {
    let mut notices = Vec::new();
    let [width, height] = wish.layout.canvas();
    let video = obs.ask("GetVideoSettings", json!({}))?;
    if video["baseWidth"] != width as u64 || video["baseHeight"] != height as u64 {
        if is_recording {
            let why = "a tall and a wide video can't be in one recording".to_owned();
            return Err(Trouble::Refused { request: "this layout".to_owned(), code: 500, why });
        }
        let size = json!({
            "baseWidth": width as u64, "baseHeight": height as u64,
            "outputWidth": width as u64, "outputHeight": height as u64,
        });
        obs.ask("SetVideoSettings", size)?;
    }

    let scenes = obs.ask("GetSceneList", json!({}))?;
    if !list(&scenes, "scenes").iter().any(|scene| scene["sceneName"] == STUDIO) {
        obs.ask("CreateScene", json!({ "sceneName": STUDIO }))?;
    }
    // New collections listen to the computer's sound and microphone, which would be in twice.
    let special = obs.ask("GetSpecialInputs", json!({}))?;
    for name in special.as_object().into_iter().flat_map(|all| all.values()) {
        if !name.is_null() {
            obs.ask("SetInputMute", json!({ "inputName": name, "inputMuted": true }))?;
        }
    }

    let inputs = obs.ask("GetInputList", json!({}))?;
    let known: Vec<String> =
        list(&inputs, "inputs").iter().map(|x| text(&x["inputName"]).to_owned()).collect();
    let has = |name: &str| known.iter().any(|other| other == name);
    for (index, part) in [Part::Webcam, Part::HandCam].into_iter().enumerate() {
        if !wish.on.contains(&part) {
            continue;
        }
        if !has(part.name()) {
            let own = borrowed.cameras.get(index).cloned();
            create(obs, part.name(), CAMERA_KIND, own.clone().unwrap_or(json!({})))?;
            if own.is_none() {
                match choices(obs, part.name(), "video_device_id")?.get(index) {
                    Some((_, device)) => {
                        set(obs, part.name(), json!({ "video_device_id": device }))?;
                    }
                    None => {
                        // So that it is looked for again the next time.
                        obs.ask("RemoveInput", json!({ "inputName": part.name() }))?;
                        notices
                            .push(format!("{}: no camera found. Is it plugged in?", part.name()));
                    }
                }
            }
        }
    }
    if wish.on.contains(&Part::Suite) {
        let name = Part::Suite.name();
        if !has(name) {
            create(obs, name, WINDOW_KIND, json!({ "method": 2, "cursor": false }))?;
        }
        // It is another window after each start of the DAW.
        let windows = choices(obs, name, "window")?;
        match windows.iter().find(|(title, _)| title.contains("Mercy Suite")) {
            Some((_, window)) => set(obs, name, json!({ "window": window }))?,
            None => notices.push("Mercy Suite: open its window in Reaper first.".to_owned()),
        }
    }
    if !has(GUITAR) {
        match borrowed.guitar {
            Some(settings) => {
                create(obs, GUITAR, SOUND_KIND, settings)?;
                to_track(obs, GUITAR, 2)?;
            }
            None => notices.push(
                "Guitar: add Reaper's sound in OBS as a source called \"Guitar\".".to_owned(),
            ),
        }
    }
    if !has(VOICE) && wish.live_mic {
        create(obs, VOICE, SOUND_KIND, json!({ "device_id": "default" }))?;
        to_track(obs, VOICE, 3)?;
    }
    if has(VOICE) || wish.live_mic {
        obs.ask("SetInputMute", json!({ "inputName": VOICE, "inputMuted": !wish.live_mic }))?;
    }

    arrange(obs, wish)?;
    obs.ask("SetCurrentProgramScene", json!({ "sceneName": STUDIO }))?;
    Ok(notices)
}

fn create(obs: &mut Obs, name: &str, kind: &str, settings: Value) -> Result<(), Trouble> {
    let data = json!({ "sceneName": STUDIO, "inputName": name, "inputKind": kind,
        "inputSettings": settings });
    obs.ask("CreateInput", data).map(|_| ())
}

fn set(obs: &mut Obs, name: &str, settings: Value) -> Result<(), Trouble> {
    obs.ask("SetInputSettings", json!({ "inputName": name, "inputSettings": settings })).map(|_| ())
}

fn set_tracks(obs: &mut Obs, tracks: &Value) -> Result<(), Trouble> {
    let data = json!({ "parameterCategory": "SimpleOutput", "parameterName": "RecTracks",
        "parameterValue": tracks });
    obs.ask("SetProfileParameter", data).map(|_| ())
}

/// The first track has everything.
fn to_track(obs: &mut Obs, name: &str, own: usize) -> Result<(), Trouble> {
    let tracks: serde_json::Map<_, _> =
        (1..=6).map(|track| (track.to_string(), (track == 1 || track == own).into())).collect();
    let data = json!({ "inputName": name, "inputAudioTracks": tracks });
    obs.ask("SetInputAudioTracks", data).map(|_| ())
}

/// Puts what is on where the layout has it, and hides the rest.
fn arrange(obs: &mut Obs, wish: &Wish) -> Result<(), Trouble> {
    let places = wish.layout.places(&wish.on);
    let items = obs.ask("GetSceneItemList", json!({ "sceneName": STUDIO }))?;
    let id_of = |part: Part| {
        let mut items = list(&items, "sceneItems").iter();
        items.find(|item| item["sourceName"] == part.name()).map(|item| item["sceneItemId"].clone())
    };
    for part in Part::ALL {
        let Some(id) = id_of(part) else { continue };
        let is_on = places.iter().any(|(other, _)| *other == part);
        let data = json!({ "sceneName": STUDIO, "sceneItemId": id, "sceneItemEnabled": is_on });
        obs.ask("SetSceneItemEnabled", data)?;
    }
    // Each to the front in turn, so that they end up in the layout's order.
    for (part, place) in &places {
        let Some(id) = id_of(*part) else { continue };
        let data = json!({ "sceneName": STUDIO, "sceneItemId": id,
            "sceneItemTransform": transform(*part, place) });
        obs.ask("SetSceneItemTransform", data)?;
        let front = list(&items, "sceneItems").len() - 1;
        let data = json!({ "sceneName": STUDIO, "sceneItemId": id, "sceneItemIndex": front });
        obs.ask("SetSceneItemIndex", data)?;
    }
    Ok(())
}

/// Cameras fill their place and lose what is too much. Of a window everything has to be seen.
fn transform(part: Part, place: &Place) -> Value {
    let is_window = part == Part::Suite;
    json!({
        "alignment": 5,
        "positionX": place.x,
        "positionY": place.y,
        "boundsAlignment": 0,
        "boundsType": if is_window { "OBS_BOUNDS_SCALE_INNER" } else { "OBS_BOUNDS_SCALE_OUTER" },
        "boundsWidth": place.width,
        "boundsHeight": place.height,
        "cropToBounds": !is_window,
    })
}

/// Leaves OBS as it was found.
pub fn put_back(obs: &mut Obs, before: &Before) -> Result<(), Trouble> {
    obs.ask("SetVideoSettings", before.video.clone())?;
    set_tracks(obs, &before.tracks)?;
    obs.ask("SetCurrentSceneCollection", json!({ "sceneCollectionName": before.collection }))?;
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::obs::tests::fake;

    /// As much of OBS as is needed: scene collections with inputs.
    #[derive(Default)]
    pub struct Model {
        pub collection: String,
        collections: Vec<String>,
        inputs: Vec<(String, String, String, Value)>,
        size: [u64; 2],
        cameras: usize,
        is_recording: bool,
        /// Where the video goes.
        pub video: String,
        pub refuses: &'static str,
    }

    impl Model {
        fn reply(&mut self, request: &str, data: &Value) -> Result<Value, i64> {
            if request == self.refuses {
                return Err(600);
            }
            let name = text(&data["inputName"]).to_owned();
            let here = self.collection.clone();
            let mine = |input: &&mut (String, String, String, Value)| input.0 == here;
            Ok(match request {
                "GetSceneCollectionList" => json!({ "currentSceneCollectionName": here,
                    "sceneCollections": self.collections }),
                "CreateSceneCollection" | "SetCurrentSceneCollection" => {
                    assert!(!self.is_recording);
                    self.collection = text(&data["sceneCollectionName"]).to_owned();
                    if request.starts_with("Create") {
                        self.collections.push(self.collection.clone());
                    }
                    json!({})
                }
                "GetRecordStatus" => json!({ "outputActive": self.is_recording,
                    "outputDuration": 1_500 }),
                "StartRecord" => {
                    self.is_recording = true;
                    json!({})
                }
                "StopRecord" => {
                    self.is_recording = false;
                    json!({ "outputPath": self.video })
                }
                "GetVideoSettings" => {
                    json!({ "baseWidth": self.size[0], "baseHeight": self.size[1] })
                }
                "SetVideoSettings" => {
                    self.size = ["baseWidth", "baseHeight"].map(|x| data[x].as_u64().unwrap());
                    json!({})
                }
                "GetProfileParameter" => json!({ "parameterValue": "1" }),
                "GetSceneList" => json!({ "scenes": [] }),
                "GetSpecialInputs" => json!({ "desktop1": "Desktop Audio", "mic1": null }),
                "GetInputList" => {
                    let inputs = self.inputs.iter().filter(|input| input.0 == here);
                    let inputs = inputs.map(|x| json!({ "inputName": x.1, "inputKind": x.2 }));
                    json!({ "inputs": inputs.collect::<Vec<_>>() })
                }
                "CreateInput" => {
                    let kind = text(&data["inputKind"]).to_owned();
                    self.inputs.push((here, name, kind, data["inputSettings"].clone()));
                    json!({ "sceneItemId": self.inputs.len() })
                }
                "RemoveInput" => {
                    self.inputs.retain(|input| input.0 != here || input.1 != name);
                    json!({})
                }
                "GetInputSettings" => {
                    let input = self.inputs.iter_mut().filter(mine).find(|x| x.1 == name).unwrap();
                    json!({ "inputSettings": input.3 })
                }
                "SetInputSettings" => {
                    let input = self.inputs.iter_mut().filter(mine).find(|x| x.1 == name).unwrap();
                    for (key, value) in data["inputSettings"].as_object().unwrap() {
                        input.3[key] = value.clone();
                    }
                    json!({})
                }
                "GetInputPropertiesListPropertyItems" => {
                    let items = if data["propertyName"] == "window" {
                        vec![
                            json!({ "itemName": "[reaper.exe]: VST3: Mercy Suite", "itemValue": "w" }),
                        ]
                    } else {
                        let device =
                            |i| json!({ "itemName": "cam", "itemValue": format!("cam{i}") });
                        (0..self.cameras).map(device).collect()
                    };
                    json!({ "propertyItems": items })
                }
                "GetSceneItemList" => {
                    let inputs = self.inputs.iter().enumerate().filter(|(_, x)| x.0 == here);
                    let items =
                        inputs.map(|(id, x)| json!({ "sourceName": x.1, "sceneItemId": id }));
                    json!({ "sceneItems": items.collect::<Vec<_>>() })
                }
                _ => json!({}),
            })
        }
    }

    pub fn own_scenes() -> Model {
        let input = |name: &str, kind: &str, settings| {
            ("Untitled".to_owned(), name.to_owned(), kind.to_owned(), settings)
        };
        Model {
            collection: "Untitled".to_owned(),
            collections: vec!["Untitled".to_owned()],
            inputs: vec![
                input("My camera", CAMERA_KIND, json!({ "video_device_id": "mine" })),
                input("Reaper sound", SOUND_KIND, json!({ "device_id": "loop" })),
            ],
            size: [1920, 1080],
            cameras: 0,
            ..Model::default()
        }
    }

    pub type Asked = Vec<(String, Value)>;

    /// Does something with an OBS like that, and gives back what it is like after.
    pub fn with<T>(model: Model, act: impl FnOnce(&mut Obs) -> T) -> (T, Asked, Arc<Mutex<Model>>) {
        let model = Arc::new(Mutex::new(model));
        let shared = model.clone();
        let (address, thread) =
            fake("", move |request, data| shared.lock().unwrap().reply(request, data));
        let mut obs = Obs::connect(&address).unwrap();
        let result = act(&mut obs);
        drop(obs);
        (result, thread.join().unwrap(), model)
    }

    fn wish(layout: Layout) -> Wish {
        Wish { layout, on: layout.parts().to_vec(), live_mic: false, goes_on: false }
    }

    #[test]
    fn a_failure_leaves_the_own_scenes() {
        let model = Model { refuses: "CreateScene", ..own_scenes() };
        let (is_err, _, model) =
            with(model, |obs| prepare(obs, &wish(Layout::Playthrough)).is_err());
        assert!(is_err);
        assert_eq!(model.lock().unwrap().collection, "Untitled");
    }

    #[test]
    fn it_borrows_what_is_there_and_leaves_it_alone() {
        let ((), asked, model) = with(own_scenes(), |obs| {
            let done = prepare(obs, &wish(Layout::Tone)).unwrap();
            assert_eq!(done.notices, Vec::<String>::new());
            // A second time there is nothing left to create or to put back.
            let again = prepare(obs, &wish(Layout::Short)).unwrap();
            assert!(again.before.is_none());
            put_back(obs, &done.before.unwrap()).unwrap();
        });
        let model = model.lock().unwrap();
        assert_eq!((model.collection.as_str(), model.size), ("Untitled", [1920, 1080]));
        let own: Vec<_> = model.inputs.iter().filter(|input| input.0 == "Untitled").collect();
        assert_eq!(own.len(), 2);
        let made = |name: &str| {
            let mut made = model.inputs.iter().filter(|x| x.0 == STUDIO && x.1 == name);
            let settings = made.next().unwrap_or_else(|| panic!("no {name}")).3.clone();
            assert!(made.next().is_none(), "{name} twice");
            settings
        };
        assert_eq!(made("Webcam")["video_device_id"], "mine");
        assert_eq!(made("Guitar")["device_id"], "loop");
        assert_eq!(made("Mercy Suite")["window"], "w");
        let muted = |asked: &(String, Value)| {
            asked.0 == "SetInputMute" && asked.1["inputName"] == "Desktop Audio"
        };
        assert!(asked.iter().any(muted));
        // The suite is behind the camera, and hidden once it is off.
        let hidden = asked.iter().rfind(|(request, data)| {
            request == "SetSceneItemEnabled" && data["sceneItemEnabled"] == false
        });
        assert!(hidden.is_some());
    }

    #[test]
    fn what_is_missing_is_told() {
        let mut model = own_scenes();
        model.inputs.clear();
        let mut wish = wish(Layout::Lesson);
        wish.live_mic = true;
        let (done, asked, model) = with(model, |obs| prepare(obs, &wish).unwrap());
        assert_eq!(done.notices.len(), 2, "{:?}", done.notices);
        assert!(done.notices[0].contains("no camera") && done.notices[1].contains("Guitar"));
        let model = model.lock().unwrap();
        assert!(model.inputs.iter().any(|x| x.1 == VOICE) && model.inputs.len() == 1);
        let voice = asked.iter().find(|(request, _)| request == "SetInputAudioTracks").unwrap();
        assert!(
            voice.1["inputAudioTracks"]["3"] == true && voice.1["inputAudioTracks"]["2"] == false
        );
    }

    #[test]
    fn cameras_are_found_without_scenes_to_borrow_from() {
        let mut model = own_scenes();
        model.inputs.clear();
        model.cameras = 2;
        let (_, _, model) = with(model, |obs| prepare(obs, &wish(Layout::CloseUp)).unwrap());
        let model = model.lock().unwrap();
        let device = |name: &str| {
            model.inputs.iter().find(|x| x.1 == name).unwrap().3["video_device_id"].clone()
        };
        assert_eq!((device("Webcam"), device("Second camera")), ("cam0".into(), "cam1".into()));
    }

    #[test]
    fn a_recording_is_never_disturbed() {
        let mut model = own_scenes();
        model.is_recording = true;
        let (result, asked, _) = with(model, |obs| prepare(obs, &wish(Layout::Tone)).map(|_| ()));
        assert!(result.unwrap_err().to_string().contains("recording already"));
        assert!(asked.iter().all(|(request, _)| request.starts_with("Get")), "{asked:?}");
        // Other layouts of the same shape can be changed to, but not a tall one.
        let mut model = own_scenes();
        model.collection = STUDIO.to_owned();
        model.is_recording = true;
        let ((wide, tall), ..) = with(model, |obs| {
            let mut to = |layout| prepare(obs, &wish(layout)).map(|_| ());
            (to(Layout::Playthrough), to(Layout::Short))
        });
        assert!(wide.is_ok() && tall.is_err());
    }
}
