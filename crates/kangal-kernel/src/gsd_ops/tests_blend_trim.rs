// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blends that trim their supports.

use super::*;
use crate::bspline::{coons, BsplineCurve};
use crate::check::check_sheet;
use crate::gsd_surface::{grid_sheet, AngleLaw, Chain};
use crate::measure::face_properties;
use std::f64::consts::PI;

/// The rectangle at height `z`.
fn flat([x0, x1]: [f64; 2], [y0, y1]: [f64; 2], z: f64) -> Solid {
    let line = |x: f64, y: f64, u: f64, v: f64| {
        let ends = [DVec3::new(x, y, z), DVec3::new(u, v, z)];
        BsplineCurve::line_segment(ends[0], ends[1], 0.0, 1.0).unwrap()
    };
    let patch = coons(
        &line(x0, y0, x1, y0),
        &line(x0, y1, x1, y1),
        &line(x0, y0, x0, y1),
        &line(x1, y0, x1, y1),
    );
    grid_sheet(&[vec![patch.unwrap()]], false, false).unwrap()
}

fn area(s: &Solid) -> f64 {
    (0..s.faces.len())
        .map(|f| face_properties(s, f).unwrap().area)
        .sum()
}

fn across(x: [f64; 2], y: f64, z: f64) -> Chain {
    let (a, b) = (DVec3::new(x[0], y, z), DVec3::new(x[1], y, z));
    Chain {
        curves: vec![BsplineCurve::line_segment(a, b, 0.0, 1.0).unwrap()],
        closed: false,
    }
}

fn ring(r: f64, z: f64) -> Chain {
    let turn = [0.0, 2.0 * PI];
    let at = DVec3::new(0.0, 0.0, z);
    let c = BsplineCurve::circle_arc(at, DVec3::X, DVec3::Y, r, turn[0], turn[1]);
    Chain {
        curves: vec![c.unwrap()],
        closed: true,
    }
}

fn side<'a>(curve: &'a Chain, support: &'a Solid) -> BlendSide<'a> {
    BlendSide {
        curve,
        support: Some(support),
        continuity: Continuity::Tangent,
        tension: 1.0,
        tension_end: None,
        flip: false,
        closing: None,
        form: Default::default(),
    }
}

