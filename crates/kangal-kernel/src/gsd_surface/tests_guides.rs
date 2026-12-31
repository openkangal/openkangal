// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lofts tangent along their guides and pulled at their ends, and paths that
//! are cut and smoothed before a sweep runs along them.

use super::tests_depth::{angle, arc, inside, line, off, open, round, section, wall};
use super::*;
use crate::check::check_sheet;
use crate::gsd_ops::{normal_curvature, support_normal};
use crate::measure::sheet_properties;
use std::f64::consts::{FRAC_PI_2, TAU};

/// The helix of radius 20 that rises 15 a radian, at `a`: the point, its
/// direction, the way out and the way across it along the cylinder.
fn on_helix(a: f64) -> [DVec3; 4] {
    let (s, c) = a.sin_cos();
    [
        DVec3::new(20.0 * c, 20.0 * s, 15.0 * a),
        DVec3::new(-0.8 * s, 0.8 * c, 0.6),
        DVec3::new(c, s, 0.0),
        DVec3::new(0.6 * s, -0.6 * c, 0.8),
    ]
}

const END: f64 = TAU / 3.0;

fn helix() -> Chain {
    let points: Vec<DVec3> = (0..=80)
        .map(|k| on_helix(END * f64::from(k) / 80.0)[0])
        .collect();
    let ends = Interpolation {
        start_tangent: Some(on_helix(0.0)[1]),
        end_tangent: Some(on_helix(END)[1]),
        ..Default::default()
    };
    open(vec![BsplineCurve::interpolate(&points, &ends).unwrap()])
}

/// The cylinder's own curvature across the helix.
const ACROSS: f64 = 0.36 / 20.0;

/// An arc that leaves the cylinder at `a` across the helix, tangent to it:
/// out of it, or bending as it does.
fn rib(a: f64, with_it: bool) -> SectionInput {
    let [p, _, e, b] = on_helix(a);
    let c = if with_it {
        let r = 1.0 / ACROSS;
        arc(p - e * r, e, b, r, 0.0, 20.0 / r)
    } else {
        arc(p + e * 15.0, -e, b, 15.0, 0.0, FRAC_PI_2)
    };
    section(open(vec![c]))
}

fn along(curved: bool) -> MultiOptions {
    MultiOptions {
        guides: vec![helix()],
        spine: Some(helix()),
        guide_supports: vec![vec![wall(20.0, -20.0, 60.0).faces[0].surface.clone()]],
        guides_curved: curved,
        ..MultiOptions::default()
    }
}

#[test]
fn a_loft_leaves_the_surface_its_guide_lies_on_tangent_all_along() {
    let ribs = [0.0, 0.5 * END, END].map(|a| rib(a, false));
    let made = |opts: &MultiOptions| multi_sections_with(&ribs, Coupling::Ratio, opts).unwrap();
    let opts = along(false);
    let tangent = made(&opts);
    let free = made(&MultiOptions {
        guide_supports: Vec::new(),
        ..opts.clone()
    });
    assert_eq!(check_sheet(&tangent), Ok(()));
    let cylinder = wall(20.0, -20.0, 60.0);
    let worst = |s: &Solid| {
        (1..40)
            .map(|k| on_helix(END * f64::from(k) / 40.0)[0])
            .map(|p| {
                assert!(off(s, p) < 1e-3, "{} off the guide", off(s, p));
                angle(s, &cylinder, p).to_degrees()
            })
            .fold(0.0, f64::max)
    };
    let (before, after) = (worst(&free), worst(&tangent));
    println!("off tangent by {before} degrees, then {after}");
    assert!(before > 0.2, "{before}");
    assert!(after < 0.05, "{after}");
    // The sections are still in it.
    for r in &ribs {
        let c = &r.chain.curves[0];
        let [a, b] = c.domain();
        for k in 0..=10 {
            let p = c.eval(a + (b - a) * f64::from(k) / 10.0);
            assert!(off(&tangent, p) < 1e-4, "{}", off(&tangent, p));
        }
    }
}

#[test]
fn a_loft_takes_the_curvature_along_its_guide() {
    let ribs = [0.0, END].map(|a| rib(a, true));
    let worst = |curved: bool| {
        let s = multi_sections_with(&ribs, Coupling::Ratio, &along(curved)).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        (1..20)
            .map(|k| {
                let [p, _, e, b] = on_helix(END * f64::from(k) / 20.0);
                let (_, _, f, uv) = support_normal(&s, p).unwrap();
                let k = normal_curvature(&s.faces[f].surface, uv, -e, b).unwrap();
                (k - ACROSS).abs()
            })
            .fold(0.0, f64::max)
    };
    let (before, after) = (worst(false), worst(true));
    println!("curvature off by {before}, then {after}");
    assert!(before > 1e-3, "{before}");
    assert!(after < 5e-4, "{after}");
    // Sections that bend otherwise cannot be followed.
    let ribs = [0.0, END].map(|a| rib(a, false));
    assert_eq!(
        multi_sections_with(&ribs, Coupling::Ratio, &along(true)).err(),
        Some(SurfError::GuideBend {
            guide: 0,
            section: 0
        })
    );
}

