// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drop Test and Impact study (docs/design/impact-cases.md): bodies that hit
//! a floor, a wall or each other, followed step by step. The numbers of the
//! solution are made in `values.rs` and `shield.rs`, its skin in `broken.rs`;
//! what flies, and what a turning body let go, is in `flight.rs`; the piece
//! that breaks off in `apart.rs`; the state it starts from in `before.rs`; the
//! shaft bearings in `bearings.rs`; how the materials yield and break in
//! `strength.rs`, and when bolts and welds let go in `breaks.rs`.

mod apart;
mod bearings;
mod before;
mod breaks;
mod broken;
mod courses;
mod flight;
mod shield;
mod strength;
mod values;

use super::loaded::single;
use super::{Computed, Job, OnMesh, Outcome, Parts};
use crate::analysis::{Blow, Hit, ItemId, Study, StudyKind, Values, LOADED};
use crate::analysis_bodies::{face_among, joining, taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::faces;
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::{case_of, solved_bodies};
use crate::build::Shape;
use crate::joint_kinds::damper;
use crate::joint_rating::fastener_values;
use crate::material::Material;
use crate::progress;
use glam::DVec3;
use kangal_analysis::structure::impact::{
    compute_drop_on, compute_impact_on, Before, Curve, Drop, End, Ending, Floor, Impact,
    ImpactStep, Moving, Progress, Sliding, Spin,
};
use kangal_analysis::structure::{skin_of, BodyFace, Load, Structure};
use kangal_analysis::{AnalysisError, Meshed, Watch};
use std::borrow::Cow;
use std::sync::Arc;

pub(super) struct ImpactEngine;

const NONE: AnalysisError = AnalysisError::BadInput("the blow");
/// ms in a second, and mm in a metre.
const KILO: f64 = 1e3;
/// Points of the history.
const SAMPLES: usize = 400;
/// Without a time of its own a blow is followed for so many passes of a wave
/// through everything, or until it is clear of the wall for two.
const PASSES: f64 = 40.0;
const CLEAR: f64 = 2.0;
/// Said of what a connection carried.
const AT_WORST: &str =
    "What it carried at the moment when that was most, held against the strengths under slow loads";

/// The bodies with what holds them together, what acts, and the state they
/// start from.
struct Standing<'a> {
    structure: Structure<'a>,
    loads: Vec<(Load, Curve)>,
    /// How each restraint moves its faces.
    moved: Vec<Option<Curve>>,
    before: Option<Before>,
    /// Which bodies turned until the start, when a piece breaks off: the
    /// piece is the last one.
    turning: Option<Vec<bool>>,
    /// So many of the last joints are shaft bearings.
    bearings: usize,
    /// Behind the joints of the structure.
    connections: Vec<ItemId>,
    /// What the user should know.
    notes: Vec<String>,
}

/// How fast the shaft turned, 1/min.
fn turns_of(kind: StudyKind) -> f64 {
    match kind {
        StudyKind::Impact(Hit {
            thrown: Some(t), ..
        }) => t.turns,
        _ => 0.0,
    }
}

/// Refuses connections that slow things down: the engine has no such force yet, and
/// without it the numbers would be those of another product.
fn refuse_dampers(job: &Job) -> Result<(), AnalysisError> {
    let bodies = taking(job.a, job.source);
    let first = joining(job.a, &bodies).iter().find_map(damper);
    first.map_or(Ok(()), |d| {
        Err(AnalysisError::Condition(format!(
            "{}: a blow cannot count its damping yet. Without it what it joins would feel less \
             force at first and swing on for longer: to compute it so, set the damping to 0 or \
             switch the connection off",
            d.name
        )))
    })
}

