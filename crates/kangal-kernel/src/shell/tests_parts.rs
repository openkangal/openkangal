// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shells of whole parts with several thicknesses and removed faces beside
//! tangent and free-form neighbours (docs/design/shell.md §1.3, §5): a
//! rounded housing, a pump cover, the barrel of a hair dryer.

use super::tests::*;
use super::*;
use crate::boolean::{subtract, unite, BooleanResult};
use crate::bspline::BsplineCurve;
use crate::fillet::fillet;
use crate::geom::Frame;
use crate::loft::{loft, LoftSection, LoftSpec};
use crate::measure::solid_properties;
use crate::primitive::make_cylinder;
use crate::surface::Surface;
use glam::DVec3;
use std::f64::consts::PI;

fn joined(a: &Solid, b: &Solid) -> Solid {
    match unite(a, b).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        _ => panic!("no solid"),
    }
}

fn cut(a: &Solid, b: &Solid) -> Solid {
    match subtract(a, b).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        _ => panic!("no solid"),
    }
}

fn volume(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

/// A housing 60 × 40 × 30 with upright corners of radius 6.
fn housing() -> Solid {
    let s = bx([0.0; 3], [60.0, 40.0, 30.0]);
    let upright: Vec<_> = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]]
        .iter()
        .map(|p| edge(&s, [p[0], p[1], 0.0], [p[0], p[1], 30.0]))
        .collect();
    fillet(&s, &upright, 6.0).unwrap().solid
}

/// The housing's hollow at thickness 2: 56 × 36 with corners of 4.
const HOLLOW: f64 = 56.0 * 36.0 - 16.0 * (4.0 - PI);

#[test]
fn a_side_between_rounds_is_removed_alone_and_with_the_top() {
    let s = housing();
    let v0 = volume(&s);
    let front = plane_face(&s, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]);
    let top = plane_face(&s, [0.0, 0.0, 30.0], [0.0, 0.0, 1.0]);
    let spec = ShellSpec::new(2.0, 0.0);
    // The side is 48 long between its rounds; the opening goes through the
    // wall there, square to it.
    let r = shell(&s, &spec.clone().with_removed(vec![front])).unwrap();
    close(valid(&r), v0 - (HOLLOW + 48.0 * 2.0) * 26.0, EXACT);
    let r = shell(&s, &spec.with_removed(vec![front, top])).unwrap();
    close(valid(&r), v0 - (HOLLOW + 48.0 * 2.0) * 28.0, EXACT);
    // Every other face has its wall.
    assert!((0..s.faces.len())
        .filter(|f| ![front, top].contains(f))
        .all(|f| r
            .faces
            .iter()
            .any(|x| matches!(x, ShellFace::Inner { face, .. } if *face == f))));
}

#[test]
fn one_side_between_rounds_is_thicker() {
    let s = housing();
    let front = plane_face(&s, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]);
    let top = plane_face(&s, [0.0, 0.0, 30.0], [0.0, 0.0, 1.0]);
    let spec = ShellSpec::new(2.0, 0.0)
        .with_removed(vec![top])
        .with_other(front, 4.0);
    let r = shell(&s, &spec).unwrap();
    let hollow = (HOLLOW - 48.0 * 2.0) * 28.0;
    close(valid(&r), volume(&s) - hollow, EXACT);
}

/// A disc cover with a hub, a rib running out from it and six bolt holes,
/// hollowed from below; then with a thicker hub top.
#[test]
fn a_pump_cover_is_hollowed_through_hub_and_rib() {
    let mut s = joined(&cyl([0.0; 3], 50.0, 10.0), &cyl([0.0; 3], 30.0, 40.0));
    s = joined(&s, &bx([20.0, -4.0, 5.0], [24.0, 8.0, 25.0]));
    for k in 0..6 {
        let a = PI / 3.0 * (k as f64 + 0.5);
        s = cut(&s, &cyl([41.0 * a.cos(), 41.0 * a.sin(), -1.0], 4.0, 20.0));
    }
    let bottom = plane_face(&s, [0.0; 3], [0.0, 0.0, -1.0]);
    let hub = plane_face(&s, [0.0, 0.0, 40.0], [0.0, 0.0, 1.0]);
    let disc = PI * (48.0 * 48.0 - 6.0 * 36.0) * 8.0;
    // The rib's hollow outside the hub's: 4 wide, up to x = 42.
    let rib = 4.0 * 42.0 - (2.0 * 780f64.sqrt() + 784.0 * (1.0 / 14.0f64).asin());
    let hollow = disc + PI * 784.0 * 30.0 + rib * 20.0;
    let spec = ShellSpec::new(2.0, 0.0).with_removed(vec![bottom]);
    let r = shell(&s, &spec).unwrap();
    close(valid(&r), volume(&s) - hollow, 1e-8);
    assert_eq!(inner(&r), s.faces.len() - 1);
    let r = shell(&s, &spec.with_other(hub, 5.0)).unwrap();
    close(valid(&r), volume(&s) - hollow + PI * 784.0 * 3.0, 1e-8);
    // Walls thicker than half the rib: the faces that fail are named.
    let e = shell(&s, &ShellSpec::new(4.5, 0.0).with_removed(vec![bottom])).unwrap_err();
    match e {
        ShellError::DoesNotFit { faces } => assert!(!faces.is_empty() && faces.len() < 15),
        other => panic!("{other:?}"),
    }
}

