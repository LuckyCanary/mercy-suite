use super::*;

/// Builds the older files, number by number.
#[derive(Default)]
struct Old(Vec<u8>);

impl Old {
    fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.0.extend(bytes);
        self
    }

    fn number(&mut self, number: i32) -> &mut Self {
        self.bytes(&number.to_le_bytes())
    }

    fn zeros(&mut self, count: usize) -> &mut Self {
        self.bytes(&vec![0; count])
    }

    /// In a field of `size` bytes.
    fn field(&mut self, text: &str, size: usize) -> &mut Self {
        self.bytes(&[text.len() as u8]).bytes(text.as_bytes()).zeros(size - text.len())
    }

    fn text(&mut self, text: &str) -> &mut Self {
        self.number(text.len() as i32 + 1).field(text, text.len())
    }
}

/// Two bars, 4/4 and 3/4, for a bass on the ninth channel and a guitar with a capo. The guitar has a
/// quarter with a bend, a quarter's triplet, a grace note before a muted note, a new tempo, and a
/// note tied into the second bar.
fn old_file(version: &str) -> Vec<u8> {
    let major: u8 = version.as_bytes()[1] - b'0';
    let newest = version == "v5.10";
    let five = major == 5;
    let mut file = Old::default();
    file.field(&format!("FICHIER GUITAR PRO {version}"), 30);
    for text in ["Song", "", "Band", "", "", "", "", ""] {
        file.text(text);
    }
    if five {
        file.text("");
    }
    file.number(1).text("A notice");
    file.zeros(usize::from(!five));
    if major >= 4 {
        file.number(1);
        for _ in 0..5 {
            file.number(1).number(2).bytes(b"la");
        }
    }
    if five {
        file.zeros(if newest { 49 } else { 30 });
        for _ in 0..11 {
            file.text("x");
        }
    }
    file.number(90);
    file.zeros(match version {
        "v3.00" => 4,
        "v5.10" => 6,
        _ => 5,
    });
    for channel in 0..64 {
        file.number(if channel == 8 { 33 } else { 29 }).zeros(8);
    }
    file.zeros(if five { 42 } else { 0 });
    file.number(2).number(2);
    // The first bar has a section name, and the second another time.
    file.bytes(&[0x01 | 0x02 | 0x20, 4, 4]).text("Intro").zeros(4);
    file.zeros(if five { 4 + 2 } else { 0 });
    file.zeros(usize::from(five)).bytes(&[0x01 | 0x08, 3, 1]).zeros(if five { 6 } else { 0 });
    for (name, channel, capo, strings) in
        [("Bass", 9, 0, vec![43, 38, 33, 28]), ("Lead", 1, 2, vec![64, 59, 55, 50, 45, 40])]
    {
        file.zeros(usize::from(version == "v5.00" || newest && name == "Bass"));
        file.bytes(&[0]).field(name, 40).number(strings.len() as i32);
        for string in 0..7 {
            file.number(strings.get(string).copied().unwrap_or(0));
        }
        file.number(1).number(channel).number(2).number(24).number(capo).zeros(4);
        if newest {
            file.zeros(49).text("").text("");
        } else if five {
            file.zeros(44);
        }
    }
    file.zeros(match version {
        "v5.00" => 2,
        "v5.10" => 1,
        _ => 0,
    });
    let end_of_beat = |file: &mut Old| {
        file.zeros(if five { 2 } else { 0 });
    };
    let end_of_bar = |file: &mut Old| {
        file.zeros(if five { 4 + 1 } else { 0 });
    };
    // A plain note: its string from 0, its kind and its fret.
    let note = |file: &mut Old, kind: u8, fret: u8| {
        file.bytes(&[0x20, kind, fret]).zeros(usize::from(five));
    };
    // The bass has a whole note, and then a rest.
    file.number(1).bytes(&[0, 0xfe, 0x40 >> 3]);
    note(&mut file, 1, 3);
    end_of_beat(&mut file);
    end_of_bar(&mut file);

    file.number(6);
    // A quarter with a bend on the third string.
    file.bytes(&[0, 0, 0x40 >> 2, 0x20 | 0x08, 1, 7]).zeros(usize::from(five));
    file.bytes(&[0x01]).zeros(usize::from(major >= 4));
    file.bytes(&[1]).number(100).number(1).number(0).number(100).zeros(1);
    end_of_beat(&mut file);
    // Three eighths in the time of two.
    for fret in 5..8 {
        file.bytes(&[0x20, 1]).number(3).bytes(&[0x40]);
        note(&mut file, 1, fret);
        end_of_beat(&mut file);
    }
    // A muted note with a grace note, and another tempo.
    file.bytes(&[0x10, 0]).zeros(if five { 17 } else { 1 }).bytes(&[0xff; 6]);
    if five {
        file.text("");
    }
    file.number(120).zeros(if newest { 2 } else { 1 });
    file.zeros(match major {
        3 => 0,
        4 => 1,
        _ => 2,
    });
    if newest {
        file.text("").text("");
    }
    file.bytes(&[0x20, 0x20 | 0x08, 3, 2]).zeros(usize::from(five));
    file.bytes(&[0x10])
        .zeros(usize::from(major >= 4))
        .bytes(&[4, 6, 2, 0])
        .zeros(usize::from(five));
    end_of_beat(&mut file);
    // The last quarter, which is held on.
    file.bytes(&[0, 0, 0x02]);
    note(&mut file, 1, 1);
    end_of_beat(&mut file);
    end_of_bar(&mut file);

    // An empty beat for the bass, and a dotted half for the guitar.
    file.number(1).bytes(&[0x40, 0, 0, 0]);
    end_of_beat(&mut file);
    end_of_bar(&mut file);
    file.number(1).bytes(&[0x01, 0xff, 0x02]);
    note(&mut file, 2, 0);
    end_of_beat(&mut file);
    end_of_bar(&mut file);
    file.0
}

