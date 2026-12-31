// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ends of beams that are let go in some ways: hinges, ball joints, slides, and
//! joints that give way (docs/design/shells-and-beams.md, "Hinges").
//!
//! The end of the beam is a point of its own that moves with the point it is
//! joined to but along or about the ways that are let go. There it has an amount
//! of its own, which is an unknown like any other: the solution at rest, the
//! vibrations and the buckling know nothing of hinges.

use glam::DVec3;

/// A way an end is let go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Let {
    /// It turns about the direction, else it slides along it.
    pub turn: bool,
    /// Of length 1, and square to those of the other ways of its kind.
    pub along: DVec3,
    /// What it takes to turn or slide by 1 against the point; 0: nothing.
    pub stiffness: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hinge {
    /// The end of the beam, and what it is joined to at the same place.
    pub point: u32,
    pub on: u32,
    /// A point that nothing else uses: it holds the amounts of `lets`.
    pub own: u32,
    /// Three of each kind at most.
    pub lets: Vec<Let>,
}

impl Hinge {
    /// Are the ways of each kind of length 1 and square to each other?
    pub(crate) fn is_sound(&self) -> bool {
        [false, true].into_iter().all(|turn| {
            let all: Vec<DVec3> = self.of(turn).map(|l| l.along).collect();
            let square = |k: usize| all[..k].iter().all(|o| o.dot(all[k]).abs() < 1e-9);
            all.len() <= 3 && (0..all.len()).all(|k| all[k].is_normalized() && square(k))
        })
    }

    fn of(&self, turn: bool) -> impl Iterator<Item = &Let> {
        self.lets.iter().filter(move |l| l.turn == turn)
    }

    /// The unknown of [`Hinge::own`] that holds the amount of each way: slides
    /// come first, turns stand where those of a point do.
    fn slots(&self) -> impl Iterator<Item = (usize, &Let)> {
        let slides = self.of(false).enumerate();
        slides.chain(self.of(true).enumerate().map(|(k, l)| (3 + k, l)))
    }

    /// For each unknown of the end what it is made of: unknowns of `on` and of
    /// `own`, the first of which are given.
    pub(crate) fn sums(&self, on: usize, own: usize) -> [Vec<(usize, f64)>; 6] {
        std::array::from_fn(|n| {
            let (turn, axis) = (n >= 3, n % 3);
            let first = on + 3 * usize::from(turn);
            let mut out = Vec::with_capacity(6);
            for m in 0..3 {
                let let_go: f64 = self.of(turn).map(|l| l.along[axis] * l.along[m]).sum();
                let by = f64::from(u8::from(axis == m)) - let_go;
                if by.abs() > 1e-14 {
                    out.push((first + m, by));
                }
            }
            let ways = self.slots().filter(|(_, l)| l.turn == turn);
            out.extend(ways.map(|(slot, l)| (own + slot, l.along[axis])));
            out.retain(|(_, by)| *by != 0.0);
            out
        })
    }

    /// The matrices of the ways that are not free, each over the amount and the
    /// three unknowns of `on` it is measured against.
    pub(crate) fn matrices(&self, on: usize, own: usize) -> Vec<([usize; 4], [f64; 16])> {
        let given = self.slots().filter(|(_, l)| l.stiffness > 0.0);
        given
            .map(|(slot, l)| {
                let first = on + 3 * usize::from(l.turn);
                let row = [1.0, -l.along.x, -l.along.y, -l.along.z];
                let matrix = std::array::from_fn(|n| l.stiffness * row[n / 4] * row[n % 4]);
                ([own + slot, first, first + 1, first + 2], matrix)
            })
            .collect()
    }
}
