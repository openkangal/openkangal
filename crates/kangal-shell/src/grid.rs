// SPDX-License-Identifier: AGPL-3.0-or-later
//! Even meshes over a rectangle of two parameters, for known problems.

use crate::model::{Model, Shell, ShellError};
use glam::DVec3;

/// What the cells of a grid are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cells {
    Quads,
    /// Two triangles for each cell, with diagonals that change from cell to
    /// cell.
    Triangles,
}

/// Adds `n × m` cells whose points are `at(s, t)` for `s` and `t` from 0 to 1.
/// The normal is that of `d at / ds × d at / dt`. The result has the numbers of
/// the points, `s` first: `n + 1` in a row.
pub fn grid(
    model: &mut Model,
    [n, m]: [usize; 2],
    cells: Cells,
    layers: usize,
    along: impl Fn(DVec3) -> DVec3,
    at: impl Fn(f64, f64) -> DVec3,
) -> Result<Vec<u32>, ShellError> {
    let first = model.points.len() as u32;
    for j in 0..=m {
        for i in 0..=n {
            let x = at(i as f64 / n as f64, j as f64 / m as f64);
            model.points.push(x);
        }
    }
    let id = |i: usize, j: usize| first + (i + (n + 1) * j) as u32;
    for j in 0..m {
        for i in 0..n {
            let [a, b, c, d] = [id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)];
            let four = [a, b, c, d].map(|p| model.points[p as usize]);
            let along = along(four.iter().sum::<DVec3>() / 4.0);
            let sides: &[&[u32]] = match cells {
                Cells::Quads => &[&[a, b, c, d]],
                Cells::Triangles if (i + j) % 2 == 0 => &[&[a, b, c], &[a, c, d]],
                Cells::Triangles => &[&[a, b, d], &[b, c, d]],
            };
            for s in sides {
                model.shells.push(Shell::new(s, layers, along)?);
            }
        }
    }
    Ok((0..=m)
        .flat_map(|j| (0..=n).map(move |i| id(i, j)))
        .collect())
}
