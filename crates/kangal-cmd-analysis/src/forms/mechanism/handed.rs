// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loads of a moment of a motion on one part, for a study of its
//! stresses (docs/design/motion.md, "Loads of one part"). They are in
//! balance with the inertia of the part, so nothing has to hold it.

use super::acting;
use super::setting::{refuse, Asked};
use crate::analysis::{Moment, Study};
use crate::analysis_bodies::taking;
use crate::analysis_mechanism::MechanismNow;
use crate::analysis_symbols::axis_of;
use crate::doc::FeatureId;
use crate::engines::{Fed, Job, Telling};
use crate::kinematics::geometry::JointPlace;
use crate::naming::{FaceName, SubName, SubRef};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_motion::{By, Flanks, Moment as Now, OnBody, Outcome as Ran};

/// The feed of these loads (`Input::what`).
#[allow(dead_code)] // until the static case takes it
pub(crate) const MOVING_LOADS: &str = "moving_loads";

/// A force (N) and a moment (N·mm) about `at` that some faces pass on, in
/// the axes the part has in the analysis.
#[allow(dead_code)] // until the static case takes it
#[derive(Clone, Debug)]
pub(crate) struct MovingLoad {
    /// The joint or load it comes from.
    pub name: String,
    pub faces: Vec<FaceName>,
    /// Its joint holds a motion other joints hold too: this is one of many
    /// ways they can share the force.
    pub shared: bool,
    pub at: DVec3,
    pub force: DVec3,
    pub moment: DVec3,
}

/// How the part moves at that moment, in its own axes: mm/s², 1/s, 1/s².
#[allow(dead_code)] // until the static case takes it
#[derive(Clone, Copy, Debug)]
pub(crate) struct Inertia {
    /// The centre of mass, mm.
    pub centre: DVec3,
    /// The pull on each mass that does not come from the turning: the weight
    /// less the acceleration of the centre.
    pub pull: DVec3,
    pub turning: DVec3,
    pub turning_faster: DVec3,
}

#[allow(dead_code)] // until the static case takes it
#[derive(Clone, Debug)]
pub(crate) struct MovingLoads {
    /// s.
    pub time: f64,
    pub on: Vec<MovingLoad>,
    pub inertia: Inertia,
}

/// Two axes this far apart are one: as a sine, and in mm.
const ALONG: f64 = 1e-6;
const BESIDE: f64 = 1e-3;

/// What acts on `body` at the moment `fed` says, of the mechanism study it
/// comes from. The motion is computed again: the document keeps only its
/// curves.
#[allow(dead_code)] // until the static case takes it
pub(crate) fn loads_at(
    job: &Job,
    fed: &Fed,
    body: FeatureId,
) -> Result<MovingLoads, AnalysisError> {
    const GONE: AnalysisError = AnalysisError::BadInput("the study of the mechanism");
    let study: &Study = job.a.study(fed.input.from).ok_or(GONE)?;
    let own = Job {
        a: job.a,
        study,
        source: job.source,
        fed: Vec::new(),
        meshes_from: Vec::new(),
        brought: Vec::new(),
        last: None,
        earlier: None,
        rounds: Default::default(),
        telling: Telling {
            line: String::new(),
            before: job.telling.before,
        },
    };
    let solids = own.bodies()?;
    let mut asked = Asked::of(&own, &solids)?;
    let name = |id: FeatureId| job.source.name(id);
    let group = asked.now.members.get(&body).copied();
    let group = group.ok_or_else(|| refuse(format!("{} is not in the mechanism", name(body))))?;
    if group == 0 {
        return Err(refuse(format!(
            "{} stands still in the mechanism: compute it held, with the forces of its joints",
            name(body)
        )));
    }
    if asked.model.bodies[group].bends.is_some() {
        return Err(refuse(format!(
            "{} bends in the mechanism: its loads at a moment are known for stiff parts only",
            name(body)
        )));
    }
    let with_it = solids.iter().filter(|b| {
        let own = b.solid.feature;
        own != body && asked.now.members.get(&own) == Some(&group)
    });
    if let Some(other) = with_it.map(|b| b.name).next() {
        return Err(refuse(format!(
            "{} moves as one with {other}: what they pass to each other is not known",
            name(body)
        )));
    }
    let mut ran = go(&asked)?;
    let last = asked.run.kept;
    let found = match fed.input.moment {
        Moment::Last => ran.moments.get(last),
        Moment::At(t) if t > asked.run.time => {
            return Err(refuse(format!("the motion ends before {t} s")));
        }
        Moment::At(t) if t <= 0.0 => ran.moments.first(),
        Moment::At(t) => meant(&ran, t),
    };
    let now = match (found.cloned(), fed.input.moment) {
        (Some(m), _) => m,
        // A time between: computed again up to there.
        (None, Moment::At(t)) => {
            let part = t / asked.run.time;
            let kept = (part * asked.run.kept as f64).ceil().max(1.0) as usize;
            (asked.run.time, asked.run.kept) = (t, kept);
            ran = go(&asked)?;
            let there = ran.moments.get(kept).cloned();
            there.ok_or_else(|| short(&ran))?
        }
        (None, Moment::Last) => return Err(short(&ran)),
    };
    let loads = kangal_motion::on_body(&asked.model, &now, group).ok_or(GONE)?;
    let mut on: Vec<(Source, MovingLoad)> = Vec::new();
    for l in &loads.loads {
        let Some(from) = source(&asked, l.by, group) else {
            continue;
        };
        match on.iter_mut().find(|(s, _)| *s == from) {
            Some((_, own)) => {
                own.moment += l.moment + (l.at - own.at).cross(l.force);
                own.force += l.force;
            }
            None => on.push((from, first(&own, &asked, from, l, body)?)),
        }
    }
    for (from, load) in &mut on {
        if let Source::Joint(j) = from {
            load.shared = now.joints[*j].undecided.contains(&true);
        }
    }
    // A gear, rack or cable that shares is told by its joints.
    let tied = ran
        .freedom
        .couplings
        .iter()
        .map(|c| &asked.model.couplings[*c]);
    for c in tied {
        let ends = [c.first.0, c.second.0];
        for (from, load) in &mut on {
            load.shared |= matches!(from, Source::Joint(j) if ends.contains(j));
        }
    }
    Ok(MovingLoads {
        time: loads.time,
        on: on.into_iter().map(|(_, l)| l).collect(),
        inertia: Inertia {
            centre: loads.centre,
            pull: loads.pull,
            turning: loads.turning,
            turning_faster: loads.turning_faster,
        },
    })
}