#[test]
fn words_over_the_tab_keep_their_places() {
    let score = score()
        .replacen(
            "<MasterBar><Time>3/4</Time>",
            "<MasterBar><Time>3/4</Time><Section><Letter><![CDATA[]]></Letter>\
             <Text><![CDATA[C Major]]></Text></Section>",
            1,
        )
        .replacen("<Beat id=\"2\">", "<Beat id=\"2\"><FreeText><![CDATA[Cmaj7]]></FreeText>", 1);
    let song = super::gpif::parse(score.as_bytes()).unwrap();
    assert_eq!(song.sections, [super::Words { at: 4.0, text: "C Major".to_owned() }]);
    assert_eq!(song.tracks[1].texts, [super::Words { at: 1.0, text: "Cmaj7".to_owned() }]);
    assert!(song.tracks[0].texts.is_empty());
}

/// The same song for the newer versions.
fn score() -> String {
    let note = |id: u32, string: u32, fret: u32, more: &str, properties: &str| {
        format!(
            "<Note id=\"{id}\">{more}<Properties><Property name=\"String\"><String>{string}</String>\
             </Property><Property name=\"Fret\"><Fret>{fret}</Fret></Property>{properties}\
             </Properties></Note>"
        )
    };
    let on = |name: &str| format!("<Property name=\"{name}\"><Enable /></Property>");
    let notes = [
        note(0, 0, 3, "", ""),
        note(1, 3, 7, "", &on("Bended")),
        note(2, 5, 5, "", ""),
        note(3, 5, 6, "", ""),
        note(4, 5, 7, "", ""),
        note(5, 4, 4, "", ""),
        note(6, 4, 2, "", &on("Muted")),
        note(7, 0, 1, "<Tie origin=\"true\" destination=\"false\" />", ""),
        note(8, 0, 1, "<Tie origin=\"false\" destination=\"true\"/>", ""),
    ];
    let beat = |id: u32, rhythm: u32, notes: &str, more: &str| {
        format!("<Beat id=\"{id}\">{more}<Rhythm ref=\"{rhythm}\" /><Notes>{notes}</Notes></Beat>")
    };
    let beats = [
        beat(0, 0, "0", ""),
        beat(1, 1, "1", ""),
        beat(2, 2, "2", ""),
        beat(3, 2, "3", ""),
        beat(4, 2, "4", ""),
        beat(5, 1, "5", "<GraceNotes>BeforeBeat</GraceNotes>"),
        beat(6, 1, "6", ""),
        beat(7, 1, "7", ""),
        beat(8, 3, "8", ""),
    ];
    let track = |id: u32, name: &str, program: u32, capo: u32, pitches: &str| {
        format!(
            "<Track id=\"{id}\"><Name><![CDATA[{name}]]></Name><Sounds><Sound><MIDI><Program>{program}\
             </Program></MIDI></Sound></Sounds><Staves><Staff><Properties><Property name=\"CapoFret\">\
             <Fret>{capo}</Fret></Property><Property name=\"Tuning\"><Pitches>{pitches}</Pitches>\
             </Property></Properties></Staff></Staves></Track>"
        )
    };
    let tempo = |bar: u32, position: f64, value: &str| {
        format!(
            "<Automation><Type>Tempo</Type><Bar>{bar}</Bar><Position>{position}</Position>\
             <Value>{value}</Value></Automation>"
        )
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<GPIF><Score><Title><![CDATA[Song]]></Title>\
         <Artist>Band</Artist></Score><MasterTrack><Tracks>0 1</Tracks><Automations>{}{}\
         </Automations></MasterTrack><Tracks>{}{}</Tracks><MasterBars><!-- a > b -->\
         <MasterBar><Time>4/4</Time><Bars>0 1</Bars></MasterBar>\
         <MasterBar><Time>3/4</Time><Bars>2 3</Bars></MasterBar></MasterBars>\
         <Bars><Bar id=\"0\"><Voices>0 -1 -1 -1</Voices></Bar><Bar id=\"1\"><Voices>1 -1</Voices></Bar>\
         <Bar id=\"2\"><Voices>-1</Voices></Bar><Bar id=\"3\"><Voices>2</Voices></Bar></Bars>\
         <Voices><Voice id=\"0\"><Beats>0</Beats></Voice><Voice id=\"1\"><Beats>1 2 3 4 5 6 7</Beats>\
         </Voice><Voice id=\"2\"><Beats>8</Beats></Voice></Voices>\
         <Beats>{}</Beats><Notes>{}</Notes><Rhythms>\
         <Rhythm id=\"0\"><NoteValue>Whole</NoteValue></Rhythm>\
         <Rhythm id=\"1\"><NoteValue>Quarter</NoteValue></Rhythm>\
         <Rhythm id=\"2\"><NoteValue>Eighth</NoteValue><PrimaryTuplet num=\"3\" den=\"2\" /></Rhythm>\
         <Rhythm id=\"3\"><NoteValue>Half</NoteValue><AugmentationDot count=\"1\" /></Rhythm>\
         </Rhythms></GPIF>\n",
        tempo(0, 0.0, "90 2"),
        tempo(0, 0.5, "60 4"),
        track(0, "Bass", 33, 0, "28 33 38 43"),
        track(1, "Lead", 29, 2, "40 45 50 55 59 64"),
        beats.concat(),
        notes.concat(),
    )
}

