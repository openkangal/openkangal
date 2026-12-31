// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts of a mechanism that bend (docs/design/motion.md, "Bodies that
//! bend"): each comes condensed from another study. Its joints and loads
//! stand on its kept places, which are found by the faces they share.

use super::acting::OnGroup;
use super::handed::faces_of_joint;
use super::outcome::Found;
use super::setting::{refuse, Asked};
use crate::analysis::{Line, CONDENSED_PART, CONDENSED_SECOND, CONDENSED_THIRD};
use crate::analysis_mechanism::MechanismNow;
use crate::build::Shape;
use crate::engines::{BodyOf, Job};
use crate::forms::condensed::{Given, KeptOn};
use crate::kinematics::geometry::JointPlace;
use glam::{DMat3, DVec3};
use kangal_analysis::AnalysisError;
use kangal_condensed::Stored;
use kangal_motion::{BendNode, Bending, Body, Model};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A part that bends further than this part of its size is said.
const FAR: f64 = 0.1;

/// A part that bends.
struct Part<'a> {
    study: String,
    solid: &'a Shape,
    places: Vec<KeptOn>,
    /// The body of the model that rides on its first place; the others follow.
    first: usize,
}

/// The parts of the mechanism that bend, by their groups.
#[derive(Default)]
pub(super) struct Bent<'a>(BTreeMap<usize, Part<'a>>);

/// Nine numbers row by row.
fn table(m: &[f64; 9]) -> DMat3 {
    DMat3::from_cols_array(m).transpose()
}

/// How `part` bends, as the engine of mechanisms takes it.
fn bending(part: &Stored) -> Option<Bending> {
    let b = part.bending.as_ref()?;
    let all = |v: &[[f64; 3]]| v.iter().map(|v| DVec3::from(*v)).collect();
    let node = |p: &kangal_condensed::Place| BendNode {
        at: DVec3::from(p.at),
        ways: all(&p.ways),
        turns: all(&p.turns),
        nearer: p.nearer.iter().map(|g| g.values.clone()).collect(),
    };
    let slowed = |square: &f64| 2.0 * part.ratio * square.max(0.0).sqrt();
    Some(Bending {
        damping: b.squares.iter().map(slowed).collect(),
        squares: b.squares.clone(),
        first: b.first.iter().map(table).collect(),
        second: b.second.iter().map(table).collect(),
        pulls: b.pulls.iter().map(|p| p.values.clone()).collect(),
        nodes: b.places.iter().map(node).collect(),
    })
}

