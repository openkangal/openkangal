// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the fill with a continuity per side, and the body of a hair
//! dryer from lofts and fills (docs/design/gsd-depth.md §2, §6). Continuity is
//! measured on the finished faces along the whole shared edges.

use super::tests_depth::{angle, arc, frame, line, off, open, round, section, wall};
use super::*;
use crate::body::surface_patch;
use crate::check::{check_sheet, check_solid};
use crate::gsd_ops::{normal_curvature, support_normal, Continuity};
use crate::sew::{join, JoinOptions};
use crate::surface::Sphere;
use std::f64::consts::{PI, TAU};

/// A side on every face of `support`.
fn on(support: &Solid, continuity: Continuity) -> FillSide {
    FillSide {
        continuity,
        faces: (0..support.faces.len())
            .map(|f| SupportFace::of(support, f))
            .collect(),
    }
}

/// The curvatures of two sheets at `p` in the direction `w`, the second's
/// normal turned to the first's.
fn bends(a: &Solid, b: &Solid, p: DVec3, w: DVec3) -> (f64, f64) {
    let (n, _, f, uv) = support_normal(a, p).unwrap();
    let (m, _, g, st) = support_normal(b, p).unwrap();
    let m = if m.dot(n) < 0.0 { -m } else { m };
    (
        normal_curvature(&a.faces[f].surface, uv, n, w).unwrap(),
        normal_curvature(&b.faces[g].surface, st, m, w).unwrap(),
    )
}

fn rim(r: f64, z: f64, pieces: usize) -> Chain {
    let step = TAU / pieces as f64;
    round(
        (0..pieces)
            .map(|k| {
                arc(
                    DVec3::new(0.0, 0.0, z),
                    DVec3::X,
                    DVec3::Y,
                    r,
                    step * k as f64,
                    step * (k as f64 + 1.0),
                )
            })
            .collect(),
    )
}

#[test]
fn a_smooth_rim_is_domed_tangent_and_curvature_continuous_all_round() {
    let tube = wall(20.0, -30.0, 10.0);
    for pieces in [1, 3] {
        for continuity in [Continuity::Tangent, Continuity::Curvature] {
            let sides = vec![on(&tube, continuity); pieces];
            let made = fill_sides(&rim(20.0, 10.0, pieces), &sides, None, false).unwrap();
            let s = &made.sheet;
            assert_eq!(check_sheet(s), Ok(()));
            let (mut worst, mut bend): (f64, f64) = (0.0, 0.0);
            for k in 0..360 {
                let a = f64::from(k).to_radians();
                let p = DVec3::new(20.0 * a.cos(), 20.0 * a.sin(), 10.0);
                assert!(off(s, p) < 1e-6);
                worst = worst.max(angle(s, &tube, p));
                let (x, y) = bends(s, &tube, p, DVec3::Z);
                bend = bend.max((x - y).abs());
            }
            eprintln!(
                "{pieces} {continuity:?}: {:.2e} deg, {bend:.2e} /mm",
                worst.to_degrees()
            );
            assert!(worst.to_degrees() < 0.05, "{} degrees", worst.to_degrees());
            if continuity == Continuity::Curvature {
                // The wall is straight that way; a dome of 20 bends by 0.05.
                assert!(bend < 1e-3, "{bend}");
            }
            let top = off(s, DVec3::new(0.0, 0.0, 10.0));
            assert!(top > 4.0, "a dome, not a lid: {top}");
            // What the fill says it reached is what was measured.
            for r in &made.sides {
                assert!(r.angle.to_degrees() < 0.05 && r.distance < 1e-6);
            }
        }
    }
}

