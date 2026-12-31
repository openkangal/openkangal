// SPDX-License-Identifier: AGPL-3.0-or-later
use super::unevenness::swelling;
use super::*;
use crate::levels::{thirds, IN_AIR};

fn tone(frequency: f64, level: f64, length: f64) -> Signal {
    swelling(frequency, level, 0.0, 0.0, length)
}

fn judged(s: &Signal) -> Judged {
    judge(s, Field::Free, &|| false).unwrap()
}

/// 40 dB at 1 kHz is one sone, ten more are twice as loud.
#[test]
fn a_tone_has_its_level_and_its_loudness() {
    for (level, sones) in [(40.0, 1.0), (60.0, 4.0), (70.0, 8.0)] {
        let j = judged(&tone(1000.0, level, 1.0));
        assert!((j.level - level).abs() < 0.01, "{}", j.level);
        assert!((j.level_a - level).abs() < 0.02 && (j.level_c - level).abs() < 0.02);
        let n = j.course.n5();
        assert!((n / sones - 1.0).abs() < 0.05, "{level}: {n}");
        assert!(j.roughness.mean < 0.05 && j.unevenness.fluctuation < 0.05);
        assert!((j.course.mean_sharpness() - 1.0).abs() < 0.15);
        assert_eq!(j.tones.len(), 1);
        assert!((j.tones[0].frequency - 1000.0).abs() < 0.2 && j.tones[0].is_prominent);
        assert!((j.tones[0].level - level).abs() < 0.1);
    }
    // Low tones are weaker for the ear and the meter.
    let low = judged(&tone(100.0, 60.0, 1.0));
    assert!((low.level_a - (60.0 - 19.1)).abs() < 0.1, "{}", low.level_a);
    assert!((low.level_c - (60.0 - 0.3)).abs() < 0.1, "{}", low.level_c);
}

#[test]
fn beats_are_rough_or_slow() {
    let whole = |beats: f64, depth: f64, length| {
        let own = judged(&swelling(1000.0, 60.0, beats, depth, length));
        (own.roughness.mean, own.unevenness)
    };
    let of = |beats: f64, depth: f64, length| whole(beats, depth, length).0;
    // The swelling makes it 1.8 dB louder than the sound the unit is of.
    let (rough, uneven) = whole(70.0, 1.0, 1.0);
    assert!((rough - 1.03).abs() < 0.03, "{rough}");
    assert!((uneven.beats - 70.0).abs() < 0.5);
    let (rough, slow) = whole(4.0, 1.0, 2.0);
    assert!(
        (slow.fluctuation - 1.0).abs() < 1e-6 && rough < 0.1,
        "{rough}"
    );
    // Most at 70 a second, more with more depth.
    for (beats, depth) in [(30.0, 1.0), (150.0, 1.0), (70.0, 0.5)] {
        let own = of(beats, depth, 1.0);
        assert!(own > 0.1 && own < 0.85, "{beats} {depth}: {own}");
    }
}

/// Levels that change: 80 dB for a quarter of the time, else 60 dB.
#[test]
fn levels_that_come_and_go() {
    let mut own = tone(1000.0, 80.0, 10.0);
    let quarter = own.values.len() / 4;
    own.values[quarter..].iter_mut().for_each(|v| *v *= 0.1);
    let j = judged(&own);
    assert!((j.level - 74.1078).abs() < 0.01, "{}", j.level);
    assert!((j.event - 84.1078).abs() < 0.05, "{}", j.event);
    for (got, known) in [(j.passed[0], 80.0), (j.passed[1], 60.0)] {
        assert!((got - known).abs() < 0.05, "{got} {known}");
    }
    // 4 kHz for 200 ms: a meter does not come to the full level.
    let mut short = tone(4000.0, 80.0, 1.0);
    short.values[9600..].fill(0.0);
    let most = |lag: f64| {
        let all = short.levels_over_time(lag);
        all.iter().map(|l| l[1]).fold(f64::NEG_INFINITY, f64::max)
    };
    assert!((most(0.125) - (80.0 - 0.979)).abs() < 0.01);
    assert!((most(1.0) - (80.0 - 7.417)).abs() < 0.01);
}

