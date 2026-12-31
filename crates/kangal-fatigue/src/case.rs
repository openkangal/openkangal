// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fatigue case and its computation node by node
//! (docs/design/fatigue.md).

use crate::curve::Below;
use crate::error::{positive, FatigueError};
use crate::events::{meet, Met};
use crate::history::History;
use crate::judge::{Judge, Judged};
use crate::loading::Loading;
use crate::measure::{largest, principals, Measure};
use crate::plane::{critical, Plane};
use crate::rainflow::Cycle;
use crate::result::{FatigueResult, Note, State, Worst};
use crate::safety::{factor_below, largest_factor, SEARCHED};
use crate::strength::Strength;
use kangal_post::von_mises;

/// What grows when the safety is asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overload {
    /// The loads as a whole: amplitude and mean together. The constant stress
    /// stays.
    #[default]
    Loads,
    /// The amplitudes only, every mean stress stays.
    Amplitude,
}

/// Fatigue from the stress fields of static cases.
#[derive(Clone, Debug)]
pub struct FatigueCase<'a> {
    /// The stress tensors of each static case, one for each node.
    pub fields: Vec<&'a [[f64; 6]]>,
    /// A stress that is always there: a tightened bolt, a press fit, weight.
    pub constant: Option<&'a [[f64; 6]]>,
    pub loading: Loading,
    /// All the loads are taken so many times.
    pub scale: f64,
    pub measure: Measure,
    pub strength: Strength,
    /// The repeats of the loading the part has to stand.
    pub wanted: f64,
    pub overload: Overload,
}

impl<'a> FatigueCase<'a> {
    /// One static case that comes and goes, with the proposed stress and a
    /// wanted life of a million repeats.
    pub fn new(field: &'a [[f64; 6]], loading: Loading, strength: Strength) -> FatigueCase<'a> {
        Self::combined(vec![field], loading, strength)
    }

    /// The same for several static cases.
    pub fn combined(
        fields: Vec<&'a [[f64; 6]]>,
        loading: Loading,
        strength: Strength,
    ) -> FatigueCase<'a> {
        FatigueCase {
            measure: Measure::proposed(fields.len()),
            fields,
            constant: None,
            loading,
            scale: 1.0,
            strength,
            wanted: 1e6,
            overload: Overload::Loads,
        }
    }
}

/// Nodes worked on between two calls of the progress.
const BATCH: usize = 4096;

/// How often the planes are searched for the safety at most, and the part of
/// it a new plane must take away to go on.
const SEARCHES: usize = 40;
const LESS: f64 = 1e-5;

/// Computes the case. `progress` gets the finished share, 0 to 1; `false`
/// stops the computation.
pub fn compute(
    case: &FatigueCase,
    progress: &mut dyn FnMut(f64) -> bool,
) -> Result<FatigueResult, FatigueError> {
    let ready = Ready::new(case)?;
    let count = case.fields[0].len();
    let mut nodes = Vec::with_capacity(count);
    while nodes.len() < count {
        if !progress(nodes.len() as f64 / count as f64) {
            return Err(FatigueError::Stopped);
        }
        let start = nodes.len();
        let batch = BATCH.min(count - start);
        nodes.extend(kangal_geom::parallel::map(batch, |i| ready.node(start + i)));
    }
    progress(1.0);
    if nodes.iter().any(|n| (n.damage + n.safety).is_nan()) {
        return Err(FatigueError::BadInput(
            "a stress for which the life comes out as no number",
        ));
    }
    Ok(gather(case, nodes))
}

/// The result at one node.
pub(crate) struct Node {
    pub life: f64,
    damage: f64,
    pub safety: f64,
    judged: Judged,
    plane: Option<Plane>,
    /// The largest stress in either direction, for stress life.
    peak: f64,
    /// The largest pull.
    pull: f64,
    /// Safety and life if nearly pure shear is taken for a pull.
    as_a_pull: Option<[f64; 2]>,
}

/// A checked case, ready for any node.
pub(crate) struct Ready<'a> {
    case: &'a FatigueCase<'a>,
    history: History<'a>,
    judge: Judge,
    /// With a single field the safety depends on the stress alone: its
    /// largest value with the sign plus and with the sign minus.
    limits: Option<[f64; 2]>,
}

