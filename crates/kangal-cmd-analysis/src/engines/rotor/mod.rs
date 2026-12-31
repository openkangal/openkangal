// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rotor Dynamics study (docs/design/study-kinds.md, "Rotors"): the bodies become a
//! row of beams and wheels about the axis of the first bearing seat. One that
//! twists instead of bending is in [`twist`].

mod twist;

use super::{elastic, on_faces, Computed, Job, OnMesh, Outcome, Parts};
use crate::analysis::{
    BearingAt, CriticalValue, ItemId, Restraint, RotorValues, Speeds, StiffnessRange, StudyKind,
    Uneven, Values,
};
use crate::analysis_bodies::{face_among, material_of_body, mesh_of_body, taking};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_case::{faces, mesh_spec};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::analysis_symbols::{axis_of, weighted_middle};
use crate::build::Shape;
use crate::forms::{bearing, condensed};
use glam::DVec3;
use kangal_analysis::structure::{
    self, rotor_of, BearingPlace, Body, RotorModel, RotorPlan, Structure,
};
use kangal_analysis::{AnalysisError, Meshed, Stage, Watch};
use kangal_rotor::{Bearing, BearingPoint, Campbell, Rotor, RotorError, Whirl};
use std::f64::consts::TAU;
use std::sync::Arc;

pub(super) struct RotorEngine;

/// The speeds computed between rest and the highest one.
const STEPS: usize = 30;
/// Beams along the shaft, at least; its shoulders are places of their own.
const PIECES: usize = 24;
/// Two seats are about one axis when they differ by less, as a part of a
/// millimetre and of the angle.
const COAXIAL: f64 = 1e-3;

/// A line in space the rotor turns about.
#[derive(Clone, Copy)]
struct Axis {
    point: DVec3,
    direction: DVec3,
}

impl Axis {
    fn along(&self, p: DVec3) -> f64 {
        (p - self.point).dot(self.direction)
    }

    fn is_same(&self, point: DVec3, direction: DVec3) -> bool {
        let off = (point - self.point).reject_from_normalized(self.direction);
        direction.cross(self.direction).length() < COAXIAL && off.length() < COAXIAL
    }
}

/// One of the bodies with the faces of a restraint on it.
type On<'a> = (usize, &'a Shape, Vec<usize>);

/// The bodies as a rotor, before they are meshed.
pub(crate) struct Turning<'a> {
    pub structure: Structure<'a>,
    pub plan: RotorPlan,
    /// Across the axis, unit: the direction `x` of the motions, the way down
    /// of the first bearing that says one.
    pub x: DVec3,
    /// The analysed bodies; none for a single solid.
    pub ids: Vec<ItemId>,
    /// Where the middle of the faces of each load is along the axis, from the
    /// point of the plan, mm.
    pub loads: Vec<f64>,
}

/// Two directions across the axis and square to each other, with which the
/// motions are drawn; the shaft turns from the first to the second.
pub(crate) fn across(turning: &Turning) -> [DVec3; 2] {
    let axis = turning.plan.direction.normalize();
    [turning.x, axis.cross(turning.x)]
}

/// The way `u` calls down, square to `axis`.
fn way_down(u: &Uneven, axis: DVec3) -> Option<DVec3> {
    let across = DVec3::from(u.down.direction()).reject_from_normalized(axis);
    // Nearer to the axis than 30 degrees it says nothing across it.
    (across.length() > 0.5).then(|| across.normalize())
}