/// The motion of the study.
fn go(asked: &Asked) -> Result<Ran, AnalysisError> {
    let mut watch = |_: f64| !crate::progress::cancelled();
    kangal_motion::run(&asked.model, &asked.run, &mut watch).map_err(super::why)
}

fn short(ran: &Ran) -> AnalysisError {
    let why = ran
        .ended
        .as_ref()
        .map_or_else(String::new, |e| e.to_string());
    refuse(format!("the motion does not get there: {why}"))
}

/// The study tells the time of a largest force with so many digits: one that is
/// off by less than this part means it.
const ROUNDED: f64 = 5e-4;

/// The moment time `t` stands for: the largest force it was read from, else a
/// kept moment at that very time. All its forces are of that instant.
fn meant(ran: &Ran, t: f64) -> Option<&Now> {
    let off = |m: &&Now| (m.time - t).abs();
    let near = ran.peaks.iter().min_by(|a, b| off(a).total_cmp(&off(b)));
    let near = near.filter(|m| off(m) <= ROUNDED * t);
    near.or_else(|| ran.moments.iter().find(|m| off(m) <= 1e-12 * t))
}

/// What faces stand for: a joint, by its number in the model, or a load, by
/// its number in the study.
#[derive(Clone, Copy, PartialEq)]
enum Source {
    Joint(usize),
    Load(usize),
}

/// Through what a force comes into `body`. What ties two joints of one part
/// is told together, at the first of them.
fn source(asked: &Asked, by: By, body: usize) -> Option<Source> {
    let m = &asked.model;
    Some(match by {
        By::Joint(j) | By::Friction(j) => Source::Joint(j),
        By::Drive(i) => Source::Joint(m.drives[i].joint),
        By::JointSpring(i) => Source::Joint(m.joint_springs[i].joint),
        By::Stop(i) => Source::Joint(m.stops[i].joint),
        By::Coupling(i) => {
            // With teeth on it, both are what the flanks do together.
            let own = |t: &kangal_motion::Teeth| matches!(t.flanks, Flanks::Exact { coupling } if coupling == i);
            if let Some(k) = m.teeth.iter().position(own) {
                return Some(of_teeth(asked, k, body));
            }
            let c = &m.couplings[i];
            let mut both = [c.first.0, c.second.0].into_iter();
            Source::Joint(both.find(|j| m.joints[*j].bodies.contains(&body))?)
        }
        By::Push(i) => Source::Load(asked.acting.pushes[i]),
        By::Spring(i) => Source::Load(asked.acting.springs[i]),
        By::Contact(i) => Source::Load(asked.acting.contacts[i]),
        By::Teeth(i) => of_teeth(asked, i, body),
        By::Belt(i) => Source::Load(asked.acting.belts[i]),
        By::Cam(i) => Source::Load(asked.acting.cams[i]),
    })
}