fn number(number: usize, size: usize) -> Vec<u8> {
    number.to_le_bytes()[..size].to_vec()
}

fn zip(name: &str, data: &[u8], packed: bool) -> Vec<u8> {
    let inside =
        if packed { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
    let method = if packed { 8 } else { 0 };
    let sizes = [number(inside.len(), 4), number(data.len(), 4), number(name.len(), 2)].concat();
    let shared = [number(20, 2), number(0, 2), number(method, 2), number(0, 8), sizes].concat();
    let mut file = [&b"PK\x03\x04"[..], &shared, &number(0, 2), name.as_bytes(), &inside].concat();
    let list = file.len();
    file.extend([&b"PK\x01\x02"[..], &number(20, 2), &shared, &[0; 16], name.as_bytes()].concat());
    let length = file.len() - list;
    let end = [number(0, 4), number(1, 2), number(1, 2), number(length, 4), number(list, 4)];
    file.extend([&b"PK\x05\x06"[..], &end.concat(), &number(0, 2)].concat());
    file
}

/// The file system of version 6 with one file.
fn disk(data: &[u8]) -> Vec<u8> {
    const SECTOR: usize = 0x1000;
    let sectors = data.len().div_ceil(SECTOR);
    let mut disk = vec![0; SECTOR * 2];
    let entry = &mut disk[SECTOR..];
    entry[0] = 2;
    entry[4..14].copy_from_slice(b"score.gpif");
    entry[0x8c..0x90].copy_from_slice(&number(data.len(), 4));
    for sector in 0..sectors {
        let at = 0x94 + sector * 4;
        entry[at..at + 4].copy_from_slice(&number(sector + 2, 4));
    }
    disk.extend(data);
    disk.resize(SECTOR * (2 + sectors), 0);
    [&b"BCFS"[..], &disk].concat()
}

/// Packs as version 6 does: rows of the same byte as copies, all else as it is.
fn bcfz(data: &[u8]) -> Vec<u8> {
    let mut bits = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let same = data[at..].iter().take_while(|byte| **byte == data[at]).count();
        if at > 0 && data[at - 1] == data[at] && same > 1 {
            // A copy is no longer than how far it looks back.
            let count = same
                .min(32_767)
                .min(data[..at].iter().rev().take_while(|b| **b == data[at]).count());
            bits.extend([1, 1, 1, 1, 1]);
            bits.extend((0..15).map(|bit| count >> bit & 1));
            bits.extend((0..15).map(|bit| count >> bit & 1));
            at += count;
        } else {
            bits.extend([0, 1, 0]);
            bits.extend((0..8).rev().map(|bit| usize::from(data[at] >> bit & 1)));
            at += 1;
        }
    }
    let bytes = bits.chunks(8).map(|byte| {
        byte.iter().enumerate().fold(0, |sum, (bit, on)| sum | (*on as u8) << (7 - bit))
    });
    [b"BCFZ".to_vec(), number(data.len(), 4), bytes.collect()].concat()
}

