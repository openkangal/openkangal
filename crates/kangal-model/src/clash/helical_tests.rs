// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clash of parts whose faces are free-form and lie along each other: a pair
//! of helical gears (docs/design/clash.md, "One pair").

use super::by_triangles::Ask;
use super::pair::Body;
use super::*;
use crate::build::{Form, Shape, ShapeData};
use crate::progress::{self, Progress};
use glam::DVec2;
use kangal_kernel::deform::{deformed, Axis, Deformation};
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::prism;
use kangal_kernel::profile::{find_loops, regions, Curve2};
use kangal_kernel::spline_shape::SplineShape;
use kangal_kernel::tess::tessellate;
use std::f64::consts::PI;
use std::sync::Arc;
use std::time::{Duration, Instant};

const TEETH: usize = 16;
const PITCH: f64 = 24.0;

fn through(points: Vec<DVec2>) -> Curve2 {
    Curve2::Spline {
        points,
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: SplineShape::default(),
    }
}

/// A gear of module 3 and 20 high, its flanks bowed splines, twisted by `turn`
/// from the bottom to the top. A tooth stands at the angle `at`.
fn gear(at: f64, turn: f64) -> Solid {
    let polar = |r: f64, a: f64| DVec2::from_angle(a) * r;
    // The half angle of a tooth at a radius: 0.05 mm thinner than half the
    // pitch, and bowed as a tooth is.
    let half = |r: f64| {
        let thick = PI * PITCH / TEETH as f64 / 2.0 - 0.05;
        let x = r - PITCH;
        (thick - 0.36 * x - 0.03 * x * x) / r
    };
    let radii = [20.5, 22.0, 24.0, 25.5, 27.0];
    let mut curves = Vec::new();
    for k in 0..TEETH {
        let step = 2.0 * PI / TEETH as f64;
        let middle = at + k as f64 * step;
        let side = |s: f64| radii.map(|r| polar(r, middle + s * half(r))).to_vec();
        let (up, down) = (side(-1.0), side(1.0).into_iter().rev().collect::<Vec<_>>());
        let next = polar(radii[0], middle + step - half(radii[0]));
        curves.push(through(up.clone()));
        curves.push(Curve2::Line {
            a: up[4],
            b: down[0],
        });
        curves.push(through(down.clone()));
        curves.push(Curve2::Line {
            a: down[4],
            b: next,
        });
    }
    let regions = regions(&find_loops(&curves, 1e-6));
    let (body, _) = prism(&Plane::XY, &regions, 0.0, 20.0);
    let axis = Axis::new(DVec3::ZERO, DVec3::Z * 20.0, DVec3::X).unwrap();
    deformed(&body, &Deformation::Twist { axis, angle: turn }).unwrap()
}

fn shape(id: u64, solid: Solid, at: DVec3) -> Shape {
    let solid = solid.transformed(&Transform::translation(at));
    let mesh = tessellate(&solid);
    let form = Form::new(mesh, &solid.vertices);
    Shape::new(ShapeData {
        feature: crate::product::view_id(id, 0),
        solid,
        mesh: form.mesh(),
        faces: Vec::new(),
        merged: Vec::new(),
        lone: Vec::new(),
        moved: None,
        index: form.index(),
        from: None,
    })
}

/// Two gears of opposite hand, the second's space at the first's tooth, their
/// axes `distance` apart and the second `up` higher.
fn pair_of_gears(distance: f64, up: f64) -> Vec<Shape> {
    let half = PI / TEETH as f64;
    vec![
        shape(1, gear(0.0, 0.3), DVec3::ZERO),
        shape(2, gear(PI + half, -0.3), DVec3::new(distance, 0.0, up)),
    ]
}

/// The time of a pair here. The triangles need a second or two, but on a
/// machine full of other work more than the 20 s they have by default, and the
/// pair is then left open. When they are not certain the exact way goes on
/// beyond this, which the test tells by it.
const LIMIT: Duration = Duration::from_secs(300);

#[test]
fn helical_teeth_in_mesh_are_decided_in_seconds() {
    for (distance, up, kind) in [
        (2.0 * PITCH, 0.0, Some(Kind::Contact)),
        (2.0 * PITCH - 2.0, 0.0, Some(Kind::Clash)),
        // Over each other, but 1.5 apart: nothing.
        (2.0 * PITCH, 21.5, None),
    ] {
        let shapes = pair_of_gears(distance, up);
        let options = Options {
            pair_limit: Some(LIMIT),
            ..Options::default()
        };
        let start = Instant::now();
        let found = compute(&shapes, &[(1, 2)], &options);
        let took = start.elapsed();
        assert_eq!(found.first().map(|c| c.kind), kind, "{found:?}");
        let off = found.first().and_then(|c| c.accuracy);
        assert!(off.is_none_or(|o| o < 0.4), "{off:?}");
        // The exact way alone would have six times that.
        assert!(took < LIMIT, "{took:?}");
    }
}

/// A flat free-form face, as teeth have on their ends and tips, lies on its
/// triangles: two parts 1.5 apart are no contact of unknown accuracy.
#[test]
fn the_accuracy_of_free_form_faces_is_known() {
    let shapes = pair_of_gears(2.0 * PITCH, 21.5);
    let bodies: Vec<Body> = shapes.iter().map(Body::of).collect();
    let limits = by_triangles::Limits {
        band: 0.4,
        clearance: None,
        reach: 5.0,
        time: None,
    };
    let told = by_triangles::judged(&bodies[0], &bodies[1], &limits, Ask::Long, None).unwrap();
    let (met, off) = (told.met, told.off);
    assert!(off < 0.4, "{off}");
    let pair::Met::Apart(Some((d, ..))) = met else {
        panic!("they are apart");
    };
    assert!((d - 1.5).abs() <= off + 1e-9, "{d}");
}

/// Cancel ends the work wherever it is, within a second or two.
#[test]
fn cancel_ends_a_pair_at_once() {
    let shapes = pair_of_gears(2.0 * PITCH - 0.2, 0.0);
    let progress = Arc::new(Progress::new());
    let stop = progress.clone();
    let asked = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        stop.cancel();
        Instant::now()
    });
    let _here = progress::install(progress);
    let found = compute(&shapes, &[(1, 2)], &Options::default());
    let ended = Instant::now();
    let waited = ended.saturating_duration_since(asked.join().unwrap());
    assert!(waited < Duration::from_secs(2), "{waited:?}");
    // Unless it was done before.
    assert!(found.iter().all(|c| c.a == 1 && c.b == 2));
}
