// SPDX-License-Identifier: AGPL-3.0-or-later
use super::line::Line;
use super::*;
use crate::boolean::{self, BooleanResult};
use crate::measure::solids_within;
use crate::primitive::{make_box, make_cylinder};
use crate::tess::tessellate;
use crate::transform::Transform;

fn round(r: f64, z: [f64; 2]) -> Solid {
    let up = Transform::translation(DVec3::Z * z[0]);
    let made = make_cylinder(&Frame::WORLD, r, z[1] - z[0]).unwrap();
    made.transformed(&up)
}

fn body(made: BooleanResult) -> Solid {
    made.solid().unwrap().clone()
}

fn cut(a: &Solid, b: &Solid) -> Solid {
    body(boolean::subtract(a, b).unwrap())
}

/// A casing from radius 50 to 60, 40 high, with a land of 2 inwards from height
/// 15 to 25.
fn casing() -> Solid {
    let tube = cut(&round(60.0, [0.0, 40.0]), &round(50.0, [-5.0, 45.0]));
    let land = cut(&round(55.0, [15.0, 25.0]), &round(48.0, [10.0, 30.0]));
    body(boolean::unite(&tube, &land).unwrap())
}

/// A disc of radius `r` between the heights `z` with four square bars through
/// it that end at radius `out`: not turned.
fn wheel(r: f64, z: [f64; 2], out: f64) -> Solid {
    let mut all = round(r, z);
    for k in 0..4 {
        let bar = make_box(&Frame::WORLD, out - 5.0, 4.0, 3.0).unwrap();
        let to = Transform::translation(DVec3::new(5.0, -2.0, 0.5 * (z[0] + z[1]) - 1.5));
        let turn = f64::from(k) * std::f64::consts::FRAC_PI_2 + 0.3;
        let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, turn).unwrap();
        let bar = bar.transformed(&to).transformed(&turn);
        all = body(boolean::unite(&all, &bar).unwrap());
    }
    all
}

fn profile(s: &Solid) -> Option<Profile> {
    Profile::new(s, &tessellate(s))
}

fn told(a: &Solid, b: &Solid, reach: f64, near: f64) -> Option<Gap> {
    let (pa, pb) = (profile(a).unwrap(), profile(b).unwrap());
    let found = gap((a, &pa), (b, &pb), reach, near);
    // The other way round the same.
    let back = gap((b, &pb), (a, &pa), reach, near);
    let length = |g: Option<Gap>| match g {
        Some(Gap::Exact(c) | Gap::Within(c, _) | Gap::Near(c)) => Some(c.distance),
        _ => None,
    };
    assert_eq!(found.is_some(), back.is_some());
    match (length(found), length(back)) {
        (Some(x), Some(y)) => assert!((x - y).abs() < 1e-9, "{x} {y}"),
        (x, y) => assert_eq!(x, y),
    }
    found
}

#[test]
fn a_body_is_its_rounds_and_one_of_its_blades() {
    let own = profile(&casing()).unwrap();
    // The bore in two pieces, the land's three lines, the outside, two ends.
    assert_eq!(own.rounds.len(), 8);
    assert!(own.rounds.iter().all(|r| r.whole));
    assert!(own.others.is_empty());
    let blades = profile(&wheel(30.0, [0.0, 10.0], 40.0)).unwrap();
    // The two ends are whole, the round has the bars in it; of the four bars
    // the five faces of one.
    let whole = blades.rounds.iter().filter(|r| r.whole).count();
    assert_eq!((blades.rounds.len(), whole), (3, 2));
    assert_eq!(blades.others.len(), 5);
    assert!(profile(&make_box(&Frame::WORLD, 1.0, 1.0, 1.0).unwrap()).is_none());
    // Half a tube goes nowhere all the way round.
    let block = make_box(&Frame::WORLD, 200.0, 200.0, 200.0).unwrap();
    let block = block.transformed(&Transform::translation(DVec3::new(0.0, -100.0, -50.0)));
    let half = profile(&cut(&casing(), &block)).unwrap();
    assert!(half.rounds.iter().all(|r| !r.whole));
}

/// Rings and discs beside the casing: the distance is that of radii and
/// heights, and the one found from face to face.
#[test]
fn rounds_are_measured_exactly() {
    let own = casing();
    for (r, z, want) in [
        (47.0, [0.0, 40.0], Some(1.0)),
        (50.0, [26.0, 40.0], Some(0.0)),
        (49.7, [25.4, 39.0], Some(0.3)),
        (48.0, [0.0, 40.0], Some(0.0)),
        (40.0, [0.0, 40.0], None),
    ] {
        let disc = round(r, z);
        let far = solids_within(&own, &disc, 5.0).map(|c| c.distance);
        match (told(&own, &disc, 5.0, 0.0), want) {
            (Some(Gap::Exact(c)), Some(d)) => {
                assert!((c.distance - d).abs() < 1e-6, "{r}: {c:?}");
                assert!((c.a.distance(c.b) - c.distance).abs() < 1e-6, "{r}: {c:?}");
                assert!((far.unwrap() - d).abs() < 1e-6, "{r}: {far:?}");
            }
            (Some(Gap::Beyond), None) => assert_eq!(far, None),
            other => panic!("{r} {z:?}: {other:?}"),
        }
    }
}

