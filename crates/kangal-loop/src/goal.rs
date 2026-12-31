// SPDX-License-Identifier: AGPL-3.0-or-later
//! Goal Search: the block that chooses the designs itself, with the search
//! of `kangal-optimize` (docs/design/design-loop.md, "Goal Search").

use crate::blocks::option;
use crate::history::{Best, End, History, Round, Told, Trouble};
use crate::open::{open, Open};
use crate::plan::{most, number, refused, Given, Plan, MOST_DESIGNS};
use crate::round::Done;
use crate::run::Driver;
use crate::slopes::Followed;
use kangal_artisan::{
    Access, Graph, GraphError, Group, NodeDef, NodeId, PortRef, PortSpec, Value, ValueType,
};
use kangal_optimize::{Answer, Foretold, Goal, Limit, Point, Search, Sense, Settings, Study};

/// The most designs when nothing else is said.
const MOST: i64 = 30;
/// The setting that has the best design computed once more.
pub(crate) const FINER: &str = "finer";
/// The setting that has all designs on the mesh of the design as it is, moved to their
/// shape: whoever computes them reads it.
pub const FOLLOW: &str = "follow";
/// The setting that has it go along the slopes from the design as it is.
pub(crate) const STEPS: &str = "steps";

pub(crate) fn block() -> NodeDef {
    let port =
        |name, summary| PortSpec::new(name, ValueType::Number, Access::Tree, summary).optional();
    NodeDef {
        id: crate::blocks::SEARCH,
        title: "Goal Search",
        summary: "Tries values of the variables that have a range or a list and no value, and the choices left to it, until nothing better is in sight",
        group: Group::Output,
        inputs: vec![
            port("least", "Values to make as small as possible: a mass"),
            port("most", "Values to make as large as possible: a frequency"),
            port(
                "limits",
                "How much of each limit is used, from Requirement: none may be above 1",
            ),
        ],
        outputs: Vec::new(),
        options: vec![
            option("most", Value::Integer(MOST), "The most designs"),
            option(
                "seed",
                Value::Integer(1),
                "Another number begins with other designs",
            ),
            option(
                "slopes",
                Value::Bool(false),
                "Follow how the results change with the dimensions: more work for each design, far fewer designs when there are several variables",
            ),
            option(
                STEPS,
                Value::Bool(false),
                "Go step by step along these changes from the design as it is: a few designs whatever the number of variables, to the nearest good one instead of the best of all",
            ),
            option(
                FINER,
                Value::Bool(true),
                "The best design is computed once more on a finer mesh before it is called best",
            ),
            option(
                FOLLOW,
                Value::Bool(false),
                "The mesh of the design as it is follows the shape of each design, so that they differ by their shape and not by their meshes; one whose elements would get too poor is meshed anew",
            ),
        ],
        run: |_| Ok(()),
    }
}

pub(crate) struct GoalSearch {
    search: Search,
    most: usize,
    open: Vec<Open>,
    /// What the round in hand tries, in the numbers of the search.
    at: Vec<f64>,
    /// Where the goals come from, then the limits.
    from: Vec<PortRef>,
    /// Are the changes of these followed too?
    slopes: bool,
    /// The rounds without values that another try may bring some, last first.
    again: Vec<usize>,
    /// The one of them under way.
    repeated: Option<usize>,
    /// Is the best design computed once more on finer meshes?
    is_checked: bool,
}

/// What the wires into `port` of `node` come from.
fn wired(graph: &Graph, node: NodeId, port: &str) -> Vec<PortRef> {
    let own = |p: &PortRef| p.node == node && p.port == port;
    let into = graph.wires.iter().filter(|w| own(&w.to));
    into.map(|w| w.from.clone()).collect()
}

