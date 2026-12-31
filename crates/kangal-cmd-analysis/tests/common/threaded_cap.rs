// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cap with a thread cut into its bore: a thin helical face, which a mesh
//! has to follow through several turns.

use glam::{DVec2, DVec3};
use kangal_kernel::boolean::subtract;
use kangal_kernel::brep::Solid;
use kangal_kernel::bspline::{BsplineCurve, Interpolation};
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::primitive::make_cylinder;
use kangal_kernel::profile::{find_loops, regions, Curve2};
use kangal_kernel::rib::{sweep, CenterCurve, Control, PathSeg, SweepSpec};
use std::f64::consts::TAU;
use std::sync::Arc;

const BORE: f64 = 14.0;
const PITCH: f64 = 3.0;
/// Height of the thread along the axis: it runs out below the opening.
const HEIGHT: f64 = 10.5;
/// Points of the helix in a turn, as the Helix command takes them.
const PER_TURN: f64 = 48.0;

/// A cup of outer radius 18 and height 20, open at the top, with 3.5 turns
/// of a trapezoidal thread 1.2 deep in its bore.
pub fn threaded_cap() -> Solid {
    let at = |z: f64| Frame::new(DVec3::Z * z, DVec3::Z, DVec3::X).unwrap();
    let body = make_cylinder(&at(0.0), 18.0, 20.0).unwrap();
    let bore = make_cylinder(&at(4.0), BORE, 20.0).unwrap();
    cut(&cut(&body, &bore), &groove())
}

fn cut(a: &Solid, b: &Solid) -> Solid {
    let made = subtract(a, b).unwrap();
    made.solid().expect("one solid").clone()
}

/// The groove of the thread: a trapezoid along a helix.
fn groove() -> Solid {
    let start = BORE - 0.5;
    let at = |t: f64| {
        let a = TAU * t / PITCH;
        DVec3::new(start * a.cos(), start * a.sin(), 6.0 + t)
    };
    let slope = |t: f64| (at(t + 1e-5) - at(t - 1e-5)) / 2e-5;
    let n = (HEIGHT / PITCH * PER_TURN).ceil() as usize;
    let points: Vec<DVec3> = (0..=n).map(|k| at(HEIGHT * k as f64 / n as f64)).collect();
    let ends = Interpolation {
        start_tangent: Some(slope(0.0)),
        end_tangent: Some(slope(HEIGHT)),
        ..Default::default()
    };
    let helix = BsplineCurve::interpolate(&points, &ends).unwrap();
    let (inner, outer) = (start, BORE + 1.2);
    let profile = [[inner, 5.0], [outer, 5.55], [outer, 6.45], [inner, 7.0]].map(DVec2::from);
    let side = |i: usize| Curve2::Line {
        a: profile[i],
        b: profile[(i + 1) % 4],
    };
    let sides: Vec<Curve2> = (0..4).map(side).collect();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let path = CenterCurve {
        segs: vec![PathSeg::Curve(Arc::new(helix))],
        closed: false,
    };
    let along = SweepSpec::new(Control::Pulling(DVec3::Z));
    let made = sweep(&plane, &regions(&find_loops(&sides, 1e-9)), &path, &along);
    made.unwrap().solid
}
