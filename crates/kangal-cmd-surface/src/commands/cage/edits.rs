// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is picked of a cage, and what is done to it. Every step keeps the cage
//! before it, so one can go back.

use super::CageCommand;
use crate::cage_skin::{self as model, Cage, CageError, LoopAt, ENDLESS};
use glam::DVec3;

/// Steps one can go back at the most.
const MOST_BACK: usize = 100;

/// What the handles stand at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    Points,
    Edges,
    Faces,
}

impl What {
    pub const ALL: [What; 3] = [What::Points, What::Edges, What::Faces];
    pub const LABELS: &'static [&'static str] =
        &["opt_cage_points", "opt_cage_edges", "opt_cage_faces"];
}

/// The numbers picked, in the order they were.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Taken(Vec<usize>);

impl Taken {
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().copied()
    }

    pub fn has(&self, k: usize) -> bool {
        self.0.contains(&k)
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn only(&mut self, k: usize) {
        self.0 = vec![k];
    }

    pub fn all(&mut self, count: usize) {
        self.0 = (0..count).collect();
    }

    pub fn toggle(&mut self, k: usize) {
        match self.0.iter().position(|x| *x == k) {
            Some(i) => {
                self.0.remove(i);
            }
            None => self.0.push(k),
        }
    }

    /// The numbers from 1, as a person reads them.
    pub fn text(&self) -> String {
        let all: Vec<String> = self.0.iter().map(|k| (k + 1).to_string()).collect();
        all.join(", ")
    }

    pub fn read(text: &str, count: usize) -> Result<Taken, &'static str> {
        let mut out = Taken::default();
        let words = text.split(|c: char| c == ',' || c.is_whitespace());
        for word in words.filter(|w| !w.is_empty()) {
            let k: usize = word.parse().map_err(|_| "err_cage_numbers")?;
            if !(1..=count).contains(&k) {
                return Err("err_cage_numbers");
            }
            if !out.has(k - 1) {
                out.0.push(k - 1);
            }
        }
        Ok(out)
    }
}

/// What the button does to the things picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Act {
    Move,
    PushOut,
    Cut,
    Sharpen,
    Corner,
    Bridge,
    Fill,
    Weld,
    Delete,
}

impl Act {
    pub const ALL: [Act; 9] = [
        Act::Move,
        Act::PushOut,
        Act::Cut,
        Act::Sharpen,
        Act::Corner,
        Act::Bridge,
        Act::Fill,
        Act::Weld,
        Act::Delete,
    ];
    pub const LABELS: &'static [&'static str] = &[
        "opt_cage_move",
        "opt_cage_push",
        "opt_cage_cut",
        "opt_cage_sharpen",
        "opt_cage_corner",
        "opt_cage_bridge",
        "opt_cage_fill",
        "opt_cage_weld",
        "opt_cage_delete",
    ];

    /// What it is done to; the first when nothing that fits is shown.
    pub fn to(self) -> &'static [What] {
        match self {
            Act::Move => &What::ALL,
            Act::PushOut | Act::Delete => &[What::Faces],
            Act::Cut | Act::Sharpen | Act::Fill => &[What::Edges],
            Act::Corner | Act::Weld => &[What::Points],
            Act::Bridge => &[What::Faces, What::Edges],
        }
    }
}

/// The numbers of the steps.
#[derive(Clone, Debug)]
pub(super) struct Values {
    /// Move: mm along X, Y and Z.
    pub by: [f64; 3],
    /// Move and drag: the points within this much go along, less and less.
    pub reach: f64,
    /// Push out, mm.
    pub distance: f64,
    /// Cut a loop, as a share of the edge.
    pub share: f64,
    pub sharp: f64,
}

impl Default for Values {
    fn default() -> Values {
        Values {
            by: [0.0; 3],
            reach: 0.0,
            distance: 20.0,
            share: 0.5,
            sharp: ENDLESS,
        }
    }
}

impl CageCommand {
    /// Keeps the cage as it is, to go back to.
    pub(super) fn keep(&mut self) {
        if self.back.len() == MOST_BACK {
            self.back.remove(0);
        }
        self.back.push(self.data.clone());
    }