/// A band of noise has the energy that was asked for; a tone in it is found
/// by its excess over the noise in the critical band.
#[test]
fn a_tone_in_noise_stands_out_by_what_was_put_in() {
    let bands: Vec<_> = thirds(200.0, 5000.0)
        .into_iter()
        // The same in every Hz, so that ends of bands do not show.
        .map(|b| (b, (b.high - b.low) * 1e-8))
        .collect();
    let square: f64 = bands.iter().map(|b| b.1).sum();
    let plain = noise(&bands, &[], 4.0).unwrap();
    let known = 10.0 * (square / (IN_AIR * IN_AIR)).log10();
    assert!((plain.level() - known).abs() < 0.3, "{}", plain.level());
    let own = tones(&spectrum(&plain));
    assert!(own.iter().all(|t| !t.is_prominent), "{own:?}");

    // 162.2 Hz of noise at 1 kHz, and 12 dB more.
    let peak = (2.0 * 162.2e-8 * 10f64.powf(1.2)).sqrt();
    let tone = Tone {
        frequency: 1000.0,
        peak,
    };
    let mixed = noise(&bands, &[tone], 4.0).unwrap();
    let own = tones(&spectrum(&mixed));
    assert!((own[0].frequency - 1000.0).abs() < 1.0 && own[0].is_prominent);
    assert!((own[0].over_noise - 12.0).abs() < 1.0, "{:?}", own[0]);
    let known = 10.0 * (1.0 + 10f64.powf(1.2)).log10() - 0.1;
    assert!((own[0].prominence - known).abs() < 1.0, "{:?}", own[0]);
}

#[test]
fn a_file_holds_its_sound() {
    let own = tone(440.0, 80.0, 0.5);
    let (bytes, full) = write_wave(&own).unwrap();
    assert_eq!(bytes.len(), 44 + 2 * own.values.len());
    assert_eq!((&bytes[..4], &bytes[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
    let read = |i: usize| f64::from(i16::from_le_bytes([bytes[i], bytes[i + 1]])) / 32_767.0;
    for (i, v) in own.values.iter().enumerate() {
        assert!((full * read(44 + 2 * i) - v).abs() <= full / 32_767.0);
    }
    let empty = Signal {
        rate: 48_000.0,
        values: Vec::new(),
    };
    assert!(write_wave(&empty).is_err());
}

#[test]
fn a_table_over_time_becomes_a_sound() {
    // 200 Hz at uneven steps.
    let at = |i: usize| (i + i % 3) as f64 * 1e-4;
    let mut points: Vec<[f64; 2]> = (0..5000)
        .map(|i| [at(i), 0.1 * (std::f64::consts::TAU * 200.0 * at(i)).sin()])
        .collect();
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let s = Signal::of_table(&points).unwrap();
    assert!((s.rate - 10_000.0).abs() < 1.0);
    let known = 20.0 * (0.1f64 / 2f64.sqrt() / IN_AIR).log10();
    assert!((s.level() - known).abs() < 0.1, "{} {known}", s.level());
    assert!(Signal::of_table(&[[0.0, 1.0]]).is_err());
    assert!(Signal::of_table(&[[1.0, 1.0], [0.0, 1.0]]).is_err());
}

#[test]
fn a_run_goes_through_its_frequencies() {
    let course = [(100.0, 0.1), (1600.0, 0.1)].map(|(frequency, peak)| Tone { frequency, peak });
    let run = run_up(&course, 4.0).unwrap();
    let levels = levels_of_bands(&run, &|| false).unwrap();
    let loudest = |part: f64| {
        let own = &levels[(part * levels.len() as f64) as usize];
        let most = own.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1));
        MIDDLES[most.unwrap().0]
    };
    // In the middle two of its four octaves are done.
    assert_eq!(
        [loudest(0.04), loudest(0.51), loudest(0.92)],
        [100.0, 400.0, 1250.0]
    );
    let steady = steady(&course[..1], 1.0).unwrap();
    let known = 20.0 * (0.1f64 / 2f64.sqrt() / IN_AIR).log10();
    assert!((steady.level() - known).abs() < 0.2);
}

#[test]
fn what_cannot_be_judged_is_refused() {
    let short = tone(1000.0, 60.0, 0.05);
    assert!(judge(&short, Field::Free, &|| false).is_err());
    let own = tone(1000.0, 60.0, 0.5);
    let got = judge(&own, Field::Free, &|| true);
    assert_eq!(got.err(), Some(SoundError::Stopped));
}
