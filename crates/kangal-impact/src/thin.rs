// SPDX-License-Identifier: AGPL-3.0-or-later
//! All that is no solid: walls, and after them bars and ropes. Design:
//! `docs/design/walls-in-a-blow.md`.

use crate::bars::{Bars, Met};
use crate::bodies::{Bodies, State};
use crate::bond::Follower;
use crate::joints;
use crate::skin::Skin;
use crate::vec3::V3;
use crate::walls::{Told, Walls};
use crate::{Fields, ImpactError, MostStress, Study};
use kangal_field::larger;

pub(crate) struct Thin {
    walls: Walls,
    pub bars: Bars,
}

impl Thin {
    pub fn new(
        study: &Study,
        bodies: &mut Bodies,
        (skin, followers): (&Skin, &[Follower]),
        met: Met,
    ) -> Result<Thin, ImpactError> {
        let bars = Bars::new(study, bodies, met, followers)?;
        let ends = (skin, followers);
        Ok(Thin {
            walls: Walls::new(study, bodies, ends, study.settings.threads)?,
            bars,
        })
    }

    pub fn take(&mut self, bodies: &Bodies, state: &State, time: f64, force: &mut [V3]) -> Told {
        let walls = self.walls.take(bodies, state, time, force);
        let bars = self.bars.take(bodies, state, time, force);
        Told {
            elastic: walls.elastic + bars.elastic,
            crushed: walls.crushed.or(bars.crushed),
        }
    }

    /// The first place that is strained beyond the curve of its material.
    pub fn beyond(&self) -> Option<([usize; 2], [f64; 2])> {
        self.walls.beyond().or_else(|| self.bars.beyond())
    }

    /// The longest step of everything, that of the solids alone being `solids`.
    pub fn longest(
        &self,
        bodies: &Bodies,
        state: &State,
        followers: &[Follower],
        solids: f64,
    ) -> f64 {
        if self.walls.is_empty() && self.bars.is_empty() {
            return solids;
        }
        let own = self.walls.steps(bodies, state);
        let mut quick = vec![0.0; bodies.places.len()];
        self.walls.hurry(bodies, state, &mut quick);
        self.bars.hurry(bodies, state, &mut quick);
        joints::pass_on(bodies, state, followers, &mut quick, |fastest| {
            self.walls.fastest(&own, fastest);
        });
        let of_solids = quick[..bodies.thin()].iter().copied().fold(0.0, larger);
        let mut out = self.walls.longest(&own, &quick, with(solids, of_solids));
        for n in self.bars.nodes() {
            out = least(out, with(f64::INFINITY, quick[n]));
        }
        out
    }

    pub fn smallest(&self, bodies: &Bodies, state: &State) -> f64 {
        (self.walls.smallest(bodies, state)).min(self.bars.smallest())
    }

    /// How fast the ends of anything move against each other, as a part of its size
    /// by second: the largest.
    pub fn spread(&self, bodies: &Bodies, state: &State) -> f64 {
        larger(self.walls.spread(bodies, state), self.bars.spread(state))
    }

    /// What is smallest for its drawn size.
    pub fn flattest(&self, bodies: &Bodies, state: &State) -> Option<([usize; 2], f64)> {
        let walls = self.walls.flattest(bodies, state).into_iter();
        let all = walls.chain(self.bars.flattest(bodies, state));
        all.min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The plastic work of each wall and bar.
    pub fn plastic(&self) -> impl Iterator<Item = f64> + '_ {
        self.walls.plastic().chain(self.bars.plastic())
    }

    pub fn cells(&self) -> usize {
        self.walls.cells() + self.bars.cells()
    }

    /// The largest equivalent stress now with its body and element.
    pub fn largest(&self) -> (f64, [usize; 2]) {
        let (walls, bars) = (self.walls.largest(), self.bars.largest());
        if bars.0 > walls.0 {
            bars
        } else {
            walls
        }
    }

    /// The largest over all steps, by body and element.
    pub fn most(&self) -> impl Iterator<Item = Vec<MostStress>> + '_ {
        self.walls.most().chain(self.bars.most())
    }

    pub fn fields<'a>(
        &'a self,
        bodies: &'a Bodies,
        state: &'a State,
    ) -> impl Iterator<Item = Fields> + 'a {
        let bars = self.bars.fields(bodies, state);
        self.walls.fields(bodies, state).chain(bars)
    }
}

/// The step of something that allows `step` alone, with `quick` more on its nodes.
pub(crate) fn with(step: f64, quick: f64) -> f64 {
    1.0 / (step.powi(-2) + 0.25 * quick).sqrt()
}

/// No number stays none.
pub(crate) fn least(out: f64, step: f64) -> f64 {
    if step < out || step.is_nan() {
        step
    } else {
        out
    }
}
