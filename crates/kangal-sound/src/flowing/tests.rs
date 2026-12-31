// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

fn fan() -> Fan {
    Fan {
        kind: FanKind::Forward,
        // 10 000 cubic feet a minute against 1 inch of water.
        flow: 4.719_47,
        pressure: 249.089,
        diameter: 0.6,
        hub: 0.5,
        blades: 24,
        speed: 1170.0 / 60.0,
        efficiency: 0.95,
        both_ends: false,
    }
}

/// `Lw = Kw + 10 lg Q + 20 lg P`, and 2 dB more in the octave of the blades.
#[test]
fn a_fan_by_hand() {
    let own = fan();
    let n = own.noise().unwrap();
    for (found, known) in n
        .bands
        .iter()
        .zip([90.0, 90.0, 80.0, 73.0, 73.0, 68.0, 63.0, 58.0])
    {
        assert!((found - known).abs() < 0.01, "{found} {known}");
    }
    // 468 Hz is in the octave of 500 Hz.
    let [(at, tone)] = n.tones[..] else {
        panic!("{:?}", n.tones)
    };
    assert!((at - 468.0).abs() < 1e-9);
    assert!((together([tone, 73.0]) - 75.0).abs() < 0.01);
    assert!(n.doubts.is_empty(), "{:?}", n.doubts);

    let worse = Fan {
        efficiency: 0.8,
        both_ends: true,
        pressure: 2.0 * own.pressure,
        ..own
    };
    let more = worse.noise().unwrap().bands[0] - n.bands[0];
    assert!((more - (6.0 + 3.0 + 6.0206)).abs() < 0.01, "{more}");
    assert!(Fan { flow: 0.0, ..own }.noise().is_err());
    let fast = Fan {
        speed: 200.0,
        ..own
    };
    assert!(!fast.noise().unwrap().doubts.is_empty());
}

fn jet() -> Jet {
    Jet {
        diameter: 0.05,
        velocity: 200.0,
        temperature: 293.15,
        around: 293.15,
    }
}

#[test]
fn a_jet_twice_as_fast_is_24_db_louder() {
    let own = jet();
    let slow = Jet {
        velocity: 100.0,
        ..own
    };
    let db = 10.0 * (own.sound_power() / slow.sound_power()).log10();
    assert!((db - 80.0 * 2f64.log10()).abs() < 1e-9);
    // 1e-4 M⁵ of the 9.5 kW in it.
    let known = 0.5 * 1.2041 * 0.001_963_495 * 200f64.powi(3) * 1e-4 * (200.0f64 / 343.2).powi(5);
    assert!((own.sound_power() / known - 1.0).abs() < 0.001);

    let n = own.noise().unwrap();
    // The octaves up to 11 kHz hold most of it, but not all.
    let part = 10f64.powf(0.1 * (n.level() - power_level(own.sound_power())));
    assert!((0.9..1.0).contains(&part), "{part}");
    // f D / U = 0.2 at 800 Hz.
    let most = (0..8).max_by(|a, b| n.bands[*a].total_cmp(&n.bands[*b]));
    assert_eq!(most.map(|i| OCTAVES[i]), Some(1000.0));
    let fast = Jet {
        velocity: 400.0,
        ..own
    };
    assert!(fast.noise().is_err());
}

/// The rule also has a level as the ear hears it, `-25 + 70 lg v + 10 lg S`,
/// which the bands must meet.
#[test]
fn a_pipe_meets_its_own_weighted_level() {
    for velocity in [8.0, 12.0, 20.0, 30.0] {
        let section = 0.1;
        let n = Pipe { section, velocity }.noise().unwrap();
        let known = -25.0 + 70.0 * f64::log10(velocity) + 10.0 * section.log10();
        assert!(
            (n.level_a() - known).abs() < 4.0,
            "{velocity}: {}",
            n.level_a()
        );
        let whole = 7.0 + 50.0 * f64::log10(velocity) + 10.0 * section.log10();
        assert!((n.level() - whole).abs() < 2.0, "{velocity}: {}", n.level());
        assert!(n.uncertainty >= 5.0);
    }
}

/// 1 W in a ball around it: 109 dB at 1 m, 11 less than its power.
#[test]
fn a_level_falls_with_the_distance() {
    let of = |distance, half| Heard::Outside { distance, half }.less();
    assert!((of(1.0, false) + 10.85).abs() < 0.02, "{}", of(1.0, false));
    assert!((of(1.0, true) - of(1.0, false) - 3.0103).abs() < 1e-3);
    assert!((of(2.0, false) - of(1.0, false) + 6.0206).abs() < 1e-3);
    let n = jet().noise().unwrap();
    let place = Heard::Outside {
        distance: 3.0,
        half: true,
    };
    let (bands, tones) = n.at(place);
    let square: f64 = bands.iter().map(|b| b.1).sum();
    let level = 10.0 * (square / (IN_AIR * IN_AIR)).log10();
    assert!((level - n.level() - place.less()).abs() < 1e-9 && tones.is_empty());
}