fn all_files() -> Vec<(&'static str, Vec<u8>)> {
    let score = score().into_bytes();
    let mut files: Vec<_> =
        ["v3.00", "v4.06", "v5.00", "v5.10"].map(|version| (version, old_file(version))).into();
    files.push(("gpx", bcfz(&disk(&score))));
    files.push(("gpx, not packed", disk(&score)));
    files.push(("gp", zip("Content/score.gpif", &score, true)));
    files.push(("gp, not packed", zip("Content/score.gpif", &score, false)));
    files
}

#[test]
fn every_version_reads_the_same_song() {
    for (version, file) in all_files() {
        let song = parse(&file).unwrap_or_else(|error| panic!("{version}: {error}"));
        assert_eq!((&song.title[..], &song.artist[..]), ("Song", "Band"), "{version}");
        let bars = [Bar { at: 0.0, count: 4, unit: 4 }, Bar { at: 4.0, count: 3, unit: 4 }];
        assert_eq!(song.bars, bars, "{version}");
        // The triplet before the second one leaves a tiny error.
        let [first, second] = song.tempos[..] else { panic!("{version}") };
        assert_eq!((first.at, first.bpm, second.bpm), (0.0, 90.0, 120.0), "{version}");
        assert!((second.at - 2.0).abs() < 1e-9, "{version}");
        let [bass, lead] = &song.tracks[..] else { panic!("{version}") };
        assert_eq!(
            (&bass.name[..], bass.kind, bass.program),
            ("Bass", Kind::Bass, 33),
            "{version}"
        );
        assert_eq!(bass.strings, [28, 33, 38, 43], "{version}");
        assert_eq!((&lead.name[..], lead.kind, lead.capo), ("Lead", Kind::Guitar, 2), "{version}");
        assert_eq!(lead.strings, [40, 45, 50, 55, 59, 64], "{version}");
        let list = |track: &Track| -> Vec<_> {
            let round = |at: f64| (at * 1000.0).round() as i32;
            let one =
                |n: &Note| (round(n.from), round(n.to), n.bar, n.string, n.fret, n.pitch, n.marks);
            track.notes.iter().map(one).collect()
        };
        assert_eq!(list(bass), [(0, 4000, 0, 3, 3, 31, 0)], "{version}");
        let expected = [
            (0, 1000, 0, 2, 7, 64, Mark::Bend.bit()),
            (1000, 1333, 0, 0, 5, 71, 0),
            (1333, 1667, 0, 0, 6, 72, 0),
            (1667, 2000, 0, 0, 7, 73, 0),
            (1875, 2000, 0, 1, 4, 65, Mark::Grace.bit()),
            (2000, 3000, 0, 1, 2, 63, Mark::Dead.bit()),
            (3000, 7000, 0, 5, 1, 43, Mark::Tied.bit()),
        ];
        assert_eq!(list(lead), expected, "{version}");
    }
}

