// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several presses, the weight of the sheet and beads, against each other and by
//! hand.

use crate::shapes::{aluminium, cup_tools, drawn_out, near, plain, quarter, strip};
use crate::sheet::Sheet;
use crate::{bead_hold, follow, Bead, Course, Mirror, Plan, Role, Stage, YieldLaw};
use glam::DVec3;

fn plan() -> Plan {
    Plan {
        friction: 0.06,
        speed: 20_000.0,
        shapes: 2,
        release: false,
        ..Plan::default()
    }
}

/// One stroke of 8 mm, or two of 4 with the same tools and nothing let go between.
/// Slow enough that what moves counts for little: at 20 m/s it held up to half of
/// the work, and starting again within 0.4 mm pushes the bottom, 0.58 g, with 577 N.
#[test]
fn two_short_strokes_are_one_long_one() {
    let blank = quarter(30.0, 8, 1.0);
    let metal = aluminium(YieldLaw::even());
    let tools = cup_tools([16.5, 5.0], [17.65, 5.0], [16.8, 40.0]);
    let run = |strokes: &[f64]| {
        let stage = |s: &f64| Stage {
            let_go: false,
            ..Stage::new(tools.clone(), *s, 1500.0)
        };
        let course = Course {
            stages: strokes.iter().map(stage).collect(),
            sinks: None,
        };
        let slow = Plan {
            speed: 5000.0,
            ..plan()
        };
        follow(&blank, &metal, &course, &slow, &mut |_| true).unwrap()
    };
    let (one, two) = (run(&[8.0]), run(&[4.0, 4.0]));
    println!("{:?} {:?}", one.stages, two.stages);
    assert_eq!((one.stages.len(), two.stages.len()), (1, 2));
    assert!(one.kinetic < 0.1 && two.kinetic < 0.1);
    near(two.last().depth, one.last().depth, 1e-3);
    near(two.hardest()[1], one.hardest()[1], 0.04);
    for (a, b) in one.last().thickness.iter().zip(&two.last().thickness) {
        assert!((a - b).abs() < 0.01, "{a} {b}");
    }
    assert!(two.triangles.len() == blank.triangles.len());
}

/// A strip of 1 mm over two edges 600 mm apart: `5 q l⁴ / (384 D)` = 6.755 mm.
#[test]
fn a_strip_sinks_under_its_weight() {
    let mut blank = strip([310.0, 20.0], [31, 2], 1.0);
    let mirror = |point, normal| Mirror { point, normal };
    blank.mirrors = vec![
        mirror([0.0, 0.0], [1.0, 0.0]),
        mirror([0.0, 0.0], [0.0, 1.0]),
        mirror([0.0, 20.0], [0.0, 1.0]),
    ];
    let metal = crate::Metal {
        young: 210_000.0,
        ..plain(1000.0)
    };
    // The die stands beyond the strip, which sinks towards it.
    let tools = vec![
        drawn_out(Role::Die, &[[340.0, 0.0], [299.5, 0.0]], 20.0),
        drawn_out(Role::Punch, &[[-5.0, 0.0], [5.0, 0.0]], 20.0),
    ];
    let course = Course {
        stages: vec![Stage::new(tools, 0.01, 0.0)],
        sinks: Some(true),
    };
    let done = follow(&blank, &metal, &course, &plan(), &mut |_| true).unwrap();
    let sunk = done.sunk.unwrap();
    assert!(!sunk.yields);
    let lay = &done.shapes[1].points;
    near(lay[0][2] - lay[30 * 3][2], 6.755, 0.03);
}

/// By hand: `6 (2/sqrt 3) 300 / (4 · 5.5)` without friction.
#[test]
fn a_round_bead_holds_by_bending_and_rubbing() {
    near(bead_hold(&plain(300.0), 1.0, 5.0, 0.0), 94.475499, 1e-3);
    near(bead_hold(&plain(300.0), 1.0, 5.0, 0.1), 132.558398, 1e-3);
    let steel = crate::Metal {
        curve: (0..=400)
            .map(|k| f64::from(k) / 400.0)
            .map(|p| [p * p, 516.0 * (p * p).max(1e-6).powf(0.23)])
            .collect(),
        ..plain(1.0)
    };
    near(bead_hold(&steel, 0.86, 5.5, 0.1), 93.67, 0.01);
}

/// A strip 50 wide drawn through a line of 80 N/mm is held with 4000 N, one that
/// stands still with nothing.
#[test]
fn a_line_holds_what_slides_through_it() {
    let metal = plain(300.0);
    let blank = strip([40.0, 50.0], [8, 10], 1.0);
    let mut sheet = Sheet::new(&blank, &metal, 5, Some(1)).unwrap();
    let bead = Bead {
        line: vec![[21.0, 0.0], [21.0, 50.0]],
        hold: 80.0,
        radius: Some(5.0),
        ..Bead::default()
    };
    let mut laid = bead.laid(&sheet);
    laid.look(&mut sheet);
    let masses = sheet.masses(|_| metal.density);
    let pull = |laid: &mut crate::bead::Laid, sheet: &Sheet, speed: f64| -> DVec3 {
        let speeds = vec![DVec3::X * speed; sheet.at.len()];
        let mut out = vec![DVec3::ZERO; sheet.at.len()];
        for _ in 0..200 {
            out.fill(DVec3::ZERO);
            laid.drag(sheet, &speeds, &masses, 1e-7, &mut out);
        }
        out.into_iter().sum()
    };
    assert_eq!(pull(&mut laid, &sheet, 0.0), DVec3::ZERO);
    let held = pull(&mut laid, &sheet, 5000.0);
    near(held.x, -4000.0, 1e-6);
    // What came through it has yielded six times.
    sheet.at.iter_mut().for_each(|p| p.x += 10.0);
    laid.look(&mut sheet);
    let own = sheet.points[0][0].abs();
    let want = 6.0 * 2.0 / 3f64.sqrt() * own / 5.5;
    let most = (sheet.cells.iter())
        .map(|c| c.memory[0].plastic)
        .fold(0.0, f64::max);
    near(most, want, 1e-9);
}

#[test]
fn the_holder_follows_its_table() {
    let stage = Stage {
        holder: vec![[0.0, 100.0], [10.0, 300.0]],
        ..Stage::new(Vec::new(), 1.0, 0.0)
    };
    for (depth, want) in [(0.0, 100.0), (5.0, 200.0), (20.0, 300.0)] {
        near(stage.holds(depth), want, 1e-12);
    }
}
