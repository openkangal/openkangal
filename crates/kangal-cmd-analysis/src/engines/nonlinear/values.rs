// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came out of a nonlinear case, as the document and the pictures keep
//! it (docs/design/nonlinear-case.md).

use super::On;
use crate::analysis::{
    ItemId, JointCondition, JointState, Loading, NonlinearValues, Peak, StateValue,
};
use crate::analysis_fields::Step;
use crate::engines::room_courses::courses;
use glam::DVec3;
use kangal_analysis::structure::nonlinear::{
    BoltForces, ContactState, Ending, HistoryPoint, NonlinearResult, NonlinearStep, Standing,
};

/// What is known of the way the loads went.
pub(super) struct Of<'a> {
    pub asked: &'a Loading,
    pub creeps: bool,
    /// Of loads that go by steps: how many are done at the end of each stage.
    pub ends: &'a [f64],
}

impl Of<'_> {
    /// How many times the loads act: all go together, and so does what moves
    /// the supports. By steps: how many of them are done.
    fn times(&self, h: &HistoryPoint) -> f64 {
        match self.ends {
            [] => h.moved,
            ends => super::stepped::done(h, ends),
        }
    }

    fn factor(&self, history: &[HistoryPoint], s: &NonlinearStep) -> f64 {
        self.times(&history[s.history])
    }
}

/// The largest of `all`, one per node.
fn peak(nodes: &[DVec3], all: impl Iterator<Item = f64>) -> Peak {
    let largest = all.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
    largest.map_or_else(Peak::default, |(n, value)| Peak {
        value,
        at: nodes[n].into(),
    })
}

/// The node that moves most in any state, and the way it goes there.
fn farthest(steps: &[NonlinearStep]) -> (usize, DVec3) {
    let all = steps
        .iter()
        .flat_map(|s| s.field.displacement.iter().enumerate());
    let most = all.max_by(|a, b| a.1.length_squared().total_cmp(&b.1.length_squared()));
    most.map_or((0, DVec3::ZERO), |(n, d)| (n, d.normalize_or_zero()))
}

/// The load before it falls for the first time: a part that has snapped over
/// may carry more, but nobody gets there without the snap. With its place in
/// the history.
fn first_peak(history: &[HistoryPoint]) -> (usize, f64) {
    let mut most = (0, 0.0);
    for (i, h) in history.iter().enumerate() {
        if h.moved < most.1 {
            break;
        }
        most = (i, h.moved);
    }
    most
}

/// At most `most` of the numbers below `all`, evenly, with the last one and
/// with `also`.
fn thinned(all: usize, most: usize, also: usize) -> Vec<usize> {
    let step = all.div_ceil(most.max(1)).max(1);
    let from_the_end = |i: &usize| (all - 1 - i) % step == 0 || *i == also;
    (0..all).filter(from_the_end).collect()
}

/// The numbers of `r`. Of a way that was found step by step only some steps
/// stay in it; the curve has all of them.
pub(super) fn values(r: &mut NonlinearResult, of: &Of, on: &On) -> NonlinearValues {
    let asked = of.asked;
    let (node, way) = farthest(&r.steps);
    let out_by = |s: &NonlinearStep| s.field.displacement.get(node).map_or(0.0, |d| d.dot(way));
    let (at, largest) = first_peak(&r.history);
    let mut ended: Vec<String> = match &r.ending {
        Ending::Limit(limit) => vec![limit.to_string()],
        Ending::Complete | Ending::Stopped => Vec::new(),
    };
    let went: Vec<f64> = r.history.iter().map(|h| of.times(h)).collect();
    let rooms = courses(&r.rooms, &went);
    let mut reached = r
        .history
        .iter()
        .map(|h| of.times(h))
        .fold(0.0, kangal_field::larger);
    let mut curve = Vec::new();
    if asked.beyond.is_some() {
        curve.push([0.0, 0.0]);
        let all = r.steps.iter().filter(|s| of.factor(&r.history, s) != 0.0);
        curve.extend(all.map(|s| [out_by(s), of.factor(&r.history, s)]));
        reached = largest;
        if at + 1 < r.history.len() {
            let falls = format!(
                "it carries no more than {largest:.4} times its loads; beyond that the load falls"
            );
            ended.insert(0, falls);
        }
        let peak = r.steps.iter().position(|s| s.history == at);
        let kept = thinned(r.steps.len(), asked.kept as usize, peak.unwrap_or(0));
        let mut number = 0..;
        r.steps.retain(|_| {
            let own = number.next();
            own.is_some_and(|n| kept.contains(&n))
        });
    }
    let last = r.steps.last();
    let joints: Vec<_> = r.steps.iter().map(|s| joints(s, on)).collect();
    NonlinearValues {
        states: (r.steps.iter())
            .map(|s| state(&r.history, s, out_by(s), of))
            .collect(),
        joints: if joints.iter().all(Vec::is_empty) {
            Vec::new()
        } else {
            joints
        },
        curve,
        steps: Vec::new(),
        rooms,
        reached,
        ended: (!ended.is_empty()).then(|| ended.join("; ")),
        yielded: r.history.last().map_or(0.0, |h| h.spread.yielded),
        reaction: last.map_or([0.0; 3], |s| held_with(s, on).into()),
        applied: last.map_or([0.0; 3], |s| s.field.applied.into()),
        free: None,
    }
}