/// The values of an uneven bearing in the directions `x` and `y`.
fn uneven_points(u: &Uneven, across: [f64; 2], down: DVec3, [x, y]: [DVec3; 2]) -> BearingPoint {
    let (cos, sin) = (down.dot(x), down.dot(y));
    // Its own directions down and across, in those of the rotor.
    let own = [[cos, sin], [-sin, cos]];
    let turned = |k: [[f64; 2]; 2]| {
        [0, 1].map(|r| {
            [0, 1].map(|c| {
                let parts = [0, 1]
                    .map(|i| -> f64 { (0..2).map(|j| own[i][r] * k[i][j] * own[j][c]).sum() });
                parts[0] + parts[1]
            })
        })
    };
    let table = |down: f64, across: f64, [a, b]: [f64; 2]| turned([[down, a], [b, across]]);
    BearingPoint {
        speed: 0.0,
        stiffness: table(u.stiffness, across[0], u.coupled_stiffness),
        damping: table(u.damping, across[1], u.coupled_damping),
        tilting: 0.0,
    }
}

fn plan<'s>(
    job: &Job,
    on: impl Fn(&[crate::analysis::Support]) -> Vec<On<'s>>,
) -> Result<(RotorPlan, DVec3), AnalysisError> {
    let refused = |name: &str, why: &str| AnalysisError::Condition(format!("{name} {why}"));
    let mut axis: Option<Axis> = None;
    let mut x: Option<DVec3> = None;
    let mut bearings = Vec::new();
    let mut wheels = Vec::new();
    for r in &job.study.restraints {
        let found = on(&job.a.with_groups(&r.supports, &r.groups));
        let Restraint::ShaftBearing {
            stiffness,
            damping,
            faster,
            uneven,
        } = r.what
        else {
            wheels.extend(found.iter().map(|f| f.0));
            continue;
        };
        let (mut sum, mut area) = (DVec3::ZERO, 0.0);
        for (_, solid, faces) in &found {
            for f in faces {
                let (point, direction) =
                    axis_of(solid, *f).ok_or_else(|| refused(&r.name, "is not on a round seat"))?;
                let direction = direction.normalize();
                let own = axis.get_or_insert(Axis { point, direction });
                if !own.is_same(point, direction) {
                    return Err(refused(&r.name, "is not on the axis of the first bearing"));
                }
            }
            let own = weighted_middle(solid, faces);
            (sum, area) = (sum + own.0, area + own.1);
        }
        let axis = axis.ok_or_else(|| refused(&r.name, "stands on no face"))?;
        let points = match (bearing::points_of(job, r.id, damping)?, uneven) {
            (Some(calculated), _) => calculated,
            (None, Some(u)) => {
                let down = way_down(&u, axis.direction);
                let down =
                    down.ok_or_else(|| refused(&r.name, "has its way down along the shaft"))?;
                let x = *x.get_or_insert(down);
                let frame = [x, axis.direction.cross(x)];
                vec![uneven_points(&u, [stiffness, damping], down, frame)]
            }
            (None, None) => points_of(stiffness, damping, faster),
        };
        bearings.push(BearingPlace {
            at: axis.along(sum / area),
            points,
        });
    }
    let axis = axis.ok_or(AnalysisError::BadInput("the bearings of the rotor"))?;
    wheels.sort_unstable();
    wheels.dedup();
    let plan = RotorPlan {
        point: axis.point,
        direction: axis.direction,
        wheels,
        bearings,
        pieces: PIECES,
        loss_time: 0.0,
    };
    Ok((
        plan,
        x.unwrap_or_else(|| axis.direction.any_orthonormal_vector()),
    ))
}

/// What a bearing does over the speed.
fn points_of(stiffness: f64, damping: f64, faster: Option<BearingAt>) -> Vec<BearingPoint> {
    let mut out = Bearing::even(0, stiffness, damping).points;
    if let Some(at) = faster {
        let other = Bearing::even(0, at.stiffness, at.damping).points;
        out.extend(other.into_iter().map(|p| BearingPoint {
            speed: per_second(at.speed),
            ..p
        }));
    }
    out
}

