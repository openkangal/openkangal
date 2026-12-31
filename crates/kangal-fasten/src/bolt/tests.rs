// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::worst;

fn m10() -> BoltCase {
    BoltCase {
        thread: Thread::coarse(10.0).unwrap(),
        strengths: Strengths::of_class(8.8),
        preload: Preload {
            middle: 25_000.0,
            tightening: Tightening::Factor(1.5),
            settled: 1_000.0,
        },
        friction: 0.12,
        clamped: Clamped {
            head: 14.6,
            hole: 11.0,
            bearing: 700.0,
            friction: 0.15,
            faces: 1,
        },
        engaged: None,
        plates: [None; 2],
        row: Row::Several,
        loads: Loads::by_factor(8_000.0, 0.2, 1_000.0),
    }
}

/// The sections every table of metric threads has.
#[test]
fn sections_of_the_usual_threads() {
    for (d, area) in [(6.0, 20.1), (10.0, 58.0), (16.0, 157.0), (24.0, 353.0)] {
        let got = Thread::coarse(d).unwrap().area();
        assert!((got - area).abs() < 0.005 * area, "M{d}: {got}");
    }
    assert_eq!(Thread::coarse(9.3), None);
    let s = Strengths::of_class(10.9);
    assert!((s.tensile - 1000.0).abs() < 1e-9 && (s.yielding - 900.0).abs() < 1e-6);
}

#[test]
fn the_scatter_keeps_the_middle() {
    let p = m10().preload;
    assert!((0.5 * (p.largest() + p.least() + p.settled) - p.middle).abs() < 1e-9);
    assert!((p.largest() / (p.least() + p.settled) - 1.5).abs() < 1e-12);
}

/// The ranges of VDI 2230 part 1 (2015), table A8.
#[test]
fn every_way_of_tightening_scatters_as_the_guideline_says() {
    for (way, [least, most]) in [
        (Tightening::Yield, [1.2, 1.4]),
        (Tightening::Length, [1.1, 1.5]),
        (Tightening::Torque, [1.4, 1.6]),
        (Tightening::TorqueEstimated, [1.6, 2.0]),
        (Tightening::Impact, [2.5, 4.0]),
    ] {
        assert!((least..=most).contains(&way.scatter()), "{way:?}");
    }
}

/// 0.85 (150 / d + 45) is 51 MPa for M10; a soft bolt says that it is not
/// one of those.
#[test]
fn the_swing_a_thread_stands() {
    let mut case = m10();
    let got = judge_bolt(&case).unwrap();
    assert!((got.demands[4].allowed - 51.0).abs() < 1e-9 && got.notes.len() == 1);
    case.strengths = Strengths::of_class(4.6);
    assert!(judge_bolt(&case).unwrap().notes[1].contains("softer"));
}

#[test]
fn a_usual_joint_holds_and_its_numbers_add_up() {
    let got = judge_bolt(&m10()).unwrap();
    // 25 000 · 2 / 2.5 - 1 000 - 6 400
    assert!((got.left - 12_600.0).abs() < 1e-9);
    assert!((got.largest - (30_000.0 + 1_600.0)).abs() < 1e-9);
    assert!(got.demands.iter().all(|d| d.utilisation() < 1.4), "{got:?}");
    let slip = &got.demands[1];
    assert!((slip.allowed - 0.15 * 12_600.0).abs() < 1e-9 && slip.holds());
}

#[test]
fn too_little_preload_parts_and_slips() {
    let mut case = m10();
    case.preload.middle = 8_000.0;
    let got = judge_bolt(&case).unwrap();
    assert!(got.left < 0.0 && got.notes.len() == 2);
    assert!(got.notes[0].contains("the shank carries it"));
    assert_eq!(worst(&got.demands).unwrap().what, "The parts do not slip");
    assert_eq!(got.demands[1].utilisation(), f64::INFINITY);
    assert!(!got.demands[0].holds());
}

/// M10 by hand: a section of 57.990 mm², of the turns of the bolt 19.736 mm²
/// shear for each mm, of those of the part 27.489 mm². In steel of like
/// strength 0.59 of the diameter is enough; a soft part takes more.
#[test]
fn soft_parts_need_more_thread() {
    let thread = Thread::coarse(10.0).unwrap();
    let force = 800.0 * thread.area();
    let steel = thread.length_for(force, 800.0, 800.0).unwrap();
    let aluminium = thread.length_for(force, 800.0, 250.0).unwrap();
    assert!((steel - 5.876_540).abs() < 1e-5, "{steel}");
    assert!((aluminium - 13.501_193).abs() < 1e-5, "{aluminium}");
    let mut case = m10();
    case.engaged = Some(Engagement {
        length: 0.8 * aluminium,
        tensile: 250.0,
    });
    let got = judge_bolt(&case).unwrap();
    assert!((got.length.unwrap() - aluminium).abs() < 1e-9);
    // The share at which threads shear, and that this one strips first.
    assert_eq!(got.notes.len(), 3, "{:?}", got.notes);
    assert!(got.notes[1].contains("0.5 of the tensile strength"));
}
