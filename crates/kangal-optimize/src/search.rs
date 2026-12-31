// SPDX-License-Identifier: AGPL-3.0-or-later
//! The search itself: asks for points and is told what they gave.

use crate::bounds::Bounds;
use crate::foretold::Foretold;
use crate::front::unbeaten;
use crate::place::{chosen, distance2, distance_max, held};
use crate::point::{Answer, Point};
use crate::propose::{Known, Look, SAME};
use crate::random::Random;
use crate::sampling::spread;
use crate::steps::Step;
use crate::study::{Study, StudyError};
use crate::surface::{Column, Surface};

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The most points that are computed.
    pub points: usize,
    /// Points of the first look; `None`: from the number of variables.
    pub first: Option<usize>,
    /// A design to begin with: the part as it is.
    pub start: Option<Vec<f64>>,
    /// Another seed gives other first points.
    pub seed: u64,
    /// The answers come with slopes ([`crate::Values::slopes`]): the first look then
    /// needs fewer points. When the first one has none it is as large as
    /// usual.
    pub slopes: bool,
    /// With slopes and one goal: goes from the start step by step along them
    /// instead of looking over the whole ranges (docs/design/goal-search.md,
    /// "Steps").
    pub steps: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            points: 40,
            first: None,
            start: None,
            seed: 1,
            slopes: false,
            steps: false,
        }
    }
}

impl Settings {
    /// Steps have one direction to go, and need slopes for it.
    fn by_steps(&self, study: &Study) -> bool {
        self.steps && self.slopes && study.goals.len() == 1
    }
}

/// Whether what was told could be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    Taken,
    /// Not as many values as goals and limits or as variables, not finite, or
    /// too large to calculate with: counted as failed.
    Unusable,
}

/// A search in progress. It can be kept between points: ask [`Search::next`],
/// compute, [`Search::tell`].
#[derive(Clone, Debug)]
pub struct Search {
    pub(crate) study: Study,
    pub(crate) settings: Settings,
    random: Random,
    pub(crate) points: Vec<Point>,
    /// The places of the points, as parts of the ranges.
    pub(crate) parts: Vec<Vec<f64>>,
    /// Asked for, not yet told.
    open: Vec<Vec<f64>>,
    /// How many were open after the last asking.
    together: usize,
    /// The first look, last point first.
    waiting: Vec<Vec<f64>>,
    /// How many points it has in all.
    look: usize,
    pub(crate) surfaces: Vec<Surface>,
    /// How far near looks go, for each goal.
    reach: Vec<f64>,
    turns: usize,
    settled: usize,
}

/// Places drawn to find one no bound excludes.
const TRIES: usize = 200;
/// A place farther away than so many ranges, and a value larger than this, are no
/// use: their squares and sums must stay finite.
const FAR: f64 = 1e6;
pub(crate) const LARGE: f64 = 1e150;
/// Near looks that found nothing new before the search is done.
const QUIET: usize = 3;
/// The first and the least reach of near looks.
const REACH: (f64, f64) = (0.25, 2e-3);

/// The fewest points a search over so many variables can begin with: one
/// more than span their space, and one to learn from.
pub fn least_points(variables: usize) -> usize {
    variables + 2
}

