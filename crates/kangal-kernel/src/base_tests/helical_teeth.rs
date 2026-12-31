// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rings with many helical teeth, tooth by tooth: teeth united with a rim whose
//! bore runs through the corners of their flanks, spaces cut from a ring whose
//! bore they reach, and teeth that end in the plane of a shoulder.

use crate::boolean::{boolean, Operation};
use crate::brep::{Face, Solid};
use crate::check::check_solid;
use crate::deform::{deformed, Axis, Deformation};
use crate::geom::Plane;
use crate::measure::solid_properties;
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use crate::revolve::revolve;
use crate::surface::Surface;
use crate::transform::Transform;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

const TEETH: usize = 93;
/// Enough of them for neighbours to meet on both sides.
const SOME: usize = 12;
const WIDTH: f64 = 24.0;
/// The bore the inward teeth stand on, and the one the spaces are cut from.
const ROOT: f64 = 76.10139963019486;
const TIP: f64 = 72.72639963019486;
const OUTSIDE: f64 = 82.10139963019486;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn plane(z: f64) -> Plane {
    Plane {
        origin: DVec3::Z * z,
        x: DVec3::X,
        y: DVec3::Y,
    }
}

/// A body `height` high on the plane `z`: a flank as a spline, the points
/// `outer` between the flanks, the flank mirrored, the points `inner`; turned
/// by `angle` over the height from `z`.
fn helical(
    flank: &[DVec2],
    [outer, inner]: [&[DVec2]; 2],
    [z, height]: [f64; 2],
    angle: f64,
) -> Solid {
    let other: Vec<DVec2> = flank.iter().rev().map(|p| v(p.x, -p.y)).collect();
    let spline = |points: &[DVec2]| Curve2::Spline {
        points: points.to_vec(),
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let lines = |from: DVec2, by: &[DVec2], to: DVec2| -> Vec<Curve2> {
        let run: Vec<DVec2> = [&[from], by, &[to]].concat();
        run.windows(2)
            .map(|w| Curve2::Line { a: w[0], b: w[1] })
            .collect()
    };
    let last = flank.len() - 1;
    let mut outline = vec![spline(flank)];
    outline.extend(lines(flank[last], outer, other[0]));
    outline.push(spline(&other));
    outline.extend(lines(other[last], inner, flank[0]));
    let regions = regions(&find_loops(&outline, 1e-9));
    let straight = prism(&plane(z), &regions, 0.0, height).0;
    let axis = Axis::new(DVec3::Z * z, DVec3::Z * (z + height), DVec3::ZERO).unwrap();
    deformed(&straight, &Deformation::Twist { axis, angle }).unwrap()
}

/// A tooth that points inward, its flanks starting on the bore `ROOT`.
fn inward_tooth() -> Solid {
    let flank = [
        v(72.72330536806503, -0.6708647508790123),
        v(73.13837426080234, -0.8134269225049788),
        v(73.74464370233244, -1.0372234291286682),
        v(74.45196860974403, -1.3207200069161433),
        v(75.23324142405146, -1.660794512790677),
        v(76.07359127859897, -2.0571182881143666),
    ];
    let h = v(77.07322586677039, 2.0841495687230105);
    helical(
        &flank,
        [&[v(h.x, -h.y), h], &[v(TIP, 0.0)]],
        [0.0, WIDTH],
        0.11768435039162796,
    )
}

/// The space between two teeth, longer than the ring at both ends.
fn space() -> Solid {
    let flank = [
        v(72.70447394401246, -1.7856852172821065),
        v(73.12412095119339, -1.6572229743428557),
        v(73.7376030454758, -1.4540303757939412),
        v(74.45409927125374, -1.1945848271561177),
        v(75.2464120869466, -0.8810911557518728),
        v(76.09966800969944, -0.513375581956013),
    ];
    let q = v(71.70477542581679, 1.7611317507780295);
    let made = helical(
        &flank,
        [&[v(ROOT, 0.0)], &[q, v(q.x, -q.y)]],
        [-1.0, WIDTH + 2.0],
        -0.1274913795909303,
    );
    made.transformed(&about_z(0.004903514599651165))
}

fn about_z(angle: f64) -> Transform {
    Transform::rotation(DVec3::ZERO, DVec3::Z, angle).unwrap()
}

fn turned(outline: &[DVec2]) -> Solid {
    let n = outline.len();
    let curves: Vec<Curve2> = (0..n)
        .map(|k| Curve2::Line {
            a: outline[k],
            b: outline[(k + 1) % n],
        })
        .collect();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let regions = regions(&find_loops(&curves, 1e-9));
    revolve(&plane, &regions, DVec2::ZERO, DVec2::Y, TAU)
        .unwrap()
        .0
}

fn ring(inside: f64) -> Solid {
    turned(&[
        v(inside, 0.0),
        v(OUTSIDE, 0.0),
        v(OUTSIDE, WIDTH),
        v(inside, WIDTH),
    ])
}

fn volume(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

/// `tool` in the first `count` of `places` round the axis, one after the other.
/// Every step changes the volume by as much as the first.
fn all_round(operation: Operation, body: Solid, tool: &Solid, [count, places]: [usize; 2]) {
    let mut body = body;
    let start = volume(&body);
    let mut step = 0.0;
    for k in 0..count {
        let t = tool.transformed(&about_z(k as f64 * TAU / places as f64));
        let made = boolean(operation, &body, &t).unwrap_or_else(|e| panic!("tool {k}: {e} {e:?}"));
        body = made.solid().expect("something is left").clone();
        if k == 0 {
            step = volume(&body) - start;
        }
    }
    assert_eq!(check_solid(&body), Ok(()));
    assert_eq!(body.lumps.len(), 1);
    let got = volume(&body) - start;
    let want = step * count as f64;
    assert!((got - want).abs() <= 1e-4 * want.abs(), "{got} for {want}");
}

/// The ends of a twisted tooth are planes, as those of the rim are: they join
/// to one face.
#[test]
fn a_twisted_tooth_keeps_flat_ends() {
    let tooth = inward_tooth();
    let flat = |f: &&Face| matches!(f.surface, Surface::Plane(_));
    let ends: Vec<_> = tooth.faces.iter().filter(flat).collect();
    assert_eq!(ends.len(), 2);
    let made = boolean(Operation::Unite, &ring(ROOT), &tooth).unwrap();
    let flat = made.solid().unwrap().faces.iter().filter(flat).count();
    assert_eq!(flat, 2);
}

#[test]
fn inward_teeth_are_united_with_their_rim() {
    all_round(Operation::Unite, ring(ROOT), &inward_tooth(), [SOME, TEETH]);
}

#[test]
fn the_spaces_of_a_ring_are_cut_one_after_the_other() {
    all_round(Operation::Subtract, ring(TIP), &space(), [SOME, TEETH]);
}

/// Teeth that end in the plane of the shoulder the shaft steps down at, or a
/// little before it; their feet stand on the edge of the shoulder.
#[test]
fn teeth_end_at_a_shoulder() {
    let flank = [
        v(21.54032668932388, -1.524407145345062),
        v(21.919400300849915, -1.501931054646941),
        v(22.477822253991846, -1.4017781936213531),
        v(23.133071867085416, -1.2167032218362708),
        v(23.858875074711218, -0.9417285784426465),
        v(24.63922976517019, -0.571921888161025),
    ];
    let q = v(20.220294322138994, 1.4309885634615873);
    let tooth = helical(
        &flank,
        [&[v(24.645866551351087, 0.0)], &[q, v(q.x, -q.y)]],
        [142.0, 24.0],
        -0.3774015374628069,
    );
    let foot = 21.2709;
    for shoulder in [165.95, 166.0, 166.05] {
        let shaft = turned(&[
            v(4.0, 130.0),
            v(13.0, 130.0),
            v(13.0, 141.5),
            v(foot, 142.0),
            v(foot, shoulder),
            v(9.0, shoulder),
            v(9.0, 182.0),
            v(4.0, 182.0),
        ]);
        all_round(Operation::Unite, shaft, &tooth, [4, 29]);
    }
}
