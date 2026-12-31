// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layers of a stiff and a soft material seen as one material.
//!
//! Closed form (Backus 1962), `M = c11` of a layer, `λ = c12`, `G = c44` and
//! `<·>` the mean over the thickness. Across the layers the stress is the
//! same in all: `C33 = 1 / <1/M>`, `C44 = 1 / <1/G>`. Along them the strain
//! is: `C66 = <G>`, `C11 = <M - λ²/M> + <λ/M>² C33`.

use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_topology::elastic::repeated;
use kangal_topology::elastic::stiffness::isotropic;

const YOUNG: f64 = 70_000.0;
const POISSON: f64 = 0.33;
/// The stiffness of the soft layers as a part of the others', and their
/// part of the thickness.
const SOFT: f64 = 0.05;
const PART: f64 = 0.75;
/// The thickness of a stiff and a soft layer together, mm.
const PERIOD: f64 = 8.0;

/// `C11`, `C33`, `C44` and `C66`.
fn stiffness() -> [f64; 4] {
    let d = isotropic(YOUNG, POISSON);
    let mean = |f: &dyn Fn(f64) -> f64| PART * f(SOFT) + (1.0 - PART) * f(1.0);
    let (m, l, g) = (d[0][0], d[0][1], d[3][3]);
    let across = 1.0 / mean(&|s| 1.0 / (s * m));
    [
        mean(&|s| s) * (m - l * l / m) + (l / m).powi(2) * across,
        across,
        1.0 / mean(&|s| 1.0 / (s * g)),
        mean(&|s| s) * g,
    ]
}

pub fn problem() -> Problem {
    let [along, across, slide, shear] = stiffness();
    Problem {
        id: "layered-material",
        title: "Layers as one material",
        physics: Physics::Static,
        about: "A pattern of stiff and soft layers without an end, homogenised.",
        source: Source::ClosedForm("Backus, layered media"),
        inputs: vec![
            Input::new("Young's modulus", YOUNG, "MPa"),
            Input::new("Poisson's ratio", POISSON, ""),
            Input::new("soft over stiff", SOFT, ""),
            Input::new("soft part of the thickness", PART, ""),
        ],
        checks: vec![
            Check::exact("C11", "MPa", along, 1e-4),
            Check::exact("C33", "MPa", across, 1e-4),
            Check::exact("C44", "MPa", slide, 1e-4),
            Check::exact("C66", "MPa", shear, 1e-4),
        ],
        status: Status::Solved(Method {
            sizes: &[2.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let high = (PERIOD / size).round() as usize;
    let stiff = ((1.0 - PART) * PERIOD / size).round() as usize;
    let dims = [3, 3, high];
    let share: Vec<f32> = (0..9 * high)
        .map(|e| if e / 9 < stiff { 1.0 } else { SOFT as f32 })
        .collect();
    let even = repeated(dims, &share, &isotropic(YOUNG, POISSON), &|| false)
        .map_err(|e| VerifyError::Engine(e.to_string()))?;
    let c = even.stiffness;
    Ok(Run {
        elements: share.len(),
        nodes: share.len(),
        values: vec![c[0][0], c[2][2], c[3][3], c[5][5]],
    })
}