impl<'a> Ready<'a> {
    pub fn new(case: &'a FatigueCase<'a>) -> Result<Ready<'a>, FatigueError> {
        check(case)?;
        let groups = case.loading.groups(case.fields.len())?;
        let mut ready = Ready {
            case,
            history: History::new(&case.fields, case.constant, groups, case.loading.meets()),
            judge: Judge::new(&case.strength, case.measure.shear())?,
            limits: None,
        };
        let searched = matches!(
            case.measure,
            Measure::CriticalNormal | Measure::CriticalShear(_)
        );
        if let (Some(factors), false, Overload::Loads) =
            (ready.history.single(), searched, case.overload)
        {
            ready.limits = Some([1.0, -1.0].map(|sign| {
                largest_factor(ready.allowed(), |k| {
                    let scaled = |g: &Vec<f64>| g.iter().map(|f| f * k * sign).collect();
                    let values: Vec<Vec<f64>> = factors.iter().map(scaled).collect();
                    ready.sum(&values, 1.0).damage
                })
            }));
        }
        Ok(ready)
    }

    /// The damage of one repeat that the wanted life allows.
    fn allowed(&self) -> f64 {
        self.case.strength.damage_limit() / self.case.wanted
    }

    pub fn node(&self, node: usize) -> Node {
        let (mut judged, mut plane, values) = self.judged(node, self.case.scale, 1.0, None);
        let safety = match (plane, &values) {
            (Some(own), _) => {
                let (least, last) = self.on_planes(node, &judged, own);
                // Just above a limit the first look, plane by plane at some
                // distance, can miss the one the safety found.
                let there = self.judged(node, self.case.scale, 1.0, Some(last)).0;
                if there.beats(&judged) {
                    (judged, plane) = (there, Some(last));
                }
                least
            }
            (None, Some(v)) => self.safety_of(node, &judged, v, false),
            (None, None) => f64::INFINITY,
        };
        let limit = self.case.strength.damage_limit();
        let steps = || self.history.at(node, self.case.scale);
        let pull = match &values {
            Some(v) => v.iter().flatten().copied().fold(0.0, kangal_field::larger),
            None => principals(&largest(&steps().groups, von_mises)).values[0],
        };
        let searched = || self.case.measure.as_a_pull(&steps().groups);
        let as_a_pull = values.is_some().then(searched).flatten().map(|v| {
            let own = self.sum(&v, 1.0);
            [self.safety_of(node, &own, &v, true), limit / own.damage]
        });
        Node {
            life: limit / judged.damage,
            damage: self.case.wanted * judged.damage / limit,
            safety,
            peak: values.map_or(0.0, |v| farthest(&v).abs()),
            pull,
            as_a_pull,
            judged,
            plane,
        }
    }

    /// The counted stress through the steps; `None` when planes are searched.
    pub fn values(&self, node: usize) -> Option<Vec<Vec<f64>>> {
        let steps = self.history.at(node, self.case.scale);
        self.case.measure.scalars(&steps.groups)
    }

    /// The damage at `node` with the loads taken `scale` times and the
    /// amplitudes `stretch` times; on `plane` when it is known already.
    fn judged(
        &self,
        node: usize,
        scale: f64,
        stretch: f64,
        plane: Option<Plane>,
    ) -> (Judged, Option<Plane>, Option<Vec<Vec<f64>>>) {
        let steps = self.history.at(node, scale);
        if let Some(values) = self.case.measure.scalars(&steps.groups) {
            return (self.sum(&values, stretch), None, Some(values));
        }
        let shear = self.case.measure.shear();
        let (judged, plane) = match plane {
            Some(p) => (p.judge(&self.judge, &steps, shear, stretch), p),
            None => critical(&self.judge, &steps, shear, stretch),
        };
        (judged, Some(plane), None)
    }

    /// The cycles of events that meet at `node`, with the damage of each: on
    /// its worst plane when planes are searched.
    pub fn met(&self, node: usize) -> (Vec<Met>, Vec<f64>) {
        let mut out = Judged::nothing();
        let steps = self.history.at(node, self.case.scale);
        if let Some(values) = self.case.measure.scalars(&steps.groups) {
            let all = meet(&values, self.history.times());
            let damage = self.judge.met(&all, 1.0, None, &mut out);
            return (all, damage);
        }
        let shear = self.case.measure.shear();
        let (_, plane) = critical(&self.judge, &steps, shear, 1.0);
        plane.met(&self.judge, &steps, shear, 1.0, &mut out)
    }

    fn sum(&self, values: &[Vec<f64>], stretch: f64) -> Judged {
        let mut out = Judged::nothing();
        if self.history.meets() {
            let all = meet(values, self.history.times());
            self.judge.met(&all, stretch, None, &mut out);
            return out;
        }
        for (group, times) in values.iter().zip(self.history.times()) {
            self.judge.history(group, *times, stretch, &mut out);
        }
        out
    }

    /// The loads and the stretch of the amplitudes when what grows is taken
    /// `k` times.
    fn grown(&self, k: f64) -> (f64, f64) {
        match self.case.overload {
            Overload::Loads => (self.case.scale * k, 1.0),
            Overload::Amplitude => (self.case.scale, k),
        }
    }

    /// Without stress, however large the loads.
    fn is_free(&self, judged: &Judged) -> bool {
        judged.severity == 0.0 && judged.damage == 0.0 && self.case.constant.is_none()
    }

    /// The safety of the counted stress `values`, which did `judged`; with
    /// `as_a_pull` by the numbers of [`Measure::as_a_pull`].
    fn safety_of(&self, node: usize, judged: &Judged, values: &[Vec<f64>], as_a_pull: bool) -> f64 {
        if self.is_free(judged) {
            return f64::INFINITY;
        }
        if let (Some(limits), Some(factors)) = (self.limits, self.history.single()) {
            // The value the node has when the factor is 1.
            let (value, factor) = (farthest(values), farthest(&factors));
            let unit = value / factor;
            return limits[usize::from(unit < 0.0)] / unit.abs();
        }
        largest_factor(self.allowed(), |k| {
            let (scale, stretch) = self.grown(k);
            if as_a_pull {
                let steps = self.history.at(node, scale);
                if let Some(v) = self.case.measure.as_a_pull(&steps.groups) {
                    return self.sum(&v, stretch).damage;
                }
            }
            self.judged(node, scale, stretch, None).0.damage
        })
    }

    /// The least safety of all planes. That of `plane`, the worst one under
    /// the loads as they are, is a bracket: only a plane with too much damage
    /// at that factor can have a smaller one, so the planes are searched
    /// there, and again as long as one is found. With the plane it holds on.
    fn on_planes(&self, node: usize, judged: &Judged, mut plane: Plane) -> (f64, Plane) {
        if self.is_free(judged) {
            return (f64::INFINITY, plane);
        }
        let allowed = self.allowed();
        let below = |most: f64, plane: Plane| {
            factor_below(most, allowed, |k| {
                let (scale, stretch) = self.grown(k);
                self.judged(node, scale, stretch, Some(plane)).0.damage
            })
        };
        let mut least = below(SEARCHED.1, plane).unwrap_or(f64::INFINITY);
        // The shear of one cycle grows alike on all planes.
        if self.history.one_cycle() && self.case.measure.shear().is_some() {
            return (least, plane);
        }
        for _ in 0..SEARCHES {
            if least == 0.0 {
                break;
            }
            let most = least.min(SEARCHED.1);
            let (scale, stretch) = self.grown(most);
            let (_, Some(worse), _) = self.judged(node, scale, stretch, None) else {
                break;
            };
            let Some(own) = below(most, worse) else {
                break;
            };
            let done = own > (1.0 - LESS) * least;
            (least, plane) = (own, worse);
            if done {
                break;
            }
        }
        (least, plane)
    }
}