impl<'a> Bent<'a> {
    /// Has the parts `job` takes condensed bend in `model`, whose bodies are
    /// the groups of `now` still.
    pub(super) fn add(
        job: &Job,
        (now, solids): (&MechanismNow, &[BodyOf<'a>]),
        model: &mut Model,
    ) -> Result<Bent<'a>, AnalysisError> {
        let shapes: Vec<&Shape> = solids.iter().map(|b| b.solid).collect();
        let mut out = Bent::default();
        for what in [CONDENSED_PART, CONDENSED_SECOND, CONDENSED_THIRD] {
            let Some(given) = Given::of(job, what, &shapes)? else {
                continue;
            };
            let own = &solids[given.solid];
            let name = own.name;
            let group = now.members.get(&own.solid.feature).copied();
            let group = group.ok_or_else(|| {
                refuse(format!(
                    "{name}, which is to bend, is no part of the mechanism"
                ))
            })?;
            if group == 0 {
                return Err(refuse(format!(
                    "{name} is to bend but stands still in the mechanism: that is not computed"
                )));
            }
            let with_it = solids.iter().filter(|b| {
                let other = b.solid.feature;
                other != own.solid.feature && now.members.get(&other) == Some(&group)
            });
            if let Some(other) = with_it.map(|b| b.name).next() {
                return Err(refuse(format!(
                    "{name} is to bend but moves as one with {other}: unite them in one part and \
                     condense that"
                )));
            }
            if out.0.contains_key(&group) {
                return Err(refuse(format!(
                    "{name} is to bend twice: choose one study for it"
                )));
            }
            let (Some(bends), Some(whole)) = (bending(&given.stored), &given.stored.bending) else {
                return Err(refuse(format!(
                    "{} does not say how {name} bends: hold nothing there and switch on what is \
                     for a mechanism",
                    given.study
                )));
            };
            let bends = Arc::new(bends);
            let centre = DVec3::from(whole.centre);
            let first = model.bodies.len();
            let riders: Vec<Body> = (given.places.iter().enumerate())
                .map(|(k, p)| Body::riding(p.name.as_str(), [group, k], centre, &bends))
                .collect();
            let rows = whole.inertia.map(DVec3::from);
            let inertia = DMat3::from_cols(rows[0], rows[1], rows[2]);
            let mut body = Body::new(now.names[group].as_str(), whole.mass, centre, inertia);
            body.bends = Some(bends);
            model.bodies[group] = body;
            model.bodies.extend(riders);
            let part = Part {
                study: given.study,
                solid: own.solid,
                places: given.places,
                first,
            };
            out.0.insert(group, part);
        }
        Ok(out)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The body of the model `name` stands on by `faces` of `group`.
    fn on(&self, group: usize, faces: &[usize], name: &str) -> Result<usize, AnalysisError> {
        let Some(part) = self.0.get(&group) else {
            return Ok(group);
        };
        let has = |p: &KeptOn| p.faces.iter().any(|f| faces.contains(&f.1));
        let k = part.places.iter().position(has).ok_or_else(|| {
            refuse(format!(
                "{name} is on no kept place of {}: add a Kept Place on its faces there",
                part.study
            ))
        })?;
        Ok(part.first + k)
    }

    /// The bodies of the model the joint at `place` holds together.
    pub(super) fn of_joint(
        &self,
        job: &Job,
        now: &MechanismNow,
        (place, name): (&JointPlace, &str),
    ) -> Result<[usize; 2], AnalysisError> {
        let mut out = place.groups;
        for body in &mut out {
            if let Some(part) = self.0.get(body) {
                let held = faces_of_joint(job, now, place, part.solid.feature);
                let number = |f| part.solid.faces.iter().position(|own| own == f);
                let faces: Vec<usize> = held.iter().filter_map(number).collect();
                *body = self.on(*body, &faces, name)?;
            }
        }
        Ok(out)
    }

    /// The faces a load `name` stands on, by the bodies of the model that
    /// carry them.
    pub(super) fn carrying(
        &self,
        name: &str,
        faces: BTreeMap<usize, OnGroup>,
    ) -> Result<BTreeMap<usize, OnGroup>, AnalysisError> {
        let of = |(group, own): (usize, OnGroup)| {
            let all: Vec<usize> = own.iter().flat_map(|f| f.1.iter().copied()).collect();
            Ok((self.on(group, &all, name)?, own))
        };
        faces.into_iter().map(of).collect()
    }

    /// Refuses a load that wanders over a part that bends.
    pub(super) fn refuse_wandering(
        &self,
        name: &str,
        faces: &BTreeMap<usize, OnGroup>,
    ) -> Result<(), AnalysisError> {
        match faces.keys().find_map(|group| self.0.get(group)) {
            Some(part) => Err(refuse(format!(
                "{name} is on the part of {}, which bends: contacts, teeth, belts and cams are \
                 computed on stiff parts only",
                part.study
            ))),
            None => Ok(()),
        }
    }

    /// Teeth whose wheels turn in a part that bends cannot be followed.
    pub(super) fn refuse_teeth(&self, model: &Model) -> Result<(), AnalysisError> {
        let bent = |j: &usize| {
            let on = &model.joints[*j].bodies;
            on.iter().any(|b| model.bodies[*b].rides.is_some())
        };
        match model.teeth.iter().find(|t| t.joints.iter().any(bent)) {
            Some(t) => Err(refuse(format!(
                "the wheels of {} turn in a part that bends, which teeth are not followed on",
                t.name
            ))),
            None => Ok(()),
        }
    }
}

/// How far each kept place is from where it would be in the stiff part.
pub(super) fn bent(found: &Found) -> Vec<Line> {
    let bodies = &found.asked.model.bodies;
    let riders = bodies.iter().enumerate();
    let riders = riders.filter_map(|(i, b)| Some((i, b, b.rides?[0])));
    let line = |(i, b, on): (usize, &Body, usize)| {
        let from = b.centre - bodies[on].centre;
        let off = |m: &kangal_motion::Moment| {
            let own = &m.places[on];
            (m.places[i].at - own.at - own.direction(from)).length()
        };
        (format!("{}, {}", bodies[on].name, b.name), found.over(off))
    };
    riders.map(line).collect()
}

/// Is a part bent so far that small shapes no longer tell it?
pub(super) fn too_far(asked: &Asked, bent: &[Line]) -> bool {
    let bodies = &asked.model.bodies;
    let riders = bodies.iter().filter_map(|b| Some((b, b.rides?[0])));
    riders.zip(bent).any(|((_, on), line)| {
        let own = bodies
            .iter()
            .filter(|b| b.rides.is_some_and(|r| r[0] == on));
        let arms = own.map(|b| b.centre.distance(bodies[on].centre));
        let size = 2.0 * arms.fold(0.0, kangal_field::larger);
        line.1.iter().any(|p| p[1] > FAR * size)
    })
}
