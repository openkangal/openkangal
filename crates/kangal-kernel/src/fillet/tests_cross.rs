// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets that run over each other, over a hole, and round a corner of both
//! kinds (docs/design/fillet.md §8).

use super::tests::*;
use super::*;
use crate::boolean::{subtract, unite};
use std::f64::consts::PI;

const RIDGE: FilletOptions = FilletOptions {
    minimal: false,
    ridge: true,
};

/// `f` integrated over `[a, b]` by the middles of many strips.
fn sum(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    let n = 200_000;
    let h = (b - a) / f64::from(n);
    (0..n).map(|k| f(a + h * (f64::from(k) + 0.5)) * h).sum()
}

/// How far the ball of radius `r` leaves the corner it touches, `d` from the
/// one face, measured along it.
fn left_out(r: f64, d: f64) -> f64 {
    r - (r * r - (r - d) * (r - d)).sqrt()
}

/// Both top edges of a web 10 thick: what the two rounds take over the ridge.
#[test]
fn two_rounds_wider_than_the_web_between_them_meet_in_a_ridge() {
    let s = bx([0.0; 3], [10.0, 30.0, 20.0]);
    let edges = [0.0, 10.0].map(|x| edge(&s, [x, 0.0, 20.0], [x, 30.0, 20.0]));
    for (r, taken) in [(6.0, 15.395543), (8.0, 26.319024)] {
        assert!(matches!(
            fillet(&s, &edges, r),
            Err(FilletError::DoesNotFit { .. })
        ));
        let f = fillet_with(&s, &edges, r, &RIDGE).unwrap();
        assert_eq!(check_solid(&f.solid), Ok(()));
        assert_eq!((fillets(&f), f.solid.faces.len()), (2, 7));
        close(6000.0 - integrated(&f.solid), taken * 30.0, 1e-6);
        // The ridge stands where the balls' circles cross.
        let top = f.solid.vertices.iter().map(|v| v.z).fold(0.0, f64::max);
        let below = r - (r * r - (r - 5.0) * (r - 5.0)).sqrt();
        assert!((20.0 - top - below).abs() < 1e-6, "{r}: {top}");
    }
}

/// The second round made after the first gives the same body.
#[test]
fn a_round_crosses_an_earlier_one_in_the_same_ridge() {
    let s = bx([0.0; 3], [10.0, 30.0, 20.0]);
    let first = edge(&s, [0.0, 0.0, 20.0], [0.0, 30.0, 20.0]);
    let one = fillet(&s, &[first], 6.0).unwrap().solid;
    let second = edge(&one, [10.0, 0.0, 20.0], [10.0, 30.0, 20.0]);
    assert!(matches!(
        fillet(&one, &[second], 6.0),
        Err(FilletError::DoesNotFit { .. })
    ));
    let f = fillet_with(&one, &[second], 6.0, &RIDGE).unwrap();
    assert_eq!(check_solid(&f.solid), Ok(()));
    close(6000.0 - integrated(&f.solid), 15.395543 * 30.0, 1e-6);
    // Another radius: the ridge of 8 and 5 stands 0.177949 below the face.
    let one = fillet(&s, &[first], 8.0).unwrap().solid;
    let second = edge(&one, [10.0, 0.0, 20.0], [10.0, 30.0, 20.0]);
    let f = fillet_with(&one, &[second], 5.0, &RIDGE).unwrap();
    let top = f.solid.vertices.iter().map(|v| v.z).fold(0.0, f64::max);
    assert!((20.0 - top - 0.177949).abs() < 1e-6, "{top}");
}

/// A web as wide as both rounds needs no ridge, and one asked for changes
/// nothing.
#[test]
fn a_ridge_allowed_and_not_needed_changes_nothing() {
    let s = bx([0.0; 3], [10.0, 30.0, 20.0]);
    let edges = [0.0, 10.0].map(|x| edge(&s, [x, 0.0, 20.0], [x, 30.0, 20.0]));
    for r in [3.0, 5.0] {
        let plain = fillet(&s, &edges, r).unwrap();
        assert_eq!(fillet_with(&s, &edges, r, &RIDGE).unwrap(), plain);
    }
}

