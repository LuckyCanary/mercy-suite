//! How early or late each pick is, on the tuner's page.

use std::path::PathBuf;

use egui::{Align2, Id, Pos2, Rect, Stroke, Ui, pos2, vec2};

use super::controls::{Kind, Notes, text_button};
use super::theme;
use crate::dsp::timing::{FEWEST, PICKS, Picks, TimingControl, Verdict};
use crate::library;

/// Close enough to call on the beat: few hear less.
const ON_BEAT_MS: f32 = 10.0;
/// Changing by more than this from the older to the newer picks is rushing or dragging.
const STEADY_MS: f32 = 8.0;
/// How early or late the edge of the picture is.
const EDGE_MS: f32 = 60.0;
/// No interface takes longer, there and back.
const LONGEST_DELAY_MS: f32 = 300.0;

/// How many steps a beat has, which picks are measured to.
const GRIDS: [(&str, u32); 4] = [("1/4", 1), ("1/8", 2), ("1/8 triplets", 3), ("1/16", 4)];

/// How loud the click can be. The first is none.
const CLICKS: [(&str, f32); 3] = [("Click off", 0.0), ("Click soft", 0.1), ("Click loud", 0.35)];

/// What it is measured by. That is remembered on this computer, as the delay belongs to the
/// interface and not to a project.
pub struct TimingPage {
    pub grid: usize,
    pub click: usize,
    /// How late the guitar arrives in milliseconds, once that was measured.
    pub delay_ms: Option<f32>,
    /// Whether changes are written down, which starts once the file was read.
    remembers: bool,
}

impl Default for TimingPage {
    fn default() -> Self {
        Self { grid: 1, click: 1, delay_ms: None, remembers: false }
    }
}

fn file() -> Option<PathBuf> {
    Some(library::default_folder()?.with_file_name("timing"))
}

/// A headline and what explains it. Without a measured delay nothing says what is early.
fn words(verdict: &Verdict, is_measured: bool) -> (String, String) {
    let spread = format!("Half of the picks are within {:.0} ms.", verdict.spread_ms.max(1.0));
    let turned = verdict.turned_ms;
    // An average says little about picks that wander off.
    if turned.abs() > STEADY_MS {
        let (headline, way) =
            if turned < 0.0 { ("You rush", "earlier") } else { ("You drag", "later") };
        let more =
            format!("The newer picks come {:.0} ms {way} than the older ones.", turned.abs());
        return (headline.to_owned(), more);
    }
    if !is_measured {
        let more = "You keep the tempo. Set zero to see early and late, too.";
        return (format!("Within {:.0} ms", verdict.spread_ms.max(1.0)), more.to_owned());
    }
    let headline = if verdict.late_ms.abs() <= ON_BEAT_MS {
        "On the beat".to_owned()
    } else {
        let way = if verdict.late_ms < 0.0 { "early" } else { "late" };
        format!("{:.0} ms {way}", verdict.late_ms.abs())
    };
    (headline, format!("You keep the tempo. {spread}"))
}

impl TimingPage {
    pub fn load(&mut self) {
        let saved = file().and_then(|file| std::fs::read_to_string(file).ok());
        self.read(&saved.unwrap_or_default());
        self.remembers = true;
    }

    /// Lines of a name and a value. Anything missing or out of range stays as it is.
    pub fn read(&mut self, text: &str) {
        for (name, value) in text.lines().filter_map(|line| line.split_once(' ')) {
            match name {
                "grid" => {
                    let known = GRIDS.iter().position(|(name, _)| *name == value);
                    self.grid = known.unwrap_or(self.grid);
                }
                "click" => {
                    let known = CLICKS.iter().position(|(name, _)| name.ends_with(value));
                    self.click = known.unwrap_or(self.click);
                }
                "delay" => {
                    let delay = value.parse().ok();
                    let delay = delay.filter(|ms: &f32| ms.abs() <= LONGEST_DELAY_MS);
                    self.delay_ms = delay.or(self.delay_ms);
                }
                _ => {}
            }
        }
    }

    pub fn written(&self) -> String {
        let delay = self.delay_ms.map_or(String::new(), |ms| format!("delay {ms:.1}\n"));
        let click = CLICKS[self.click].0.trim_start_matches("Click ");
        format!("grid {}\nclick {click}\n{delay}", GRIDS[self.grid].0)
    }