impl Search {
    pub fn new(study: Study, settings: Settings) -> Result<Search, StudyError> {
        study.check()?;
        let dims = study.variables.len();
        let by_steps = settings.by_steps(&study);
        let least = if by_steps { 2 } else { least_points(dims) };
        if settings.points < least {
            return Err(StudyError::TooFewPoints { needed: least });
        }
        let mut random = Random::new(settings.seed);
        let mut waiting = Vec::new();
        if let Some(start) = &settings.start {
            let parts: Vec<f64> = study
                .variables
                .iter()
                .zip(start)
                .map(|(v, s)| held(v.part(*s), 0.0, 1.0))
                .collect();
            if parts.len() == dims && parts.iter().all(|p| p.is_finite()) {
                waiting.push(study.snap(&parts));
            }
        }
        let first = first_look(&settings, &study);
        if by_steps && waiting.is_empty() {
            waiting.push(study.snap(&study.chosen(&vec![0.5; dims])));
        }
        let count = first - waiting.len();
        let laid = spread(count, dims, &waiting, &mut random);
        waiting.extend(laid.iter().map(|p| study.snap(p)));
        let mut own: Vec<Vec<f64>> = Vec::new();
        for p in waiting {
            // Steps can bring two together.
            if own.iter().all(|q| distance2(&p, q) > SAME * SAME) {
                own.push(p);
            }
        }
        own.reverse();
        Ok(Search {
            reach: vec![REACH.0; study.goals.len()],
            study,
            settings,
            random,
            points: Vec::new(),
            parts: Vec::new(),
            open: Vec::new(),
            together: 1,
            look: own.len(),
            waiting: own,
            surfaces: Vec::new(),
            turns: 0,
            settled: 0,
        })
    }

    /// A search that goes on from points computed before: kept with a file,
    /// or by another search over the same variables. They count as points of
    /// this one, and the first look only fills up what they leave open.
    pub fn going_on(
        study: Study,
        settings: Settings,
        points: &[(Vec<f64>, Answer)],
    ) -> Result<Search, StudyError> {
        let mut own = Search::new(study, settings)?;
        if points.is_empty() {
            return Ok(own);
        }
        for (n, (at, answer)) in points.iter().enumerate() {
            if n == own.look {
                // The first look was over by then.
                own.waiting.clear();
            }
            own.tell(at, answer.clone());
        }
        own.waiting.clear();
        own.lay(own.look.saturating_sub(points.len()));
        Ok(own)
    }

    /// Adds `count` points to the first look, away from all there are.
    fn lay(&mut self, count: usize) {
        let mut all = self.parts.clone();
        all.extend(self.open.iter().chain(&self.waiting).cloned());
        let dims = self.study.variables.len();
        let laid = spread(count, dims, &all, &mut self.random);
        let mut fresh = Vec::new();
        for p in laid.iter().map(|p| self.study.snap(p)) {
            if all.iter().all(|q| distance2(&p, q) > SAME * SAME) {
                all.push(p.clone());
                fresh.push(p);
            }
        }
        self.waiting.splice(0..0, fresh);
    }

    /// Slopes were promised, and the first values came without: looks at as
    /// many points as usual.
    fn do_without_slopes(&mut self) {
        (self.settings.slopes, self.settings.steps) = (false, false);
        let first = first_look(&self.settings, &self.study);
        self.lay(first.saturating_sub(self.look));
        self.look = self.look.max(first);
    }

    pub fn study(&self) -> &Study {
        &self.study
    }

    /// Every point told so far.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Whether the points are used up or nothing better is in sight.
    pub fn is_done(&self) -> bool {
        self.points.len() + self.open.len() >= self.settings.points || self.settled >= QUIET
    }

    /// The next points to compute, at most `count`, to be computed side by
    /// side. None: the search is done, or waits for points that are open.
    pub fn next(&mut self, count: usize) -> Vec<Vec<f64>> {
        let mut out = Vec::new();
        while out.len() < count && !self.is_done() {
            let next = self.waited().or_else(|| self.propose());
            let Some(p) = next else {
                break;
            };
            out.push(self.study.values(&p));
            self.open.push(p);
        }
        self.together = self.open.len().max(1);
        out
    }

    /// The next point of the first look that may exist.
    fn waited(&mut self) -> Option<Vec<f64>> {
        let bounds = self.bounds();
        while let Some(p) = self.waiting.pop() {
            if !bounds.exclude(&p) {
                return Some(p);
            }
        }
        None
    }

    /// What the refused points say about others.
    fn bounds(&self) -> Bounds {
        let of = |is: fn(&Point) -> bool| -> Vec<Vec<f64>> {
            let own = self.points.iter().zip(&self.parts);
            own.filter(|(p, _)| is(p)).map(|o| o.1.clone()).collect()
        };
        let refused = of(|p| matches!(p.answer, Answer::Refused(_)));
        Bounds::of(&refused, &of(|p| p.values().is_some()))
    }

