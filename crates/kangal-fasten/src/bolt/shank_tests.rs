// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::{worst, Verdict};

fn thread(d: f64) -> Thread {
    Thread::coarse(d).unwrap()
}

fn near(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got} for {want}");
}

fn of<'a>(got: &'a BoltVerdict, what: &str) -> &'a Verdict {
    let found = got.demands.iter().find(|d| d.what == what);
    found.unwrap_or_else(|| panic!("no {what}: {got:?}"))
}

/// An open table of the resistances of bolts after EN 1993-1-8
/// (eurocodeapplied.com, "bolt design properties"), kN: the cut through the
/// thread and the pull. It rounds the areas to whole mm².
#[test]
fn the_table_of_bolts() {
    for (d, class, cut, pull) in [
        (16.0, 8.8, 60.3, 90.4),
        (20.0, 8.8, 94.1, 141.1),
        (16.0, 10.9, 62.8, 113.0),
        (20.0, 10.9, 98.0, 176.4),
    ] {
        let [v, n] = thread_holds(&thread(d), &Strengths::of_class(class)).unwrap();
        near(v, 1e3 * cut, 4e-3);
        near(n, 1e3 * pull, 4e-3);
    }
    for (class, part) in [("5.6", 0.6), ("4.8", 0.5), ("12.9", 0.5), ("A2-70", 0.5)] {
        assert_eq!(Strengths::sheared_of(class), part, "{class}");
    }
}

/// M10 of class 8.8 tightened to 26 kN, its parts joined by no faces.
fn alone(shear: f64) -> BoltCase {
    BoltCase {
        thread: thread(10.0),
        strengths: Strengths::of_class(8.8),
        preload: Preload {
            middle: 26_000.0,
            tightening: Tightening::TorqueEstimated,
            settled: 0.0,
        },
        friction: 0.12,
        clamped: Clamped {
            head: 16.0,
            hole: 11.0,
            bearing: 700.0,
            friction: 0.12,
            faces: 0,
        },
        engaged: None,
        plates: [None; 2],
        row: Row::Several,
        loads: Loads {
            shear,
            ..Loads::default()
        },
    }
}

/// By hand, with a stress area of 57.99 mm²: pulled by 33.4 kN, twisted by half
/// of the tightening and cut by 20 kN it stands under 984 MPa, 1.54 of its
/// yield strength; without the shear 610 MPa, 0.95. By the table it uses 20 of
/// 22.3 kN.
#[test]
fn shear_that_no_friction_holds_goes_through_the_shank() {
    let quiet = judge_bolt(&alone(0.0)).unwrap();
    near(
        of(&quiet, "Stress under the loads").utilisation(),
        0.954,
        0.005,
    );
    let got = judge_bolt(&alone(20_000.0)).unwrap();
    near(
        of(&got, "Stress under the loads").utilisation(),
        1.54,
        0.005,
    );
    near(
        of(&got, "Shear and pull of the shank").acting,
        20.0 / 22.27,
        1e-3,
    );
    assert!(worst(&got.demands).unwrap().utilisation() > 1.5);
    assert!(!got.demands.iter().any(|d| d.what.starts_with("The parts")));
    assert!(got.notes[0].starts_with("No friction is counted"));
}

/// Pull of the loads counts beside the shear by 1 / 1.4, and alone.
#[test]
fn shear_and_pull_count_together() {
    let mut case = alone(10_000.0);
    case.loads.tension[0] = 10_000.0;
    let got = judge_bolt(&case).unwrap();
    let [cut, pull] = thread_holds(&case.thread, &case.strengths).unwrap();
    let both = of(&got, "Shear and pull of the shank").acting;
    near(both, 1e4 / cut + 1e4 / (1.4 * pull), 1e-12);
    case.loads.shear = 0.0;
    case.loads.tension[0] = 1.2 * pull;
    let got = judge_bolt(&case).unwrap();
    near(of(&got, "Shear and pull of the shank").acting, 1.2, 1e-12);
}

/// The same shear in a joint that friction holds with a reserve does not
/// reach the shank; just before the parts slip it does.
#[test]
fn friction_keeps_the_shear_from_the_shank() {
    let mut case = alone(0.0);
    case.clamped.faces = 1;
    let grip = 0.12 * case.preload.least();
    let quiet = judge_bolt(&case).unwrap();
    case.loads.shear = 0.79 * grip;
    let held = judge_bolt(&case).unwrap();
    let stress = "Stress under the loads";
    assert_eq!(of(&held, stress), of(&quiet, stress));
    assert!(held.demands.iter().all(|d| !d.what.contains("shank")));
    assert!(held.notes[0].contains("does not reach the shank"));
    case.loads.shear = 0.81 * grip;
    let slips = judge_bolt(&case).unwrap();
    assert!(of(&slips, stress).acting > of(&quiet, stress).acting);
    assert!(of(&slips, "The parts do not slip").holds());
    of(&slips, "Shear and pull of the shank");
    assert!(slips.notes[0].contains("the shank carries it"));
}

