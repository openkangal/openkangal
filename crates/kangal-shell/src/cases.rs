// SPDX-License-Identifier: AGPL-3.0-or-later
//! Known problems of thin shells, as models with `n` cells along each side.
//!
//! The first four are the usual obstacle course (MacNeal and Harder, 1985;
//! Belytschko and others, 1985). Where their reference values come from, and
//! how far others differ, is in `kangal-verify` (`problems/shells/known.rs`); units
//! are those of the papers.

use crate::grid::{grid, Cells};
use crate::layers::{Layers, Ply};
use crate::model::*;
use glam::DVec3;
use std::f64::consts::PI;

const ALL: [usize; 6] = [X, Y, Z, TURN_X, TURN_Y, TURN_Z];

/// A model, its loads and where its answer is read.
#[derive(Clone, Debug)]
pub struct Case {
    pub model: Model,
    pub loads: Vec<Load>,
    pub point: u32,
    pub direction: DVec3,
    pub reference: f64,
}

impl Case {
    /// The displacement at the point.
    pub fn solve(&self) -> Result<f64, ShellError> {
        let r = self.model.rest(&[self.loads.clone()], &|| false)?;
        Ok(r[0].at(Place::Point(self.point))?[0].dot(self.direction))
    }
}

fn even(thickness: f64, young: f64, poisson: f64) -> Model {
    Model {
        layers: vec![Layers::even(thickness, Ply::even(young, poisson, 0.0))],
        ..Model::default()
    }
}

/// Symmetry about the plane across an axis.
fn mirror(axis: usize) -> [usize; 3] {
    [axis, 3 + (axis + 1) % 3, 3 + (axis + 2) % 3]
}

fn near(v: f64) -> bool {
    v.abs() < 1e-9
}

fn push(point: u32, force: DVec3) -> Load {
    Load::Force {
        place: Place::Point(point),
        force,
        moment: DVec3::ZERO,
    }
}

/// A roof, part of a cylinder of radius 25, 50 long and 80 degrees wide, on
/// stiff end walls, under 90 per area. A quarter is modelled. The sag in the
/// middle of the free edge is 0.3020.
pub fn roof(n: usize, cells: Cells) -> Result<Case, ShellError> {
    let mut m = even(0.25, 4.32e8, 0.0);
    // `s` around from the crown, `t` along from the middle.
    let id = grid(
        &mut m,
        [n, n],
        cells,
        0,
        |_| DVec3::Y,
        |s, t| {
            let a = s * 40f64.to_radians();
            DVec3::new(25.0 * a.sin(), 25.0 * t, 25.0 * a.cos())
        },
    )?;
    m.hold_where(|p| near(p.y - 25.0), &[X, Z]);
    m.hold_where(|p| near(p.x), &mirror(0));
    m.hold_where(|p| near(p.y), &mirror(1));
    let loads = (0..m.shells.len())
        .map(|shell| Load::OnShell {
            shell,
            force: DVec3::Z * -90.0,
        })
        .collect();
    Ok(Case {
        point: id[n],
        model: m,
        loads,
        direction: DVec3::NEG_Z,
        reference: 0.3020,
    })
}

/// A cylinder of radius 300, 600 long and 3 thick with stiff end walls, pinched
/// by two forces of 1 in the middle. An eighth is modelled.
pub fn pinched_cylinder(n: usize, cells: Cells) -> Result<Case, ShellError> {
    let mut m = even(3.0, 3e6, 0.3);
    let id = grid(
        &mut m,
        [n, n],
        cells,
        0,
        |_| DVec3::Y,
        |s, t| {
            let a = 0.5 * PI * s;
            DVec3::new(300.0 * a.sin(), 300.0 * t, 300.0 * a.cos())
        },
    )?;
    m.hold_where(|p| near(p.y - 300.0), &[X, Z]);
    m.hold_where(|p| near(p.x), &mirror(0));
    m.hold_where(|p| near(p.z), &mirror(2));
    m.hold_where(|p| near(p.y), &mirror(1));
    Ok(Case {
        point: id[0],
        loads: vec![push(id[0], DVec3::Z * -0.25)],
        model: m,
        direction: DVec3::NEG_Z,
        reference: 1.8248e-5,
    })
}