/// The barrel: two free-form halves tangent along their joints, a flat rear
/// and a mouth that the walls run into at a slant.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn a_lofted_barrel_is_hollowed_open_at_its_mouth() {
    let ring = |x: f64, a: f64, b: f64| {
        let c = DVec3::new(x, 0.0, 0.0);
        LoftSection::new(vec![BsplineCurve::ellipse_closed(
            c,
            DVec3::Y * a,
            DVec3::Z * b,
            0.0,
        )
        .unwrap()])
    };
    let rings = [
        ring(0.0, 34.0, 34.0),
        ring(60.0, 38.0, 38.0),
        ring(130.0, 28.0, 28.0),
        ring(180.0, 24.0, 20.0),
    ];
    let s = loft(&rings, &LoftSpec::default()).unwrap().solid;
    let props = solid_properties(&s).unwrap();
    let mouth = plane_face(&s, [180.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let rear = plane_face(&s, [0.0; 3], [-1.0, 0.0, 0.0]);
    let r = shell(&s, &ShellSpec::new(2.0, 0.0).with_removed(vec![mouth])).unwrap();
    let v = valid(&r);
    assert_eq!(inner(&r), s.faces.len() - 1);
    // The wall is the outside's area times the thickness, less what the
    // curvature takes (at most the thickness over the diameter).
    let skin = 2.0 * (props.area - PI * 24.0 * 20.0);
    assert!(v < skin && v > skin * (1.0 - 2.0 / 40.0), "{v} of {skin}");
    // A rear 3 thick adds a disc 1 thick, about 32.5 in radius.
    let spec = ShellSpec::new(2.0, 0.0)
        .with_removed(vec![mouth])
        .with_other(rear, 3.0);
    let thicker = valid(&shell(&s, &spec).unwrap()) - v;
    close(thicker, PI * 32.5 * 32.5, 0.01);
}

/// A block with a boss as thin as the wall is or thinner: the boss stays
/// solid and the wall below it is flat, by itself and when its faces are
/// given as faces to ignore. A thicker boss is hollow.
#[test]
fn a_boss_thinner_than_the_wall_stays_solid() {
    let round = |r: f64| {
        let f = Frame::new(DVec3::new(20.0, 20.0, 5.0), DVec3::Z, DVec3::X).unwrap();
        make_cylinder(&f, r, 25.0).unwrap()
    };
    let block = bx([0.0; 3], [60.0, 40.0, 20.0]);
    let s = joined(&block, &round(3.0));
    let bottom = plane_face(&s, [0.0; 3], [0.0, 0.0, -1.0]);
    let open = |t: f64| ShellSpec::new(t, 0.0).with_removed(vec![bottom]);
    let hollow = |t: f64| (60.0 - 2.0 * t) * (40.0 - 2.0 * t) * (20.0 - t);
    let whole = 48000.0 + 90.0 * PI;
    for t in [3.0, 4.0] {
        close(
            valid(&shell(&s, &open(t)).unwrap()),
            whole - hollow(t),
            EXACT,
        );
    }
    let r = shell(&s, &open(2.0)).unwrap();
    close(valid(&r), whole - hollow(2.0) - 10.0 * PI, EXACT);
    let top = plane_face(&s, [20.0, 20.0, 30.0], [0.0, 0.0, 1.0]);
    let side = (0..s.faces.len()).find(|&f| matches!(s.faces[f].surface, Surface::Cylinder(_)));
    let spec = open(4.0).with_ignored(top).with_ignored(side.unwrap());
    close(
        valid(&shell(&s, &spec).unwrap()),
        whole - hollow(4.0),
        EXACT,
    );
    // A square one too; the block's own walls still have to fit.
    let post = joined(&block, &bx([10.0, 10.0, 10.0], [6.0, 6.0, 20.0]));
    let bottom = plane_face(&post, [0.0; 3], [0.0, 0.0, -1.0]);
    let spec = |t: f64| ShellSpec::new(t, 0.0).with_removed(vec![bottom]);
    let r = shell(&post, &spec(3.5)).unwrap();
    close(valid(&r), 48360.0 - hollow(3.5), EXACT);
    assert!(shell(&post, &spec(20.0)).is_err());
}