/// One that goes in, one all around, one the casing is inside of, and itself.
#[test]
fn a_shared_volume_is_left_to_the_intersection() {
    let own = casing();
    assert_eq!(told(&own, &round(48.5, [0.0, 40.0]), 5.0, 0.0), None);
    assert_eq!(told(&own, &round(90.0, [-20.0, 60.0]), 5.0, 0.0), None);
    assert_eq!(told(&own, &own.clone(), 5.0, 0.0), None);
    let around = cut(&round(90.0, [-20.0, 60.0]), &round(61.0, [-30.0, 70.0]));
    let found = told(&own, &around, 5.0, 0.0);
    assert!(matches!(found, Some(Gap::Exact(c)) if (c.distance - 1.0).abs() < 1e-6));
}

/// Bars that end at radius `out` have their corners at the root of out² + 2²,
/// inside the land of radius 48.
#[test]
fn faces_that_are_not_turned_have_to_stay_away() {
    let own = casing();
    let wheel_in = |out: f64| wheel(40.0, [18.0, 22.0], out);
    assert_eq!(told(&own, &wheel_in(47.0), 0.4, 0.4), Some(Gap::Beyond));
    let want = |out: f64| 48.0 - out.hypot(2.0);
    let Some(Gap::Within(c, off)) = told(&own, &wheel_in(47.0), 2.0, 0.4) else {
        panic!("0.957 away");
    };
    assert!(
        off <= 0.02 && (c.distance - want(47.0)).abs() < 1e-6,
        "{c:?}"
    );
    let Some(Gap::Near(c)) = told(&own, &wheel_in(47.8), 0.4, 0.4) else {
        panic!("nearer than 0.4");
    };
    assert!((c.distance - want(47.8)).abs() < 1e-6, "{c:?}");
    // Into the land.
    assert_eq!(told(&own, &wheel_in(49.0), 0.4, 0.4), None);
    // With a rim that touches the bore above the land.
    let rim = cut(&round(50.0, [25.0, 30.0]), &round(45.0, [20.0, 35.0]));
    let web = body(boolean::unite(&wheel(40.0, [25.0, 30.0], 46.0), &rim).unwrap());
    let found = told(&own, &web, 0.4, 0.4);
    assert!(
        matches!(found, Some(Gap::Exact(c)) if c.distance < 1e-6),
        "{found:?}"
    );
    // Two wheels behind each other: 5 between their bars, 4 between the discs.
    let next = wheel(40.0, [26.0, 30.0], 47.0);
    let found = told(&wheel_in(47.0), &next, 10.0, 0.4);
    assert!(
        matches!(found, Some(Gap::Exact(c)) if (c.distance - 4.0).abs() < 1e-6),
        "{found:?}"
    );
}

/// Around another axis, and with one of the two upside down: the same.
#[test]
fn it_does_not_matter_where_the_axis_is() {
    let turn = Transform::rotation(DVec3::ZERO, DVec3::new(1.0, 2.0, 0.5), 0.8).unwrap();
    let to = turn.then(&Transform::translation(DVec3::new(300.0, -40.0, 7.0)));
    let over = Transform::rotation(DVec3::ZERO, DVec3::X, std::f64::consts::PI).unwrap();
    let over = over.then(&Transform::translation(DVec3::Z * 64.4));
    let disc = round(49.7, [25.4, 39.0]);
    for disc in [
        disc.transformed(&to),
        disc.transformed(&over).transformed(&to),
    ] {
        let found = told(&casing().transformed(&to), &disc, 5.0, 0.0);
        let near = |c: Closest| (c.distance - 0.3).abs() < 1e-6;
        assert!(matches!(found, Some(Gap::Exact(c)) if near(c)), "{found:?}");
    }
    let aside = round(10.0, [0.0, 5.0]).transformed(&Transform::translation(DVec3::X * 3.0));
    assert_eq!(told(&casing(), &aside, 5.0, 0.0), None);
}

#[test]
fn lines_and_arcs_meet_and_come_near() {
    let straight = |a: [f64; 2], b: [f64; 2]| Line::Straight {
        a: a.into(),
        b: b.into(),
    };
    let bow = Line::Arc {
        centre: DVec2::new(10.0, 0.0),
        radius: 2.0,
        from: 0.0,
        span: std::f64::consts::PI,
    };
    // Over the bow by 1; through it; beside its open side, nearest its end.
    for (line, want) in [
        (straight([0.0, 3.0], [20.0, 3.0]), 1.0),
        (straight([10.0, 0.0], [10.0, 5.0]), 0.0),
        (straight([0.0, -1.0], [20.0, -1.0]), 1.0),
        (straight([10.0, 0.0], [10.0, 0.5]), 1.5),
    ] {
        let (d, p, q) = line.closest(&bow);
        assert!((d - want).abs() < 1e-12, "{line:?}: {d}");
        assert!((p.distance(q) - d).abs() < 1e-12);
        assert!((bow.closest(&line).0 - want).abs() < 1e-12);
    }
    // A box beside a slanted line, on it, and beside the bow.
    let slant = straight([0.0, 0.0], [4.0, 4.0]);
    let at = |x: f64, y: f64| (DVec2::new(x, y), DVec2::new(x + 1.0, y + 1.0));
    let from = |l: &Line, b: (DVec2, DVec2)| l.from_box(b.0, b.1);
    assert!((from(&slant, at(3.0, 0.0)) - 2.0f64.sqrt()).abs() < 1e-12);
    assert_eq!(from(&slant, at(1.5, 1.2)), 0.0);
    assert!(from(&bow, at(9.5, 4.0)) <= 2.0 && from(&bow, at(9.5, 14.0)) > 11.0);
}