    /// Tells what the point `at` gave.
    pub fn tell(&mut self, at: &[f64], answer: Answer) -> Told {
        let place = self.place(at);
        let has_place = place.is_some();
        let parts = place.unwrap_or_else(|| self.near_place(at));
        self.open.retain(|p| distance2(p, &parts) > 1e-18);
        let (answer, told) = match has_place && self.is_usable(&answer) {
            true => (self.with_sound_slopes(answer), Told::Taken),
            false => (Answer::Failed("no usable values".into()), Told::Unusable),
        };
        let allowed = self.allows(&answer);
        let before: Vec<Option<usize>> = (0..self.study.goals.len())
            .map(|g| self.leader(g))
            .collect();
        self.points.push(Point {
            at: at.to_vec(),
            answer,
            allowed,
        });
        self.parts.push(parts);
        let mut valued = self.points.iter().filter_map(Point::values);
        let first = valued.next().filter(|_| valued.next().is_none());
        if self.settings.slopes && first.is_some_and(|v| v.slopes.iter().all(Option::is_none)) {
            self.do_without_slopes();
        }
        if self.waiting.is_empty() {
            for (g, before) in before.into_iter().enumerate() {
                self.adapt(g, before);
            }
        }
        told
    }

    /// Tells what point `n` of [`Search::points`] gave when it was computed
    /// once more: it had no values before.
    pub fn tell_again(&mut self, n: usize, answer: Answer) -> Told {
        if n >= self.points.len() || !self.is_usable(&answer) {
            return Told::Unusable;
        }
        let answer = self.with_sound_slopes(answer);
        let allowed = self.allows(&answer);
        let point = &mut self.points[n];
        (point.answer, point.allowed) = (answer, allowed);
        if point.values().is_some() {
            // There is more to go by.
            self.settled = 0;
        }
        Told::Taken
    }

    /// Has it as many values as are asked for, all to calculate with, or
    /// none and a reason?
    fn is_usable(&self, answer: &Answer) -> bool {
        let Answer::Values(v) = answer else {
            return true;
        };
        v.goals.len() == self.study.goals.len()
            && v.limits.len() == self.study.limits.len()
            && v.goals.iter().chain(&v.limits).all(|v| v.abs() <= LARGE)
    }

    /// Does it keep all limits?
    pub fn allows(&self, answer: &Answer) -> bool {
        let Answer::Values(v) = answer else {
            return false;
        };
        let mut own = self.study.limits.iter().zip(&v.limits);
        own.all(|(l, v)| l.holds(*v))
    }

    /// The place of `at`, as parts of the ranges, if it is one.
    fn place(&self, at: &[f64]) -> Option<Vec<f64>> {
        let own = self.study.variables.iter().zip(at);
        let parts: Vec<f64> = own.map(|(v, a)| v.part(*a)).collect();
        let is_place = at.len() == self.study.variables.len();
        // Only a variable with choices may stand at one: a very large number
        // of another would read as a choice.
        let mut both = self.study.variables.iter().zip(&parts);
        let is_near = both.all(|(v, p)| match v.choices() {
            Some(_) => chosen(*p).is_some(),
            None => p.abs() <= FAR,
        });
        (is_place && is_near).then_some(parts)
    }

    /// Where a point without a place is counted: every point has one.
    fn near_place(&self, at: &[f64]) -> Vec<f64> {
        let own = self.study.variables.iter().enumerate();
        own.map(|(n, v)| match at.get(n).map(|a| v.part(*a)) {
            Some(p) if !p.is_nan() && v.choices().is_some() => p,
            _ if v.choices().is_some() => v.part(0.0),
            Some(p) if !p.is_nan() => p.clamp(0.0, 1.0),
            _ => 0.5,
        })
        .collect()
    }

