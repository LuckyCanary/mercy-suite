use std::f32::consts::TAU;

use super::*;

const RATE: f32 = 48_000.0;

fn tone(hz: f32, peak_db: f32, seconds: f32) -> Vec<f32> {
    let gain = db_to_gain(peak_db);
    (0..(seconds * RATE) as usize).map(|i| gain * (TAU * hz * i as f32 / RATE).sin()).collect()
}

/// Plays the same sound on both sides through a track's channel.
fn play(track: &Track, plays: bool, sound: &[f32]) -> Vec<f32> {
    let mut channel = Channel::new(RATE);
    let mut output = Vec::new();
    for block in sound.chunks(512) {
        let (mut left, mut right) = (block.to_vec(), block.to_vec());
        channel.process(track, plays, &mut left, &mut right);
        output.extend(left);
    }
    output
}

#[test]
fn a_track_is_measured_while_the_song_plays_and_not_in_its_pauses() {
    let track = Track::default();
    let mut sound = tone(1_000.0, -20.0, 4.0);
    assert_eq!(play(&track, false, &sound), sound, "at 0 dB nothing changes");
    assert_eq!(track.measured().seconds, 0.0, "the song stood still");
    // As much silence behind it doesn't make it quieter.
    sound.extend(vec![0.0; sound.len()]);
    play(&track, true, &sound);
    let measured = track.measured();
    assert!((measured.seconds - 4.0).abs() < 0.2, "{measured:?}");
    assert!((measured.peak_db + 20.0).abs() < 0.1, "{measured:?}");
    // A sine is 3 dB below its peak, and the ear's filter hardly touches 1 kHz.
    assert!((measured.loudness_db + 23.0).abs() < 1.5, "{measured:?}");
    assert!(measured.lows_db < -50.0, "{measured:?}");
    track.measure_again();
    assert!(!track.measured().is_enough());
    play(&track, true, &tone(60.0, -10.0, 4.0));
    let measured = track.measured();
    assert!((measured.peak_db + 10.0).abs() < 0.1, "the old peak is gone: {measured:?}");
    assert!((measured.lows_db + 13.0).abs() < 1.0, "{measured:?}");
}

#[test]
fn the_level_is_set_without_changing_what_is_measured() {
    let track = Track::default();
    track.set_level(-6.0);
    let sound = tone(440.0, -12.0, 4.0);
    let output = play(&track, true, &sound);
    let gain = db_to_gain(-6.0);
    for at in (4_800..sound.len()).step_by(101) {
        assert!((output[at] - gain * sound[at]).abs() < 1e-5, "{at}");
    }
    assert!((track.measured().peak_db + 12.0).abs() < 0.1);
    track.choose_role(Role::Master);
    assert_eq!(play(&track, true, &sound), sound, "the master changes nothing");
    track.set_level(1_000.0);
    assert_eq!(track.level_db(), *LEVELS_DB.end());
}

fn measured(role: Role, loudness_db: f32, peak_db: f32) -> Measured {
    Measured { role, seconds: 20.0, loudness_db, lows_db: -60.0, peak_db }
}

#[test]
fn balancing_goes_by_role_and_keeps_the_headroom() {
    let tracks = [
        measured(Role::Drums, -12.0, -0.5),
        measured(Role::Bass, -35.0, -22.0),
        measured(Role::Rhythm, -9.0, 1.0),
        measured(Role::Harmony, -30.0, -18.0),
        measured(Role::Melody, -16.0, -4.0),
        measured(Role::Master, -5.0, 6.0),
        Measured { seconds: 1.0, ..measured(Role::Voice, -20.0, -8.0) },
    ];
    let levels = balance(&tracks);
    assert_eq!((levels[5], levels[6]), (None, None));
    let loudness = |index: usize| tracks[index].loudness_db + levels[index].unwrap();
    assert!((loudness(0) - loudness(4)).abs() < 0.01, "drums and melody are alike");
    assert!((loudness(4) - loudness(2) - 3.5).abs() < 0.01, "the melody is above the rhythm");
    assert!((loudness(4) - loudness(3) - 6.0).abs() < 0.01, "and more above the harmony");
    let peaks = (0..5).map(|index| tracks[index].peak_db + levels[index].unwrap());
    assert!(sum_peak_db(peaks) <= -HEADROOM_DB + 0.01);
    assert_eq!(balance(&[]), []);
}