/// What all supports do to the part, with those that hold at a point: their
/// joints stand behind the connections.
fn held_with(s: &NonlinearStep, on: &On) -> DVec3 {
    let points = s.joints.iter().filter(|j| j.0 >= on.connections.len());
    s.field.reaction + points.map(|j| j.1.force).sum::<DVec3>()
}

fn state(history: &[HistoryPoint], s: &NonlinearStep, path: f64, of: &Of) -> StateValue {
    let nodes = &s.field.nodes;
    StateValue {
        factor: of.factor(history, s),
        displacement: peak(nodes, s.field.displacement.iter().map(|d| d.length())),
        path,
        von_mises: peak(nodes, s.field.von_mises.iter().copied()),
        plastic_strain: peak(nodes, s.plastic_strain.iter().copied()),
        hours: history[s.history].hours,
        creep_strain: (of.creeps).then(|| peak(nodes, s.creep_strain.iter().copied())),
    }
}

/// What the faces that can part and the bolts carry in `s`.
fn joints(s: &NonlinearStep, on: &On) -> Vec<JointState> {
    let mut out: Vec<JointState> = Vec::new();
    let all = on.structure.joints.iter().zip(on.connections);
    for (number, (joint, &connection)) in all.enumerate() {
        let own = s.contacts.iter().filter(|c| c.name == joint.name);
        out.extend(together(connection, own));
        let bolt = s.bolts.iter().find(|b| b.0 == number);
        out.extend(bolt.map(|b| of_bolt(connection, &b.1)));
    }
    out
}

/// The pieces of one connection as one; `None`: it has none.
fn together<'a>(
    connection: ItemId,
    pieces: impl Iterator<Item = &'a ContactState>,
) -> Option<JointState> {
    let mut force = DVec3::ZERO;
    let mut standing = Vec::new();
    let mut out = JointState {
        connection,
        state: JointCondition::Holding,
        force: 0.0,
        tension: None,
        area: 0.0,
        pressure: 0.0,
        gap: 0.0,
        worn: None,
        entered: None,
    };
    for p in pieces {
        force += DVec3::from(p.force);
        standing.push(p.standing);
        out.area += p.area;
        let most = p
            .pressure
            .iter()
            .map(|n| n.1)
            .fold(0.0, kangal_field::larger);
        out.pressure = out.pressure.max(most);
        out.gap = out.gap.max(p.gap);
        if let Some(worn) = &p.worn {
            let own = out.worn.get_or_insert_default();
            for k in 0..2 {
                own.depth[k] = kangal_field::larger(own.depth[k], worn.depth[k]);
                own.volume[k] += worn.volume[k];
            }
        }
        if let Some(entered) = &p.entered {
            let own = out.entered.get_or_insert_default();
            own.area += entered.area;
            own.force += entered.force;
            own.through |= entered.through;
        }
    }
    out.force = force.length();
    out.state = condition(&standing)?;
    Some(out)
}

