// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs the rounds of a graph until they end (docs/design/design-loop.md).

use crate::blocks::Blocks;
use crate::check::Checked;
use crate::follow::Follow;
use crate::goal::GoalSearch;
use crate::graph::DesignGraph;
use crate::history::{End, History, Round, Trouble};
use crate::plan::{Given, Plan};
use crate::round::{Done, Means};
use crate::slopes::Followed;
use crate::stamps::{dimensions, Stamps};
use crate::world::World;
use kangal_artisan::{CancelToken, Evaluation, Executor, GraphError, NodeId};

/// How many rounds are run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// One more, added to those there are.
    Once,
    /// Until they end.
    All,
}

/// What a run tells while it goes on.
#[derive(Clone, Copy, Debug)]
pub enum Step<'a> {
    /// A round begins, counted from 1, of at most so many.
    Begins {
        number: usize,
        most: usize,
    },
    /// The world begins to compute a block, `at` (from 0) of the `of` blocks
    /// it computes in round `number`. Those that are known are left out.
    Works {
        number: usize,
        block: NodeId,
        at: usize,
        of: usize,
    },
    Finished(&'a Round),
    /// The best design is computed once more, on finer meshes.
    Finer,
}

/// Runs graphs and remembers what their blocks gave last.
#[derive(Clone, Debug, Default)]
pub struct Runner {
    executor: Executor,
    /// What the blocks gave in the last round, for the values on the wires.
    pub seen: Evaluation,
    /// The keys of the tasks of the last round, in the order they were asked
    /// for ([`crate::Task::key`]).
    pub chain: Vec<u64>,
}

/// Says what goes into the next round.
pub(crate) trait Driver {
    fn most(&self) -> usize;

    /// A round of the series that gave nothing in an earlier run, counted
    /// from 0, and what goes into it: it is run again in its place.
    fn again(&mut self) -> Option<(usize, Given)> {
        None
    }

    /// What it wants to know the changes of, at every design; none: of
    /// nothing.
    fn followed(&self) -> Option<Followed<'_>> {
        None
    }

    /// What goes into the round after those of `history`; `None`: there is
    /// nothing more to try.
    fn next(&mut self, history: &History) -> Option<Given>;

    /// The best round so far, counted from 0, and what goes into it, when it
    /// is to be computed once more on finer meshes.
    fn to_check(&mut self) -> Option<(usize, Given)> {
        None
    }

    /// Does `round` keep all limits? None: one of them has no value.
    fn holds(&self, _round: &Round) -> Option<bool> {
        None
    }

    /// Learns from the round `done`, the last of `history` or the one that
    /// was run again; an end when no other is to follow.
    fn after(&mut self, done: &Done, history: &mut History) -> Option<End>;
}

impl Runner {
    pub fn new() -> Runner {
        Runner::default()
    }