/// The guess at the peak of the sum against sums of sounds that are made up like tracks.
#[test]
fn the_sum_of_balanced_tracks_stays_below_full_scale() {
    let length = 6 * RATE as usize;
    let hits = |every: f32, hz: f32, fade: f32, gain: f32| -> Vec<f32> {
        (0..length)
            .map(|i| {
                let t = (i as f32 / RATE) % every;
                gain * (-t / fade).exp() * (TAU * hz * t).sin()
            })
            .collect()
    };
    let sounds = [
        (Role::Drums, hits(0.5, 60.0, 0.1, 0.9)),
        (Role::Bass, hits(0.5, 82.0, 0.6, 0.05)),
        (Role::Rhythm, hits(0.25, 220.0, 0.3, 0.7)),
        (Role::Rhythm, hits(0.25, 223.0, 0.3, 0.7)),
        (Role::Melody, hits(1.0, 660.0, 0.8, 0.02)),
    ];
    let measured: Vec<Measured> = sounds
        .iter()
        .map(|(role, sound)| {
            let track = Track::default();
            track.choose_role(*role);
            play(&track, true, sound);
            track.measured()
        })
        .collect();
    let levels: Vec<f32> = balance(&measured).into_iter().map(Option::unwrap).collect();
    let peak = (0..length)
        .map(|i| {
            let tracks = sounds.iter().zip(&levels);
            tracks.map(|((_, sound), level)| db_to_gain(*level) * sound[i]).sum::<f32>().abs()
        })
        .fold(0.0f32, f32::max);
    let peak = gain_to_db(peak);
    assert!((-14.0..-2.0).contains(&peak), "the sum peaks at {peak} dB: {levels:?}");
}

#[test]
fn advice_names_what_is_wrong() {
    let row = |name: &str, level, track| (name.to_owned(), level, track);
    assert!(advice(&[]).starts_with("Play the song"));
    let loud = [
        row("Kick", 0.0, measured(Role::Drums, -12.0, 0.0)),
        row("Lead", 0.0, measured(Role::Melody, -20.0, -9.0)),
    ];
    let text = advice(&loud);
    assert!(text.contains("too loud") && text.contains("Kick takes"), "{text}");
    let low = |role, lows_db| Measured { lows_db, ..measured(role, -22.0, -14.0) };
    let shared =
        [row("Kick", 0.0, low(Role::Drums, -24.0)), row("Bass", 0.0, low(Role::Bass, -26.0))];
    let text = advice(&shared);
    assert!(text.contains("Kick and Bass share the lows"), "{text}");
    let fine = [shared[0].clone(), row("Lead", 0.0, measured(Role::Melody, -20.0, -14.0))];
    assert!(advice(&fine).contains("below full scale"), "{}", advice(&fine));
    // The master knows better than a guess.
    let mut heard = loud.to_vec();
    heard.push(row("Master", 0.0, measured(Role::Master, -14.0, -4.0)));
    assert!(advice(&heard).contains("4 dB below"), "{}", advice(&heard));
}

#[test]
fn tracks_come_back_with_the_project_and_guess_their_role() {
    let track = Track::default();
    track.tell_name("Bass DI");
    assert_eq!((track.name().as_str(), track.role()), ("Bass DI", Role::Bass));
    track.rename("  Fake\nbass ");
    track.choose_role(Role::Rhythm);
    track.set_level(-3.5);
    let loaded = Track::default();
    loaded.restore(&track.save());
    assert_eq!(loaded.name(), "Fake bass");
    assert_eq!((loaded.role(), loaded.level_db()), (Role::Rhythm, -3.5));
    loaded.tell_name("Drums");
    assert_eq!(loaded.role(), Role::Rhythm, "a chosen role stays");
    loaded.rename("");
    assert_eq!(loaded.name(), "Drums");
    for damaged in ["", "NaN", "x y z", "9e99 Bass"] {
        loaded.restore(damaged);
        assert!(LEVELS_DB.contains(&loaded.level_db()), "{damaged}");
    }
}

#[test]
fn tracks_leave_the_list_with_their_plugin() {
    let tracks = Tracks::default();
    let (one, two) = (Arc::new(Track::default()), Arc::new(Track::default()));
    one.choose_role(Role::Melody);
    two.choose_role(Role::Drums);
    for track in [&one, &two, &one] {
        tracks.join(track);
    }
    let numbers = || tracks.all().iter().map(|track| track.number()).collect::<Vec<_>>();
    assert_eq!(numbers(), [two.number(), one.number()]);
    drop(two);
    assert_eq!(numbers(), [one.number()]);
}