/// Teeth push on the faces their load stands on; what holds both wheels gets
/// nothing from them but in its joints.
fn of_teeth(asked: &Asked, i: usize, body: usize) -> Source {
    let [a, b] = asked.model.teeth[i].joints;
    let holds = |j: usize| asked.model.joints[j].bodies.contains(&body);
    match holds(a) && holds(b) {
        true => Source::Joint(a),
        false => Source::Load(asked.acting.teeth[i]),
    }
}

/// The first of the forces through `from`, with the faces that pass it on.
fn first(
    job: &Job,
    asked: &Asked,
    from: Source,
    l: &OnBody,
    body: FeatureId,
) -> Result<MovingLoad, AnalysisError> {
    let (name, faces) = match from {
        Source::Joint(j) => {
            let place = &asked.geometry.joints[j];
            let name = asked.model.joints[j].name.clone();
            let faces = faces_of_joint(job, asked.now, place, body);
            (name, faces)
        }
        Source::Load(i) => {
            let load = &job.study.loads[i];
            let on = taking(job.a, job.source);
            let all = acting::faces_of(job, asked.now, &on, load)?;
            let own = all.into_values().flatten();
            let own = own.filter(|(b, _)| on[*b].solid.feature == body);
            let faces = own.flat_map(|(b, faces)| {
                let solid = on[b].solid;
                faces
                    .into_iter()
                    .filter_map(move |f| match solid.name_of(SubRef::Face(f)) {
                        SubName::Face(name) => Some(name),
                        _ => None,
                    })
            });
            (load.name.clone(), faces.collect())
        }
    };
    if faces.is_empty() {
        return Err(refuse(format!(
            "no face of {} is known that {name} acts through: hold the joint by faces, not by \
             axes or points alone",
            job.source.name(body)
        )));
    }
    Ok(MovingLoad {
        name,
        faces,
        shared: false,
        at: l.at,
        force: l.force,
        moment: l.moment,
    })
}

/// The faces of `body` that pass on what the joint at `place` carries: those
/// its constraints stand on, else the round ones about its axis.
pub(super) fn faces_of_joint(
    job: &Job,
    now: &MechanismNow,
    place: &JointPlace,
    body: FeatureId,
) -> Vec<FaceName> {
    let held = now.faces.iter();
    let held = held.filter(|(j, b, _)| *j == place.joint && *b == body);
    let mut out: Vec<FaceName> = Vec::new();
    for (_, _, name) in held {
        if !out.contains(name) {
            out.push(*name);
        }
    }
    let Some(solid) = job.source.solid(Some(body)).filter(|_| out.is_empty()) else {
        return out;
    };
    let way = place.axis.normalize_or_zero();
    let about = |face: &usize| {
        axis_of(solid, *face).is_some_and(|(point, axis)| {
            let beside = (point - place.at).cross(way).length();
            axis.normalize_or_zero().cross(way).length() < ALONG && beside < BESIDE
        })
    };
    let round = (0..solid.faces.len()).filter(about);
    out.extend(round.map(|f| solid.faces[f]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_motion::{Along, Body, Joint, JointKind, Model, Settings, StartAt, Stop};

    /// 1 kg at 1 m/s on a stop of 1e6 N/m at 0.12 s: the time as a table tells
    /// it gives the blow, another one what was then.
    #[test]
    fn a_time_read_from_a_table_means_the_largest_force() {
        let inertia = glam::DMat3::IDENTITY;
        let guide = Joint::new("Guide", JointKind::Prismatic, [0, 1], DVec3::ZERO, DVec3::X);
        let model = Model {
            bodies: vec![
                Body::ground("Floor"),
                Body::new("Block", 1e-3, DVec3::ZERO, inertia),
            ],
            joints: vec![guide],
            stops: vec![Stop {
                name: "End".into(),
                joint: 0,
                along: Along::Slide,
                lower: f64::NEG_INFINITY,
                upper: 120.0,
                stiffness: 1e3,
                bounce: 1.0,
            }],
            start: vec![StartAt {
                joint: 0,
                along: Along::Slide,
                value: None,
                speed: Some(1000.0),
            }],
            ..Model::default()
        };
        let settings = Settings {
            time: 0.5,
            kept: 10,
            ..Settings::default()
        };
        let ran = kangal_motion::run(&model, &settings, &mut |_| true).unwrap();
        let peak = ran.peaks[0].time;
        let push = |m: &Now| {
            let loads = kangal_motion::on_body(&model, m, 1).unwrap().loads;
            kangal_field::largest(loads.iter().map(|l| l.force.length()))
        };
        let told = (peak * 1e4).round() / 1e4;
        let found = meant(&ran, told).unwrap();
        assert_eq!(found.time, peak);
        assert!((push(found) - 1000.0).abs() < 10.0, "{}", push(found));
        assert_eq!(push(meant(&ran, 0.1).unwrap()), 0.0);
        assert!(meant(&ran, 0.13).is_none());
    }
}
