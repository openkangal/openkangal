// SPDX-License-Identifier: AGPL-3.0-or-later
//! Elements that break, bodies that stay together.

use crate::parts::{balanced, bar, elastic, faces, flowing, follow, near, DENSITY};
use kangal_fe::nonlinear::{Beyond, Hardening, Law};
use kangal_impact::{Body, Bond, Doubt, Ending, Settings, Study, Trust};
use kangal_response::Curve;

/// A soft bar is torn: both ends run apart, the middle breaks. The energy must
/// still add up when elements that share their change of volume are gone.
#[test]
fn a_bar_is_torn() {
    let mut mesh = bar(0.0, 20.0, 4.0, 14, 3);
    // A waist in the middle.
    mesh.map_nodes(|[x, y, z]| {
        let thin = 1.0 - 0.3 * (-((x - 10.0) / 3.0).powi(2)).exp();
        [x, 2.0 + (y - 2.0) * thin, 2.0 + (z - 2.0) * thin]
    });
    let mut body = Body::new("bar", mesh, flowing(300.0), DENSITY);
    body.failure.plastic_strain = Some(0.3);
    let mut study = Study::new(vec![body], Settings::until(1.5e-4));
    assert!(study.hold_set(0, "x0", [true; 3]));
    assert!(study.hold_set(0, "x1", [true; 3]));
    study.curves.push(Curve::constant(20_000.0));
    let far = study.bodies[0].mesh.node_sets["x1"].clone();
    for hold in &mut study.holds {
        if far.contains(&hold.node) && hold.direction[0] > 0.0 {
            hold.speed = Some(0);
        }
    }
    let out = follow(&study);
    assert_eq!(out.ending, Ending::Complete);
    let last = &out.history[out.history.len() - 1];
    assert!(last.broken > 0.0 && last.broken < 0.4, "{}", last.broken);
    let most = out
        .history
        .iter()
        .map(|h| h.stress.value)
        .fold(0.0, f64::max);
    assert!((300.0..=430.0).contains(&most), "{most}");
    // The halves go on ringing with nearly the stress that flowed, as nothing
    // damps them, but the supports do no more work: it only goes to and fro.
    let half = &out.history[2 * out.history.len() / 3..];
    let work = |h: &kangal_impact::HistoryPoint| h.energies.loads;
    let least = half.iter().map(work).fold(f64::INFINITY, f64::min);
    let largest = half.iter().map(work).fold(0.0, f64::max);
    println!(
        "work {least} to {largest}, stress {most}, at last {:?}",
        last
    );
    assert!(largest - least < 0.05 * largest, "{least} to {largest}");
    // Where it broke: in the waist.
    let whole = &out.frames[out.frames.len() - 1].bodies[0].whole;
    let mesh = &study.bodies[0].mesh;
    for e in (0..whole.len()).filter(|&e| !whole[e]) {
        let own = mesh.blocks[0].element(e);
        let x = own.iter().map(|&n| mesh.nodes[n as usize][0]).sum::<f64>() / 4.0;
        assert!((4.0..=16.0).contains(&x), "{x}");
    }
    balanced(&out, 0.03);
}

/// The end of a bar is driven through the end that is held: nothing can follow
/// that, and the run says that it is not to be used.
#[test]
fn a_bar_pressed_to_nothing_breaks_the_run_down() {
    let body = Body::new("bar", bar(0.0, 20.0, 4.0, 10, 2), flowing(300.0), DENSITY);
    // 30 mm on 20.
    let mut study = Study::new(vec![body], Settings::until(3e-4));
    assert!(study.hold_set(0, "x0", [true; 3]));
    let first = study.holds.len();
    assert!(study.hold_set(0, "x1", [true, false, false]));
    study.curves.push(Curve::constant(-100_000.0));
    study.holds[first..]
        .iter_mut()
        .for_each(|h| h.speed = Some(0));
    let out = follow(&study);
    assert!(out.ending.broke_down(), "{:?}", out.ending);
    let verdict = out.verdict();
    assert!(verdict.doubts.contains(&Doubt::Ending));
    assert_eq!(verdict.trust, Trust::Poor);
}

/// A curve that says nothing beyond its end ends the run there; a body that breaks
/// later keeps the last stress until then.
#[test]
fn a_run_ends_with_the_curve() {
    const LAST: f64 = 0.05;
    let mesh = bar(0.0, 20.0, 4.0, 10, 2);
    let law = Law::Plastic {
        young: crate::parts::YOUNG,
        poisson: 0.3,
        hardening: Hardening::table(vec![[0.0, 300.0], [LAST, 350.0]], Beyond::Refuse),
    };
    let body = Body::new("bar", mesh, law, DENSITY);
    // 4 mm on 20.
    let mut study = Study::new(vec![body], Settings::until(2e-4));
    assert!(study.hold_set(0, "x0", [true; 3]));
    let first = study.holds.len();
    assert!(study.hold_set(0, "x1", [true, false, false]));
    study.curves.push(Curve::constant(20_000.0));
    study.holds[first..]
        .iter_mut()
        .for_each(|h| h.speed = Some(0));
    let out = follow(&study);
    let Ending::BeyondCurve { at, last } = out.ending else {
        panic!("{:?}", out.ending);
    };
    assert_eq!(last, LAST);
    // It is seen in the step in which it happens.
    assert!(at.value > LAST && at.value < 1.1 * LAST, "{at:?}");
    let verdict = out.verdict();
    assert!(verdict.doubts.contains(&Doubt::Curve) && verdict.trust >= Trust::Fair);
    study.bodies[0].failure.plastic_strain = Some(2.0);
    assert_eq!(follow(&study).ending, Ending::Complete);
}

/// A wave goes through a bond between bars with other meshes as through one
/// bar: a bar of two halves comes back from the free end like a whole.
#[test]
fn a_bond_lets_a_wave_through() {
    let one = Body::new("one", bar(0.0, 30.0, 5.0, 18, 2), elastic(0.0), DENSITY);
    let two = Body::new("two", bar(30.0, 30.0, 5.0, 18, 3), elastic(0.0), DENSITY);
    let bond = Bond {
        first: (1, faces(&two.mesh, "x0")),
        second: (0, faces(&one.mesh, "x1")),
        reach: 0.1,
    };
    // Both move and are stopped at the left end: the wave needs 60 mm / c to
    // the free end, then everything goes back.
    let speed = [-1000.0, 0.0, 0.0];
    let time = 2.0 * 60.0 / crate::parts::SOUND;
    let mut study = Study::new(
        vec![one.moving(speed), two.moving(speed)],
        Settings::until(time),
    );
    study.bonds.push(bond);
    study.apart.push([0, 1]);
    assert!(study.hold_set(0, "x0", [true, false, false]));
    let out = follow(&study);
    assert_eq!(out.bonded, [16]);
    let last = &out.history[out.history.len() - 1];
    // The part of the energy that the viscosity took is missing.
    near(last.speed[1][0], 1000.0, 0.06);
    balanced(&out, 0.02);
}
