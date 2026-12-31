// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the tangency healing and its report: the roof panels of a car
//! body, a wall frozen while the other comes to it.

use super::*;
use crate::body::surface_patch;
use crate::bspline::Coupling;
use crate::check::check_sheet;
use crate::gsd_ops::Continuity;
use crate::gsd_surface::{chain, multi_sections, SectionInput};

/// A panel lofted between lines along y at `x0` and `x1`, rising by `slope`
/// and bowed by `bow` along y.
fn panel(x0: f64, x1: f64, z0: f64, slope: f64, bow: f64) -> Solid {
    let row = |x: f64| {
        let z = z0 + (x - x0) * slope;
        let pts: Vec<DVec3> = (0..=8)
            .map(|k| {
                let y = 5.0 * f64::from(k);
                DVec3::new(x, y, z + bow * (1.0 - (y / 20.0 - 1.0).powi(2)))
            })
            .collect();
        let c = BsplineCurve::interpolate(&pts, &Interpolation::default()).unwrap();
        let dom = c.domain();
        SectionInput {
            chain: chain(&[(Curve::Bspline(Arc::new(c)), dom)]).unwrap(),
            closing: None,
            reversed: false,
        }
    };
    let mid = 0.5 * (x0 + x1);
    multi_sections(&[row(x0), row(mid), row(x1)], Coupling::Ratio).unwrap()
}

fn spec(continuity: Continuity) -> HealSpec {
    HealSpec {
        distance: 0.05,
        continuity,
        tangency_angle: 1f64.to_radians(),
        ..HealSpec::default()
    }
}

/// The worst angle along the edges between two faces, off their ends too.
fn crease(s: &Solid) -> f64 {
    (0..s.edges.len())
        .filter_map(|e| smooth::sharpness(s, e))
        .fold(0.0, f64::max)
        .to_degrees()
}

/// Two bowed roof panels 0.02 mm apart that meet at half a degree: the gap
/// is closed and named, the edge made tangent, no point moved more than
/// allowed; with position only, or with the edge kept, the angle stays.
#[test]
fn two_roof_panels_are_closed_and_made_tangent() {
    let (a, b) = (
        panel(0.0, 30.0, 0.0, 0.0, 2.0),
        panel(30.0, 60.0, 0.02, 0.5f64.to_radians().tan(), 2.0),
    );
    let parts = [&a, &b];
    let made = heal_with(&parts, &spec(Continuity::Tangent)).unwrap();
    let s = &made.joined.body;
    assert_eq!(check_sheet(s), Ok(()));
    let r = &made.report;
    eprintln!("{r:?}");
    assert_eq!(r.closed.len(), 1);
    assert!((r.closed[0].gap - 0.02).abs() < 1e-3, "{:?}", r.closed);
    assert_eq!((r.smoothed.len(), r.left.len(), r.sharp.len()), (1, 0, 0));
    assert!((r.smoothed[0].before.to_degrees() - 0.5).abs() < 0.1);
    assert!(crease(s) < 0.05, "{}", crease(s));
    assert!(r.moved < 0.15, "{}", r.moved);
    // Position only.
    let point = heal_with(&parts, &spec(Continuity::Point)).unwrap();
    assert!((crease(&point.joined.body) - 0.5).abs() < 0.1);
    assert!(point.report.smoothed.is_empty() && point.report.sharp.is_empty());
    // The edge kept sharp, on whichever part the result took it from.
    let kept = HealSpec {
        sharp: (0..4).flat_map(|e| [(0, e), (1, e)]).collect(),
        ..spec(Continuity::Tangent)
    };
    let kept = heal_with(&parts, &kept).unwrap();
    assert_eq!(kept.report.sharp.len(), 1);
    assert!((crease(&kept.joined.body) - 0.5).abs() < 0.1);
}

/// A panel beside a plane takes the plane's direction: the plane stays.
#[test]
fn a_panel_bends_to_the_plane_beside_it() {
    let flat = surface_patch(
        &Surface::Plane(Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
        }),
        [-30.0, 0.0],
        [0.0, 40.0],
    )
    .unwrap();
    let leaning = panel(0.0, 30.0, 0.0, 0.8f64.to_radians().tan(), 0.0);
    let made = heal_with(&[&flat, &leaning], &spec(Continuity::Tangent)).unwrap();
    let s = &made.joined.body;
    assert!(matches!(s.faces[0].surface, Surface::Plane(_)));
    assert!(made.report.closed.is_empty(), "no gap to begin with");
    assert_eq!(made.report.smoothed.len(), 1, "{:?}", made.report);
    assert!(crease(s) < 0.05, "{}", crease(s));
}

