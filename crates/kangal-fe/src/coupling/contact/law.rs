// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pressure and friction at one node: the multiplier found so far plus a
//! stiff spring on what is left. Design: `docs/design/mesh-connections.md`,
//! "Contact".

use super::bond::Bond;

/// What is known of a node between two rounds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Memory {
    pub pressure: f64,
    /// Along the two directions across the normal.
    pub friction: [f64; 2],
    /// The most friction there can be in this round.
    pub bound: f64,
    /// The sliding from which friction is counted.
    pub anchor: [f64; 2],
    /// The glue that holds the node.
    pub bond: Option<Bond>,
    /// Worn off the following face and the other one before this step, mm.
    pub worn: [f64; 2],
    /// Worn off in this step for each MPa that presses, mm/MPa.
    pub soft: f64,
    /// It was brought to its place in the last step already and rubs no more.
    pub still: bool,
    /// The source of the fluid that is there, and its pressure now, MPa.
    pub wet: Option<u32>,
    pub fluid: f64,
}

impl Memory {
    /// How far the node rubbed in this step with the sliding `slip`.
    pub fn rubbed(&self, along: f64, slip: [f64; 2]) -> f64 {
        if self.still {
            return 0.0;
        }
        let way = [0, 1].map(|k| slip[k] - self.anchor[k]);
        if self.bound <= 0.0 {
            // Without friction all of it.
            return way[0].hypot(way[1]);
        }
        let trial = [0, 1].map(|k| self.friction[k] + along * way[k]);
        ((trial[0].hypot(trial[1]) - self.bound) / along).max(0.0)
    }

    /// The part `gone` of its glue is gone, at the sliding `slip`: friction
    /// counts from there once it is all gone.
    pub fn let_go(&mut self, gone: f64, slip: [f64; 2]) {
        match &mut self.bond {
            Some(bond) if gone < 1.0 => bond.gone = gone,
            _ => {
                self.bond = None;
                self.anchor = slip;
            }
        }
    }
}

/// The state of a node at some displacement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Response {
    pub pressure: f64,
    pub friction: [f64; 2],
    /// More pressure for more overlap, and friction for sliding (11, 12, 22).
    pub stiffness: [f64; 4],
    pub slides: bool,
    /// Glue holds it.
    pub bonded: bool,
}

/// The springs of a node, MPa/mm.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Springs {
    pub across: f64,
    pub along: f64,
}

/// The response to an `overlap` (negative: a gap) and a `slip`.
pub(crate) fn respond(springs: Springs, known: &Memory, overlap: f64, slip: [f64; 2]) -> Response {
    if let Some(bond) = &known.bond {
        return bond.respond(overlap, slip);
    }
    let mut out = Response::default();
    // What is worn off opens the gap: of `p = e (overlap - soft p)` the answer.
    let across = springs.across / (1.0 + springs.across * known.soft);
    let gone = known.worn[0] + known.worn[1];
    let press = across * (known.pressure / springs.across + overlap - gone);
    // A node that just touches counts as closed: what rests on another part
    // is held by it from the first step on.
    if press >= 0.0 {
        out.pressure = press;
        out.stiffness[0] = across;
    }
    if known.bound <= 0.0 {
        return out;
    }
    let trial = [0, 1].map(|k| known.friction[k] + springs.along * (slip[k] - known.anchor[k]));
    let size = trial[0].hypot(trial[1]);
    if size <= known.bound {
        out.friction = trial;
        out.stiffness[1] = springs.along;
        out.stiffness[3] = springs.along;
        return out;
    }
    let e = trial.map(|t| t / size);
    let turn = known.bound * springs.along / size;
    out.friction = e.map(|x| known.bound * x);
    out.stiffness[1] = turn * (1.0 - e[0] * e[0]);
    out.stiffness[2] = -turn * e[0] * e[1];
    out.stiffness[3] = turn * (1.0 - e[1] * e[1]);
    out.slides = true;
    out
}
