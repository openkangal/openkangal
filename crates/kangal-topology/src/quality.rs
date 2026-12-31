// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far an optimised part can be trusted.

use crate::best::MET;
use crate::optimise::{is_at_most, Outcome};
use crate::problem::{Goal, Problem};
use kangal_voxel::parts::parts;

/// The numbers behind the verdict.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// The difference of loads and reactions over the loads, worst case.
    pub unbalanced: f64,
    /// Voxels across the least member.
    pub across_member: f64,
    /// 0: every voxel full or empty, 1: all half.
    pub undecided: f64,
    /// Separate pieces of material.
    pub pieces: usize,
    /// How far the volume or the worst limit is missed, as a part of it.
    pub missed: f64,
    /// How much of the volume allowed was left, as a part of it, where less
    /// can be better.
    pub spared: f64,
    /// The part of the free material that is thicker than allowed.
    pub too_thick: f64,
    pub settled: bool,
}

/// Something to look at before the part is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remark {
    /// Loads and reactions differ by more than a thousandth.
    Unbalanced,
    /// Fewer than two voxels across the least member: use smaller voxels.
    Coarse,
    /// More than a tenth is neither full nor empty.
    Undecided,
    /// There are loose pieces.
    Loose,
    /// The volume or a limit is missed by more than a hundredth, which is
    /// where the method stops counting it as met.
    Missed,
    /// Members thicker than allowed.
    TooThick,
    /// Less than the volume allowed was used.
    Spared,
    /// The rounds ran out while it still changed.
    StillChanging,
}

impl Remark {
    pub fn text(self) -> &'static str {
        match self {
            Remark::Unbalanced => "loads and reactions are not in balance",
            Remark::Coarse => "the voxels are too large for the member size; halve them",
            Remark::Undecided => "many voxels are neither full nor empty; ask for clear edges",
            Remark::Loose => "there are loose pieces; they go when the body is made",
            Remark::Missed => "the volume or a limit is not met",
            Remark::TooThick => {
                "some members are thicker than allowed: allow more thickness, less volume, or \
                 another way to make it"
            }
            Remark::Spared => {
                "less material than allowed is best here: more would only add mass or make \
                 members too thick"
            }
            Remark::StillChanging => "the shape still changed in the last round; allow more rounds",
        }
    }
}

impl Outcome {
    /// The numbers that tell how far the part can be trusted; `problem` is
    /// the one it was made for.
    pub fn quality(&self, problem: &Problem) -> Quality {
        let at_most = is_at_most(problem);
        let left = problem.goal.volume().map_or(0.0, |v| 1.0 - self.volume / v);
        let missed = match &problem.goal {
            Goal::Stiffest { .. } | Goal::Highest { .. } if at_most => (-left).max(0.0),
            Goal::Stiffest { .. } | Goal::Highest { .. } => left.abs(),
            Goal::Lightest { limits } => limits
                .iter()
                .zip(&self.limits)
                .map(|(l, v)| v / l.at_most() - 1.0)
                .fold(0.0, kangal_field::larger),
        };
        Quality {
            unbalanced: self.unbalanced,
            across_member: problem.shape.member / problem.model.frame.cell,
            undecided: self.undecided,
            pieces: parts(&self.density, |d| d > 0.5).sizes.len(),
            missed,
            spared: if at_most { left.max(0.0) } else { 0.0 },
            too_thick: self.too_thick,
            settled: self.settled,
        }
    }
}

impl Quality {
    /// What to look at; empty: nothing speaks against the part.
    pub fn remarks(&self) -> Vec<Remark> {
        [
            (!(self.unbalanced <= 1e-3), Remark::Unbalanced),
            (self.across_member < 2.0, Remark::Coarse),
            (self.undecided > 0.1, Remark::Undecided),
            (self.pieces > 1, Remark::Loose),
            (!(self.missed <= MET), Remark::Missed),
            (self.too_thick > MET, Remark::TooThick),
            (self.spared > 0.03, Remark::Spared),
            (!self.settled, Remark::StillChanging),
        ]
        .into_iter()
        .filter(|(seen, _)| *seen)
        .map(|(_, r)| r)
        .collect()
    }
}