#[test]
fn a_bar_can_stand_for_the_one_before() {
    let two = "<Bars>2 3</Bars></MasterBar><MasterBar><Time>3/4</Time><Bars>4 5</Bars></MasterBar>";
    let bars = "<Bar id=\"4\"/><Bar id=\"5\"><SimileMark>Simple</SimileMark></Bar></Bars>";
    let score = score()
        .replace("<Bars>2 3</Bars></MasterBar>", two)
        .replace("</Bar></Bars>", &format!("</Bar>{bars}"));
    let score = score.replace("<Tie origin=\"false\" destination=\"true\"/>", "");
    let song = parse(&zip("score.gpif", score.as_bytes(), true)).unwrap();
    let last = |bar| song.tracks[1].notes.iter().find(|note| note.bar == bar).unwrap().clone();
    assert_eq!(song.bars.len(), 3);
    assert_eq!(last(2), Note { from: 7.0, to: 10.0, bar: 2, ..last(1) });
}

#[test]
fn damaged_files_end_with_an_error() {
    let mut seed = 1_u32;
    let mut random = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize
    };
    for (_, file) in all_files() {
        for length in (0..file.len()).step_by(file.len() / 150 + 1) {
            let _ = parse(&file[..length]);
        }
        for _ in 0..300 {
            let mut broken = file.clone();
            for _ in 0..1 + random() % 4 {
                let at = random() % broken.len();
                broken[at] = random() as u8;
            }
            let _ = parse(&broken);
        }
    }
    assert!(parse(b"").unwrap_err().contains("empty"));
    assert!(parse(b"ptab-4").unwrap_err().contains("Power Tab"));
    assert!(parse(&old_file("v3.00")[..200]).unwrap_err().contains("ends too early"));
    assert!(parse(&zip("Content/other.txt", b"", true)).unwrap_err().contains("no score"));
    // Bars that name each other's voices without end stop somewhere.
    let endless =
        score().replace("<Beats>0</Beats>", &format!("<Beats>{}</Beats>", "0 ".repeat(300_000)));
    let endless = endless.replace("<Bars>0 1</Bars>", "<Bars>0 0</Bars>");
    let bars = "<MasterBar><Time>4/4</Time><Bars>0 0</Bars></MasterBar>".repeat(200);
    let endless = endless.replace("<MasterBars>", &format!("<MasterBars>{bars}"));
    let file = zip("score.gpif", endless.as_bytes(), true);
    assert!(parse(&file).unwrap_err().contains("too many notes"));
}

fn files_of(folder: &str) -> Vec<std::path::PathBuf> {
    let entries = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let mut files: Vec<_> = entries.filter(|path| path.is_file()).collect();
    files.sort();
    files
}

/// Seconds from the start of the song.
fn seconds(tempos: &[Tempo], at: f64) -> f64 {
    let ends = tempos.iter().skip(1).map(|next| next.at).chain([f64::INFINITY]);
    let parts = tempos.iter().zip(ends).filter(|(tempo, _)| tempo.at < at);
    parts.map(|(tempo, end)| (at.min(end) - tempo.at) * 60.0 / tempo.bpm).sum()
}

