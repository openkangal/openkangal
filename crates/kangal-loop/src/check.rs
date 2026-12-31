// SPDX-License-Identifier: AGPL-3.0-or-later
//! The best design of a search computed once more on finer meshes
//! (docs/design/design-loop.md, "Goal Search"): a limit kept by a hair on a
//! coarse mesh is often broken on a finer one. It tells, and changes neither
//! the rounds nor which of them is best.

use crate::designs::Designs;
use crate::history::History;
use crate::plan::Plan;
use crate::round::Means;
use crate::run::{Driver, Step};
use crate::task::Tasks;
use crate::world::World;
use kangal_artisan::{CancelToken, Executor};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Checked {
    /// Or there was nothing to check.
    Done,
    Stopped,
}

impl Plan<'_> {
    /// Computes the best round of `history` on finer meshes, unless that was
    /// done already.
    pub(crate) fn check(
        &self,
        driver: &mut dyn Driver,
        world: &dyn World,
        history: &mut History,
        watch: &mut dyn FnMut(Step),
        cancel: &CancelToken,
    ) -> Checked {
        let Some((n, given)) = driver.to_check() else {
            return Checked::Done;
        };
        let own = history
            .best
            .as_mut()
            .filter(|b| b.rounds.first() == Some(&n));
        let Some(best) = own.filter(|b| b.finer.as_ref().is_none_or(|r| r.is_open())) else {
            return Checked::Done;
        };
        let Some(mut finer) = world.finer() else {
            return Checked::Done;
        };
        watch(Step::Finer);
        // What the usual meshes gave is no answer here.
        let mut means = Means {
            executor: &mut Executor::default(),
            world: finer.as_mut(),
            designs: &mut Designs::default(),
            tasks: &mut Tasks::default(),
            chain: &mut Vec::new(),
            watch,
            cancel,
        };
        let Some(done) = self.round(n + 1, &given, &mut means) else {
            return Checked::Stopped;
        };
        let mut round = done.round;
        round.mark_unfinished(finer.as_ref());
        round.repeated = best.finer.is_some();
        round.holds = driver.holds(&round);
        best.finer = Some(round);
        Checked::Done
    }
}
