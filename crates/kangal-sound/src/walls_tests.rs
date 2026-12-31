// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

fn air() -> Medium {
    Medium::new(1.2, 343.0)
}

#[test]
fn a_wall_swallows_the_share_it_is_given() {
    for share in [0.0, 0.1, 0.5, 0.99, 1.0] {
        let got = Wall::Share(share).swallowed(500.0, 1.0, &air());
        assert!((got - share).abs() < 1e-12, "{got} for {share}");
    }
    let table = Wall::Shares(vec![(100.0, 0.1), (200.0, 0.3)]);
    let at = |f: f64| table.swallowed(f, 1.0, &air());
    assert!((at(150.0) - 0.2).abs() < 1e-12);
    assert!((at(50.0) - 0.1).abs() < 1e-12 && (at(900.0) - 0.3).abs() < 1e-12);
    assert!(table.is_known(150.0) && !table.is_known(900.0));
}

/// Fibres swallow little of long waves, much of those four times as long as
/// the layer is thick and of shorter ones.
#[test]
fn a_layer_of_fibres_swallows_high_tones() {
    let wool = Wall::Porous {
        resistivity: 10_000.0,
        thickness: 0.05,
    };
    let at = |f: f64| wool.swallowed(f, 1.0, &air());
    // By hand from the law of Miki; at 500 Hz the impedance is 0.596258 - 1.537910 i.
    for (f, share) in [
        (100.0, 0.045_652),
        (250.0, 0.192_147),
        (500.0, 0.485_433),
        (1000.0, 0.882_978),
        (2000.0, 0.981_589),
    ] {
        assert!((at(f) - share).abs() < 2e-6, "{f} Hz: {}", at(f));
    }
    assert!((0..60).all(|i| (0.0..=1.0).contains(&at(100.0 * 1.08f64.powi(i)))));
    assert!(wool.is_known(1000.0) && !wool.is_known(50.0));
}

#[test]
fn an_endless_pipe_gives_no_echo_and_a_mouth_gives_most_of_a_long_wave_back() {
    assert_eq!(Wall::Endless.swallowed(100.0, 1.0, &air()), 1.0);
    let mouth = Wall::Mouth { flanged: true };
    let area = PI * 0.01 * 0.01;
    assert!(mouth.swallowed(100.0, area, &air()) < 0.01);
}

#[test]
fn walls_that_cannot_be_are_refused() {
    let bad = [
        Wall::Share(1.2),
        Wall::Shares(Vec::new()),
        Wall::Shares(vec![(200.0, 0.1), (100.0, 0.1)]),
        Wall::Impedance { re: -1.0, im: 0.0 },
        Wall::Impedance { re: 0.0, im: 0.0 },
        Wall::Porous {
            resistivity: 0.0,
            thickness: 1.0,
        },
    ];
    assert!(bad.iter().all(|w| w.check().is_err()));
    assert!(Wall::Impedance { re: 0.0, im: 1.0 }.check().is_ok());
}
