// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies of regular meshes for the problems of impact, and their runs.

use crate::{Run, VerifyError};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use kangal_impact::{run, Outcome, Study, Watch};

/// Follows a study that nobody stops.
pub fn follow(study: &Study) -> Result<Outcome, VerifyError> {
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
    };
    run(study, &mut watch).map_err(|e| VerifyError::Engine(e.to_string()))
}

/// The run of a study with the values read from it.
pub fn measured(study: &Study, values: Vec<f64>) -> Run {
    let meshes = || study.bodies.iter().map(|b| &b.mesh);
    Run {
        elements: meshes().map(Mesh::element_count).sum(),
        nodes: meshes().map(|m| m.nodes.len()).sum(),
        values,
    }
}

/// 1 and the largest energy that is missing or too much, as a part of what
/// the run was given.
pub fn balance(out: &Outcome) -> f64 {
    1.0 + out.balance().share()
}

/// A bar along x with cells of about `size`.
pub fn bar(from: f64, length: f64, side: f64, size: f64) -> Mesh {
    let cells = |l: f64| (l / size).round().max(1.0) as usize;
    let y = linspace(0.0, side, cells(side));
    box_tet4(&linspace(from, from + length, cells(length)), &y, &y)
}

/// A quarter of a round bar along z from 0, cut at x = 0 and y = 0.
pub fn quarter_rod(radius: f64, length: f64, size: f64) -> Mesh {
    let across = linspace(0.0, 1.0, (radius / size).round().max(1.0) as usize);
    let along = linspace(0.0, length, (length / size).round().max(1.0) as usize);
    let mut mesh = box_tet4(&across, &across, &along);
    mesh.map_nodes(|[x, y, z]| {
        let side = |a: f64, b: f64| radius * a * (1.0 - 0.5 * b * b).sqrt();
        [side(x, y), side(y, x), z]
    });
    mesh
}

/// A quarter of a ball whose lowest point is the origin, cut at x = 0 and
/// y = 0, with `cells` along its radius, finer towards that point.
pub fn quarter_ball(radius: f64, cells: usize) -> Mesh {
    let fine = |n: usize| -> Vec<f64> {
        let even = linspace(0.0, 1.0, n);
        even.iter().map(|t| t * (0.35 + 0.65 * t * t)).collect()
    };
    let up: Vec<f64> = fine(2 * cells).iter().map(|t| 2.0 * t - 1.0).collect();
    let mut mesh = box_tet4(&fine(cells), &fine(cells), &up);
    // A cube on a ball, every plane through the middle kept.
    mesh.map_nodes(|p| {
        let of = |k: usize| {
            let (b, c) = (p[(k + 1) % 3].powi(2), p[(k + 2) % 3].powi(2));
            radius * p[k] * (1.0 - 0.5 * (b + c) + b * c / 3.0).sqrt()
        };
        [of(0), of(1), radius + of(2)]
    });
    mesh
}

/// The time at which a value of the history passes `limit` upwards.
pub fn passes(out: &Outcome, limit: f64, of: impl Fn(&kangal_impact::HistoryPoint) -> f64) -> f64 {
    for w in out.history.windows(2) {
        let (a, b) = (of(&w[0]), of(&w[1]));
        if a < limit && b >= limit {
            return w[0].time + (w[1].time - w[0].time) * (limit - a) / (b - a);
        }
    }
    f64::NAN
}