    /// Runs rounds of `graph` and adds them to `history`, from where it
    /// ended while the blocks are as they were, else from the start. An
    /// error says why the graph cannot run; the history then stays as it
    /// is.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        graph: &DesignGraph,
        blocks: &Blocks,
        world: &mut dyn World,
        history: &mut History,
        how: How,
        watch: &mut dyn FnMut(Step),
        cancel: &CancelToken,
    ) -> Result<End, GraphError> {
        let drawn = graph.as_drawn();
        let graph: &DesignGraph = &drawn;
        let plan = Plan::of(graph, blocks, world)?;
        let stamps = Stamps::of(graph, blocks, world);
        let repeats = match plan.search {
            Some(id) => {
                // A search that cannot begin leaves the history alone.
                GoalSearch::of(&plan, id, &[])?;
                true
            }
            None => Follow::of(&plan)?.repeats(),
        };
        if !history.is_sound() {
            *history = History::default();
        }
        history
            .designs
            .hold(world.stamp(&dimensions(graph, blocks)));
        let changed = history.stamps.out_of_date(&stamps);
        let is_new = |id: &NodeId| Some(*id) != plan.repeat;
        // Other settings of Repeat may only want more rounds.
        let follows = history.next.is_some() && !changed.iter().any(is_new);
        let mut ended = None;
        if !follows || (how == How::All && !repeats) {
            if how == How::All {
                history.rounds.clear();
            }
            history.first = history.rounds.len();
            history.next = None;
            history.end = None;
            history.best = None;
            history.told.clear();
            history.designs.forget_failures();
            history.tasks.forget_failures();
        } else if how == How::All {
            if history.is_final() && changed.is_empty() {
                ended = history.end.clone();
            }
            if plan.search.is_some() {
                history.designs.forget_failures();
                history.tasks.forget_failures();
            } else if let Some(end) = ended {
                return Ok(end);
            }
        }
        let mut driver: Box<dyn Driver + '_> = match plan.search {
            Some(id) => Box::new(GoalSearch::of(&plan, id, history.series())?),
            None => Box::new(Follow::of(&plan)?),
        };
        history.stamps = stamps;
        let end = loop {
            let again = match how {
                How::All => driver.again(),
                How::Once => None,
            };
            let place = again.as_ref().map(|a| a.0);
            let number = place.unwrap_or(history.series().len()) + 1;
            let given = match again {
                Some((_, given)) => given,
                None => {
                    if let Some(end) = ended {
                        // Nothing new came of what was run again.
                        break end;
                    }
                    if how == How::All && number > driver.most() {
                        break End::Most;
                    }
                    match driver.next(history) {
                        Some(given) => given,
                        None => break End::Searched,
                    }
                }
            };
            watch(Step::Begins {
                number,
                most: driver.most(),
            });
            let Runner {
                executor,
                seen,
                chain,
            } = self;
            let mut means = Means {
                executor,
                world: &mut *world,
                designs: &mut history.designs,
                tasks: &mut history.tasks,
                chain,
                watch: &mut *watch,
                cancel,
            };
            let done = plan.round(number, &given, &mut means);
            let Some(mut done) = done else {
                break End::Stopped;
            };
            done.round.mark_unfinished(world);
            let wanted = driver.followed();
            if let Some(wanted) = wanted.filter(|_| done.round.troubles.is_empty()) {
                let designs = &mut history.designs;
                // Stopped here, the design itself is finished all the same.
                let found = plan.slopes(number, &given, &wanted, world, designs, cancel);
                done.round.slopes = found.unwrap_or_default();
            }
            seen.clone_from(&done.seen);
            done.round.repeated = place.is_some();
            let at = history.first + number - 1;
            match history.rounds.get_mut(at) {
                Some(own) => own.clone_from(&done.round),
                None => history.rounds.push(done.round.clone()),
            }
            let mut end = driver.after(&done, history);
            if history.rounds.get(at).is_some_and(|r| r.holds.is_some()) {
                ended = None;
            }
            if let Some(trouble) = for_all_designs(world, &done.round) {
                // Once it is mended, the rounds begin again.
                history.next = None;
                end = Some(End::Failed(trouble));
            }
            if let Some(own) = history.rounds.get(at) {
                watch(Step::Finished(own));
            }
            if let Some(end) = end {
                break end;
            }
            if how == How::Once {
                break End::Once;
            }
        };
        let is_over = how == How::All && matches!(end, End::Searched | End::Most);
        let is_stopped = is_over
            && plan.check(driver.as_mut(), world, history, watch, cancel) == Checked::Stopped;
        let end = if is_stopped { End::Stopped } else { end };
        history.end = Some(end.clone());
        Ok(end)
    }
}

/// The only trouble of `round`, when every other design would have it too.
fn for_all_designs(world: &dyn World, round: &Round) -> Option<Trouble> {
    let first = round.troubles.first()?;
    let why = world.never()?;
    let is_it = |t: &Trouble| t.why == why;
    round.troubles.iter().all(is_it).then(|| first.clone())
}