/// Position only on part of the rim: tangent where asked for, up to the ends
/// of that part.
#[test]
fn a_smooth_rim_follows_a_support_on_one_side_only() {
    let tube = wall(20.0, -30.0, 10.0);
    let sides = vec![
        on(&tube, Continuity::Tangent),
        FillSide::default(),
        on(&tube, Continuity::Tangent),
        FillSide::default(),
    ];
    let made = fill_sides(&rim(20.0, 10.0, 4), &sides, None, false).unwrap();
    assert_eq!(check_sheet(&made.sheet), Ok(()));
    for k in [0, 2] {
        assert!(
            made.sides[k].angle.to_degrees() < 0.05,
            "{:?}",
            made.sides[k]
        );
    }
}

/// The square, triangular and five-sided openings of a ball, whose own
/// surface continues over them: tangent on every side up to the corners.
#[test]
fn openings_of_a_ball_with_three_four_and_five_corners_are_closed_smoothly() {
    let r = 30.0;
    let ball = surface_patch(
        &Surface::Sphere(Sphere {
            frame: frame(),
            radius: r,
        }),
        [0.0, TAU],
        [-1.2, 1.2],
    )
    .unwrap();
    for n in [3usize, 4, 5] {
        // Great circle arcs between corners round the x axis.
        let corner = |k: usize| {
            let a = TAU * (k % n) as f64 / n as f64;
            DVec3::new(0.85, 0.5267827 * a.cos(), 0.5267827 * a.sin()).normalize()
        };
        let boundary = round(
            (0..n)
                .map(|k| {
                    let (a, b) = (corner(k), corner(k + 1));
                    let y = (b - a * a.dot(b)).normalize();
                    arc(DVec3::ZERO, a, y, r, 0.0, a.angle_between(b))
                })
                .collect(),
        );
        // The ball is a face all round: which side its material lies on is
        // told by nothing but the way in.
        let side = |continuity| FillSide {
            continuity,
            faces: vec![SupportFace {
                surface: ball.faces[0].surface.clone(),
                edges: Vec::new(),
            }],
        };
        for continuity in [Continuity::Tangent, Continuity::Curvature] {
            let made = fill_sides(&boundary, &vec![side(continuity); n], None, false).unwrap();
            let s = &made.sheet;
            assert_eq!(check_sheet(s), Ok(()));
            assert_eq!(s.faces.len(), if n == 4 { 1 } else { n });
            let mut worst: f64 = 0.0;
            for c in &boundary.curves {
                let [a, b] = c.domain();
                for i in 1..100 {
                    let p = c.eval(a + (b - a) * f64::from(i) / 100.0);
                    assert!(off(s, p) < 1e-6);
                    worst = worst.max(angle(s, &ball, p));
                }
            }
            let bend = made.sides.iter().map(|x| x.curvature).fold(0.0, f64::max);
            eprintln!(
                "{n} corners {continuity:?}: {:.2e} deg, {bend:.2e} /mm",
                worst.to_degrees()
            );
            assert!(worst.to_degrees() < 0.05, "{n}: {}", worst.to_degrees());
            // The ball itself comes back, nearly (sagitta 4.5): between the
            // sides the shape is the fill's own.
            let far = super::tests_depth::inside(s, 8)
                .iter()
                .map(|p| (p.length() - r).abs())
                .fold(0.0, f64::max);
            eprintln!("{n} corners {continuity:?}: {far:.3} off the ball");
            assert!(
                far < if n == 5 { 2.5 } else { 1.0 },
                "{n} corners: {far} off the ball"
            );
        }
    }
}

#[test]
fn a_tangent_fill_passes_a_point_exactly() {
    let tube = wall(20.0, -30.0, 10.0);
    let p = DVec3::new(4.0, -3.0, 22.0);
    let sides = vec![on(&tube, Continuity::Tangent)];
    let made = fill_sides(&rim(20.0, 10.0, 1), &sides, Some(p), false).unwrap();
    assert_eq!(check_sheet(&made.sheet), Ok(()));
    assert!(off(&made.sheet, p) < 1e-6, "{}", off(&made.sheet, p));
    assert!(made.sides[0].angle.to_degrees() < 0.05);
}