/// 10 N m on the section of M10 that carries: 160.5 MPa at its edge.
#[test]
fn a_bent_shank_is_told_and_counted() {
    let mut case = alone(0.0);
    let quiet = judge_bolt(&case).unwrap();
    case.loads.bending = 10_000.0;
    let got = judge_bolt(&case).unwrap();
    let area = case.thread.area();
    let d = (4.0 * area / std::f64::consts::PI).sqrt();
    let bent = 8.0 * 10_000.0 / (d * area);
    near(bent, 160.5, 1e-3);
    near(of(&got, "Swing of the stress").acting, 0.5 * bent, 1e-9);
    let stress = "Stress under the loads";
    assert!(of(&got, stress).acting > of(&quiet, stress).acting + 0.7 * bent);
    assert!(got.notes.iter().any(|n| n.contains("10.00 N m, 161 MPa")));
    // Between parts that friction holds it is in the swing alone.
    case.clamped.faces = 1;
    let got = judge_bolt(&case).unwrap();
    assert_eq!(of(&got, stress), of(&quiet, stress));
    near(of(&got, "Swing of the stress").acting, 0.5 * bent, 1e-9);
}

/// M20 in a plate of S275 (410 MPa), 10 mm thick with a hole of 22: at least 66
/// mm from every edge it holds 2.5 x 410 x 20 x 10 / 1.25 = 164 kN, 40 mm
/// from its end 40 / 66 of that.
#[test]
fn a_hole_near_an_edge_holds_less() {
    let plate = |edge: f64, next: Option<f64>| Plate {
        thickness: 10.0,
        hole: 22.0,
        edge,
        next,
        tensile: 410.0,
    };
    let holds = |p: Plate| p.holds(20.0, 800.0, Row::Several).unwrap();
    near(holds(plate(66.0, None)), 164_000.0, 1e-9);
    near(holds(plate(40.0, None)), 164_000.0 * 40.0 / 66.0, 1e-9);
    // Holes 60 mm apart: 60 / 66 - 1 / 4 along, 1.4 x 60 / 22 - 1.7 across.
    let part = (60.0 / 66.0 - 0.25) * (84.0 / 22.0 - 1.7) / 2.5;
    near(holds(plate(90.0, Some(60.0))), 164_000.0 * part, 1e-9);
    let wide = Plate {
        hole: 24.0,
        ..plate(80.0, None)
    };
    near(holds(wide), 0.8 * 164_000.0, 1e-9);
    // 304: 0.5 x 210 + 0.6 x 520.
    near(Plate::reduced(210.0, 520.0), 417.0, 1e-9);
    let mut case = alone(20_000.0);
    case.plates[1] = Some(Plate {
        thickness: 2.0,
        hole: 11.0,
        edge: 16.5,
        next: None,
        tensile: 360.0,
    });
    let got = judge_bolt(&case).unwrap();
    // 0.5 x 2.5 x 360 x 10 x 2 / 1.25
    let hole = of(&got, "The shank against its hole");
    near(hole.allowed, 7_200.0, 1e-9);
    assert!(!hole.holds());
}

/// M20 in 10 mm of S275, far from every edge: 164 kN, and as the only row of a
/// lap 1.5 x 410 x 20 x 10 / 1.25 = 98.4 kN.
#[test]
fn the_only_row_of_a_lap_holds_less() {
    let plate = Plate {
        thickness: 10.0,
        hole: 22.0,
        edge: 66.0,
        next: None,
        tensile: 410.0,
    };
    let holds = |p: &Plate, row| p.holds(20.0, 800.0, row).unwrap();
    near(holds(&plate, Row::Several), 164_000.0, 1e-9);
    near(holds(&plate, Row::Unknown), 164_000.0, 1e-9);
    near(holds(&plate, Row::Only), 98_400.0, 1e-9);
    // Near its edge it holds less than that anyway.
    let part = (84.0 / 22.0 - 1.7) * 30.0 / 66.0;
    assert!(part < 1.5);
    let close = Plate {
        edge: 30.0,
        ..plate
    };
    assert_eq!(holds(&close, Row::Only), holds(&close, Row::Several));

    let mut case = alone(20_000.0);
    case.thread = thread(20.0);
    case.preload.middle = 100_000.0;
    (case.clamped.head, case.clamped.hole) = (30.0, 22.0);
    let said = |case: &BoltCase| {
        let got = judge_bolt(case).unwrap();
        let allowed = of(&got, "The shank against its hole").allowed;
        let word = got.notes.into_iter().find(|n| n.contains("3.6.1"));
        (allowed, word)
    };
    for (near_edge, row, holds, word) in [
        (false, Row::Several, 164_000.0, None),
        (false, Row::Only, 98_400.0, Some("which bends")),
        (false, Row::Unknown, 164_000.0, Some("is not known")),
        (true, Row::Unknown, part * 65_600.0, None),
    ] {
        case.plates[0] = Some(if near_edge { close } else { plate });
        case.row = row;
        let (allowed, told) = said(&case);
        near(allowed, holds, 1e-9);
        assert_eq!(told.is_some(), word.is_some(), "{told:?}");
        assert!(told.unwrap_or_default().contains(word.unwrap_or_default()));
    }
}