    /// Reaches farther after a success, less far after a miss.
    fn adapt(&mut self, goal: usize, before: Option<usize>) {
        let last = self.points.len() - 1;
        let Some(before) = before else {
            return;
        };
        let reach = &mut self.reach[goal];
        if distance_max(&self.parts[last], &self.parts[before]) > *reach * 1.01 {
            // A wide look: says nothing about the reach.
            return;
        }
        let better = self.leader(goal) == Some(last);
        // Of points computed side by side most miss: they count together.
        let factor = if better {
            1.3
        } else {
            0.5f64.powf(1.0 / self.together as f64)
        };
        let reach = &mut self.reach[goal];
        *reach = (*reach * factor).clamp(REACH.1, REACH.0);
    }

    /// The best point by one goal: allowed before not allowed, then the
    /// cost, or how little the limits are passed.
    pub(crate) fn leader(&self, goal: usize) -> Option<usize> {
        let rank = |p: &Point| -> Option<(bool, f64)> {
            let own = if p.allowed {
                p.costs(&self.study)?[goal]
            } else {
                p.passed(&self.study)?
            };
            Some((!p.allowed, own))
        };
        (0..self.points.len())
            .filter_map(|n| rank(&self.points[n]).map(|r| (n, r)))
            .min_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|(n, _)| n)
    }

    /// The best allowed point of a study with one goal.
    pub fn best(&self) -> Option<&Point> {
        let n = self.leader(0)?;
        Some(&self.points[n]).filter(|p| p.allowed)
    }

    /// The point that comes nearest to the limits when none meets them all.
    pub fn nearest(&self) -> Option<&Point> {
        self.leader(0).map(|n| &self.points[n])
    }

    /// The allowed points no other beats in both goals, by the first goal
    /// (the best alone when there is one goal).
    pub fn front(&self) -> Vec<&Point> {
        if self.study.goals.len() == 1 {
            return self.best().into_iter().collect();
        }
        let own: Vec<(&Point, [f64; 2])> = self
            .points
            .iter()
            .filter(|p| p.allowed)
            .filter_map(|p| p.costs(&self.study).map(|c| (p, [c[0], c[1]])))
            .collect();
        let costs: Vec<[f64; 2]> = own.iter().map(|o| o.1).collect();
        unbeaten(&costs).into_iter().map(|n| own[n].0).collect()
    }

    /// Fits the surfaces, goals first, then limits. Open points take the
    /// value the surface has there, so that the next one goes elsewhere.
    fn fit(&mut self) -> bool {
        let (at, good) = self.good();
        if good.len() < 2 {
            return false;
        }
        let of = |(n, told): (usize, Foretold)| {
            let (mut values, mut slopes) = self.column(&good, n);
            match told.helps() {
                true => self.keep_some(&at, &mut slopes),
                false => slopes.clear(),
            }
            let near = self.surfaces.get(n);
            let column = Column {
                values: &values,
                slopes: &slopes,
            };
            let own = Surface::new(&at, column, near);
            if self.open.is_empty() {
                return own;
            }
            let mut at = at.clone();
            for p in &self.open {
                values.push(own.value(p));
                at.push(p.clone());
            }
            slopes.resize(at.len(), None);
            let column = Column {
                values: &values,
                slopes: &slopes,
            };
            Surface::new(&at, column, Some(&own))
        };
        let surfaces = self.foretold().into_iter().enumerate().map(of).collect();
        self.surfaces = surfaces;
        true
    }

    fn propose(&mut self) -> Option<Vec<f64>> {
        if self.settings.by_steps(&self.study) {
            if !self.open.is_empty() {
                // Where it goes next follows from what comes of that.
                return None;
            }
            match self.step() {
                Step::To(p) => return Some(p),
                Step::Done => {
                    self.settled = QUIET;
                    return None;
                }
                Step::Lost => {}
            }
        }
        if !self.fit() {
            // Hardly anything worked so far: keep looking evenly.
            let mut known = self.parts.clone();
            known.extend(self.open.iter().cloned());
            let dims = self.study.variables.len();
            let laid = spread(1, dims, &known, &mut self.random);
            let bounds = self.bounds();
            for _ in 0..TRIES {
                let wild: Vec<f64> = laid[0].iter().map(|_| self.random.part()).collect();
                let p = self.study.snap(&wild);
                let is_known = known.iter().any(|q| distance2(&p, q) <= SAME * SAME);
                if !is_known && !bounds.exclude(&p) {
                    return Some(p);
                }
            }
            return None;
        }
        let goals = self.study.goals.len();
        let mut good: Vec<Vec<f64>> = self.open.clone();
        let (mut failed, mut unfinished) = (Vec::new(), Vec::new());
        for (p, at) in self.points.iter().zip(&self.parts) {
            let own = match p.answer {
                Answer::Values(_) => &mut good,
                Answer::Unfinished(_) => &mut unfinished,
                Answer::Failed(_) | Answer::Refused(_) => &mut failed,
            };
            own.push(at.clone());
        }
        let own_scale = |p: &Point| -> Option<Vec<f64>> {
            let v = p.values()?;
            let both = v.goals.iter().zip(&self.study.goals).zip(&self.surfaces);
            Some(
                both.map(|((v, g), s)| crate::point::signed(g.sense, s.inwards(*v)))
                    .collect(),
            )
        };
        let known = Known {
            study: &self.study,
            good: &good,
            failed: &failed,
            unfinished: &unfinished,
            open: &self.open,
            bounds: self.bounds(),
            goals: self.surfaces[..goals].to_vec(),
            limits: self.surfaces[goals..].to_vec(),
            allowed: self
                .points
                .iter()
                .filter(|p| p.allowed)
                .filter_map(own_scale)
                .collect(),
        };
        self.turns += 1;
        // Of two goals each end of the front gets every fourth point.
        let near = match goals {
            1 => (self.turns % 3 != 0).then_some(0),
            _ => [None, Some(0), None, Some(1)][self.turns % 4],
        };
        if let Some(goal) = near {
            if let Some(leader) = self.leader(goal) {
                let look = |hope| Look::Near {
                    goal,
                    from: &self.parts[leader],
                    reach: self.reach[goal],
                    hope,
                };
                if let Some(p) = known.best(look(false), &mut self.random) {
                    self.settled = 0;
                    return Some(p);
                }
                if !self.open.is_empty() {
                    // The best by the surface is being computed: look beside
                    // it, where the surface is least sure.
                    if let Some(p) = known.best(look(true), &mut self.random) {
                        return Some(p);
                    }
                } else if goals == 1 {
                    // Nothing to gain near the best; a front has more to it.
                    self.settled += 1;
                }
            }
        }
        [true, false]
            .into_iter()
            .find_map(|shy| known.best(Look::Wide { shy }, &mut self.random))
    }
}

/// How many points the first look has.
fn first_look(settings: &Settings, study: &Study) -> usize {
    if settings.by_steps(study) {
        return 1;
    }
    let dims = study.variables.len();
    let least = dims + 2;
    let usual = match settings.slopes {
        true => least,
        false => 3 * dims + 2,
    };
    // Each choice is looked at once when there are not too many.
    let choices = study.variables.iter().filter_map(|v| v.choices()).max();
    let usual = usual.max(choices.unwrap_or(0)).min(settings.points / 2);
    let first = settings.first.unwrap_or(usual);
    first.clamp(least, settings.points)
}

/// Runs a whole search over `compute`, telling `report` after each point.
pub fn search(
    study: Study,
    settings: Settings,
    compute: &mut dyn FnMut(&[f64]) -> Answer,
    report: &mut dyn FnMut(&Search),
    stopped: &dyn Fn() -> bool,
) -> Result<Search, StudyError> {
    let mut own = Search::new(study, settings)?;
    while let Some(at) = own.next(1).pop() {
        if stopped() {
            break;
        }
        let answer = compute(&at);
        own.tell(&at, answer);
        report(&own);
    }
    Ok(own)
}