/// The value farthest from zero; the first of equal ones.
fn farthest(values: &[Vec<f64>]) -> f64 {
    let far = |best: f64, v: &f64| if v.abs() > best.abs() { *v } else { best };
    values.iter().flatten().fold(0.0, far)
}

fn check(case: &FatigueCase) -> Result<(), FatigueError> {
    let Some(first) = case.fields.first() else {
        return Err(FatigueError::BadInput("at least one static case"));
    };
    if first.is_empty() {
        return Err(FatigueError::BadInput("a mesh with nodes"));
    }
    for field in case.fields.iter().chain(&case.constant) {
        if field.len() != first.len() {
            return Err(FatigueError::Sizes {
                expected: first.len(),
                got: field.len(),
            });
        }
        if field.iter().flatten().any(|s| !s.is_finite()) {
            return Err(FatigueError::BadInput("a stress that is no number"));
        }
    }
    positive(case.scale, "the factor on the loads")?;
    positive(case.wanted, "the wanted life")?;
    case.measure.check()?;
    if case.loading.meets() && matches!(case.strength, Strength::Strain(_)) {
        return Err(FatigueError::Together(
            "events that meet in the worst order have no path of the local strains: let them come in the order they stand, or go by the S-N curve",
        ));
    }
    if case.overload == Overload::Amplitude {
        if matches!(case.strength, Strength::Strain(_)) {
            return Err(FatigueError::Together(
                "strain life has no safety for the amplitude alone: the mean stress follows from it",
            ));
        }
        if case.measure.shear().is_some() {
            return Err(FatigueError::Together(
                "the shear of a plane has no safety for the amplitude alone: its normal stress grows with the load",
            ));
        }
    }
    Ok(())
}