    /// It works without remembering, too, so errors don't matter.
    fn remember(&self) {
        if let Some(file) = file().filter(|_| self.remembers) {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, self.written());
        }
    }

    /// How loud the click is, as a gain.
    pub fn click_gain(&self) -> f32 {
        CLICKS[self.click].1
    }

    pub fn draw(&mut self, ui: &Ui, notes: &Notes, control: &TimingControl, rect: Rect) {
        ui.painter().rect_filled(rect, theme::CORNER, theme::CARD);
        let steps = GRIDS[self.grid].1;
        let picks = control.picks();
        // As long as the delay isn't known, the picks are measured by each other.
        let delay = self.delay_ms.or_else(|| picks.delay_ms(steps)).unwrap_or(0.0);
        let verdict = picks.verdict(steps, delay);
        let at = |share: f32| pos2(rect.center().x, rect.top() + share * rect.height());
        let (headline, more) = match &verdict {
            Some(verdict) => words(verdict, self.delay_ms.is_some()),
            None if control.is_playing() => {
                let missing = FEWEST - picks.all().len().min(FEWEST);
                ("Play along".to_owned(), format!("{missing} more picks to go."))
            }
            None => {
                let how = if self.click == 0 {
                    "Turn on your DAW's metronome, start the song there and play along."
                } else {
                    "Start the song in your DAW and play along with the click."
                };
                ("Timing".to_owned(), how.to_owned())
            }
        };
        let text = |place: Pos2, text: String, font, color| {
            ui.painter().text(place, Align2::CENTER_CENTER, text, font, color);
        };
        text(at(0.12), headline, egui::FontId::proportional(40.0), theme::TEXT);
        text(at(0.22), more, theme::heading(), theme::TEXT_WEAK);
        let graph =
            Rect::from_center_size(at(0.52), vec2(0.8 * rect.width(), 0.46 * rect.height()));
        self.draw_picks(ui, graph, &picks, delay);
        self.draw_settings(ui, notes, &picks, at(0.88));
    }

    /// The oldest pick on the left, early ones at the top.
    fn draw_picks(&self, ui: &Ui, rect: Rect, picks: &Picks, delay: f32) {
        let painter = ui.painter();
        painter.rect_filled(rect, 4.0, theme::BACKGROUND);
        let y = |late: f32| rect.center().y + late / EDGE_MS * (0.5 * rect.height() - 6.0);
        let band = Rect::from_x_y_ranges(rect.x_range(), y(-ON_BEAT_MS)..=y(ON_BEAT_MS));
        painter.rect_filled(band, 0.0, theme::ACCENT.gamma_multiply(0.15));
        painter.hline(rect.x_range(), y(0.0), Stroke::new(1.0, theme::TEXT_WEAK));
        let label = |corner: Pos2, align, text| {
            painter.text(corner, align, text, theme::small(), theme::TEXT_WEAK);
        };
        label(rect.left_top() + vec2(8.0, 6.0), Align2::LEFT_TOP, "Early");
        label(rect.left_bottom() + vec2(8.0, -6.0), Align2::LEFT_BOTTOM, "Late");
        let step = (rect.width() - 80.0) / (PICKS - 1) as f32;
        for (index, pick) in picks.all().iter().enumerate() {
            let late = pick.late_by(GRIDS[self.grid].1, delay);
            let color = if late.abs() <= ON_BEAT_MS { theme::ACCENT } else { theme::WARNING };
            let x = rect.left() + 60.0 + index as f32 * step;
            painter.circle_filled(pos2(x, y(late.clamp(-EDGE_MS, EDGE_MS))), 4.5, color);
        }
    }

    fn draw_settings(&mut self, ui: &Ui, notes: &Notes, picks: &Picks, middle: Pos2) {
        let at = |left: f32, width: f32| {
            Rect::from_min_size(middle + vec2(left, -13.0), vec2(width, 26.0))
        };
        let steps = GRIDS[self.grid].1;
        for (index, (name, _)) in GRIDS.into_iter().enumerate() {
            let place = at(-450.0 + 96.0 * index as f32, 90.0);
            let response = text_button(ui, place, Id::unique(("timing grid", index)), name);
            if index == self.grid {
                let line = Rect::from_min_max(place.left_bottom() - vec2(0.0, 2.0), place.max);
                ui.painter().rect_filled(line, 1.0, theme::ACCENT);
            }
            let hint = "The shortest notes you play. Each pick is measured to the nearest of them.";
            notes.point(&response, Kind::Button, "Steps", hint);
            if response.clicked() {
                self.grid = index;
                self.remember();
            }
        }
        let name = CLICKS[self.click].0;
        let response = text_button(ui, at(-48.0, 90.0), Id::unique("timing click"), name);
        let hint = "A metronome while the song plays and this page is open: off, soft or loud. It is \
                    silent while your DAW records, so use the DAW's own for that.";
        notes.point(&response, Kind::Button, "Click", hint);
        if response.clicked() {
            self.click = (self.click + 1) % CLICKS.len();
            self.remember();
        }
        let response = text_button(ui, at(60.0, 90.0), Id::unique("timing zero"), "Set zero");
        let hint = "Leaves out the delay of your interface. Play along with the click as tightly \
                    as you can, then click here. Once is enough, until you change the interface \
                    or its buffer.";
        notes.point(&response, Kind::Button, "Set zero", hint);
        if response.clicked()
            && let Some(delay) = picks.delay_ms(steps)
        {
            self.delay_ms = Some(delay);
            self.remember();
        }
        let text = match (self.delay_ms, picks.all().len() < FEWEST) {
            (Some(ms), _) => format!("Delay left out: {ms:.0} ms"),
            (None, true) => "Play along first, then click it".to_owned(),
            (None, false) => "Click it while you play tightly".to_owned(),
        };
        let place = middle + vec2(162.0, 0.0);
        ui.painter().text(place, Align2::LEFT_CENTER, text, theme::small(), theme::TEXT_WEAK);
    }
}