impl OnMesh for ImpactEngine {
    /// The state it starts from is a static solution of its own.
    fn stages(&self, study: &Study) -> usize {
        match study.input(LOADED) {
            Some(_) => 3,
            None => 1,
        }
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        if apart::breaking(job.study.kind).is_some() {
            return Err(AnalysisError::Condition(
                "a piece breaks off here and nothing is there to hold it: analyse the body \
                 around it as well"
                    .into(),
            ));
        }
        let study = bearings::left_out(job.study);
        let (structure, loads) = single(job, &study, solid)?;
        let own = [job.material()?];
        let mut stands = Standing {
            structure,
            loads: courses::of_loads(&study, loads)?,
            moved: courses::of_restraints(&study)?,
            before: before::of_solid(job, solid, meshed, watch)?,
            turning: None,
            bearings: 0,
            notes: Vec::new(),
            connections: Vec::new(),
        };
        bearings::put(job, &mut stands, turns_of(job.study.kind), |r| {
            let own = faces(solid, &job.a.with_groups(&r.supports, &r.groups));
            let of = |face| (BodyFace { body: 0, face }, solid);
            own.into_iter().map(of).collect()
        })?;
        let mut out = compute(job, stands, &own, &[meshed], &[], watch)?;
        // As with other cases on a single solid.
        out.parts.bodies.clear();
        Ok(out)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        // Before the meshes, which take long.
        refuse_dampers(job)?;
        let study = bearings::left_out(job.study);
        let mut case = case_of(job.a, &study, job.source, meshes.plan(job.a, job.study)?)?;
        let mut own = job.materials();
        let made = meshes.make(job.a, job.study, None, watch)?;
        let on: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
        let kind = job.study.kind;
        let apart = apart::apart(kind, &case.bodies, &case.structure, &on)?;
        let mut stands = Standing {
            before: before::of_bodies(job, meshes, &on, watch)?,
            structure: case.structure,
            loads: courses::of_loads(&study, case.loads)?,
            moved: courses::of_restraints(&study)?,
            turning: None,
            bearings: 0,
            notes: Vec::new(),
            connections: case.connections,
        };
        let on = match &apart {
            Some(apart) => {
                apart.put(&mut stands, &on);
                own.push(own[apart.body].clone());
                case.bodies.push(case.bodies[apart.body]);
                apart.meshes(&on)
            }
            None => on,
        };
        let bodies = taking(job.a, job.source);
        bearings::put(job, &mut stands, turns_of(kind), |r| {
            let supports = job.a.with_groups(&r.supports, &r.groups);
            let found = supports.iter().filter_map(|s| face_among(&bodies, s));
            let of = |(body, face): (usize, usize)| (BodyFace { body, face }, bodies[body].solid);
            found.map(of).collect()
        })?;
        compute(job, stands, &own, &on, &case.bodies, watch)
    }
}

/// How long a wave of shear needs through everything, s.
fn pass(structure: &Structure, on: &[&Meshed]) -> f64 {
    let mut lo = DVec3::INFINITY;
    let mut hi = DVec3::NEG_INFINITY;
    for x in nodes(on) {
        (lo, hi) = (lo.min(x), hi.max(x));
    }
    let sound = |b: &kangal_analysis::structure::Body| {
        let shear = b.material.young / (2.0 * (1.0 + b.material.poisson));
        (shear / (kangal_analysis::TONNE_PER_MM3 * b.density.unwrap_or(0.0))).sqrt()
    };
    let slowest = (structure.bodies.iter().map(sound)).fold(f64::INFINITY, f64::min);
    (hi - lo).length() / slowest
}