/// A half round opening: two corners. Tangent is the one patch, curvature is
/// refused with its reason.
#[test]
fn two_corners_take_the_one_patch_and_refuse_curvature() {
    let boundary = round(vec![
        arc(DVec3::ZERO, DVec3::X, DVec3::Y, 10.0, 0.0, PI),
        line(DVec3::new(-10.0, 0.0, 0.0), DVec3::new(10.0, 0.0, 0.0)),
    ]);
    let flat = surface_patch(
        &Surface::Plane(Plane {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
        }),
        [-20.0, 20.0],
        [-20.0, 20.0],
    )
    .unwrap();
    let sides = |c| vec![on(&flat, c); 2];
    let p = Some(DVec3::new(0.0, 4.0, 2.0));
    let made = fill_sides(&boundary, &sides(Continuity::Tangent), p, false).unwrap();
    assert_eq!(check_sheet(&made.sheet), Ok(()));
    assert_eq!(
        fill_sides(&boundary, &sides(Continuity::Curvature), p, false).err(),
        Some(SurfError::FillCorners)
    );
}

/// An ellipse in the plane square to `t` at `o`, `r` wide along y.
fn oval(o: DVec3, t: DVec3, y: f64, x: f64) -> Chain {
    let side = DVec3::Y.cross(t).normalize();
    let n = 64;
    let pts: Vec<DVec3> = (0..n)
        .map(|k| {
            let a = TAU * f64::from(k) / f64::from(n);
            o + side * (x * a.cos()) + DVec3::Y * (y * a.sin())
        })
        .collect();
    let c = BsplineCurve::interpolate(
        &pts,
        &Interpolation {
            closed: true,
            ..Default::default()
        },
    )
    .unwrap()
    .to_clamped();
    round(vec![c])
}

/// The housing of a hair dryer: five oval sections along a bent spine, the
/// rear closed by a fill tangent all round, the nozzle by a flat one; joined
/// and closed into a solid.
#[test]
fn a_hair_dryer_housing_is_lofted_filled_joined_and_closed() {
    let spine = BsplineCurve::interpolate(
        &[
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(35.0, 0.0, 1.0),
            DVec3::new(80.0, 0.0, 6.0),
            DVec3::new(120.0, 0.0, 14.0),
            DVec3::new(165.0, 0.0, 26.0),
        ],
        &Interpolation {
            start_tangent: Some(DVec3::X),
            ..Default::default()
        },
    )
    .unwrap();
    let [a, b] = spine.domain();
    let sizes = [
        (0.0, 34.0, 36.0),
        (0.22, 37.0, 39.0),
        (0.5, 33.0, 34.0),
        (0.75, 25.0, 25.0),
        (1.0, 21.0, 20.0),
    ];
    let sections: Vec<SectionInput> = sizes
        .iter()
        .map(|&(x, y, z)| {
            let t = a + (b - a) * x;
            section(oval(spine.eval(t), spine.d1(t).normalize(), y, z))
        })
        .collect();
    // The ovals' areas along the spine.
    let tube: f64 = sizes
        .windows(2)
        .map(|w| {
            let area = PI * 0.5 * (w[0].1 * w[0].2 + w[1].1 * w[1].2);
            area * spine.length_between(a + (b - a) * w[0].0, a + (b - a) * w[1].0, 1e-6)
        })
        .sum();
    let dome = 2.0 / 3.0 * PI * sizes[0].1 * sizes[0].2 * sizes[0].2;
    let opts = MultiOptions {
        spine: Some(open(vec![spine.clone()])),
        ..MultiOptions::default()
    };
    let clock = std::time::Instant::now();
    let lap = |what: &str| eprintln!("housing {what}: {:.1} s", clock.elapsed().as_secs_f64());
    let barrel = multi_sections_with(&sections, Coupling::Ratio, &opts).unwrap();
    lap("barrel");
    assert_eq!(check_sheet(&barrel), Ok(()));
    let rear = &sections[0].chain;
    for continuity in [Continuity::Tangent, Continuity::Curvature] {
        let cap = fill_sides(rear, &[on(&barrel, continuity)], None, false).unwrap();
        assert_eq!(check_sheet(&cap.sheet), Ok(()));
        lap("cap");
        let front = fill(&sections[4].chain).unwrap();
        let shell = join(&[&barrel, &cap.sheet, &front], &JoinOptions::default()).unwrap();
        assert!(shell.closed, "no free edge is left");
        // Along the shared edge, measured on the joined faces themselves.
        let (mut worst, mut bend): (f64, f64) = (0.0, 0.0);
        let c = &rear.curves[0];
        let [s, e] = c.domain();
        for k in 0..240 {
            let x = s + (e - s) * (f64::from(k) + 0.5) / 240.0;
            let p = c.eval(x);
            worst = worst.max(angle(&barrel, &cap.sheet, p));
            let n = support_normal(&barrel, p).unwrap().0;
            let w = n.cross(c.d1(x).normalize()).normalize();
            let (u, v) = bends(&barrel, &cap.sheet, p, w);
            bend = bend.max((u - v).abs());
        }
        eprintln!(
            "housing {continuity:?}: {:.2e} deg, {bend:.2e} /mm",
            worst.to_degrees()
        );
        assert!(worst.to_degrees() < 0.1, "{} degrees", worst.to_degrees());
        if continuity == Continuity::Curvature {
            assert!(bend < 2e-3, "{bend}");
        }
        let solid = crate::surface_solid::close(&shell.body).unwrap().solid;
        assert_eq!(check_solid(&solid), Ok(()));
        lap("joined and closed");
        let v = crate::measure::solid_properties(&solid).unwrap().volume;
        lap("volume");
        // The tube, and behind it at most half an ellipsoid as deep as wide.
        assert!(
            (0.98 * tube..tube + dome).contains(&v),
            "volume {v}, tube {tube}, dome {dome}"
        );
    }
}

