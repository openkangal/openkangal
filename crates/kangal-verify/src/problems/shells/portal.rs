// SPDX-License-Identifier: AGPL-3.0-or-later
//! A portal of three equal round bars, feet held, pushed at the top.
//!
//! Slopes and sway without stretch and shear: both corners turn by `a`, the top
//! moves by `d`. With `4 a / h - 6 d / h² + 6 a / l = 0` at a corner and
//! `F = 2 E I (12 d / h³ - 6 a / h²)` over the posts, `a = 3 l d / (h (2 l + 3 h))`
//! and the moment at the foot is `E I (6 d / h² - 2 a / h)`.
//!
//! For three bars of one length this is `d = 5 F h³ / (84 E I)` and
//! `a = F h² / (28 E I)`, the values published for that frame at
//! leancrew.com, "Frame sidesway again" (2025); the test below holds to them.

use super::failed;
use crate::engine::{POISSON, YOUNG};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_shell::{
    Bar, Beam, Load, Model, Place, Ply, Profile, Warp, TURN_X, TURN_Y, TURN_Z, X, Y, Z,
};
use std::f64::consts::PI;

const HEIGHT: f64 = 3000.0;
const WIDTH: f64 = 4000.0;
const DIAMETER: f64 = 50.0;
const FORCE: f64 = 100.0;

/// Sway and turn of the corners for a force of 1 and `E I` of 1.
fn sways(h: f64, l: f64) -> (f64, f64) {
    let turn = 3.0 * l / (h * (2.0 * l + 3.0 * h));
    let sway = 1.0 / (2.0 * (12.0 / h.powi(3) - 6.0 * turn / (h * h)));
    (sway, turn * sway)
}

/// The sway and the largest stress at the feet from bending.
fn reference() -> (f64, f64) {
    let h = HEIGHT;
    let ei = YOUNG * PI / 64.0 * DIAMETER.powi(4);
    let (sway, turn) = sways(h, WIDTH);
    let moment = FORCE * (6.0 * sway / (h * h) - 2.0 * turn / h);
    let sway = FORCE * sway / ei;
    (sway, moment * 0.5 * DIAMETER * YOUNG / ei)
}

pub fn problem() -> Problem {
    let (sway, stress) = reference();
    Problem {
        id: "portal-frame",
        title: "Portal frame",
        physics: Physics::Static,
        about: "Three round bars joined stiffly, feet held, with a force at the top.",
        source: Source::ClosedForm("Slopes and sway of a stiff frame"),
        inputs: super::super::with_steel(vec![
            Input::new("height", HEIGHT, "mm"),
            Input::new("width", WIDTH, "mm"),
            Input::new("diameter", DIAMETER, "mm"),
            Input::new("force", FORCE, "N"),
        ]),
        checks: vec![
            Check::theory("sway", "mm", sway, 0.01),
            Check::theory("stress at the foot", "MPa", stress, 0.02),
        ],
        status: Status::Solved(Method {
            sizes: &[1000.0, 500.0, 250.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let section = Profile::Rod { diameter: DIAMETER }
        .section()
        .map_err(failed)?;
    let mut m = Model {
        points: vec![DVec3::ZERO],
        bars: vec![Bar::new(section, &Ply::even(YOUNG, POISSON, 0.0))],
        ..Model::default()
    };
    let mut corner = 0;
    for (n, way) in [DVec3::Z * HEIGHT, DVec3::X * WIDTH, DVec3::NEG_Z * HEIGHT]
        .into_iter()
        .enumerate()
    {
        let pieces = (way.length() / size).round();
        let from = m.points[m.points.len() - 1];
        for k in 1..=pieces as u32 {
            let last = m.points.len() as u32 - 1;
            m.points.push(from + way * (f64::from(k) / pieces));
            m.beams.push(Beam {
                ends: [last, last + 1],
                bar: 0,
                up: DVec3::Y,
                offset: [0.0; 2],
                warp: [Warp::Free; 2],
            });
        }
        if n == 0 {
            corner = m.points.len() as u32 - 1;
        }
    }
    let foot = m.points.len() as u32 - 1;
    for p in [0, foot] {
        m.hold(p, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
    }
    let push = Load::Force {
        place: Place::Point(corner),
        force: DVec3::X * FORCE,
        moment: DVec3::ZERO,
    };
    let rest = m.rest(&[vec![push]], &|| false).map_err(failed)?;
    let sway = rest[0].at(Place::Point(corner)).map_err(failed)?[0].x;
    // Bending alone: the half of what lies between both sides of the foot.
    let section = &m.bars[0].section;
    let around = section.outline.iter().flatten();
    let all = around.map(|p| rest[0].beams[0].stress(section, *p, 0.0));
    let (low, high) = all.fold((f64::MAX, f64::MIN), |(l, h), s| (l.min(s), h.max(s)));
    Ok(Run {
        elements: m.beams.len(),
        nodes: m.points.len(),
        values: vec![sway, 0.5 * (high - low)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_equal_bars_have_the_published_values() {
        let (sway, turn) = sways(1.0, 1.0);
        assert!((sway - 5.0 / 84.0).abs() < 1e-12, "{sway}");
        assert!((turn - 1.0 / 28.0).abs() < 1e-12, "{turn}");
    }
}
