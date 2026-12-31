// SPDX-License-Identifier: AGPL-3.0-or-later
use super::super::pair::{pair, Body};
use super::super::{Conflict, Kind, Options};
use super::*;
use glam::DVec3;
use kangal_kernel::boolean::{self, BooleanResult};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::{make_box, make_cylinder};
use kangal_kernel::transform::Transform;

fn body(made: BooleanResult) -> Solid {
    made.solid().unwrap().clone()
}

/// From radius `r[0]` to `r[1]`, between the heights `z`.
fn ring(r: [f64; 2], z: [f64; 2]) -> Solid {
    let round = |r: f64, a: f64, b: f64| {
        let made = make_cylinder(&Frame::WORLD, r, b - a).unwrap();
        made.transformed(&Transform::translation(DVec3::Z * a))
    };
    let hole = round(r[0], z[0] - 5.0, z[1] + 5.0);
    body(boolean::subtract(&round(r[1], z[0], z[1]), &hole).unwrap())
}

/// `ring` with sixteen bars of 4 by 3 across it, from radius `r[0]` to `r[1]`,
/// at the height `z`.
fn barred(ring: Solid, r: [f64; 2], z: f64) -> Solid {
    (0..16).fold(ring, |all, k| {
        let bar = make_box(&Frame::WORLD, r[1] - r[0], 4.0, 3.0).unwrap();
        let to = Transform::translation(DVec3::new(r[0], -2.0, z - 1.5));
        let turn = f64::from(k) * std::f64::consts::TAU / 16.0 + 0.1;
        let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, turn).unwrap();
        body(boolean::unite(&all, &bar.transformed(&to).transformed(&turn)).unwrap())
    })
}

/// Bored to 60 below the height 20 and to 58 above it.
fn casing() -> Solid {
    let wide = ring([60.0, 66.0], [0.0, 20.0]);
    body(boolean::unite(&wide, &ring([58.0, 66.0], [20.0, 40.0])).unwrap())
}

fn row(a: &Solid, b: &Solid, clearance: Option<f64>) -> Option<Conflict> {
    let options = Options {
        clearance,
        pair_limit: None,
        ..Options::default()
    };
    let of = |s: &Solid| [Body::alone(s.clone())];
    pair(&of(a), &of(b), &options, None)
}

fn told(a: &Solid, b: &Solid, clearance: Option<f64>) -> Option<(Met, Option<f64>)> {
    let options = Options {
        clearance,
        ..Options::default()
    };
    let (a, b) = (Body::alone(a.clone()), Body::alone(b.clone()));
    by_rounds(&a, &b, &Limits::of(&options))
}

/// A rotor whose bars end at radius `out` has their corners at the root of
/// out² + 2². It is told by radius and height unless it goes in.
#[test]
fn a_rotor_in_its_casing_is_told_by_the_corners_of_one_blade() {
    let casing = casing();
    let rotor = |out: f64| barred(ring([30.0, 40.0], [25.0, 35.0]), [35.0, out], 30.0);
    // Corners at 57.036: 0.964 from the bore of 58.
    let free = rotor(57.0);
    assert!(matches!(
        told(&casing, &free, None),
        Some((Met::Apart(None), None))
    ));
    assert!(row(&casing, &free, None).is_none());
    let near = row(&casing, &free, Some(1.2)).expect("nearer than 1.2");
    assert_eq!(near.kind, Kind::Clearance);
    assert!(
        (near.value - (58.0 - 57f64.hypot(2.0))).abs() < 1e-6,
        "{near:?}"
    );
    // 0.265 is within the band.
    let touching = row(&casing, &rotor(57.7), None).expect("a contact");
    assert_eq!((touching.kind, touching.accuracy), (Kind::Contact, None));
    // 1.035 into the bore, over the 4 by 3 of the end of a bar.
    let into = rotor(59.0);
    assert!(told(&casing, &into, None).is_none());
    let clash = row(&casing, &into, None).expect("a clash");
    assert_eq!(clash.kind, Kind::Clash);
}

/// A stator whose rim fills the bore, bars inwards: rim on bore and on the
/// step, nothing shared. A rim 1 mm larger is a clash.
#[test]
fn a_stator_seated_in_its_casing_is_a_contact() {
    let casing = casing();
    let stator = |r: f64| barred(ring([55.0, r], [10.0, 20.0]), [40.0, 56.0], 15.0);
    let seated = stator(60.0);
    let known = told(&casing, &seated, None);
    assert!(matches!(known, Some((Met::Apart(Some((d, ..))), None)) if d < 1e-6));
    let found = row(&casing, &seated, None).expect("a contact");
    assert_eq!((found.kind, found.volume), (Kind::Contact, 0.0));
    let clash = row(&casing, &stator(61.0), None).expect("a clash");
    assert_eq!(clash.kind, Kind::Clash);
    // 61² - 60² over a height of 10.
    let want = std::f64::consts::PI * 121.0 * 10.0;
    assert!(
        (clash.volume - want).abs() < 1e-3 * want,
        "{}",
        clash.volume
    );
}

/// Two rings of blades end to end, and with 0.3 and 1 mm between them.
#[test]
fn rings_of_blades_behind_each_other_are_told_by_their_ends() {
    let one = |z: f64| barred(ring([50.0, 55.0], [z, z + 10.0]), [30.0, 52.0], z + 5.0);
    let first = one(0.0);
    for (gap, kind) in [
        (0.0, Some(Kind::Contact)),
        (0.3, Some(Kind::Contact)),
        (1.0, None),
        (-1.0, Some(Kind::Clash)),
    ] {
        let next = one(10.0 + gap);
        assert_eq!(told(&first, &next, None).is_some(), gap >= 0.0, "{gap}");
        assert_eq!(row(&first, &next, None).map(|r| r.kind), kind, "{gap}");
    }
}
