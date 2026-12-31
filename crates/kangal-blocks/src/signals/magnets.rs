// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a coil pulls, and iron that remembers. SI units.

use crate::part::{Now, Part, Turned};
use crate::BlockError;

const MU_0: f64 = 1.256_637_062_12e-6;
/// Places in the memory: the end it rests at, -1 or 1, or 0; has it begun?
const END: usize = 0;
const BEGUN: usize = 1;
/// The states.
const LINKAGE: usize = 0;
const WAY: usize = 1;
const SPEED: usize = 2;

/// Current (A) and pull along the way (N) at a linkage (V s) and way (m).
pub type Pull = Box<dyn Fn(f64, f64) -> [f64; 2]>;

/// A coil on a voltage that pulls a body against a spring, between two ends.
/// The linkage goes on through a blow, the current does not.
pub struct PullMagnet {
    pub pull: Pull,
    /// Ohm, and kg.
    pub resistance: f64,
    pub mass: f64,
    /// N along the way, all that stays; N/m, of a spring that pulls it to 0;
    /// N s/m.
    pub load: f64,
    pub stiffness: f64,
    pub damping: f64,
    /// m; it begins at 0.
    pub ends: [f64; 2],
    /// The part of its speed it comes back with.
    pub back: f64,
    /// Slower than this it rests at an end, m/s.
    pub rests: f64,
}

/// `L = μ₀ N² A / (2 x + g)`: two gaps `x` and iron like `g` of air, without
/// what goes around them.
pub fn pull_of_gap(turns: f64, area: f64, gap: f64, iron: f64) -> Pull {
    let strength = MU_0 * turns * turns * area;
    Box::new(move |linkage, way| {
        // Towards a smaller gap.
        let current = linkage * (2.0 * (gap - way) + iron) / strength;
        [current, linkage * linkage / strength]
    })
}

impl PullMagnet {
    pub fn check(self) -> Result<PullMagnet, BlockError> {
        let stays = [self.load, self.stiffness, self.damping, self.rests];
        let good = [self.resistance, self.mass].iter().all(|v| *v > 0.0)
            && stays.iter().all(|v| v.is_finite())
            && self.stiffness >= 0.0
            && self.damping >= 0.0
            && self.ends[0] <= 0.0
            && self.ends[1] >= 0.0
            && self.ends[0] < self.ends[1]
            && (0.0..1.0).contains(&self.back)
            && self.rests > 0.0;
        match good {
            true => Ok(self),
            false => BlockError::drawn(
                "a pull magnet needs a resistance and a mass above 0, and ends its way begins \
                 between",
            ),
        }
    }

    /// What drives the body, N.
    fn drive(&self, now: &Now) -> f64 {
        let [_, pull] = (self.pull)(now.states[LINKAGE], now.states[WAY]);
        pull + self.load - self.stiffness * now.states[WAY] - self.damping * now.states[SPEED]
    }
}

impl Part for PullMagnet {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        4
    }

    fn states(&self) -> Vec<f64> {
        vec![0.0; 3]
    }

    fn memory(&self) -> Vec<f64> {
        vec![0.0; 2]
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let [current, pull] = (self.pull)(now.states[LINKAGE], now.states[WAY]);
        out.copy_from_slice(&[now.states[WAY], now.states[SPEED], current, pull]);
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        let [current, _] = (self.pull)(now.states[LINKAGE], now.states[WAY]);
        out[LINKAGE] = now.inputs[0] - self.resistance * current;
        let moves = now.memory[END] == 0.0;
        out[WAY] = if moves { now.states[SPEED] } else { 0.0 };
        out[SPEED] = if moves {
            self.drive(now) / self.mass
        } else {
            0.0
        };
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        let x = now.states[WAY];
        match now.memory[END] == 0.0 {
            true => out.extend([x - self.ends[0], self.ends[1] - x]),
            false => out.extend([now.memory[END] * self.drive(now), 1.0]),
        }
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let (x, v) = (now.states[WAY], now.states[SPEED]);
        let is_first = now.memory[BEGUN] == 0.0;
        to.memory[BEGUN] = 1.0;
        if is_first {
            let drive = self.drive(now);
            if x == self.ends[0] && drive < 0.0 {
                to.memory[END] = -1.0;
            } else if x == self.ends[1] && drive > 0.0 {
                to.memory[END] = 1.0;
            }
            return Some("");
        }
        if now.memory[END] != 0.0 {
            return (now.memory[END] * self.drive(now) < 0.0).then(|| {
                to.memory[END] = 0.0;
                "leaves its end"
            });
        }
        let end = if x < self.ends[0] {
            -1.0
        } else if x > self.ends[1] {
            1.0
        } else {
            return None;
        };
        to.states[WAY] = self.ends[usize::from(end > 0.0)];
        if v * end < 0.0 {
            return Some("");
        }
        let after = -self.back * v;
        if after.abs() < self.rests {
            to.states[SPEED] = 0.0;
            to.memory[END] = end;
            return Some("rests at its end");
        }
        to.states[SPEED] = after;
        Some("hits its end")
    }
}

/// Iron as cells side by side, each held back by a friction of its own (A.
/// Bergqvist 1997): `J = Σ part J(h)`, where `h` follows the field no nearer
/// than the friction. What it takes up in a loop falls out as heat.
pub struct IronMemory {
    /// A/m and T of `J = 2 Js / π atan(h / A)`.
    pub bends: f64,
    pub full: f64,
    /// Friction, A/m, and part of each cell.
    cells: Vec<[f64; 2]>,
    /// Of each cell, `h` at the last moment.
    held: Vec<f64>,
    heat: f64,
}

impl IronMemory {
    pub fn new(bends: f64, full: f64, cells: Vec<[f64; 2]>) -> Result<IronMemory, BlockError> {
        let sum: f64 = cells.iter().map(|c| c[1]).sum();
        let good = bends > 0.0
            && full > 0.0
            && (sum - 1.0).abs() < 1e-6
            && cells.iter().all(|c| c[0] >= 0.0 && c[1] > 0.0);
        match good {
            true => Ok(IronMemory {
                bends,
                full,
                held: vec![0.0; cells.len()],
                cells,
                heat: 0.0,
            }),
            false => BlockError::drawn(
                "iron needs a bend and a full polarisation above 0, and cells whose parts add up \
                 to 1",
            ),
        }
    }

    fn of(&self, h: f64) -> f64 {
        2.0 * self.full / std::f64::consts::PI * (h / self.bends).atan()
    }

    /// Of each cell at a field, `h` and the heat on the way there, J/m³.
    fn moved(&self, field: f64) -> impl Iterator<Item = [f64; 2]> + '_ {
        self.cells
            .iter()
            .zip(&self.held)
            .map(move |([friction, part], held)| {
                let h = held.clamp(field - friction, field + friction);
                [h, part * friction * (self.of(h) - self.of(*held)).abs()]
            })
    }
}

impl Part for IronMemory {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        3
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let field = now.inputs[0];
        let (mut j, mut heat) = (0.0, self.heat);
        for ([h, own], [_, part]) in self.moved(field).zip(&self.cells) {
            j += part * self.of(h);
            heat += own;
        }
        out.copy_from_slice(&[j, MU_0 * field + j, heat]);
    }

    fn pass(&mut self, now: &Now, _settled: bool) -> Result<(), String> {
        let moved: Vec<[f64; 2]> = self.moved(now.inputs[0]).collect();
        for (held, [h, heat]) in self.held.iter_mut().zip(moved) {
            *held = h;
            self.heat += heat;
        }
        Ok(())
    }
}