/// A round along the edge of a block whose contact line crosses a bore: the
/// bore goes on through the round.
#[test]
fn a_raised_round_runs_over_a_hole() {
    let block = bx([0.0; 3], [40.0, 20.0, 20.0]);
    let s = solid_of(subtract(&block, &cyl([20.0, 6.0, -1.0], 2.0, 22.0)));
    let e = edge(&s, [0.0, 0.0, 20.0], [40.0, 0.0, 20.0]);
    let f = fillet(&s, &[e], 5.0).unwrap();
    assert_eq!(check_solid(&f.solid), Ok(()));
    assert_eq!(fillets(&f), 1);
    let bore = sum(4.0, 5.0, |y| {
        2.0 * (4.0 - (y - 6.0) * (y - 6.0)).sqrt() * left_out(5.0, y)
    });
    let taken = integrated(&s) - integrated(&f.solid);
    close(taken, corner_area(5.0) * 40.0 - bore, 1e-6);
}

/// The same at the foot of a wall: the fill does not close the hole.
#[test]
fn a_fill_at_the_foot_of_a_wall_runs_over_a_hole() {
    let plate = bx([0.0; 3], [40.0, 30.0, 10.0]);
    let s = solid_of(unite(&plate, &bx([0.0, 20.0, 0.0], [40.0, 10.0, 30.0])));
    let s = solid_of(subtract(&s, &cyl([20.0, 14.0, -1.0], 2.0, 40.0)));
    let e = edge(&s, [0.0, 20.0, 10.0], [40.0, 20.0, 10.0]);
    let f = fillet(&s, &[e], 6.0).unwrap();
    assert_eq!(check_solid(&f.solid), Ok(()));
    let hole = sum(14.0, 16.0, |y| {
        2.0 * (4.0 - (y - 14.0) * (y - 14.0)).sqrt() * left_out(6.0, 20.0 - y)
    });
    let added = integrated(&f.solid) - integrated(&s);
    close(added, corner_area(6.0) * 40.0 - hole, 1e-6);
    // The bore is one wall still.
    let bores = |s: &Solid| {
        let hollow = |f: &&crate::brep::Face| {
            f.reversed && matches!(f.surface, Surface::Cylinder(c) if c.radius == 2.0)
        };
        s.faces.iter().filter(hollow).count()
    };
    assert_eq!((bores(&s), bores(&f.solid)), (1, 1));
}

/// The upright hollow edge of an L and the two raised edges that meet it on
/// top: the hollow one first, then a ring of `r1 + r2` round the corner.
#[test]
fn a_corner_of_both_kinds_goes_round_in_a_ring() {
    let block = bx([0.0; 3], [60.0, 60.0, 20.0]);
    let s = solid_of(subtract(
        &block,
        &bx([20.0, 20.0, -1.0], [50.0, 50.0, 30.0]),
    ));
    let hollow = edge(&s, [20.0, 20.0, 0.0], [20.0, 20.0, 20.0]);
    let raised = [[60.0, 20.0, 20.0], [20.0, 60.0, 20.0]].map(|p| edge(&s, [20.0; 3], p));
    let edges = [hollow, raised[0], raised[1]];
    for (r1, r2, taken) in [
        (5.0, 5.0, 427.10223),
        (3.0, 5.0, 431.70763),
        (3.0, 8.0, 1119.62844),
    ] {
        let spec = FilletSpec {
            own_size: vec![(hollow, r1)],
            ..FilletSpec::new(r2)
        };
        let f = fillet_spec(&s, &edges, &spec).unwrap();
        assert_eq!(check_solid(&f.solid), Ok(()));
        assert_eq!((fillets(&f), corners(&f)), (3, 1), "{r1}, {r2}");
        let more = integrated(&f.solid) - integrated(&s);
        close(more, corner_area(r1) * 20.0 - taken, 1e-7);
        let ring = f.solid.faces.iter().find_map(|f| match &f.surface {
            Surface::Torus(t) => Some((t.major, t.minor)),
            _ => None,
        });
        let (major, minor) = ring.expect("a ring");
        assert!((major - r1 - r2).abs() < 1e-9 && (minor - r2).abs() < 1e-9);
    }
    // One radius for all is the same corner.
    let f = fillet(&s, &edges, 5.0).unwrap();
    let more = integrated(&f.solid) - integrated(&s);
    close(more, 25.0 * (1.0 - PI / 4.0) * 20.0 - 427.10223, 1e-7);
}