impl GoalSearch {
    /// Of block `id`, going on from the rounds of `series`.
    pub(crate) fn of(plan: &Plan, id: NodeId, series: &[Round]) -> Result<Self, GraphError> {
        let graph = plan.graph.graph();
        let open = open(plan)?;
        if open.is_empty() {
            return refused(
                "Goal Search has nothing to change: a Design Variable needs a range or a list and no value, a choice the setting 'search'"
                    .into(),
            );
        }
        let goals = |port, sense| {
            let all = wired(graph, id, port).into_iter();
            all.map(move |from| (from, sense)).collect::<Vec<_>>()
        };
        let goals = [goals("least", Sense::Least), goals("most", Sense::Most)].concat();
        let limits = wired(graph, id, "limits");
        let goal = |(from, sense): &(PortRef, Sense)| Goal {
            name: from.to_string(),
            sense: *sense,
        };
        let limit = |from: &PortRef| Limit::at_most(from.to_string(), 1.0);
        let study = Study {
            variables: open.iter().map(Open::variable).collect(),
            goals: goals.iter().map(goal).collect(),
            limits: limits.iter().map(limit).collect(),
        };
        let node = graph.node(id);
        let most = most(node, "Goal Search", MOST, MOST_DESIGNS)?;
        let now = open.iter().map(|o| o.start(plan));
        // Between choices there is nothing to follow.
        let is_on = |name: &str| node.and_then(|n| n.options.get(name)) == Some(&Value::Bool(true));
        let steps = is_on(STEPS);
        let slopes = (steps || is_on("slopes")) && open.iter().any(|o| o.followed().is_some());
        if steps && goals.len() > 1 {
            return refused(
                "Goal Search cannot go step by step to two goals at once: add them up with weights, or make one of them a limit"
                    .into(),
            );
        }
        let settings = Settings {
            points: most,
            slopes,
            steps,
            start: now.collect(),
            seed: number(node, "seed", 1.0).max(0.0) as u64,
            ..Settings::default()
        };
        let count = goals.len();
        let from: Vec<PortRef> = goals.into_iter().map(|g| g.0).chain(limits).collect();
        let known = |r: &Round| {
            let told = with_slopes(answer(&from, count, r), r, &from, &open, slopes);
            (tried(&open, r), told)
        };
        let known: Vec<(Vec<f64>, Answer)> = series.iter().map(known).collect();
        let search = Search::going_on(study, settings, &known);
        let search = search.or_else(|e| refused(format!("Goal Search {id}: {e}")))?;
        let may_bring = |p: &Point| p.values().is_none() && p.at.iter().all(|v| v.is_finite());
        // The points are the rounds, in their order.
        let points = search.points().iter().zip(series).enumerate();
        let missing = points.filter(|(_, (p, r))| may_bring(p) && r.may_do());
        let mut again: Vec<usize> = missing.map(|(n, _)| n).collect();
        again.reverse();
        Ok(GoalSearch {
            again,
            search,
            most,
            open,
            at: Vec::new(),
            from,
            slopes,
            repeated: None,
            is_checked: node.and_then(|n| n.options.get(FINER)) != Some(&Value::Bool(false)),
        })
    }

    /// What goes into a round that tries `at`.
    fn given(&mut self, at: Vec<f64>) -> Given {
        let mut given = Given::default();
        for (open, at) in self.open.iter().zip(&at) {
            open.give(*at, &mut given);
        }
        self.at = at;
        given
    }

    /// How well the slopes did so far.
    fn told(&self) -> Vec<Told> {
        if !self.slopes {
            return Vec::new();
        }
        let both = self.from.iter().zip(self.search.foretold());
        let one = |(of, f): (&PortRef, Foretold)| Told {
            of: of.clone(),
            right: f.right,
            count: f.of,
            used: f.of > 0 && f.helps(),
        };
        both.map(one).collect()
    }

    /// The best rounds so far. The points are the rounds, in their order.
    fn best(&self) -> Option<Best> {
        let points = self.search.points();
        let round = |p: &Point| points.iter().position(|own| std::ptr::eq(own, p));
        let front = self.search.front();
        let allowed = !front.is_empty();
        let best = match allowed {
            true => front,
            false => self.search.nearest().into_iter().collect(),
        };
        let rounds: Vec<usize> = best.into_iter().filter_map(round).collect();
        (!rounds.is_empty()).then_some(Best {
            rounds,
            allowed,
            finer: None,
        })
    }
}

/// Where a round lies for the search; what had no value has no place, and the
/// search counts the round as failed.
fn tried(open: &[Open], round: &Round) -> Vec<f64> {
    let of = |o: &Open| o.tried(round).unwrap_or(f64::NAN);
    open.iter().map(of).collect()
}