/// How many notes of a converted track are in the one read here, how many are held on by a tie here but
/// start again there, and the others of both sides.
fn compare(song: &Song, track: &Track, old: &serde_json::Value) -> (usize, usize, Vec<String>) {
    let quarter = |value: &serde_json::Value| value["quarter"].as_f64().unwrap();
    // They count quarters from one.
    let tempos: Vec<Tempo> = old["tempos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tempo| Tempo {
            at: (quarter(tempo) - 1.0).max(0.0),
            bpm: tempo["bpm"].as_f64().unwrap(),
        })
        .collect();
    let mut ours: Vec<_> = track.notes.iter().filter(|note| !note.has(Mark::Grace)).collect();
    let (mut same, mut held, mut other) = (0, 0, Vec::new());
    for note in old["notes"].as_array().unwrap() {
        let at = note["metadata"]["onset_quarter"].as_f64().unwrap() - 1.0;
        let bar = note["metadata"]["measure"].as_u64().unwrap() as usize - 1;
        // Past the end of its bar, which can't be played.
        if song.bars.get(bar).is_some_and(|bar| at >= bar.end() - 0.001) {
            continue;
        }
        let number = |name: &str| note[name].as_i64().unwrap() as i32;
        let (string, fret, pitch) = (number("string") - 1, number("fret"), number("midi_pitch"));
        let start = seconds(&tempos, at);
        // They leave out what the capo adds.
        let found = ours.iter().position(|one| {
            (seconds(&song.tempos, one.from) - start).abs() < 0.005
                && (one.string as i32, one.fret, one.pitch - track.capo) == (string, fret, pitch)
        });
        let is_held = || {
            track.notes.iter().any(|one| {
                let (from, to) = (seconds(&song.tempos, one.from), seconds(&song.tempos, one.to));
                let holds = from < start - 0.004 && start < to - 0.0005;
                one.has(Mark::Tied) && holds && (one.string as i32, one.fret) == (string, fret)
            })
        };
        match found {
            Some(index) => {
                ours.remove(index);
                same += 1;
            }
            None if is_held() => held += 1,
            None => {
                other.push(format!("bar {}: only there {start:.3} s, {string}/{fret}", bar + 1))
            }
        }
    }
    let only_here = |note: &&Note| {
        let start = seconds(&song.tempos, note.from);
        format!("bar {}: only here {start:.3} s, {}/{}", note.bar + 1, note.string, note.fret)
    };
    other.extend(ours.iter().map(only_here));
    (same, held, other)
}

/// `EIGHTFOLD_CONVERTED` names a folder with a `manifest.json` of tabs that were converted before.
#[test]
#[ignore = "prints numbers"]
fn converted_report() {
    let folder = std::env::var("EIGHTFOLD_CONVERTED").expect("EIGHTFOLD_CONVERTED is a folder");
    let json = |path: String| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    };
    let list = json(format!("{folder}/manifest.json"));
    let mut formats = std::collections::BTreeMap::<String, [usize; 5]>::new();
    for item in list["items"].as_array().unwrap() {
        let path = Path::new(item["source_file"].as_str().unwrap());
        let name = path.file_name().unwrap().to_string_lossy();
        let index = item["track_index"].as_u64().unwrap() as usize;
        let sums = formats.entry(path.extension().unwrap().to_string_lossy().into()).or_default();
        sums[0] += 1;
        let song = match open(path) {
            Ok(song) => song,
            Err(error) => {
                println!("{name}: {error}");
                continue;
            }
        };
        let old = json(format!("{folder}/{}", item["target"].as_str().unwrap()));
        // Tracks count from one, and those without a name got one.
        let named = item["track_name"].as_str().unwrap().trim();
        let is_it = |track: &&Track| track.name == named || track.name.is_empty();
        let Some(track) = song.tracks.get(index - 1).filter(is_it) else {
            println!("{name}: no track {index} {named}");
            continue;
        };
        let (same, held, other) = compare(&song, track, &old);
        let all = same + other.len();
        sums[1] += usize::from(same * 100 > all * 99);
        sums[2] += same;
        sums[3] += all;
        sums[4] += held;
        if !other.is_empty() {
            println!("{name}, {named}: {same} of {all}, capo {}", track.capo);
            other.iter().take(3).for_each(|line| println!("    {line}"));
        }
    }
    for (format, [tracks, good, same, all, held]) in formats {
        println!(
            "{format}: {good} of {tracks} tracks over 99 %, {same} of {all} notes the same, {held} held"
        );
    }
}