#[test]
fn a_section_that_leaves_the_support_of_a_guide_is_named() {
    let [p, _, e, b] = on_helix(END);
    let steep = section(open(vec![line(p, p + (e + b) * 10.0)]));
    let made = multi_sections_with(&[rib(0.0, false), steep], Coupling::Ratio, &along(false));
    let Err(SurfError::GuideTangent {
        guide: 0,
        section: 1,
        angle,
    }) = made
    else {
        panic!("{:?}", made.err());
    };
    assert!((angle.to_degrees() - 45.0).abs() < 0.1, "{angle}");
}

/// The radius of a sheet round z at the height `z`.
fn radius_at(s: &Solid, z: f64) -> f64 {
    let near = inside(s, 60)
        .into_iter()
        .min_by(|a, b| (a.z - z).abs().total_cmp(&(b.z - z).abs()))
        .unwrap();
    near.truncate().length()
}

#[test]
fn tension_holds_a_loft_to_its_support_longer() {
    let ring = |z: f64, r: f64| {
        let o = DVec3::new(0.0, 0.0, z);
        section(round(vec![arc(o, DVec3::X, DVec3::Y, r, 0.0, TAU)]))
    };
    let tube = wall(12.0, -10.0, 0.0);
    let made = |t: f64| {
        let opts = MultiOptions {
            start_support: Some(tube.faces[0].surface.clone()),
            tension: [t, 1.0],
            ..MultiOptions::default()
        };
        multi_sections_with(&[ring(0.0, 12.0), ring(30.0, 24.0)], Coupling::Ratio, &opts)
    };
    let radii = [0.5, 1.0, 2.0].map(|t| {
        let s = made(t).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        let rim = DVec3::new(0.0, 12.0, 0.0);
        assert!(angle(&s, &tube, rim).to_degrees() < 0.05);
        radius_at(&s, 10.0)
    });
    println!("radii at the height 10 with tension 0.5, 1 and 2: {radii:?}");
    assert!(radii[0] > radii[1] + 0.1 && radii[1] > radii[2] + 0.1);
    assert_eq!(made(3.0).err(), Some(SurfError::Tension));
}

/// The quarter circle of radius 50 round y, from the origin.
fn bend() -> Chain {
    let o = DVec3::new(50.0, 0.0, 0.0);
    open(vec![arc(o, -DVec3::X, DVec3::Z, 50.0, 0.0, FRAC_PI_2)])
}

fn on_bend(a: f64) -> DVec3 {
    DVec3::new(50.0 - 50.0 * a.cos(), 0.0, 50.0 * a.sin())
}

#[test]
fn a_sweep_is_kept_between_two_limits_on_its_path() {
    let limits = [
        Some(PathLimit::Point(on_bend(0.3))),
        Some(PathLimit::Plane {
            at: on_bend(1.2),
            normal: DVec3::new(1.2f64.sin(), 0.0, 1.2f64.cos()),
        }),
    ];
    let cut = relimited(&bend(), &limits).unwrap();
    assert!(cut.start().distance(on_bend(0.3)) < 1e-9);
    assert!(cut.end().distance(on_bend(1.2)) < 1e-9);
    // Given the other way round they keep the same part.
    let back = relimited(&bend(), &[limits[1], limits[0]]).unwrap();
    assert!(back.start().distance(cut.start()) < 1e-9);
    // The profile is carried from where it is drawn, at the whole path's
    // start, 3 beside it.
    let beside = DVec3::new(0.0, 3.0, 0.0);
    let ring = round(vec![arc(beside, DVec3::X, DVec3::Y, 8.0, 0.0, TAU)]);
    let carry = Carry {
        limits,
        ..Carry::default()
    };
    let s = sweep_explicit_carried(&ring, &bend(), &carry).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
    for p in inside(&s, 12) {
        let a = p.z.atan2(50.0 - p.x);
        (lo, hi) = (lo.min(a), hi.max(a));
        let r = (p - on_bend(a) - beside).length();
        assert!((r - 8.0).abs() < 1e-3, "{r}");
    }
    assert!(
        (lo - 0.3).abs() < 1e-6 && (hi - 1.2).abs() < 1e-6,
        "{lo} {hi}"
    );
    let far = Some(PathLimit::Plane {
        at: DVec3::new(0.0, 0.0, 90.0),
        normal: DVec3::Z,
    });
    assert_eq!(
        relimited(&bend(), &[None, far]).err(),
        Some(SurfError::PathLimit)
    );
}

