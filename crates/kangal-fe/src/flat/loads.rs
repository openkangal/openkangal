// SPDX-License-Identifier: AGPL-3.0-or-later
//! The forces of the loads at the nodes, two per node.

use super::cell::Cells;
use super::{FlatError, FlatLoad, P2};

/// Of all loads but the warmth.
pub(super) fn load_vector(cells: &Cells) -> Result<Vec<f64>, FlatError> {
    let case = cells.case;
    let mut f = vec![0.0; 2 * case.mesh.nodes.len()];
    for load in &case.loads {
        match load {
            FlatLoad::Traction { line, force } => {
                on_line(cells, line, &mut f, |_, area| force.map(|t| t * area));
            }
            FlatLoad::Pressure { line, pressure } => {
                on_line(cells, line, &mut f, |outward, _| {
                    outward.map(|a| -pressure * a)
                });
            }
            FlatLoad::Force { line, force } => {
                let area = area(cells, line);
                if !(area > 0.0) {
                    let words = format!("the line {line} has no area to spread a force over");
                    return Err(FlatError::BadValue(words));
                }
                on_line(cells, line, &mut f, |_, own| force.map(|t| t * own / area));
            }
            FlatLoad::Point { node, force } => {
                (0..2).for_each(|k| f[2 * *node as usize + k] += force[k]);
            }
            FlatLoad::Turning { about, speed } => {
                by_mass(cells, &mut f, |p| {
                    [0, 1].map(|k| match k == 1 && cells.extent.is_round() {
                        // Along the axis nothing pulls.
                        true => 0.0,
                        false => speed * speed * (p[k] - about[k]),
                    })
                })?;
            }
            FlatLoad::Weight(force) => by_mass(cells, &mut f, |_| *force)?,
        }
    }
    Ok(f)
}

/// Adds the force `of` gives for the outward area and its size at each point
/// of a line.
fn on_line(cells: &Cells, line: &str, f: &mut [f64], of: impl Fn(P2, f64) -> P2) {
    let mesh = cells.case.mesh;
    for &(t, side) in mesh.sides.get(line).into_iter().flatten() {
        let nodes = mesh.side_nodes((t, side));
        let body = cells.body(t as usize);
        for p in mesh.triangle(t as usize).side(side as usize) {
            let depth = cells.extent.depth(body, p.place[0]);
            let outward = p.normal.map(|n| n * depth);
            let force = of(outward, outward[0].hypot(outward[1]));
            for (node, n) in nodes.iter().zip(p.n) {
                (0..2).for_each(|k| f[2 * *node as usize + k] += n * force[k]);
            }
        }
    }
}

fn area(cells: &Cells, line: &str) -> f64 {
    let mesh = cells.case.mesh;
    let mut sum = 0.0;
    for &(t, side) in mesh.sides.get(line).into_iter().flatten() {
        let body = cells.body(t as usize);
        for p in mesh.triangle(t as usize).side(side as usize) {
            sum += p.normal[0].hypot(p.normal[1]) * cells.extent.depth(body, p.place[0]);
        }
    }
    sum
}

/// Adds the force per mass that `of` gives at each place.
fn by_mass(cells: &Cells, f: &mut [f64], of: impl Fn(P2) -> P2) -> Result<(), FlatError> {
    let case = cells.case;
    for (t, nodes) in case.mesh.triangles.iter().enumerate() {
        let density = case.bodies[cells.body(t)].density.unwrap_or(0.0);
        for p in cells.points(t)? {
            let force = of(p.place).map(|a| density * p.volume * a);
            for (node, n) in nodes.iter().zip(p.n) {
                (0..2).for_each(|k| f[2 * *node as usize + k] += n * force[k]);
            }
        }
    }
    Ok(())
}