/// Where the loads of the study stand along the axis of `plan`.
fn load_places<'s>(
    job: &Job,
    plan: &RotorPlan,
    on: impl Fn(&[crate::analysis::Support]) -> Vec<On<'s>>,
) -> Vec<f64> {
    let axis = Axis {
        point: plan.point,
        direction: plan.direction.normalize(),
    };
    let of = |supports: &[crate::analysis::Support], groups: &[ItemId]| {
        let (mut sum, mut area) = (DVec3::ZERO, 0.0);
        for (_, solid, faces) in on(&job.a.with_groups(supports, groups)) {
            let own = weighted_middle(solid, &faces);
            (sum, area) = (sum + own.0, area + own.1);
        }
        axis.along(sum / area.max(f64::MIN_POSITIVE))
    };
    let loads = job.study.loads.iter();
    loads.map(|l| of(&l.supports, &l.groups)).collect()
}

/// The single `solid` as a rotor.
pub(crate) fn turning_solid<'a>(job: &Job, solid: &'a Shape) -> Result<Turning<'a>, AnalysisError> {
    let own = job.material()?;
    let on = |supports: &[crate::analysis::Support]| vec![(0, solid, faces(solid, supports))];
    let (plan, x) = plan(job, on)?;
    let body = Body {
        name: own.name.clone(),
        solid: &solid.solid,
        material: elastic(&own),
        by_place: None,
        density: Some(own.density),
        expansion: None,
        mesh: mesh_spec(job.a.mesh_of(job.study), solid, job.source),
    };
    Ok(Turning {
        structure: Structure {
            bodies: vec![body],
            ..Structure::default()
        },
        loads: load_places(job, &plan, on),
        plan,
        x,
        ids: Vec::new(),
    })
}

/// The bodies that take part as a rotor, without those `beside`, which do not
/// turn with it.
pub(crate) fn turning_bodies_but<'a>(
    job: &Job<'a>,
    beside: &[ItemId],
) -> Result<Turning<'a>, AnalysisError> {
    let mut on = taking(job.a, job.source);
    on.retain(|t| !beside.contains(&t.entry.id));
    let on_faces = |supports: &[crate::analysis::Support]| {
        let found: Vec<_> = supports.iter().filter_map(|s| face_among(&on, s)).collect();
        let of = |body: usize| {
            let own = found.iter().filter(|f| f.0 == body).map(|f| f.1);
            (body, on[body].solid, own.collect::<Vec<_>>())
        };
        let all = (0..on.len()).map(of);
        all.filter(|f| !f.2.is_empty()).collect::<Vec<_>>()
    };
    let (plan, x) = plan(job, on_faces)?;
    let mut bodies = Vec::new();
    for t in &on {
        let own = material_of_body(job.a, job.study, job.source, t.entry);
        let own = own
            .ok_or_else(|| AnalysisError::Condition(format!("{} has no material", t.entry.name)))?;
        bodies.push(Body {
            name: t.entry.name.clone(),
            solid: &t.solid.solid,
            material: elastic(&own),
            by_place: None,
            density: Some(own.density),
            expansion: None,
            mesh: mesh_spec(
                &mesh_of_body(job.a, job.study, t.entry),
                t.solid,
                job.source,
            ),
        });
    }
    Ok(Turning {
        structure: Structure {
            bodies,
            ..Structure::default()
        },
        loads: load_places(job, &plan, on_faces),
        plan,
        x,
        ids: on.iter().map(|t| t.entry.id).collect(),
    })
}

impl OnMesh for RotorEngine {
    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        condensed::beside(job)?;
        compute(job, &turning_solid(job, solid)?, &[meshed], watch)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let beside: Vec<ItemId> = condensed::beside(job)?.into_iter().collect();
        let turning = turning_bodies_but(job, &beside)?;
        let made = meshes.make(job.a, job.study, None, watch)?;
        let on = taking(job.a, job.source);
        let own = made.iter().zip(&on);
        let own = own.filter(|(_, t)| !beside.contains(&t.entry.id));
        let meshed: Vec<&Meshed> = own.map(|(m, _)| &**m).collect();
        compute(job, &turning, &meshed, watch)
    }
}

