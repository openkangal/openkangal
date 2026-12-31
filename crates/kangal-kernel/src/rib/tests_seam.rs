// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grooves along a steep helix cut into turned sleeves, wherever the helix
//! lies to the seam of the turned face: starting on it, ending on it,
//! crossing it, running beside it (docs/design/booleans.md §5). The sleeve
//! is a cylinder, a cone, a ball, a ring or a turned spline outside.

use super::*;
use crate::boolean::{subtract, BooleanResult};
use crate::bspline::Interpolation;
use crate::check::check_solid_deep;
use crate::measure::solid_properties;
use crate::profile::{find_loops, regions, Curve2};
use crate::revolve::revolve;
use std::f64::consts::TAU;

/// The sleeve's inner radius, its ends, and those of the groove.
const INNER: f64 = 33.0;
const ENDS: [f64; 2] = [26.0, 146.0];
const START: f64 = 34.0;
const HEIGHT: f64 = 104.0;
const PITCH: f64 = 480.0;
/// The helix runs this far outside the sleeve.
const OUTSIDE: f64 = 0.8;

/// The outer side of a sleeve: its profile and its radius at a height.
struct Outside {
    name: &'static str,
    profile: Curve2,
    radius: fn(f64) -> f64,
}

/// The height above the middle of the sleeve.
fn above(z: f64) -> f64 {
    z - 86.0
}

/// An arc about `(x, 86)` between the ends of the sleeve, bulging out when
/// its centre lies inside.
fn round(x: f64, radius: fn(f64) -> f64) -> Curve2 {
    let [mut start, mut end] = ENDS.map(|z| DVec2::new(radius(z), z));
    if x > start.x {
        (start, end) = (end, start);
    }
    Curve2::Arc {
        center: DVec2::new(x, 86.0),
        start,
        end,
    }
}

fn outsides() -> Vec<Outside> {
    let line = |radius: fn(f64) -> f64| {
        let [a, b] = ENDS.map(|z| DVec2::new(radius(z), z));
        Curve2::Line { a, b }
    };
    let cylinder: fn(f64) -> f64 = |_| 39.0;
    let cone: fn(f64) -> f64 = |z| 41.0 - 0.05 * above(z);
    let ball: fn(f64) -> f64 = |z| (90f64.powi(2) - above(z).powi(2)).sqrt();
    let ring: fn(f64) -> f64 = |z| 338.0 - (300f64.powi(2) - above(z).powi(2)).sqrt();
    let wave: fn(f64) -> f64 = |z| 40.0 + 1.5 * (above(z) / 25.0).sin();
    let points = (0..=24).map(|k| {
        let z = ENDS[0] + (ENDS[1] - ENDS[0]) * k as f64 / 24.0;
        DVec2::new(wave(z), z)
    });
    let spline = Curve2::Spline {
        points: points.collect(),
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let outside = |name, profile, radius| Outside {
        name,
        profile,
        radius,
    };
    vec![
        outside("cylinder", line(cylinder), cylinder),
        outside("cone", line(cone), cone),
        outside("sphere", round(0.0, ball), ball),
        outside("torus", round(338.0, ring), ring),
        outside("turned spline", spline, wave),
    ]
}

/// The sleeve, its seams at +y.
fn sleeve(outside: &Outside) -> Solid {
    let [low, high] = ENDS.map(|z| (DVec2::new(INNER, z), DVec2::new((outside.radius)(z), z)));
    let line = |a, b| Curve2::Line { a, b };
    let sides = [
        line(low.0, low.1),
        outside.profile.clone(),
        line(high.1, high.0),
        line(high.0, low.0),
    ];
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
    };
    let found = regions(&find_loops(&sides, 1e-9));
    revolve(&plane, &found, DVec2::ZERO, DVec2::Y, TAU)
        .expect("a sleeve")
        .0
}

/// The sweep of a circle of radius 1.6 along the helix that starts `from`
/// radians past the seam and climbs by `turn` (±1).
fn groove(outside: &Outside, from: f64, turn: f64) -> Solid {
    let w = turn * TAU / PITCH;
    let at = |h: f64| {
        let (a, r) = (from + w * h, (outside.radius)(START + h) + OUTSIDE);
        DVec3::new(-r * a.sin(), r * a.cos(), START + h)
    };
    let along = |h: f64| (at(h + 1e-4) - at(h - 1e-4)).normalize();
    let n = 22;
    let points: Vec<DVec3> = (0..=n).map(|k| at(HEIGHT * k as f64 / n as f64)).collect();
    let ends = Interpolation {
        start_tangent: Some(along(0.0)),
        end_tangent: Some(along(HEIGHT)),
        ..Default::default()
    };
    let path = CenterCurve {
        segs: vec![PathSeg::Curve(Arc::new(
            BsplineCurve::interpolate(&points, &ends).expect("a helix"),
        ))],
        closed: false,
    };
    let plane = Plane {
        origin: DVec3::new(0.0, 0.0, START),
        x: DVec3::X,
        y: DVec3::Y,
    };
    let circle = Curve2::Circle {
        center: DVec2::new(at(0.0).x, at(0.0).y),
        radius: 1.6,
    };
    let found = regions(&find_loops(&[circle], 1e-9));
    sweep(&plane, &found, &path, &SweepSpec::new(Control::KeepAngle))
        .expect("a groove")
        .solid
}

/// The volume the groove takes out of the sleeve. `deep`: the faces of the
/// result are checked against each other too, which takes seconds.
fn cut_away(sleeve: &Solid, groove: &Solid, deep: bool) -> Result<f64, String> {
    let volume = |s: &Solid| solid_properties(s).expect("measurable").volume;
    match subtract(sleeve, groove) {
        Ok(BooleanResult::Solid { solid, .. }) => {
            if deep {
                check_solid_deep(&solid).map_err(|e| format!("{e:?}"))?;
            }
            Ok(volume(sleeve) - volume(&solid))
        }
        Ok(_) => Err("nothing left".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// What goes wrong when the groove is cut wherever the seam is: every place
/// has to take away what one clear of the seam does.
fn wrong_beside_the_seam(outside: &Outside, turns: &[f64], deep: bool) -> Vec<String> {
    let body = sleeve(outside);
    let climb = TAU * HEIGHT / PITCH;
    let clear = cut_away(&body, &groove(outside, 0.7, 1.0), deep).expect("clear of the seam");
    let mut wrong = Vec::new();
    for &turn in turns {
        for (place, from) in [
            ("starts on", 0.0),
            ("ends on", -turn * climb),
            ("crosses", -turn * climb / 2.0),
            ("starts beside", 0.02),
            ("starts across", -0.02),
        ] {
            let said = match cut_away(&body, &groove(outside, from, turn), deep) {
                Ok(v) if (v - clear).abs() < 1e-3 * clear => continue,
                Ok(v) => format!("{v} for {clear}"),
                Err(e) => e,
            };
            wrong.push(format!(
                "{} {place} the seam ({turn}): {said}",
                outside.name
            ));
        }
    }
    wrong
}

#[test]
fn a_steep_helical_groove_is_cut_wherever_the_seam_of_a_cylinder_is() {
    let wrong = wrong_beside_the_seam(&outsides()[0], &[1.0], false);
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn a_steep_helical_groove_is_cut_wherever_the_seam_of_any_turned_face_is() {
    let wrong: Vec<String> = (outsides().iter())
        .flat_map(|o| wrong_beside_the_seam(o, &[1.0, -1.0], true))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
}