fn gather(case: &FatigueCase, nodes: Vec<Node>) -> FatigueResult {
    let state = |n: &Node| match n.judged {
        j if j.damage.is_infinite() => State::Broken,
        j if j.above => State::AboveCurve,
        j if j.damage > 0.0 => State::Finite,
        _ => State::Endless,
    };
    let states: Vec<State> = nodes.iter().map(state).collect();
    let worst = (0..nodes.len())
        .min_by(|&a, &b| {
            let (a, b) = (&nodes[a], &nodes[b]);
            (a.safety.total_cmp(&b.safety)).then(b.damage.total_cmp(&a.damage))
        })
        .unwrap_or(0);
    FatigueResult {
        life: nodes.iter().map(|n| n.life).collect(),
        damage: nodes.iter().map(|n| n.damage).collect(),
        safety: nodes.iter().map(|n| n.safety).collect(),
        cycle: nodes.iter().map(|n| n.judged.worst).collect::<Vec<Cycle>>(),
        plane: (nodes.iter())
            .map(|n| n.plane.map(|p| p.normal))
            .collect::<Option<Vec<_>>>(),
        worst: Worst {
            node: worst,
            life: nodes[worst].life,
            damage: nodes[worst].damage,
            safety: nodes[worst].safety,
        },
        notes: notes(case, &nodes, &states),
        state: states,
    }
}

fn notes(case: &FatigueCase, nodes: &[Node], states: &[State]) -> Vec<Note> {
    let mut out = Vec::new();
    if case.strength.estimated() {
        out.push(Note::Estimated);
    }
    let mut count = |n: usize, note: fn(usize) -> Note| {
        if n > 0 {
            out.push(note(n));
        }
    };
    let having = |s: State| states.iter().filter(|x| **x == s).count();
    count(having(State::Broken), Note::Broken);
    count(having(State::AboveCurve), Note::AboveCurve);
    if let Strength::Stress(s) = &case.strength {
        let over = |n: &&Node| s.yielding.is_some_and(|y| n.peak > y);
        count(nodes.iter().filter(over).count(), Note::Yielding);
        let torn = |n: &&Node| {
            let over = s.tensile.is_some_and(|t| n.pull > t);
            over && n.judged.damage.is_finite()
        };
        count(nodes.iter().filter(torn).count(), Note::AboveTensile);
        let spared = |n: &&Node| n.judged.spared && n.judged.damage > 0.0;
        count(nodes.iter().filter(spared).count(), Note::SmallCyclesFree);
        if s.below == Below::AsCurve && s.curve.ends_open() {
            out.push(Note::CurveGoesOn);
        }
    }
    out.extend(push_or_pull(nodes));
    out
}

/// Places in nearly pure shear that would be the worst ones as a pull.
fn push_or_pull(nodes: &[Node]) -> Option<Note> {
    let told = nodes.iter().map(|n| n.safety).fold(f64::INFINITY, f64::min);
    let worse = |p: &[f64; 2]| p[0] < 0.99 * told;
    let all = nodes.iter().filter_map(|n| n.as_a_pull).filter(worse);
    let least = all.clone().min_by(|a, b| a[0].total_cmp(&b[0]))?;
    Some(Note::PushOrPull {
        nodes: all.count(),
        safety: least[0],
        life: least[1],
    })
}