/// Four panels round one point: every edge crosses another that is smoothed
/// too, so the bends fade out towards the point. The edges are tangent away
/// from it and keep their small angle at it, which the report says.
#[test]
fn four_panels_round_a_point_are_smoothed_away_from_it() {
    let tilt = 0.4f64.to_radians().tan();
    let quarter = |sx: f64, sy: f64| {
        let row = |x: f64| {
            let c = BsplineCurve::bezier(
                (0..4)
                    .map(|k| {
                        let y = sy * 10.0 * f64::from(k);
                        let z = -tilt * (x + y.abs()) + 0.002 * x * x;
                        DVec3::new(sx * x, y, z)
                    })
                    .collect(),
                None,
            )
            .unwrap();
            let dom = c.domain();
            SectionInput {
                chain: chain(&[(Curve::Bspline(Arc::new(c)), dom)]).unwrap(),
                closing: None,
                reversed: false,
            }
        };
        multi_sections(&[row(0.0), row(15.0), row(30.0)], Coupling::Ratio).unwrap()
    };
    let parts = [
        quarter(1.0, 1.0),
        quarter(-1.0, 1.0),
        quarter(-1.0, -1.0),
        quarter(1.0, -1.0),
    ];
    let refs: Vec<&Solid> = parts.iter().collect();
    let made = heal_with(&refs, &spec(Continuity::Tangent)).unwrap();
    let s = &made.joined.body;
    assert_eq!(check_sheet(s), Ok(()));
    eprintln!("{:?}", made.report);
    assert_eq!(made.report.smoothed.len() + made.report.left.len(), 4);
    assert!(crease(s) < 0.8 + 1e-3, "never worse than before");
    for c in &made.report.left {
        assert!(c.after <= c.before + 1e-6, "{c:?}");
        let [f, g] = s.edge_faces(c.edge)[..] else {
            panic!("two faces");
        };
        let edge = &s.edges[c.edge];
        for k in 3..=7 {
            let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * f64::from(k) / 10.0);
            let n = |f: usize| {
                let face = &s.faces[f];
                face.normal(face.surface.project(p)).normalize()
            };
            let a = n(f).angle_between(n(g)).to_degrees();
            assert!(a < 0.05, "tangent in the middle: {a}");
        }
    }
}

/// A frozen wall keeps its place; the other comes the whole way.
#[test]
fn a_frozen_element_does_not_move() {
    let (a, b) = (
        panel(0.0, 30.0, 0.0, 0.0, 2.0),
        panel(30.0, 60.0, 0.03, 0.0, 2.0),
    );
    for frozen in [0, 1] {
        let spec = HealSpec {
            frozen: vec![frozen],
            ..spec(Continuity::Tangent)
        };
        let made = heal_with(&[&a, &b], &spec).unwrap();
        let old = [&a, &b][frozen];
        for (f, &(k, g)) in made.joined.faces.iter().enumerate() {
            if k == frozen {
                assert_eq!(made.joined.body.faces[f].surface, old.faces[g].surface);
            }
        }
        assert!(made.report.moved > 0.02 && made.report.moved < 0.15);
    }
    let both = HealSpec {
        frozen: vec![0, 1],
        ..spec(Continuity::Point)
    };
    assert!(heal_with(&[&a, &b], &both).is_err());
}

/// A gap wider than the merging distance is left and named.
#[test]
fn a_gap_left_open_is_reported() {
    let (a, b, c) = (
        panel(0.0, 30.0, 0.0, 0.0, 2.0),
        panel(30.0, 60.0, 0.0, 0.0, 2.0),
        panel(60.2, 90.0, 0.0, 0.0, 2.0),
    );
    let made = heal_with(&[&a, &b, &c], &spec(Continuity::Point));
    match made {
        Ok(made) => {
            assert_eq!(made.report.open.len(), 2, "both sides of the gap");
            assert!((made.report.open[0].gap - 0.2).abs() < 1e-3);
        }
        Err(e) => assert!(matches!(e, JoinError::Gap { .. }), "{e}"),
    }
}