/// `EIGHTFOLD_TABS` names a folder with Guitar Pro files.
#[test]
#[ignore = "prints numbers"]
fn files_report() {
    let folder = std::env::var("EIGHTFOLD_TABS").expect("EIGHTFOLD_TABS is a folder");
    let mut formats = std::collections::BTreeMap::<String, [usize; 6]>::new();
    let mut slowest = (0.0, String::new());
    let mut songs = std::collections::BTreeMap::<String, Vec<(String, Song)>>::new();
    for path in files_of(&folder) {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let format = path.extension().unwrap_or_default().to_string_lossy().into_owned();
        let sums = formats.entry(format.clone()).or_default();
        sums[0] += 1;
        let start = std::time::Instant::now();
        let read = open(&path);
        let took = start.elapsed().as_secs_f64() * 1000.0;
        if took > slowest.0 {
            slowest = (took, name.clone());
        }
        let song = match read {
            Ok(song) => song,
            Err(error) => {
                println!("{name}: {error}");
                continue;
            }
        };
        sums[1] += 1;
        let notes = || song.tracks.iter().flat_map(|track| &track.notes);
        let frets = notes().filter(|note| note.fret > 24).count();
        let highest = notes().map(|note| note.fret).max().unwrap_or(0);
        let (low, high) = song.tempos.iter().fold((999.0_f64, 0.0_f64), |(low, high), tempo| {
            (low.min(tempo.bpm), high.max(tempo.bpm))
        });
        let long = song.bars.iter().enumerate().filter(|(index, bar)| {
            let last = notes().filter(|note| note.bar == *index && !note.has(Mark::Tied));
            last.fold(0.0, |end: f64, note| end.max(note.to)) > bar.end() + 0.001
        });
        let long = long.count();
        sums[2] += notes().count();
        sums[3] += frets;
        sums[4] += song.bars.len();
        sums[5] += long;
        if highest > 24 || low < 30.0 || high > 300.0 || long > 0 || notes().next().is_none() {
            let count = notes().count();
            println!(
                "{name}: {count} notes, highest fret {highest}, {low} to {high} BPM, {long} long bars"
            );
        }
        let stem = name.rsplit_once('.').map_or(&name[..], |(stem, _)| stem);
        let plain = stem.split(" (").next().unwrap().to_lowercase();
        songs.entry(plain).or_default().push((format, song));
    }
    for (format, [files, read, notes, frets, bars, long]) in formats {
        println!(
            "{format}: {read} of {files} files, {notes} notes, {frets} above fret 24, {long} of {bars} bars too long"
        );
    }
    println!("slowest: {:.0} ms, {}", slowest.0, slowest.1);
    songs
        .values()
        .filter(|versions| versions.len() > 1)
        .for_each(|versions| compare_formats(versions));
}

/// Prints how much is the same in the tracks that two formats of a song share by name.
fn compare_formats(versions: &[(String, Song)]) {
    let [(format, first), rest @ ..] = versions else { return };
    for (other, second) in rest.iter().filter(|(other, _)| other != format) {
        for track in &first.tracks {
            let Some(twin) = second.tracks.iter().find(|twin| twin.name == track.name) else {
                continue;
            };
            let list = |track: &Track| -> std::collections::HashSet<_> {
                let one =
                    |note: &Note| ((note.from * 960.0).round() as i64, note.string, note.pitch);
                track.notes.iter().filter(|note| !note.has(Mark::Grace)).map(one).collect()
            };
            let (one, two) = (list(track), list(twin));
            let same = one.intersection(&two).count();
            for (at, string, pitch) in one.symmetric_difference(&two).take(3) {
                println!("    quarter {:.3}, string {string}, pitch {pitch}", *at as f64 / 960.0);
            }
            let (one, two) = (one.len(), two.len());
            println!(
                "{} {format}/{other}, {}: {same} the same of {one} and {two}",
                first.title, track.name
            );
        }
    }
}
