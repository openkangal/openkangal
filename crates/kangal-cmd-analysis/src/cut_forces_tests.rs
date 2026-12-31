// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cuts of a beam with a stress that is known everywhere.

use super::*;
use crate::analysis::{Course, Shown};
use crate::reading::tests::beam;

fn path(points: Vec<[f64; 3]>, count: u32, cuts: Cuts) -> PathValues {
    PathValues {
        shown: Shown::VonMises,
        step: 0,
        course: Course::Points(points),
        count,
        split: false,
        system: None,
        cuts: Some(cuts),
    }
}

/// The beam is 60 x 10 x 20 with 30 MPa in its middle and 5 MPa more for each
/// mm of height: 6000 N and 5 I = 5 · 10 · 20³ / 12 N·mm in every section.
#[test]
fn a_known_stress_gives_its_pull_and_its_bending() {
    let solved = beam();
    let on = vec![[5.0, 0.0, 0.0], [55.0, 0.0, 0.0]];
    let found = along(&solved, &path(on, 6, Cuts::default()), None).unwrap();
    assert_eq!(found.cuts.len(), 6);
    let bending = 5.0 * 10.0 * 8000.0 / 12.0 / MM;
    for c in &found.cuts {
        let t = c.through.unwrap();
        assert!((t.area - 200.0).abs() < 1e-6);
        assert!(t.middle.distance(DVec3::new(c.at.x, 5.0, 10.0)) < 1e-6);
        assert!(t.force.distance(DVec3::X * 6000.0) < 1e-5, "{}", t.force);
        // Direction 1 is Y: the upper side is pulled more.
        assert!(t.moment.distance(DVec3::Y * bending) < 1e-7, "{}", t.moment);
    }
    let words = crate::test_words::words();
    assert_eq!(found.chart(&words, true).series.len(), 3);
    // Without a restraint to compare with there are no columns for it.
    assert_eq!(found.table(&words).heads.len(), 11);
    assert_eq!(found.off_said(&words), None);
    assert_eq!(
        found.directions_said(&words).unwrap(),
        "1 is (0, 1, 0), 2 is (0, 0, 1) at the start"
    );
}

/// Looked at from the other end, along the axes of the part and about a
/// corner: what the left half does to the right one.
#[test]
fn the_other_way_round_everything_changes_its_sign() {
    let solved = beam();
    let on = vec![[30.0, 0.0, 0.0], [0.0, 0.0, 0.0]];
    let cuts = Cuts {
        part_axes: true,
        about: Some([30.0, 5.0, 0.0]),
        ..Cuts::default()
    };
    let found = along(&solved, &path(on, 1, cuts), None).unwrap();
    let [cut] = &found.cuts[..] else {
        panic!("one cut");
    };
    let t = cut.through.unwrap();
    assert!(t.force.distance(DVec3::X * -6000.0) < 1e-5, "{}", t.force);
    let about_y = -(6000.0 * 10.0 + 5.0 * 10.0 * 8000.0 / 12.0) / MM;
    assert!(t.moment.distance(DVec3::Y * about_y) < 1e-7, "{}", t.moment);
}

#[test]
fn a_bent_path_keeps_its_directions() {
    let first = axes(DVec3::X, None);
    assert_eq!((first.y_axis, first.z_axis), (DVec3::Y, DVec3::Z));
    let mut before = first.y_axis;
    // A quarter of a circle from X to Y: 1 stays in the plane of the bend.
    for i in 0..=18 {
        let turn = f64::from(i) * 5f64.to_radians();
        let own = axes(DVec3::new(turn.cos(), turn.sin(), 0.0), Some(before));
        assert!(own.y_axis.dot(before) > 0.99, "it jumps at {i}");
        assert!((own.determinant() - 1.0).abs() < 1e-12);
        before = own.y_axis;
    }
    assert!(before.distance(-DVec3::X) < 1e-9, "{before}");
}

#[test]
fn a_path_beside_the_part_is_told() {
    let solved = beam();
    let away = vec![[100.0, 0.0, 0.0], [200.0, 0.0, 0.0]];
    let why = along(&solved, &path(away, 3, Cuts::default()), None).err();
    assert_eq!(why, Some("ana_cut_nothing"));
}
