//! What is left to do once a take is chosen: the title and the description to copy, and what Reaper
//! found in the video that it saved.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::reaper::{Lesson, Told};

/// YouTube takes no longer titles.
const LONGEST_TITLE: usize = 100;

/// Texts with places for what differs from lesson to lesson.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub title: String,
    pub description: String,
}

impl Default for Words {
    fn default() -> Self {
        Self {
            title: "{lesson} {about} | Guitar Lesson with Tab".to_owned(),
            description: "{lesson} {about} at {tempo} BPM, with tab.".to_owned(),
        }
    }
}

impl Words {
    pub const PLACES: &str = "{lesson}, {about}, {number} and {tempo} are filled in.";

    pub fn from_json(value: &Value) -> Self {
        let usual = Self::default();
        let text = |key: &str, usual| value[key].as_str().map_or(usual, str::to_owned);
        Self {
            title: text("title", usual.title),
            description: text("description", usual.description),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({ "title": self.title, "description": self.description })
    }

    pub fn title_of(&self, lesson: &Lesson) -> String {
        fill(&self.title, lesson)
    }

    pub fn description_of(&self, lesson: &Lesson) -> String {
        fill(&self.description, lesson)
    }
}

/// Puts the lesson in. A place without anything for it leaves no gap.
fn fill(text: &str, lesson: &Lesson) -> String {
    let places = [
        ("{lesson}", &lesson.name),
        ("{about}", &lesson.about),
        ("{number}", &lesson.number),
        ("{tempo}", &lesson.tempo),
    ];
    let mut filled = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if let Some((place, word)) = places.iter().find(|(place, _)| rest.starts_with(place)) {
            filled.push_str(word);
            rest = &rest[place.len()..];
            if word.is_empty() && (filled.is_empty() || filled.ends_with([' ', '\n'])) {
                rest = rest.strip_prefix(' ').unwrap_or(rest);
            }
        } else {
            filled.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    filled.trim().to_owned()
}

pub fn is_too_long(title: &str) -> bool {
    title.chars().count() > LONGEST_TITLE
}

/// A lesson's video that was saved, kept while the next lesson is already open.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    pub lesson: Lesson,
    pub video: PathBuf,
    pub stills: Option<PathBuf>,
    /// Its length, size and loudness.
    pub about: String,
    pub wrong: Vec<String>,
}

/// Follows the saving of a video from the click on.
#[derive(Default)]
pub struct Finish {
    /// The number of the wish to save, until it is answered.
    asked: Option<u64>,
    pub done: Option<Done>,
}

impl Finish {
    pub fn begin(&mut self, asked: Option<u64>) {
        self.asked = asked;
    }

    /// Takes in what Reaper tells, and says whether a video that was asked for is there now.
    pub fn follow(&mut self, told: &Told) -> bool {
        let Some(asked) = self.asked else { return false };
        if told.seen < asked || told.is_saving {
            return false;
        }
        // Anything else that was asked since then has cleared the answer, or it went wrong.
        self.asked = None;
        let Some(video) = told.saved.clone() else { return false };
        self.done = Some(Done {
            lesson: told.lesson.clone(),
            video,
            stills: told.stills.clone(),
            about: told.about.clone(),
            wrong: told.wrong.clone(),
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesson(about: &str) -> Lesson {
        let [name, number, tempo] = ["C major", "3", "90"].map(str::to_owned);
        Lesson { name, about: about.to_owned(), number, tempo }
    }

    #[test]
    fn words_are_filled_in_without_gaps() {
        let words = Words {
            title: "{lesson} {about} #{number}".to_owned(),
            description: "{about} {lesson}\n{tempo} BPM {other}".to_owned(),
        };
        assert_eq!(words.title_of(&lesson("Arpeggios")), "C major Arpeggios #3");
        assert_eq!(words.title_of(&lesson("")), "C major #3");
        assert_eq!(words.description_of(&lesson("")), "C major\n90 BPM {other}");
        // What is put in isn't searched again.
        assert_eq!(words.title_of(&lesson("{tempo}")), "C major {tempo} #3");
        assert!(is_too_long(&"é".repeat(101)) && !is_too_long(&"é".repeat(100)));
    }

    #[test]
    fn a_video_counts_once_and_only_after_it_was_asked_for() {
        let saved = Some(PathBuf::from("C lesson.mp4"));
        let told = |seen, is_saving, saved: &Option<PathBuf>| Told {
            seen,
            is_saving,
            saved: saved.clone(),
            lesson: lesson(""),
            ..Told::default()
        };
        let mut finish = Finish::default();
        assert!(!finish.follow(&told(4, false, &saved)), "nobody asked");
        finish.begin(Some(5));
        assert!(!finish.follow(&told(4, false, &saved)), "the one before");
        assert!(!finish.follow(&told(5, true, &None)));
        assert!(finish.follow(&told(5, false, &saved)));
        assert!(!finish.follow(&told(5, false, &saved)), "again");
        assert_eq!(finish.done.as_ref().unwrap().video, PathBuf::from("C lesson.mp4"));
        finish.begin(Some(6));
        assert!(!finish.follow(&told(6, false, &None)), "it went wrong");
        assert!(finish.asked.is_none() && finish.done.is_some());
    }
}