    /// The points of what is picked, each once.
    fn points(&self) -> Vec<usize> {
        let cage = &self.data.cage;
        let edges = cage.edges();
        let mut out: Vec<usize> = Vec::new();
        for k in self.taken.iter() {
            match self.what {
                What::Points => out.push(k),
                What::Edges => out.extend(edges.get(k).iter().flat_map(|e| e.map(|p| p as usize))),
                What::Faces => {
                    let f = cage.faces.get(k).into_iter().flatten();
                    out.extend(f.map(|p| *p as usize));
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Moves what is picked, and with a reach what is near it.
    pub(super) fn shift(&mut self, by: DVec3) {
        let own = self.points();
        let cage = &self.data.cage;
        if own.is_empty() || own.iter().any(|k| *k >= cage.points.len()) {
            return;
        }
        let reach = self.values.reach;
        let mut by = by;
        if let ([k], true, Some(whole)) = (own.as_slice(), reach <= 0.0, &self.whole) {
            // The skin goes where the hand does.
            by *= model::pull(whole, *k).unwrap_or(1.0);
        }
        let moves: Vec<(usize, DVec3)> = (cage.points.iter().enumerate())
            .filter_map(|(k, p)| {
                if own.binary_search(&k).is_ok() {
                    return Some((k, by));
                }
                let near = own.iter().map(|q| cage.points[*q].distance(*p));
                let off = near.fold(f64::MAX, f64::min);
                (reach > 0.0 && off < reach)
                    .then(|| (k, by * (1.0 - kangal_kernel::deform::soft(off / reach))))
            })
            .collect();
        self.keep();
        self.shaped();
        self.data.move_points(self.plane.as_ref(), &moves);
    }

    /// Where a loop would cut the edge picked.
    pub(super) fn cut_at(&self) -> Option<DVec3> {
        let k = self.taken.iter().next()?;
        if self.act != Act::Cut || self.what != What::Edges {
            return None;
        }
        let [a, b] = (*self.data.cage.edges().get(k)?).map(|p| self.grips()[p as usize]);
        Some(a.lerp(b, self.values.share))
    }

    /// Does what the dialog says to the things picked.
    pub(super) fn apply(&mut self) -> Result<(), &'static str> {
        let taken: Vec<usize> = self.taken.iter().collect();
        if taken.is_empty() || !self.act.to().contains(&self.what) {
            return Err("err_cage_pick");
        }
        if self.act == Act::Move {
            let by = DVec3::from_array(self.values.by);
            if !by.is_finite() || by == DVec3::ZERO {
                return Err("err_cage_value");
            }
            self.shift(by);
            return Ok(());
        }
        let made = self.done(&taken).map_err(|e| model::failure(e).key)?;
        self.keep();
        self.shaped();
        // Pushed faces keep their numbers, to be pushed on or moved.
        let is_kept = matches!(self.act, Act::PushOut | Act::Sharpen | Act::Corner);
        self.data.cage = made;
        if !is_kept {
            self.taken.clear();
        }
        Ok(())
    }

    fn done(&self, taken: &[usize]) -> Result<Cage, CageError> {
        let cage = &self.data.cage;
        let edges = cage.edges();
        let edge = |k: usize| edges.get(k).copied().ok_or(CageError::Loop);
        let points = || self.points().into_iter().map(|p| p as u32);
        match self.act {
            Act::Move => Err(CageError::Loop),
            Act::PushOut => model::push_out(cage, taken, self.values.distance),
            Act::Cut => match taken {
                [k] => model::cut_loop(cage, edge(*k)?, self.values.share),
                _ => Err(CageError::Loop),
            },
            Act::Sharpen => {
                let mut out = cage.clone();
                for k in taken {
                    out.set_sharp(edge(*k)?, self.values.sharp);
                }
                Ok(out)
            }
            Act::Corner => {
                let mut out = cage.clone();
                for p in points() {
                    match out.corners.iter().position(|c| *c == p) {
                        Some(i) => {
                            out.corners.remove(i);
                        }
                        None => out.corners.push(p),
                    }
                }
                out.corners.sort_unstable();
                Ok(out)
            }
            Act::Bridge => {
                let [a, b] = taken else {
                    return Err(CageError::Loop);
                };
                let at = |k: usize| match self.what {
                    What::Faces => Ok(LoopAt::Face(k)),
                    _ => edge(k).map(LoopAt::Border),
                };
                model::bridge(cage, at(*a)?, at(*b)?)
            }
            Act::Fill => match taken {
                [k] => model::fill(cage, edge(*k)?),
                _ => Err(CageError::Loop),
            },
            Act::Weld => model::weld(cage, &points().collect::<Vec<_>>()),
            Act::Delete => model::delete(cage, taken),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_as_they_are_written() {
        let taken = Taken::read("3, 1 3,7", 7).unwrap();
        assert_eq!(taken.text(), "3, 1, 7");
        assert_eq!(Taken::read("8", 7), Err("err_cage_numbers"));
        assert_eq!(Taken::read("0", 7), Err("err_cage_numbers"));
        assert_eq!(Taken::read("one", 7), Err("err_cage_numbers"));
        assert_eq!(Taken::read("", 7), Ok(Taken::default()));
    }

    #[test]
    fn every_act_and_thing_has_its_name() {
        assert_eq!(Act::ALL.len(), Act::LABELS.len());
        assert_eq!(What::ALL.len(), What::LABELS.len());
    }
}
