// SPDX-License-Identifier: AGPL-3.0-or-later
//! A stack of steel sheets with something thin between them that is no iron,
//! taken as one body. Along the sheets the field is the same in steel and gap,
//! through them the flux density is.

use super::{beside, turned, Answer, Law};
use crate::{ElectroError, MU_0};
use kangal_field::vec3::{add, dot, norm, V3};

const ROUNDS: usize = 60;
const HALVINGS: usize = 40;
/// What may be left of the flux density, as a part of it.
const LEFT: f64 = 1e-12;

#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    steel: Box<Law>,
    /// Two directions along the sheets and the one through them.
    axes: [V3; 3],
    filled: f64,
}

/// The steel at one mean flux density.
struct Inside {
    /// Of the steel, along the sheets.
    along: [f64; 2],
    answer: Answer,
}

impl Stack {
    /// `through`: the way through the sheets; `filled`: the part of the height
    /// that is steel.
    pub fn new(steel: Law, through: V3, filled: f64) -> Result<Stack, ElectroError> {
        let bad = |what: &str| Err(ElectroError::BadValue(what.into()));
        if !(filled > 0.0 && filled <= 1.0) {
            return bad("the part of a stack that is steel, which lies between 0 and 1,");
        }
        if matches!(steel, Law::Stack(_) | Law::Magnet(_)) || !steel.is_usable() {
            return bad("the steel of a stack");
        }
        let Some(normal) = super::unit(through) else {
            return bad("the way through the sheets of a stack");
        };
        let [a, b] = beside(normal);
        Ok(Stack {
            steel: Box::new(steel),
            axes: [a, b, normal],
            filled,
        })
    }

    pub fn steel(&self) -> &Law {
        &self.steel
    }

    /// The flux density in the steel with `along` its sheets.
    fn whole(&self, along: [f64; 2], through: f64) -> V3 {
        let mut b = [0.0; 3];
        add(&mut b, along[0], self.axes[0]);
        add(&mut b, along[1], self.axes[1]);
        add(&mut b, through, self.axes[2]);
        b
    }

    /// `y` with `F y + (1 - F) μ0 H(y) = B` along the sheets.
    fn inside(&self, b: V3) -> Inside {
        let [mean_a, mean_b, through] = self.axes.map(|a| dot(a, b));
        let gap = (1.0 - self.filled) * MU_0;
        let left = |y: [f64; 2]| -> (Answer, [f64; 2]) {
            let answer = self.steel.answer(self.whole(y, through));
            let own =
                |k: usize, mean: f64| self.filled * y[k] + gap * dot(self.axes[k], answer.h) - mean;
            let left = [own(0, mean_a), own(1, mean_b)];
            (answer, left)
        };
        let size = |r: [f64; 2]| r[0].hypot(r[1]);
        let enough = LEFT * norm(b);
        let mut y = [mean_a / self.filled, mean_b / self.filled];
        let (mut answer, mut rest) = left(y);
        for _ in 0..ROUNDS {
            if size(rest) <= enough {
                break;
            }
            let part = |i: usize, j: usize| {
                let own = super::times(&answer.slope, self.axes[j]);
                let same = if i == j { self.filled } else { 0.0 };
                same + gap * dot(self.axes[i], own)
            };
            let step = solved([[part(0, 0), part(0, 1)], [part(1, 0), part(1, 1)]], rest);
            let mut way = 1.0;
            let mut nearer = None;
            for _ in 0..HALVINGS {
                let next = [y[0] - way * step[0], y[1] - way * step[1]];
                let found = left(next);
                if size(found.1) < size(rest) {
                    nearer = Some((next, found));
                    break;
                }
                way *= 0.5;
            }
            // Nothing is nearer than rounding lets it be.
            let Some((next, found)) = nearer else { break };
            y = next;
            (answer, rest) = found;
        }
        Inside { along: y, answer }
    }

    pub(super) fn in_steel(&self, b: V3) -> V3 {
        self.whole(self.inside(b).along, dot(self.axes[2], b))
    }

    pub(super) fn answer(&self, b: V3) -> Answer {
        let Inside { answer: steel, .. } = self.inside(b);
        let (f, gap) = (self.filled, 1.0 - self.filled);
        let through = dot(self.axes[2], b);
        let h = self.axes.map(|a| dot(a, steel.h));
        let own = [h[0], h[1], f * h[2] + gap * through / MU_0];
        let mut field = [0.0; 3];
        for (part, axis) in own.iter().zip(self.axes) {
            add(&mut field, *part, axis);
        }
        // How the steel answers along the axes of the stack.
        let d = self.axes.map(|a| {
            let row = super::times(&steel.slope, a);
            self.axes.map(|c| dot(c, row))
        });
        let inner = [
            [f + gap * MU_0 * d[0][0], gap * MU_0 * d[0][1]],
            [gap * MU_0 * d[1][0], f + gap * MU_0 * d[1][1]],
        ];
        // How the flux density in the steel goes with the mean one: along
        // each axis of the stack.
        let columns = [
            solved(inner, [1.0, 0.0]),
            solved(inner, [0.0, 1.0]),
            solved(inner, [-gap * MU_0 * d[0][2], -gap * MU_0 * d[1][2]]),
        ];
        let mut slope = [[0.0; 3]; 3];
        for (j, y) in columns.iter().enumerate() {
            let whole = if j == 2 { 1.0 } else { 0.0 };
            for (i, row) in slope.iter_mut().enumerate() {
                let steel = d[i][0] * y[0] + d[i][1] * y[1] + d[i][2] * whole;
                row[j] = match i {
                    2 => f * steel + gap * whole / MU_0,
                    _ => steel,
                };
            }
        }
        let between = 0.5 * MU_0 * (h[0] * h[0] + h[1] * h[1]) + 0.5 * through * through / MU_0;
        Answer {
            h: field,
            slope: turned(&slope, &self.axes),
            energy: f * steel.energy + gap * between,
        }
    }
}

fn solved(m: [[f64; 2]; 2], side: [f64; 2]) -> [f64; 2] {
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    [
        (side[0] * m[1][1] - side[1] * m[0][1]) / det,
        (side[1] * m[0][0] - side[0] * m[1][0]) / det,
    ]
}
