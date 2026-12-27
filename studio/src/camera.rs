//! What the camera sees, a few times a second, for the window. It asks OBS over a connection of its
//! own, and never opens OBS for it.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use eframe::egui::{Color32, ColorImage};
use serde_json::json;

use crate::layout::Part;
use crate::obs::{Address, Obs, Trouble};

const PAUSE: Duration = Duration::from_millis(100);
const NEXT_TRY: Duration = Duration::from_secs(2);
const WIDTH: u32 = 480;

/// The newest picture that the window hasn't taken yet.
#[derive(Clone, Default)]
pub struct Camera(Arc<Mutex<News>>);

#[derive(Default)]
struct News {
    picture: Option<ColorImage>,
    is_gone: bool,
}

pub enum Seen {
    Picture(ColorImage),
    /// The last one still holds.
    Same,
    Nothing,
}

impl Camera {
    /// OBS is left alone whenever `is_busy`, as it doesn't like questions while its scenes change.
    pub fn new(
        is_busy: impl Fn() -> bool + Send + 'static,
        changed: impl Fn() + Send + 'static,
    ) -> Self {
        let camera = Self::default();
        let own = camera.clone();
        std::thread::spawn(move || {
            loop {
                if !is_busy()
                    && let Some(address) = Address::of_this_computer().filter(|x| x.is_enabled)
                {
                    // Whatever went wrong, it is tried again.
                    let _ = own.watch(&address, &is_busy, &changed);
                    own.set(News { picture: None, is_gone: true });
                    changed();
                }
                std::thread::sleep(NEXT_TRY);
            }
        });
        camera
    }

    pub fn look(&self) -> Seen {
        let mut news = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match news.picture.take() {
            Some(picture) => Seen::Picture(picture),
            None if news.is_gone => Seen::Nothing,
            None => Seen::Same,
        }
    }

    fn set(&self, news: News) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = news;
    }

    fn watch(
        &self,
        address: &Address,
        is_busy: &dyn Fn() -> bool,
        changed: &dyn Fn(),
    ) -> Result<(), Trouble> {
        let mut obs = Obs::connect(address)?;
        loop {
            if !is_busy() {
                let Some(input) = find(&mut obs)? else { return Ok(()) };
                let wish =
                    json!({ "sourceName": input, "imageFormat": "bmp", "imageWidth": WIDTH });
                let reply = obs.ask("GetSourceScreenshot", wish)?;
                let data = reply["imageData"].as_str().and_then(|text| text.split_once(','));
                let bytes = data.and_then(|(_, data)| STANDARD.decode(data).ok());
                let Some(picture) = bytes.and_then(|bytes| read(&bytes)) else { return Ok(()) };
                self.set(News { picture: Some(picture), is_gone: false });
                changed();
            }
            std::thread::sleep(PAUSE);
        }
    }
}

/// The one that is filmed, or else the first there is.
fn find(obs: &mut Obs) -> Result<Option<String>, Trouble> {
    let reply = obs.ask("GetInputList", json!({ "inputKind": "dshow_input" }))?;
    let inputs = reply["inputs"].as_array().map(Vec::as_slice).unwrap_or_default();
    let names = || inputs.iter().filter_map(|input| input["inputName"].as_str());
    let own = names().find(|name| *name == Part::Webcam.name());
    Ok(own.or_else(|| names().next()).map(str::to_owned))
}

/// An uncompressed Windows bitmap.
pub fn read(bytes: &[u8]) -> Option<ColorImage> {
    let number = |at: usize| Some(i32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let from = usize::try_from(number(10)?).ok()?;
    let (width, height) = (usize::try_from(number(18)?).ok()?, number(22)?);
    let depth = usize::from(u16::from_le_bytes(bytes.get(28..30)?.try_into().ok()?)) / 8;
    let rows = height.unsigned_abs() as usize;
    if !(3..=4).contains(&depth) || !(1..=4096).contains(&width) || !(1..=4096).contains(&rows) {
        return None;
    }
    // Each row fills whole words, and the lowest usually comes first.
    let stride = (width * depth).next_multiple_of(4);
    let mut pixels = Vec::with_capacity(width * rows);
    for row in 0..rows {
        let line = if height > 0 { rows - 1 - row } else { row };
        let start = from + line * stride;
        let line = bytes.get(start..start + width * depth)?;
        pixels.extend(line.chunks_exact(depth).map(|x| Color32::from_rgb(x[2], x[1], x[0])));
    }
    Some(ColorImage::new([width, rows], pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitmaps_are_read_from_the_top() {
        let mut file = vec![0; 54];
        file[10] = 54;
        file[18] = 1;
        file[22] = 2;
        file[28] = 24;
        // Blue below, red above, each with a byte to fill the word.
        file.extend([255, 0, 0, 0, 0, 0, 255, 0]);
        let picture = read(&file).unwrap();
        assert_eq!(picture.resolution(), [1, 2]);
        assert_eq!(picture.pixels(), [Color32::RED, Color32::BLUE]);
        assert!(read(&file[..60]).is_none());
        assert!(read(b"BM").is_none());
    }
}