/// What a round says to the search; the first `goals` of `from` are goals.
fn answer(from: &[PortRef], goals: usize, round: &Round) -> Answer {
    let values: Option<Vec<f64>> = from.iter().map(|p| round.number(p)).collect();
    match values {
        Some(v) => Answer::of(&v[..goals], &v[goals..]),
        None => {
            if let Some(t) = round.troubles.iter().find(|t| t.unfinished) {
                return Answer::Unfinished(t.why.clone());
            }
            let why = round.troubles.first().map(|t| t.why.clone());
            let usual = || "a goal or limit is not one number".into();
            Answer::Failed(why.unwrap_or_else(usual))
        }
    }
}

/// `answer` with the slopes the round has, when they are `wanted`: 0 along a
/// choice, which the search passes over.
fn with_slopes(
    answer: Answer,
    round: &Round,
    from: &[PortRef],
    open: &[Open],
    wanted: bool,
) -> Answer {
    if !wanted {
        return answer;
    }
    let followed: Vec<NodeId> = (open.iter().filter_map(Open::followed))
        .map(|(node, _)| node)
        .collect();
    let of = |p: &PortRef| -> Option<Vec<f64>> {
        let mut own = round.slopes.along(p, &followed)?.into_iter();
        let one = |o: &Open| o.followed().map_or(Some(0.0), |_| own.next());
        open.iter().map(one).collect()
    };
    answer.with_slopes(from.iter().map(of).collect())
}

impl Driver for GoalSearch {
    fn followed(&self) -> Option<Followed<'_>> {
        self.slopes.then(|| Followed {
            of: &self.from,
            by: self.open.iter().filter_map(Open::followed).collect(),
        })
    }

    fn most(&self) -> usize {
        self.most
    }

    fn again(&mut self) -> Option<(usize, Given)> {
        let n = self.again.pop()?;
        let at = self.search.points().get(n)?.at.clone();
        self.repeated = Some(n);
        Some((n, self.given(at)))
    }

    fn to_check(&mut self) -> Option<(usize, Given)> {
        // Of two goals many are best, and none of them more than another.
        if !self.is_checked || self.search.study().goals.len() != 1 {
            return None;
        }
        let best = self.best().filter(|b| b.allowed)?;
        let n = *best.rounds.first()?;
        let at = self.search.points().get(n)?.at.clone();
        Some((n, self.given(at)))
    }

    fn holds(&self, round: &Round) -> Option<bool> {
        let goals = self.search.study().goals.len();
        let answer = answer(&self.from, goals, round);
        matches!(answer, Answer::Values(_)).then(|| self.search.allows(&answer))
    }

    fn next(&mut self, _history: &History) -> Option<Given> {
        let at = self.search.next(1).pop()?;
        Some(self.given(at))
    }

    fn after(&mut self, done: &Done, history: &mut History) -> Option<End> {
        // A choice that failed with its block is still the one that was tried.
        let round = &done.round;
        let at = self.open.iter().zip(&self.at);
        let at = at.map(|(o, at)| o.tried(round).or(o.is_choice().then_some(*at)));
        let Some(at) = at.collect::<Option<Vec<f64>>>() else {
            // A variable without a value has none in any round.
            history.next = None;
            let first = done.round.troubles.first().cloned();
            let first = first.unwrap_or_else(|| Trouble::new(None, "there is no design"));
            return Some(End::Failed(first));
        };
        let goals = self.search.study().goals.len();
        let answer = answer(&self.from, goals, &done.round);
        let round = &done.round;
        let answer = with_slopes(answer, round, &self.from, &self.open, self.slopes);
        let repeated = self.repeated.take();
        match repeated {
            Some(n) => self.search.tell_again(n, answer),
            None => self.search.tell(&at, answer),
        };
        history.next = Some(Vec::new());
        history.best = self.best();
        history.told = self.told();
        let points = self.search.points();
        let n = repeated.unwrap_or(points.len().saturating_sub(1));
        // One without values neither holds nor does it not.
        let holds = points.get(n).filter(|p| p.values().is_some());
        let holds = holds.map(|p| p.allowed);
        if let Some(own) = history.rounds.get_mut(history.first + n) {
            own.holds = holds;
        }
        None
    }
}