pub(crate) fn failed(e: RotorError) -> AnalysisError {
    match e {
        RotorError::Stopped => AnalysisError::Stopped,
        other => AnalysisError::Solve(other.to_string()),
    }
}

fn compute(job: &Job, turning: &Turning, meshed: &[&Meshed], watch: &mut Watch) -> Outcome {
    let StudyKind::Rotor(speeds) = job.study.kind else {
        return Err(AnalysisError::BadInput("the speeds"));
    };
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let plan = &turning.plan;
    let mut model = rotor_of(&turning.structure, meshed, plan)?;
    if !speeds.twisting {
        stand(job, turning, &mut model)?;
    }
    let drawn = structure::skin_of(meshed);
    if speeds.map.is_some() && !speeds.twisting && model.rotor.housing.is_some() {
        return Err(AnalysisError::Condition(
            "critical speeds over the stiffness of the bearings are for bearings on solid ground: \
             switch that off, or take the condensed part away"
                .into(),
        ));
    }
    if speeds.twisting {
        let found = twist::compute(job, turning, &model, speeds, &drawn.nodes, watch.stopped)?;
        return Ok(computed(job, turning, model, drawn, meshed, found));
    }
    let most = per_second(speeds.most);
    let steps: Vec<f64> = (0..=STEPS)
        .map(|i| most * i as f64 / STEPS as f64)
        .collect();
    let stopped = || (watch.stopped)();
    let mut orders = vec![1.0];
    orders.extend((speeds.also > 0.0 && speeds.also != 1.0).then_some(speeds.also));
    let found = (model.rotor)
        .campbell(&steps, speeds.motions as usize, &orders, &stopped)
        .map_err(failed)?;
    let steps = shapes(&model, &found, speeds, turning, &drawn.nodes)?;
    let mut values = values(&found);
    if let Some(range) = speeds.map {
        values.map = map(&model.rotor, range, speeds.motions as usize, watch.stopped)?;
    }
    let found = (values, steps);
    Ok(computed(job, turning, model, drawn, meshed, found))
}

/// Puts the bearings of `model` on the condensed part the study takes.
pub(crate) fn stand(
    job: &Job,
    turning: &Turning,
    model: &mut RotorModel,
) -> Result<(), AnalysisError> {
    let stations = &model.rotor.stations;
    let length = stations
        .last()
        .zip(stations.first())
        .map_or(0.0, |(b, a)| b - a);
    model.rotor.housing = condensed::under(job, turning, length)?;
    if model.rotor.housing.is_some() {
        model.notes.push(
            "the bearings stand on a part that gives way: its motions are among those of the \
             rotor, the pictures show the rotor alone"
                .into(),
        );
    }
    Ok(())
}

/// The numbers and the shapes as the outcome of the study.
fn computed(
    job: &Job,
    turning: &Turning,
    model: RotorModel,
    drawn: structure::Skins,
    meshed: &[&Meshed],
    (values, steps): (RotorValues, Vec<Step>),
) -> Computed {
    Computed {
        values: Values::Rotor(values),
        elements: meshed.iter().map(|m| m.elements()).sum(),
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(&turning.ids, &drawn.bodies),
            joints: Vec::new(),
            notes: model.notes,
        },
        fields: on_faces(
            Fields {
                skin: Arc::new(Skin {
                    nodes: drawn.nodes,
                    triangles: drawn.triangles,
                    parabolic: job.parabolic(),
                    faces: Vec::new(),
                }),
                steps,
            },
            meshed,
        ),
    }
}

/// The station nearest to the place `at` along the axis.
pub(crate) fn nearest(rotor: &Rotor, at: f64) -> usize {
    let away = |i: &usize| (rotor.stations[*i] - at).abs();
    let all = 0..rotor.stations.len();
    all.min_by(|a, b| away(a).total_cmp(&away(b))).unwrap_or(0)
}