/// Half a ball of radius 10 and thickness 0.04 with a hole of 18 degrees at the
/// top, pulled along x and pressed along y at its rim by 2. A quarter is
/// modelled.
pub fn holed_hemisphere(n: usize, cells: Cells) -> Result<Case, ShellError> {
    let mut m = even(0.04, 6.825e7, 0.3);
    let id = grid(
        &mut m,
        [n, n],
        cells,
        0,
        |_| DVec3::Z,
        |s, t| {
            let (a, b) = (0.5 * PI * s, t * 72f64.to_radians());
            DVec3::new(b.cos() * a.cos(), b.cos() * a.sin(), b.sin()) * 10.0
        },
    )?;
    m.hold_where(|p| near(p.y), &mirror(1));
    m.hold_where(|p| near(p.x), &mirror(0));
    m.hold(id[n / 2], &[Z]);
    Ok(Case {
        loads: vec![push(id[0], DVec3::X), push(id[n], DVec3::NEG_Y)],
        point: id[0],
        model: m,
        direction: DVec3::X,
        reference: 0.0936,
    })
}

/// A strip 12 long and 1.1 wide, twisted by 90 degrees, held at one end, with a
/// force of 1 at the other, across its width or its thickness of 0.32. `2 n`
/// cells along.
pub fn twisted_strip(n: usize, cells: Cells, flat: bool) -> Result<Case, ShellError> {
    let mut m = even(0.32, 29e6, 0.22);
    let across = 2 * n.div_ceil(6);
    let id = grid(
        &mut m,
        [2 * n, across],
        cells,
        0,
        |_| DVec3::X,
        |s, t| {
            let a = 0.5 * PI * s;
            DVec3::new(12.0 * s, 0.0, 0.0) + DVec3::new(0.0, a.cos(), a.sin()) * (1.1 * (t - 0.5))
        },
    )?;
    m.hold_where(|p| near(p.x), &ALL);
    let direction = if flat { DVec3::Y } else { DVec3::Z };
    let end: Vec<u32> = (0..=across).map(|j| id[2 * n + (2 * n + 1) * j]).collect();
    let loads = end
        .iter()
        .enumerate()
        .map(|(j, p)| {
            let half = if j == 0 || j == across { 0.5 } else { 1.0 };
            push(*p, direction * (half / across as f64))
        })
        .collect();
    Ok(Case {
        loads,
        point: end[across / 2],
        model: m,
        direction,
        reference: if flat { 1.754e-3 } else { 5.424e-3 },
    })
}

/// A square plate of 200 mm, held but free to turn at its edges, of these
/// layers. The whole of it, for its frequencies and its buckling too. `skew`
/// moves the inner points, so that no cell is square; from a quarter on some
/// cells have a corner that points inwards.
pub fn plate(n: usize, cells: Cells, layers: Layers, skew: f64) -> Result<Model, ShellError> {
    let mut m = Model {
        layers: vec![layers],
        ..Model::default()
    };
    grid(
        &mut m,
        [n, n],
        cells,
        0,
        |_| DVec3::X,
        |s, t| {
            let wave = skew * (PI * s).sin() * (PI * t).sin() / n as f64;
            let turn = if ((s + t) * n as f64).round() as usize % 2 == 0 {
                1.0
            } else {
                -1.0
            };
            DVec3::new(s + wave * turn, t - wave * turn, 0.0) * 200.0
        },
    )?;
    for axis in [X, Y] {
        let side = |p: DVec3| near(p[axis]) || near(p[axis] - 200.0);
        // Along the edge it does not turn either.
        m.hold_where(side, &[Z, if axis == X { TURN_X } else { TURN_Y }]);
    }
    Ok(m)
}
