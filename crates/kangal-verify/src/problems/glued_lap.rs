// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two equal sheets glued over a length and pulled apart along it.
//!
//! Volkersen: the layer carries most at its ends. With `k` its stiffness
//! along the sheets (MPa/mm), `w² = 2 k / (E t)` and the mean shear `m`, the
//! shear at the ends is `m (w L / 2) coth(w L / 2)`. The sheets are kept from
//! bending by sliders on their flat sides and have a number of Poisson of
//! zero, as the formula wants it. They also shear through their thickness,
//! which acts like a softer layer: `1 / k` grows by `2 t / (3 G)`.

use crate::assembly::{on, Assembly};
use crate::engine::YOUNG;
use crate::geometry::{rectangle, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::{FaceJoint, Glue, Load, StartGap};
use kangal_analysis::{Action, Hold, Material};

const LONG: f64 = 60.0;
const WIDE: f64 = 6.0;
const THICK: f64 = 2.0;
const LAYER: f64 = 400.0;
const FORCE: f64 = 3_600.0;
const STRENGTH: f64 = 40.0;

/// The shear at the ends of the layer.
fn largest() -> f64 {
    let own = 1.0 / LAYER + 2.0 * THICK / (3.0 * 0.5 * YOUNG);
    let half = 0.5 * LONG * (2.0 / (own * YOUNG * THICK)).sqrt();
    FORCE / (LONG * WIDE) * half / half.tanh()
}

pub fn problem() -> Problem {
    Problem {
        id: "glued-lap",
        title: "Glued lap of two sheets",
        physics: Physics::Nonlinear,
        about: "Two sheets glued face to face over their whole length, one held at one end and the other pulled at the opposite end; the glue holds.",
        source: Source::ClosedForm("Volkersen's lap joint"),
        inputs: vec![
            Input::new("length", LONG, "mm"),
            Input::new("width", WIDE, "mm"),
            Input::new("thickness of each sheet", THICK, "mm"),
            Input::new("stiffness of the layer along the sheets", LAYER, "MPa/mm"),
            Input::new("force", FORCE, "N"),
            Input::new("Young's modulus", YOUNG, "MPa"),
            Input::new("Poisson's ratio", 0.0, ""),
        ],
        checks: vec![
            Check::exact("largest shear in the glue", "MPa", largest(), 0.02),
            Check::exact("area that holds", "mm²", LONG * WIDE, 1e-6),
        ],
        status: Status::Solved(Method {
            sizes: &[4.0, 3.0, 2.0],
            judged_from: 1,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let sheet = |from: f64| Part::slab(&rectangle(LONG, WIDE), from, from + THICK);
    let parts = [sheet(0.0)?, sheet(THICK)?];
    let material = Material {
        young: YOUNG,
        poisson: 0.0,
    };
    let mut a = Assembly::default();
    a.body("Held", &parts[0], material, size);
    a.body("Pulled", &parts[1], material, size);
    let glue = Glue {
        stiffness: [LAYER; 2],
        strength: [STRENGTH; 2],
        toughness: None,
        mix: None,
        friction: 0.0,
    };
    let faces = [on(0, parts[0].end()?), on(1, parts[1].start()?)];
    a.join(faces, FaceJoint::Glued(glue), StartGap::Closed);
    // The rectangle runs from its corner along x, then along y.
    let flat = vec![
        on(0, parts[0].start()?),
        on(1, parts[1].end()?),
        on(0, parts[0].side(0)?),
        on(1, parts[1].side(0)?),
    ];
    a.hold(Hold::Slide, flat);
    a.hold(Hold::Slide, vec![on(0, parts[0].side(3)?)]);
    let load = Load::Faces {
        action: Action::Force(DVec3::X * FORCE),
        faces: vec![on(1, parts[1].side(1)?)],
    };
    let (r, f) = a.solve(&[load])?;
    let layer = r.fastened.glue[0];
    Ok(f.run(vec![layer.used * STRENGTH, layer.holds]))
}