/// What is to be said of the wear and of the pressures that entered, at the end.
pub(super) fn said_between(s: &NonlinearStep) -> Vec<String> {
    // Of the distance between two nodes: the mesh does not move with the wear.
    const DEEP: f64 = 0.3;
    // Where a face ends inside an element of the other one, a node stood at three
    // times the pressure beside it, and that was 1.9 times the mean.
    const UNEVEN: f64 = 1.5;
    let mut out = Vec::new();
    for c in &s.contacts {
        if let Some(worn) = c.worn.as_ref().filter(|w| w.part > DEEP) {
            out.push(format!(
                "{}: the wear is {:.1} of the distance between two nodes, and the shape it is \
                 computed on is still the one as drawn: take the answer as a first guess, or \
                 draw the worn shape and go on from there",
                c.name, worn.part
            ));
        }
        let most = c.pressure.iter().map(|p| p.1);
        let most = most.fold(0.0, kangal_field::larger);
        let mean = DVec3::from(c.force).length() / c.area;
        if c.area > 0.0 && most > UNEVEN * mean {
            out.push(format!(
                "Warning: {}: the largest contact pressure, {most:.4} MPa, is {:.1} times the \
                 mean one. At a single node beside the edge of a face it can read up to three \
                 times too high: look where it lies, and halve the size of the elements there",
                c.name,
                most / mean
            ));
        }
        if c.entered.is_some_and(|e| e.through) {
            out.push(format!(
                "{}: the pressure that enters comes through to another edge: it leaks",
                c.name
            ));
        }
    }
    out
}

/// How pieces that stand so stand together; `None`: there are none.
fn condition(all: &[Standing]) -> Option<JointCondition> {
    let any = |s: Standing| all.contains(&s);
    if all.is_empty() {
        None
    } else if all.iter().all(|s| *s == Standing::Open) {
        Some(JointCondition::Open)
    } else if any(Standing::Open) || any(Standing::PartlyOpen) {
        Some(JointCondition::PartlyOpen)
    } else if any(Standing::Sliding) {
        Some(JointCondition::Sliding)
    } else {
        Some(JointCondition::Holding)
    }
}

fn of_bolt(connection: ItemId, b: &BoltForces) -> JointState {
    JointState {
        connection,
        state: JointCondition::Holding,
        force: b.tension.hypot(b.shear),
        tension: Some(b.tension),
        area: 0.0,
        pressure: 0.0,
        gap: 0.0,
        worn: None,
        entered: None,
    }
}

/// The pressure at every node; empty when no faces can part.
fn pressures(s: &NonlinearStep) -> Vec<f64> {
    if s.contacts.is_empty() {
        return Vec::new();
    }
    let mut out = vec![0.0; s.field.nodes.len()];
    for (node, pressure) in s.contacts.iter().flat_map(|c| &c.pressure) {
        if let Some(own) = out.get_mut(*node) {
            *own = f64::max(*own, *pressure);
        }
    }
    out
}

/// The depth worn off at every node; empty when no faces wear.
fn worn(s: &NonlinearStep) -> Vec<f64> {
    let all = s.contacts.iter().filter_map(|c| c.worn.as_ref());
    let mut out = Vec::new();
    for (node, depth) in all.flat_map(|w| &w.nodes) {
        if out.is_empty() {
            out = vec![0.0; s.field.nodes.len()];
        }
        if let Some(own) = out.get_mut(*node) {
            *own = kangal_field::larger(*own, *depth);
        }
    }
    out
}

/// The fields of the states of `v`.
pub(super) fn fields(steps: Vec<NonlinearStep>, v: &NonlinearValues, creeps: bool) -> Vec<Step> {
    let field = |(s, state): (NonlinearStep, &StateValue)| Step {
        at: state.factor,
        contact_pressure: pressures(&s),
        worn_depth: worn(&s),
        displacement: s.field.displacement,
        von_mises: s.field.von_mises,
        stress: s.field.stress,
        plastic_strain: s.plastic_strain,
        creep_strain: if creeps { s.creep_strain } else { Vec::new() },
        ..Step::default()
    };
    steps.into_iter().zip(&v.states).map(field).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_way_keeps_its_end_and_its_peak() {
        assert_eq!(thinned(3, 10, 1), [0, 1, 2]);
        let kept = thinned(101, 10, 33);
        assert!(kept.contains(&33) && kept.contains(&100));
        assert!(kept.len() <= 11, "{kept:?}");
    }

    #[test]
    fn pieces_stand_as_the_worst_of_them_says() {
        use Standing::*;
        assert_eq!(condition(&[]), None);
        assert_eq!(
            condition(&[Holding, Sliding]),
            Some(JointCondition::Sliding)
        );
        assert_eq!(
            condition(&[Holding, Open]),
            Some(JointCondition::PartlyOpen)
        );
        assert_eq!(condition(&[Open, Open]), Some(JointCondition::Open));
    }
}