fn nodes<'a>(on: &'a [&'a Meshed]) -> impl Iterator<Item = DVec3> + 'a {
    on.iter().flat_map(|m| m.places())
}

/// A hard wall across the way `toward`, where the first of the nodes is.
fn wall(on: &[&Meshed], before: Option<&Before>, toward: DVec3, friction: f64) -> Floor {
    let moved = before
        .into_iter()
        .flat_map(|b| b.displacement.iter().copied());
    let moved = moved.chain(std::iter::repeat(DVec3::ZERO));
    let ahead = nodes(on).zip(moved).map(|(x, u)| (x + u).dot(toward));
    let first = ahead.fold(f64::MIN, f64::max);
    Floor {
        point: (first * toward).to_array(),
        normal: (-toward).to_array(),
        friction,
    }
}

/// Gives those that fly their speed at the start: the typed one, or that of
/// the body that let them go. The speed of the middle of the fastest, m/s.
fn start(
    hit: &Hit,
    structure: &Structure,
    on: &[&Meshed],
    who: &flight::Who,
    moving: &mut [Moving],
) -> Result<f64, AnalysisError> {
    let Some(thrown) = hit.thrown else {
        let velocity = KILO * hit.speed * DVec3::from_array(hit.blow.direction());
        for (own, _) in moving.iter_mut().zip(&who.flying).filter(|m| *m.1) {
            own.velocity = velocity;
        }
        return Ok(hit.speed);
    };
    let spin = flight::spin(&thrown);
    for (own, _) in moving.iter_mut().zip(&who.turning).filter(|m| *m.1) {
        own.spin = Some(spin);
    }
    let speeds = flight::speeds(structure, on, moving)?;
    let speeds = speeds.iter().zip(&who.flying).filter(|s| *s.1);
    let fastest = speeds
        .map(|(v, _)| v.length())
        .fold(0.0, kangal_field::larger);
    Ok(fastest / KILO)
}

/// Everything of the blow but what flies where.
fn followed(blow: &Blow, loads: Vec<(Load, Curve)>, moving: Vec<Moving>, end: End) -> Impact {
    let class = (blow.filter > 0).then_some(f64::from(blow.filter));
    Impact {
        loads,
        added: blow.added,
        every: class.map(kangal_response::channel::longest_step),
        friction: blow.friction,
        sliding: blow.sliding.map(|s| Sliding {
            friction: s.friction,
            falls: s.falls,
        }),
        itself: blow.itself,
        samples: SAMPLES,
        frames: blow.kept as usize,
        ..Impact::new(moving, end)
    }
}

fn compute(
    job: &Job,
    stands: Standing,
    materials: &[Cow<Material>],
    on: &[&Meshed],
    bodies: &[ItemId],
    watch: &mut Watch,
) -> Outcome {
    let Standing {
        mut structure,
        loads,
        moved,
        before,
        turning,
        bearings,
        mut notes,
        connections,
    } = stands;
    let blow = job.study.kind.blow().ok_or(NONE)?;
    let toward = DVec3::from_array(blow.direction());
    let hit = match job.study.kind {
        StudyKind::Impact(hit) => Some(hit),
        _ => None,
    };
    let mut who = flight::who(hit, bodies, materials.len())?;
    if let Some(turning) = turning {
        who.lets_go(turning);
    }
    let flying = who.flying.clone();
    let rigid = flight::rigid(&blow, bodies, materials.len())?;
    let (mut moving, answers, said) = strength::answers(&blow, materials, job.kelvin());
    notes.extend(said);
    let thrown = hit.and_then(|h| h.thrown);
    if blow.turns != 0.0 && thrown.is_none() {
        let about = DVec3::from_array(blow.about.direction());
        let spin = Spin {
            point: flight::centre(&structure, on, &flying)
                .ok_or(NONE)?
                .to_array(),
            speed: (about * blow.turns * std::f64::consts::PI / 30.0).to_array(),
        };
        for (own, _) in moving.iter_mut().zip(&flying).filter(|m| *m.1) {
            own.spin = Some(spin);
        }
    }
    let breaks = breaks::breaks(job.a, &connections);
    let told = (blow.follow > 0.0).then_some(blow.follow / KILO);
    let mut go_on = |p: &Progress| {
        progress::percent(p.time / p.end);
        true
    };
    let (speed, r) = match job.study.kind {
        StudyKind::Drop(fall) => {
            structure.restraints.clear();
            let drop = Drop {
                friction: blow.friction,
                floor: fall.floor,
                most: told,
                ..Drop::from(fall.height, blow.direction())
            };
            let how = Impact {
                before,
                breaks,
                rigid,
                ..followed(&blow, loads, moving, End::Time(1.0))
            };
            let (r, _) = compute_drop_on(&structure, on, &drop, &how, watch, &mut go_on)?;
            (drop.speed() / KILO, r)
        }
        StudyKind::Impact(hit) => {
            let speed = start(&hit, &structure, on, &who, &mut moving)?;
            let pass = pass(&structure, on);
            let walled = hit.flies.is_none() && who.shields.is_empty();
            let end = match (told, walled) {
                (Some(time), _) => End::Time(time),
                (None, false) => End::Time(PASSES * pass),
                (None, true) => End::Left {
                    most: PASSES * pass,
                    after: CLEAR * pass,
                },
            };
            let way = match thrown {
                Some(_) if walled => flight::way(&structure, on, &moving)?,
                _ => toward,
            };
            let mut how = followed(&blow, loads, moving, end);
            if walled {
                how.floors
                    .push(wall(on, before.as_ref(), way, blow.friction));
            }
            (how.before, how.breaks) = (before, breaks);
            (how.rigid, how.moved) = (rigid, moved);
            let r = compute_impact_on(&structure, on, &how, watch, &mut go_on)?;
            (speed, r)
        }
        _ => return Err(NONE),
    };
    if r.ending == Ending::Stopped {
        return Err(AnalysisError::Stopped);
    }
    let ended = answers.ended(&r);
    // First, since the forces may rest on a gap that was not there.
    notes.splice(0..0, r.warnings.iter().cloned());
    notes.extend(answers.remarks(&r));
    notes.extend(r.notes.iter().cloned());
    notes.extend(r.verdict.doubts.iter().map(ToString::to_string));
    let mut values = values::values(&r, on, speed, thrown.is_some(), ended);
    if !values::filter(&mut values, &r, blow.filter) {
        notes.push(format!(
            "The force could not be read through the filter of class {}: the steps are too long \
             for it",
            blow.filter
        ));
    }
    values::thin(&mut values.history, SAMPLES);
    notes.extend(values.ended.clone());
    // Of numbers that broke down nothing is judged.
    let usable = !r.ending.broke_down();
    if usable {
        values.bearings = bearings::pushes(&r, &structure, bearings);
        values.left = thrown.and_then(|t| flight::left(&t, &structure, on, &flying));
    }
    if usable && !who.shields.is_empty() {
        let named = who.shields.iter();
        let named: Vec<(usize, &str)> = named
            .map(|b| (*b, structure.bodies[*b].name.as_str()))
            .collect();
        let (own, said) = shield::judged(&r, on, &named, &flying, answers.break_anywhere());
        values.shield = own;
        notes.extend(said);
    }
    let elements = r.steps.last().ok_or(NONE)?.field.elements;
    let joined = (&structure, &connections[..]);
    let mut fastened = match usable {
        true => fastener_values(job, joined, &r.joints, &r.fastened),
        false => Vec::new(),
    };
    for own in &mut fastened {
        own.remarks.push(AT_WORST.to_owned());
    }
    let moments: Vec<&[[u32; 3]]> = r.steps.iter().map(|s| &s.field.skin[..]).collect();
    let faces = on.iter().map(|m| m.skin_faces()).collect();
    let drawn = broken::outside(skin_of(on), faces, &moments, job.parabolic());
    let ranges = solved_bodies(bodies, &drawn.skin.bodies);
    let steps = r.steps.into_iter().zip(drawn.hidden);
    let mut fields = Fields {
        skin: Arc::new(Skin {
            nodes: drawn.skin.nodes,
            triangles: drawn.skin.triangles,
            parabolic: job.parabolic(),
            faces: Vec::new(),
        }),
        steps: steps.map(|(s, hidden)| shown(s, hidden)).collect(),
    };
    fields.sort_by_face(&drawn.faces);
    Ok(Computed {
        values: Values::Impact(values),
        elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: ranges,
            joints: fastened,
            notes,
        },
        fields,
    })
}

fn shown(s: ImpactStep, hidden: Vec<u32>) -> Step {
    Step {
        hidden,
        at: KILO * s.time,
        displacement: s.field.displacement,
        von_mises: s.field.von_mises,
        stress: s.field.stress,
        plastic_strain: s.plastic_strain,
        ..Step::default()
    }
}