/// More tension holds a fill to its support longer: a higher dome, tangent
/// all the same.
#[test]
fn tension_raises_a_dome_and_keeps_its_rim_tangent() {
    let tube = wall(20.0, -30.0, 10.0);
    let middle = DVec3::new(0.0, 0.0, 10.0);
    for pieces in [1, 4] {
        let sides = vec![on(&tube, Continuity::Tangent); pieces];
        let boundary = rim(20.0, 10.0, pieces);
        let heights = [0.5, 1.0, 2.0].map(|t| {
            let made = fill_pulled(&boundary, &sides, &vec![t; pieces], &[], false).unwrap();
            assert_eq!(check_sheet(&made.sheet), Ok(()));
            assert!(made.sides.iter().all(|r| r.angle.to_degrees() < 0.05));
            off(&made.sheet, middle)
        });
        println!("{pieces} curves: heights {heights:?} with tension 0.5, 1 and 2");
        assert!(heights[0] < heights[1] - 1.0 && heights[1] < heights[2] - 1.0);
    }
    // One side of four pulled: still tangent on all of them.
    let sides = vec![on(&tube, Continuity::Tangent); 4];
    let tensions = [2.0, 1.0, 1.0, 1.0];
    let made = fill_pulled(&rim(20.0, 10.0, 4), &sides, &tensions, &[], false).unwrap();
    assert_eq!(check_sheet(&made.sheet), Ok(()));
    for r in &made.sides {
        assert!(r.angle.to_degrees() < 0.05, "{r:?}");
    }
    let far = fill_pulled(&rim(20.0, 10.0, 4), &sides, &[9.0], &[], false);
    assert_eq!(far.err(), Some(SurfError::Tension));
    let patch = fill_pulled(&rim(20.0, 10.0, 4), &sides, &tensions, &[], true);
    assert_eq!(patch.err(), Some(SurfError::FillTension));
}
