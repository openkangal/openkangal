// SPDX-License-Identifier: AGPL-3.0-or-later
//! A force and a moment that turn along with the face they act on. How they
//! change with the turning is not symmetric; for each such load it is a
//! product of three columns and three rows, which the equations take beside
//! their symmetric factor. Design: `docs/design/nonlinear.md`, "Forces that
//! turn along".

use super::grip::Grip;
use super::spin::times;
use crate::coupling::vec3::{add_scaled, cross, V3};
use crate::coupling::Linked;

/// A force at a face that goes along with it.
#[derive(Clone, Debug, PartialEq)]
pub struct TurningForce {
    pub body: usize,
    /// Nodes of the body with their shares of an even traction on the face.
    pub shares: Vec<(u32, f64)>,
    pub force: V3,
    /// About `at`, a place on the undeformed body.
    pub moment: V3,
    pub at: V3,
}

/// The same made ready.
pub(in super::super) struct Following {
    /// The body it stands on, whose loads can rise.
    pub body: usize,
    grip: Grip,
    force: V3,
    /// About the middle of the grip.
    moment: V3,
}

/// `out inᵀ`, taken off the stiffness.
#[derive(Clone, Debug)]
pub(in super::super) struct Column {
    pub out: Vec<(u32, f64)>,
    pub by: Vec<(u32, f64)>,
}

/// What a following force does at some displacements.
pub(in super::super) struct Led {
    /// What its spreading adds to the stiffness, on [`Following::freedoms`]:
    /// empty when not asked for, as the columns.
    pub stiffness: Vec<f64>,
    pub columns: Vec<Column>,
}

impl Following {
    /// `nodes` as the grip of a joint takes them; `None`: they do not say how
    /// they turn.
    pub fn new(nodes: &[Linked], of: &TurningForce) -> Option<Following> {
        let grip = Grip::new(nodes)?;
        let arm = add_scaled(of.at, -1.0, grip.centre);
        Some(Following {
            body: of.body,
            moment: add_scaled(of.moment, 1.0, cross(arm, of.force)),
            force: of.force,
            grip,
        })
    }

    pub fn freedoms(&self) -> Vec<u32> {
        self.grip.freedoms().collect()
    }

    /// Adds the forces under `factor` to `out`, which has all freedoms.
    pub fn push(&self, u: &[f64], factor: f64, stiffness: bool, out: &mut [f64]) -> Led {
        let at = self.grip.stand(u);
        let turned = |v: V3| times(&at.turn, v).map(|x| factor * x);
        let (force, moment) = (turned(self.force), turned(self.moment));
        self.grip.take(&at, [force, moment], out);
        let mut led = Led {
            stiffness: Vec::new(),
            columns: Vec::new(),
        };
        if !stiffness {
            return led;
        }
        let size = 3 * self.grip.len();
        led.stiffness = vec![0.0; size * size];
        (self.grip).bend(&at, moment, (&mut led.stiffness, size, 0));
        let freedoms = self.freedoms();
        let named = |v: &[f64]| -> Vec<(u32, f64)> {
            let own = freedoms.iter().copied().zip(v.iter().copied());
            own.filter(|t| t.1 != 0.0).collect()
        };
        let slopes = self.grip.slopes(&at);
        for k in 0..3 {
            let mut about = [0.0; 3];
            about[k] = 1.0;
            let own = (self.grip).spread(&at, [cross(about, force), cross(about, moment)]);
            led.columns.push(Column {
                out: named(&own),
                by: named(&slopes[3 + k]),
            });
        }
        led
    }
}

/// `y + Y (1 − Vᵀ Y)⁻¹ Vᵀ y`: `plain`, solved without the products `out byᵀ`,
/// made right for them. `solved` has the solution for each `out`, `by` the
/// rows on the unknowns. `None`: with them nothing holds the body any more.
pub(in super::super) fn made_right(
    plain: &[f64],
    solved: &[Vec<f64>],
    by: &[Vec<f64>],
) -> Option<Vec<f64>> {
    let n = solved.len();
    let dot = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
    // Rows of `1 − Vᵀ Y`, each with its right side behind it.
    let mut rows: Vec<Vec<f64>> = (by.iter().enumerate())
        .map(|(i, v)| {
            let own = solved.iter().enumerate();
            let unit = |j: usize| if i == j { 1.0 } else { 0.0 };
            let mut row: Vec<f64> = own.map(|(j, y)| unit(j) - dot(v, y)).collect();
            row.push(dot(v, plain));
            row
        })
        .collect();
    let mut sign = 1.0;
    for k in 0..n {
        let best = (k..n).max_by(|a, b| rows[*a][k].abs().total_cmp(&rows[*b][k].abs()))?;
        if best != k {
            rows.swap(k, best);
            sign = -sign;
        }
        let pivot = rows[k][k];
        if !pivot.is_finite() || pivot == 0.0 {
            return None;
        }
        sign *= pivot.signum();
        let own = rows[k].clone();
        for row in &mut rows[k + 1..] {
            let part = row[k] / pivot;
            row.iter_mut().zip(&own).for_each(|(r, o)| *r -= part * o);
        }
    }
    if sign <= 0.0 {
        return None;
    }
    let mut z = vec![0.0; n];
    for k in (0..n).rev() {
        let known: f64 = (k + 1..n).map(|j| rows[k][j] * z[j]).sum();
        z[k] = (rows[k][n] - known) / rows[k][k];
    }
    let mut out = plain.to_vec();
    for (y, z) in solved.iter().zip(z) {
        out.iter_mut().zip(y).for_each(|(o, y)| *o += z * y);
    }
    Some(out)
}