/// Turns per minute to rad/s, and back.
pub(crate) fn per_second(speed: f64) -> f64 {
    speed * TAU / 60.0
}

pub(crate) fn per_minute(speed: f64) -> f64 {
    speed * 60.0 / TAU
}

fn values(c: &Campbell) -> RotorValues {
    let line = |points: &Vec<Option<kangal_rotor::LinePoint>>| {
        let of = |(speed, p): (&f64, &Option<kangal_rotor::LinePoint>)| {
            Some([per_minute(*speed), p.as_ref()?.omega / TAU])
        };
        c.speeds.iter().zip(points).filter_map(of).collect()
    };
    RotorValues {
        criticals: (c.criticals.iter())
            .map(|c| CriticalValue {
                speed: per_minute(c.speed),
                sense: c.sense,
                damping: c.damping_ratio,
                order: c.order,
            })
            .collect(),
        lines: c.lines.iter().map(line).collect(),
        stable_up_to: c.stable_up_to.map(per_minute),
        remainder: c.remainder,
        twist: None,
        map: Vec::new(),
    }
}

/// The stiffnesses the bearings are tried with, evenly by their logarithm.
const TRIED: usize = 60;

/// The critical speeds over the stiffness of all bearings.
fn map(
    rotor: &Rotor,
    range: StiffnessRange,
    count: usize,
    stopped: fn() -> bool,
) -> Result<Vec<Vec<[f64; 2]>>, AnalysisError> {
    let whole = (range.most / range.least).ln();
    let at = |i: usize| range.least * (whole * i as f64 / TRIED as f64).exp();
    let stiffness: Vec<f64> = (0..=TRIED).map(at).collect();
    let found = rotor.critical_map(&stiffness, count, &|| stopped());
    let shown = |line: Vec<[f64; 2]>| -> Vec<[f64; 2]> {
        line.into_iter().map(|[k, w]| [k, per_minute(w)]).collect()
    };
    Ok(found.map_err(failed)?.into_iter().map(shown).collect())
}

/// How the bodies bend at each critical speed, at the moment the motion is
/// widest; the largest displacement is 1.
fn shapes(
    model: &RotorModel,
    found: &Campbell,
    speeds: Speeds,
    turning: &Turning,
    nodes: &[DVec3],
) -> Result<Vec<Step>, AnalysisError> {
    let [x, y] = across(turning);
    let mut all = Vec::new();
    for c in &found.criticals {
        let own = (model.rotor)
            .whirls(c.speed, speeds.motions as usize + 4)
            .map_err(failed)?;
        let off = |w: &Whirl| (w.omega - c.order * c.speed).abs();
        let Some(own) = own.into_iter().min_by(|a, b| off(a).total_cmp(&off(b))) else {
            continue;
        };
        let bent: Vec<DVec3> = (own.shape.iter())
            .map(|[u, v]| x * u.re + y * v.re)
            .collect();
        let moved = carried_along(&turning.plan, &model.rotor.stations, &bent, nodes);
        all.push((per_minute(c.speed), moved));
    }
    Ok(Fields::shapes(all.into_iter()))
}

/// The motion of `nodes` when the shaft is `bent` so much at its stations.
pub(crate) fn carried_along(
    plan: &RotorPlan,
    stations: &[f64],
    bent: &[DVec3],
    nodes: &[DVec3],
) -> Vec<DVec3> {
    let axis = plan.direction.normalize();
    let along = |p: &DVec3| (*p - plan.point).dot(axis);
    let at = |p| between(stations, bent, along(p));
    nodes.iter().map(at).collect()
}

/// The value at `along`, straight between two stations.
fn between(stations: &[f64], values: &[DVec3], along: f64) -> DVec3 {
    let last = stations.len() - 1;
    let next = stations.partition_point(|s| *s < along).clamp(1, last);
    let part = (along - stations[next - 1]) / (stations[next] - stations[next - 1]);
    values[next - 1].lerp(values[next], part.clamp(0.0, 1.0))
}