#[test]
fn a_guide_with_a_corner_is_smoothed_and_swept() {
    let [a, b, c] = [
        DVec3::ZERO,
        DVec3::new(0.0, 0.0, 40.0),
        DVec3::new(10.0, 0.0, 80.0),
    ];
    let guide = open(vec![line(a, b), line(b, c)]);
    let ring = round(vec![arc(a, DVec3::X, DVec3::Y, 2.0, 0.0, TAU)]);
    assert_eq!(
        sweep_explicit(&ring, &guide).err(),
        Some(SurfError::GuideCorner)
    );
    let eased = smoothed(&guide, 0.2).unwrap();
    assert!(eased.start().distance(a) < 1e-9 && eased.end().distance(c) < 1e-9);
    let away = eased
        .samples(40)
        .into_iter()
        .map(|p| {
            let on = |k: usize| guide.curves[k].closest(p).1.distance(p);
            on(0).min(on(1))
        })
        .fold(0.0, f64::max);
    println!("the eased guide is {away} off");
    assert!(away <= 0.2 + 1e-9 && away > 0.05, "{away}");
    let s = sweep_explicit(&ring, &eased).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
}

#[test]
fn a_closed_section_starts_at_any_of_its_points() {
    let square = [
        DVec3::ZERO,
        DVec3::new(10.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 0.0),
        DVec3::new(0.0, 10.0, 0.0),
    ];
    let chain = round(
        (0..4)
            .map(|k| line(square[k], square[(k + 1) % 4]))
            .collect(),
    );
    let inner = started_at(&chain, DVec3::new(10.0, 4.0, 1.0)).unwrap();
    assert_eq!(inner.curves.len(), 5);
    assert!(inner.start().distance(DVec3::new(10.0, 4.0, 0.0)) < 1e-9);
    assert!(inner.end().distance(inner.start()) < 1e-9);
    let corner = started_at(&chain, square[2]).unwrap();
    assert_eq!(corner.curves.len(), 4);
    assert!(corner.start().distance(square[2]) < 1e-9);
}

/// A rectangle of 6 by 4 along a line and along a quarter circle: the same
/// sheet with a face for each side, or cut in two over the corners.
#[test]
fn a_profile_with_corners_has_a_face_for_each_curve() {
    let corners = [(-3.0, 0.0), (3.0, 0.0), (3.0, 4.0), (-3.0, 4.0)];
    let corners = corners.map(|(x, y)| DVec3::new(x, y, 0.0));
    let sides = (0..4).map(|k| line(corners[k], corners[(k + 1) % 4]));
    let rectangle = round(sides.collect());
    let straight = open(vec![line(DVec3::ZERO, DVec3::Z * 40.0)]);
    let centre = DVec3::X * 50.0;
    let bent = open(vec![arc(centre, -DVec3::X, DVec3::Z, 50.0, 0.0, FRAC_PI_2)]);
    // Round the outline 20; on the bend every point goes its own radius, and
    // that of the middle of the outline is the guide's.
    for (guide, area) in [(straight, 800.0), (bent, 20.0 * 50.0 * FRAC_PI_2)] {
        for (by_curve, faces) in [(true, 4), (false, 2)] {
            let opts = ExplicitOptions {
                by_curve,
                ..Default::default()
            };
            let s = sweep_explicit_with(&rectangle, &guide, &opts).unwrap();
            assert_eq!(check_sheet(&s), Ok(()));
            assert_eq!(s.faces.len(), faces);
            let made = sheet_properties(&s).unwrap().area;
            assert!((made - area).abs() < 1e-4 * area, "{made} for {area}");
        }
    }
}

/// Without a corner there is nothing to cut at.
#[test]
fn a_smooth_profile_stays_cut_in_two() {
    let third = |k: f64| {
        arc(
            DVec3::ZERO,
            DVec3::X,
            DVec3::Y,
            5.0,
            k * TAU / 3.0,
            (k + 1.0) * TAU / 3.0,
        )
    };
    let ring = round(vec![third(0.0), third(1.0), third(2.0)]);
    let guide = open(vec![line(DVec3::ZERO, DVec3::Z * 40.0)]);
    let opts = ExplicitOptions {
        by_curve: true,
        ..Default::default()
    };
    let s = sweep_explicit_with(&ring, &guide, &opts).unwrap();
    assert_eq!(s.faces.len(), 2);
}
