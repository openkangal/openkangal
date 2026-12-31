// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pipes put to the end of a volute: the pipe's end disc lies in the plane of
//! the volute's end, beside its centre or on it.

use crate::boolean::{unite, BooleanResult};
use crate::brep::Solid;
use crate::bspline::{BsplineCurve, Interpolation};
use crate::check::check_solid_deep;
use crate::curve::Curve;
use crate::geom::Frame;
use crate::measure::solid_properties;
use crate::primitive::make_cylinder;
use glam::DVec3;
use std::sync::Arc;

/// Where the volute ends: the centre of its end disc, the way out of it,
/// and the way away from its axis.
struct End {
    at: DVec3,
    out: DVec3,
    side: DVec3,
}

/// The radius of the volute's end disc.
const MOUTH: f64 = 16.5;

fn volute() -> (Solid, End) {
    let end = 270f64.to_radians();
    let points: Vec<DVec3> = (0..=54)
        .map(|k| {
            let a = end * k as f64 / 54.0;
            let r = 49.0 + 10.0 * a / end;
            DVec3::new(r * a.cos(), r * a.sin(), 6.0)
        })
        .collect();
    let b = BsplineCurve::interpolate(&points, &Interpolation::default()).unwrap();
    let dom = b.domain();
    let path = Curve::Bspline(Arc::new(b));
    let out = path.d1(dom[1]).normalize();
    let end = End {
        at: path.eval(dom[1]),
        out,
        side: out.cross(DVec3::Z),
    };
    let chain = crate::gsd_surface::chain(&[(path, dom)]).unwrap();
    let grown = |t: f64| MOUTH - 10.0 + 10.0 * t;
    let sheet = crate::gsd_surface::sweep_circle_law(&chain, &grown).unwrap();
    (crate::surface_solid::close(&sheet).unwrap().solid, end)
}

fn volume(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

/// The volume of the volute united with a pipe of `radius` from its end
/// plane on, `aside` of its centre, and the pipe's.
fn with_pipe(volute: &Solid, end: &End, aside: f64, radius: f64) -> Result<(f64, f64), String> {
    leaning_pipe(volute, end, [aside, radius, 0.0])
}

/// [`with_pipe`] with the pipe's axis `lean` (radians) off the way out.
fn leaning_pipe(
    volute: &Solid,
    end: &End,
    [aside, radius, lean]: [f64; 3],
) -> Result<(f64, f64), String> {
    let out = end.out + end.side * lean;
    let f = Frame::new(end.at + end.side * aside, out.normalize(), DVec3::Z).unwrap();
    let pipe = make_cylinder(&f, radius, 60.0).unwrap();
    match unite(volute, &pipe) {
        Ok(BooleanResult::Solid { solid, .. }) => {
            check_solid_deep(&solid).map_err(|d| format!("{d:?}"))?;
            Ok((volume(&solid), volume(&pipe)))
        }
        Ok(_) => Err("nothing left".into()),
        Err(e) => Err(format!("{e}: {e:?}").chars().take(300).collect()),
    }
}

#[test]
fn a_pipe_in_the_plane_of_the_end_of_a_volute_joins_it() {
    let (volute, end) = volute();
    let own = volume(&volute);
    let mut wrong = Vec::new();
    for (aside, radius) in [
        (6.0, 16.0),
        (6.0, MOUTH),
        (-6.0, 14.0),
        (0.0, 12.0),
        (0.0, 20.0),
        (0.0, MOUTH),
        (0.25, 16.0),
        // On the rim, from inside.
        (0.5, 16.0),
        (-0.25, MOUTH - 0.25),
        (6.5, 10.0),
    ] {
        match with_pipe(&volute, &end, aside, radius) {
            Ok((both, pipe)) if (both - own - pipe).abs() < 1e-5 * both => {}
            Ok((both, pipe)) => {
                wrong.push(format!("{aside}, {radius}: {both}, not {own} + {pipe}"))
            }
            Err(e) => wrong.push(format!("{aside}, {radius}: {e}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
}

/// The way out measured or typed instead of taken from the volute.
#[test]
fn a_pipe_as_wide_as_the_end_of_a_volute_leans_a_little() {
    let (volute, end) = volute();
    let own = volume(&volute);
    let mut wrong = Vec::new();
    // Between one and ten tolerances apart at the rim or the wall: a sliver,
    // refused by name.
    for lean in [1e-7, 1e-6, 1e-5] {
        let refused = leaning_pipe(&volute, &end, [0.0, MOUTH, lean]);
        assert!(refused.is_err_and(|e| e.contains("Touching")), "{lean}");
    }
    for lean in [1e-4, 1e-3, 1e-2, -1e-4, -1e-3] {
        match leaning_pipe(&volute, &end, [0.0, MOUTH, lean]) {
            Ok((both, pipe)) if (both - own - pipe).abs() < 1e-3 * both => {}
            Ok((both, pipe)) => wrong.push(format!("{lean}: {both}, not {own} + {pipe}")),
            Err(e) => wrong.push(format!("{lean}: {e}")),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