/// The end of the cross curve that leaves `from`, on the other curve.
fn across_from(s: &Solid, from: DVec3) -> DVec3 {
    (s.faces.iter())
        .map(|f| {
            let uv = f.surface.closest(from).0;
            let v = f.surface.domain().v[1];
            (
                f.surface.eval(uv).distance(from),
                f.surface.eval(DVec2::new(uv.x, v)),
            )
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap()
        .1
}

/// A side with no support.
fn plain(curve: &Chain) -> BlendSide<'_> {
    BlendSide {
        curve,
        support: None,
        continuity: Continuity::Point,
        tension: 1.0,
        tension_end: None,
        flip: false,
        closing: None,
        form: Default::default(),
    }
}

#[test]
fn coupled_points_lie_on_one_cross_curve() {
    // Two straight edges, 60 long: a third of one with two thirds of the
    // other, whichever way the second runs.
    for x in [[0.0, 60.0], [60.0, 0.0]] {
        let (a, b) = (across([0.0, 60.0], 0.0, 0.0), across(x, 30.0, 10.0));
        let pair = [DVec3::new(20.0, 0.0, 0.0), DVec3::new(40.0, 30.0, 10.0)];
        let spec = BlendSpec::Points(vec![pair]);
        let s = blend([&plain(&a), &plain(&b)], spec).unwrap();
        let end = across_from(&s, pair[0]);
        println!("coupled {end}");
        assert!(end.distance(pair[1]) < 1e-3, "{end}");
        assert_eq!(s.faces.len(), 1);
        // Pairs that cross are refused by their place.
        let far = [DVec3::new(50.0, 0.0, 0.0), DVec3::new(5.0, 30.0, 10.0)];
        let near = [DVec3::new(10.0, 0.0, 0.0), DVec3::new(20.0, 30.0, 10.0)];
        let spec = BlendSpec::Points(vec![near, pair, far]);
        assert_eq!(
            blend([&plain(&a), &plain(&b)], spec),
            Err(BlendError::Coupling { pair: 2 })
        );
    }
    // Two rings: the first pair is where they start, the second turns the
    // surface by another 30 degrees.
    let (a, b) = (ring(30.0, 0.0), ring(20.0, 40.0));
    let at = |r: f64, z: f64, deg: f64| (DVec2::from_angle(deg.to_radians()) * r).extend(z);
    let pairs = [(40.0, 50.0), (200.0, 240.0)];
    let pairs = pairs.map(|(u, v)| [at(30.0, 0.0, u), at(20.0, 40.0, v)]);
    let spec = BlendSpec::Points(pairs.to_vec());
    let s = blend([&plain(&a), &plain(&b)], spec).unwrap();
    for [p, q] in pairs {
        let end = across_from(&s, p);
        println!("round {end} for {q}");
        assert!(end.distance(q) < 1e-3, "{end} for {q}");
    }
}

#[test]
fn a_blend_between_two_terraces_takes_their_edges_off() {
    let low = flat([0.0, 40.0], [0.0, 40.0], 0.0);
    let high = flat([0.0, 40.0], [30.0, 70.0], 15.0);
    let (a, b) = (
        across([0.0, 40.0], 30.0, 0.0),
        across([0.0, 40.0], 45.0, 15.0),
    );
    let (one, two) = (side(&a, &low), side(&b, &high));
    let t = blend_trimmed([&one, &two], BlendSpec::Ratio, [true, true]).unwrap();
    check_sheet(&t.joined).unwrap();
    assert_eq!(t.joined.faces.len(), 3);
    for from in [
        BlendFace::Blend(0),
        BlendFace::Support { side: 0, face: 0 },
        BlendFace::Support { side: 1, face: 0 },
    ] {
        assert!(t.faces.contains(&from), "{:?}", t.faces);
    }
    let left: Vec<f64> = t.supports.iter().flatten().map(area).collect();
    assert!((left[0] - 1200.0).abs() < 1e-3 && (left[1] - 1000.0).abs() < 1e-3);
    // Only one of them.
    let t = blend_trimmed([&one, &two], BlendSpec::Ratio, [false, true]).unwrap();
    assert!(t.supports[0].is_none());
    assert_eq!(t.joined.faces.len(), 2);
    assert!(!t.faces.contains(&BlendFace::Support { side: 0, face: 0 }));
}

#[test]
fn a_blend_round_a_hole_takes_the_discs_out() {
    let low = flat([-30.0, 30.0], [-30.0, 30.0], 0.0);
    let high = flat([-30.0, 30.0], [-30.0, 30.0], 12.0);
    let (a, b) = (ring(10.0, 0.0), ring(6.0, 12.0));
    let (one, two) = (side(&a, &low), side(&b, &high));
    let t = blend_trimmed([&one, &two], BlendSpec::Ratio, [true, true]).unwrap();
    check_sheet(&t.joined).unwrap();
    // The plate with a hole, and the lid of the hat.
    let left: Vec<f64> = t.supports.iter().flatten().map(area).collect();
    assert!((left[0] - (3600.0 - PI * 100.0)).abs() < 1e-3, "{left:?}");
    assert!((left[1] - PI * 36.0).abs() < 1e-3, "{left:?}");
}

#[test]
fn a_curve_that_ends_inside_its_support_does_not_part_it() {
    let low = flat([0.0, 40.0], [0.0, 40.0], 0.0);
    let high = flat([0.0, 40.0], [45.0, 70.0], 15.0);
    let (a, b) = (
        across([10.0, 40.0], 30.0, 0.0),
        across([0.0, 40.0], 45.0, 15.0),
    );
    let (one, two) = (side(&a, &low), side(&b, &high));
    let refused = blend_trimmed([&one, &two], BlendSpec::Ratio, [true, false]);
    let Err(TrimError::Cut { side: 0, error }) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(error, CutAlongError::EndsInside);
    // The other runs along the border of its support: nothing to take off.
    let t = blend_trimmed([&one, &two], BlendSpec::Ratio, [false, true]).unwrap();
    assert_eq!(t.supports[1].as_ref(), Some(&high));
}

#[test]
fn the_tension_of_a_blend_changes_along_its_edge() {
    let (a, b) = (
        across([0.0, 60.0], 0.0, 0.0),
        across([0.0, 60.0], 30.0, 10.0),
    );
    let (low, high) = (
        flat([0.0, 60.0], [-10.0, 0.0], 0.0),
        flat([0.0, 60.0], [30.0, 40.0], 10.0),
    );
    // The height 8 from the lower edge, near either end.
    let heights = |end: Option<(f64, AngleLaw)>| {
        let first = BlendSide {
            tension: 0.5,
            tension_end: end,
            ..side(&a, &low)
        };
        let s = blend([&first, &side(&b, &high)], BlendSpec::Ratio).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        [2.0, 58.0].map(|x| {
            let at = DVec2::new(x, 8.0);
            let d = s.faces[0].surface.domain();
            (0..=200)
                .flat_map(|i| (0..=200).map(move |j| (f64::from(i) / 200.0, f64::from(j) / 200.0)))
                .map(|(i, j)| {
                    let u = d.u[0] + (d.u[1] - d.u[0]) * i;
                    let v = d.v[0] + (d.v[1] - d.v[0]) * j;
                    s.faces[0].surface.eval(DVec2::new(u, v))
                })
                .min_by(|p, q| {
                    let off = |p: &DVec3| p.truncate().distance(at);
                    off(p).total_cmp(&off(q))
                })
                .unwrap()
                .z
        })
    };
    let same = heights(None);
    let rising = heights(Some((2.0, AngleLaw::Linear)));
    println!("heights with one tension {same:?}, with a rising one {rising:?}");
    assert!((same[0] - same[1]).abs() < 0.05);
    assert!(rising[1] < rising[0] - 0.3);
    let bad = BlendSide {
        tension_end: Some((0.0, AngleLaw::SType)),
        ..side(&a, &low)
    };
    assert!(matches!(
        blend([&bad, &side(&b, &high)], BlendSpec::Ratio),
        Err(BlendError::BadValue(_))
    ));
}
