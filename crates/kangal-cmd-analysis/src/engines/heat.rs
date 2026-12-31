// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steady Heat study and Heat over Time (docs/design/heat.md): what the document
//! says as bodies, conditions and contacts for `kangal_analysis::heat`, and its
//! result back as numbers in °C and W and fields in K. A single solid is a
//! structure of one body.

use super::finer::Place;
use super::heat_current::{driven, fill, Driven};
use super::heat_flow::{settled, wet, Wet};
use super::heat_loads::{self, Acting, Passed, Site, MILLI, PER_AREA};
use super::heat_losses::{lost, Lost};
use super::heat_material::{heat_material, melting_note};
use super::heat_said;
use super::laid::conducting;
use super::temperatures::{carried, chosen};
use super::{on_faces, BodyOf, Computed, Job, OnMesh, Outcome, Parts};
use crate::analysis::{
    Behaviour, HeatFlowValue, HeatPass, HeatQualityValues, HeatValues, ItemId, MomentValue, Study,
    StudyKind, Support, Values,
};
use crate::analysis_bodies::{
    face_among, grain_of, is_structure, joining, material_of_body, taking, Taking,
};
use crate::analysis_body_meshes::BodyMeshes;
use crate::analysis_bolts::{axis_of_bolt, bearing_of, diameter_of, material_of_bolt};
use crate::analysis_case::faces;
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_structure::solved_bodies;
use crate::build::Shape;
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::finer::{spread, Followed, Judged};
use kangal_analysis::heat::{
    compute_heat_on, compute_heat_steps_on, compute_heated_on, compute_heated_steps_on,
    heat_errors, Between, Curve, Ends, HeatBolt, HeatContact, HeatMaterial, HeatPart, HeatQuality,
    HeatStructure, Keep, Molecules, Pass, Pressed, Start, StepSize, StepSummary, TimeSpan,
};
use kangal_analysis::slice::{compute_heat_slice, compute_heat_slice_steps, Section};
use kangal_analysis::structure::{BodyFace, BodyRange};
use kangal_analysis::{AnalysisError, Extreme, Meshed, Watch};
use std::sync::Arc;

pub(super) struct HeatEngine;

/// A study of heat as it is computed.
struct Case<'a> {
    job: &'a Job<'a>,
    structure: HeatStructure<'a>,
    acting: Acting,
    driven: Option<Driven>,
    /// The flow along its walls.
    wet: Option<Wet>,
    /// What a field loses in the bodies.
    lost: Option<Lost>,
    materials: Vec<&'a Material>,
    meshed: &'a [&'a Meshed],
    /// Instead of the meshes.
    slice: Option<&'a Section>,
    /// None for a single solid.
    bodies: Vec<ItemId>,
}

impl<'a> Case<'a> {
    /// `structure` has the bodies and what joins them; the loads of the
    /// study are put on it.
    fn of(
        job: &'a Job<'a>,
        mut structure: HeatStructure<'a>,
        site: &Site<'a>,
        materials: Vec<&'a Material>,
        bodies: Vec<ItemId>,
    ) -> Result<Case<'a>, AnalysisError> {
        let acting = heat_loads::act(job, site, &mut structure)?;
        let wet = wet(job, site.meshed.len(), &mut structure)?;
        if let (Some(_), Some(coat)) = (&wet, structure.coats.first()) {
            return heat_loads::refused(
                &coat.name,
                "a flow does not know thin layers yet; leave out one of the two",
            );
        }
        let lost = lost(job, site.meshed, &mut structure)?;
        let driven = driven(job, site, &structure, &materials)?;
        Ok(Case {
            job,
            structure,
            acting,
            driven,
            wet,
            lost,
            materials,
            meshed: site.meshed,
            slice: None,
            bodies,
        })
    }

    /// What the materials say of a body that gets as warm as `highest` (K,
    /// of each body).
    fn notes(&self, mut notes: Vec<String>, highest: &[f64]) -> Vec<String> {
        let over_time = needs_capacity(self.job.study);
        for (m, kelvin) in self.materials.iter().zip(highest) {
            let note = melting_note(m, *kelvin, over_time);
            notes.extend(note.filter(|n| !notes.contains(n)));
        }
        notes.extend(self.acting.notes.iter().cloned());
        notes.extend(self.lost.iter().flat_map(|l| l.notes.iter().cloned()));
        notes
    }

    /// What the liquids that boil have to say, with the temperatures of each step kept.
    fn boiling<'t>(&self, steps: impl Iterator<Item = &'t [f64]> + Clone) -> Vec<String> {
        let of = |b: &super::boiling_walls::Judged| {
            let warmest = steps.clone().filter_map(|t| b.warmest(self.meshed, t));
            Some(b.said(warmest.reduce(f64::max)?))
        };
        self.acting.boiling.iter().filter_map(of).collect()
    }

    /// The heat through each load, then from the flow and from a field.
    fn flows(&self, passed: &Passed) -> Vec<HeatFlowValue> {
        let mut out = self.acting.flows(self.job, passed);
        out.extend(self.wet.as_ref().and_then(|w| {
            let heat = passed.conditions.get(w.condition)? / MILLI;
            Some(HeatFlowValue {
                item: w.study,
                heat,
            })
        }));
        out.extend(self.lost.as_ref().and_then(|l| {
            let heat = passed.sources.get(l.sources.clone())?.iter().sum::<f64>() / MILLI;
            Some(HeatFlowValue {
                item: l.study,
                heat,
            })
        }));
        out
    }
}

/// The nodes of each body.
fn counts(bodies: &[BodyRange]) -> Vec<usize> {
    bodies.iter().map(|b| b.nodes.len()).collect()
}

/// The highest of `values` in each body with so many nodes.
fn highest(values: &[f64], counts: &[usize]) -> Vec<f64> {
    let mut rest = values;
    let most = |count: &usize| {
        let (own, others) = rest.split_at((*count).min(rest.len()));
        rest = others;
        own.iter().copied().fold(0.0, kangal_field::larger)
    };
    counts.iter().map(most).collect()
}

/// Gives `run` the single `solid` of `job` with what acts on it.
fn on_single<R>(
    job: &Job,
    solid: &Shape,
    meshes: &[&Meshed],
    run: impl FnOnce(&Case) -> Result<R, AnalysisError>,
) -> Result<R, AnalysisError> {
    let own = job.material()?;
    let on = |supports: &[_]| {
        let of = |face| BodyFace { body: 0, face };
        faces(solid, supports).into_iter().map(of).collect()
    };
    let structure = HeatStructure {
        bodies: vec![HeatPart {
            name: own.name.clone(),
            solid: &solid.solid,
            material: heat_material(&own, needs_capacity(job.study))?,
        }],
        ..HeatStructure::default()
    };
    let site = Site {
        shapes: vec![solid],
        meshed: meshes,
        faces: &on,
    };
    let case = Case::of(job, structure, &site, vec![&*own], Vec::new())?;
    run(&case)
}

/// Gives `run` the bodies of `job` that take part, with what acts on them and
/// what the study starts at.
fn on_several<R>(
    job: &Job,
    meshes: &mut BodyMeshes,
    watch: &mut Watch,
    run: impl FnOnce(&Case, Start, &mut Watch) -> Result<R, AnalysisError>,
) -> Result<R, AnalysisError> {
    let on = taking(job.a, job.source);
    let faces = |supports: &[Support]| {
        let mut found: Vec<_> = (supports.iter().filter(|s| s.edge.is_none()))
            .filter_map(|s| face_among(&on, s))
            .collect();
        found.sort_unstable();
        found.dedup();
        body_faces(&found)
    };
    let structure = joined(job, &on)?;
    let made = meshes.make(job.a, job.study, None, watch)?;
    let meshed: Vec<&Meshed> = made.iter().map(|m| &**m).collect();
    let from = job.heated_meshes(meshes, watch)?;
    let from: Vec<&Meshed> = from.iter().map(|m| &**m).collect();
    let start = start(job, &from, &meshed)?;
    let site = Site {
        shapes: on.iter().map(|t| t.solid).collect(),
        meshed: &meshed,
        faces: &faces,
    };
    let own = job.materials();
    let materials = own.iter().map(|m| &**m).collect();
    let bodies = on.iter().map(|t| t.entry.id).collect();
    let case = Case::of(job, structure, &site, materials, bodies)?;
    run(&case, start, watch)
}

/// What a study is computed on.
pub(super) enum On<'a, 'm> {
    Single(&'a Shape, &'a Meshed),
    Several(&'m mut BodyMeshes<'a>),
}

/// Gives `run` the structure of `job` and the meshes of its bodies, for another
/// study about them. Not when a flow or a current takes part.
pub(super) fn structure_of<R>(
    job: &Job,
    on: On,
    watch: &mut Watch,
    run: impl FnOnce(&HeatStructure, &[&Meshed], &mut Watch) -> Result<R, AnalysisError>,
) -> Result<R, AnalysisError> {
    let alone = |case: &Case, watch: &mut Watch| {
        if case.driven.is_some() || case.wet.is_some() {
            return heat_loads::refused(
                &job.study.name,
                "it counts a current or a flow, whose heat follows the temperatures",
            );
        }
        run(&case.structure, case.meshed, watch)
    };
    match on {
        On::Single(solid, meshed) => on_single(job, solid, &[meshed], |case| alone(case, watch)),
        On::Several(meshes) => on_several(job, meshes, watch, |case, _, watch| alone(case, watch)),
    }
}

/// The same as the structure alone, when the solid takes no part in a flow or
/// a current.
pub(super) fn structure_alone<R>(
    job: &Job,
    solid: &Shape,
    meshed: &Meshed,
    run: impl FnOnce(&HeatStructure) -> Result<R, AnalysisError>,
) -> Result<R, AnalysisError> {
    on_single(job, solid, &[meshed], |case| {
        if case.driven.is_some() || case.wet.is_some() {
            return Err(AnalysisError::Condition(format!(
                "{} counts a current or a flow: how their heat changes with the shape is not \
                 computed yet",
                job.study.name
            )));
        }
        run(&case.structure)
    })
}

impl OnMesh for HeatEngine {
    /// The equations, then the flux.
    fn stages(&self, _study: &Study) -> usize {
        2
    }

    fn on_solid(&self, job: &Job, solid: &Shape, meshed: &Meshed, watch: &mut Watch) -> Outcome {
        let meshes = [meshed];
        let start = start(job, job.warmed_mesh().as_slice(), &meshes)?;
        let mut out = on_single(job, solid, &meshes, |case| compute(case, start, watch))?;
        out.fields = on_faces(out.fields, &meshes);
        Ok(out)
    }

    fn on_bodies(&self, job: &Job, meshes: &mut BodyMeshes, watch: &mut Watch) -> Outcome {
        let mut out = on_several(job, meshes, watch, |case, start, watch| {
            let mut out = compute(case, start, watch)?;
            out.fields = on_faces(out.fields, case.meshed);
            Ok(out)
        })?;
        let on = taking(job.a, job.source);
        let welds = joining(job.a, &on).into_iter().map(|j| j.connection);
        let welds = welds.filter(|c| matches!(c.behaviour, Behaviour::Weld(_)));
        out.parts.notes.extend(welds.map(|c| {
            format!(
                "{}: a weld passes no heat here; add a connection between the faces that touch",
                c.name
            )
        }));
        Ok(out)
    }

    fn judge(
        &self,
        job: &Job,
        _place: Place,
        on: &[&Meshed],
        out: &Computed,
        watch: &mut Watch,
    ) -> Result<Judged, AnalysisError> {
        let steps = &out.fields.steps;
        let moments: Vec<&[f64]> = (spread(steps.len(), JUDGED).into_iter())
            .map(|i| &steps[i].temperature[..])
            .collect();
        Ok(Judged {
            errors: heat_errors(&conductors(job)?, on, &moments, &watch.stopped),
            followed: match &out.values {
                Values::Heat(v) => followed(v),
                _ => Vec::new(),
            },
        })
    }
}

/// So many moments of a study over time say how fine the mesh must be.
const JUDGED: usize = 8;

/// What the bodies of the study conduct like.
fn conductors(job: &Job) -> Result<Vec<HeatMaterial>, AnalysisError> {
    if !is_structure(job.a) {
        let own = heat_material(job.material()?.as_ref(), needs_capacity(job.study))?;
        return Ok(vec![own]);
    }
    let on = taking(job.a, job.source);
    on.iter().map(|t| conductor(job, t)).collect()
}

/// What one of several bodies conducts like.
fn conductor(job: &Job, t: &Taking) -> Result<HeatMaterial, AnalysisError> {
    let own = material_of_body(job.a, job.study, job.source, t.entry)
        .ok_or_else(|| lacks(&t.entry.name))?;
    conducting(
        heat_material(&own, needs_capacity(job.study))?,
        grain_of(job.a, job.study, job.source, t.entry),
    )
}

fn lacks(name: &str) -> AnalysisError {
    AnalysisError::Condition(format!("{name} has no material"))
}

/// What has to stand still from mesh to mesh: the highest and the lowest
/// temperature against what lies between them, and the heat through each load
/// against the largest. Of a part between two given temperatures only the
/// heat tells anything.
fn followed(v: &HeatValues) -> Vec<Followed> {
    let between = v.highest - v.lowest;
    let warm = [v.highest, v.lowest].map(|value| Followed {
        value,
        against: between,
        ..Followed::default()
    });
    let sizes = v.flows.iter().map(|f| f.heat.abs());
    let largest = sizes.fold(0.0, kangal_field::larger);
    let heats = v.flows.iter().map(|f| Followed {
        value: f.heat,
        against: largest,
        ..Followed::default()
    });
    warm.into_iter().chain(heats).collect()
}

/// The study on `section`, the slice of its `bodies`. Its loads are those that
/// need no mesh of a solid.
pub(super) fn on_slice(
    job: &Job,
    section: &Section,
    bodies: &[BodyOf],
    watch: &mut Watch,
) -> Outcome {
    heat_loads::need_plain(job)?;
    let on = taking(job.a, job.source);
    let several = is_structure(job.a);
    let shapes: Vec<&Shape> = bodies.iter().map(|b| b.solid).collect();
    let faces = |supports: &[Support]| match several {
        true => {
            let whole = supports.iter().filter(|s| s.edge.is_none());
            let mut found: Vec<_> = whole.filter_map(|s| face_among(&on, s)).collect();
            found.sort_unstable();
            found.dedup();
            body_faces(&found)
        }
        false => {
            let own = faces(shapes[0], supports).into_iter();
            own.map(|face| BodyFace { body: 0, face }).collect()
        }
    };
    let materials: Vec<&Material> = (bodies.iter())
        .filter_map(|b| b.material.as_deref())
        .collect();
    let mut structure = match several {
        true => joined(job, &on)?,
        false => HeatStructure::default(),
    };
    if !several {
        let own = job.material()?;
        structure.bodies.push(HeatPart {
            name: own.name.clone(),
            solid: &shapes[0].solid,
            material: heat_material(&own, needs_capacity(job.study))?,
        });
    }
    let site = Site {
        shapes: shapes.clone(),
        meshed: &[],
        faces: &faces,
    };
    let acting = heat_loads::act(job, &site, &mut structure)?;
    let start = match (job.study.kind, job.temperatures()) {
        (StudyKind::HeatOverTime(_), Some(fed)) => {
            let kelvin = chosen(fed)?;
            // Refused with its reason when it is of another slice.
            section.read(&section.shown(), &fed.fields.skin.nodes, &kelvin)?;
            Start::Given(vec![kelvin])
        }
        _ => start(job, &[], &[])?,
    };
    let ids = match several {
        true => on.iter().map(|t| t.entry.id).collect(),
        false => Vec::new(),
    };
    let case = Case {
        job,
        structure,
        acting,
        driven: None,
        wet: None,
        lost: None,
        materials,
        meshed: &[],
        slice: Some(section),
        bodies: ids,
    };
    compute(&case, start, watch)
}

pub(super) fn body_faces(all: &[(usize, usize)]) -> Vec<BodyFace> {
    let of = |&(body, face): &(usize, usize)| BodyFace { body, face };
    all.iter().map(of).collect()
}

pub(super) fn needs_capacity(study: &Study) -> bool {
    study.kind.about().over_time
}

/// The bodies and what passes heat between them: faces that hold on to each
/// other or touch have the same temperature, a bolt conducts along itself.
/// A spring, a joint of a mechanism and a weld pass none.
fn joined<'a>(job: &'a Job, on: &[Taking<'a>]) -> Result<HeatStructure<'a>, AnalysisError> {
    let mut out = HeatStructure::default();
    for t in on {
        out.bodies.push(HeatPart {
            name: t.entry.name.clone(),
            solid: &t.solid.solid,
            material: conductor(job, t)?,
        });
    }
    for j in joining(job.a, on) {
        let c = j.connection;
        let [first, second] = [&j.sides[0], &j.sides[1]].map(|s| body_faces(s));
        match c.behaviour {
            // Of a weld it is said: see `on_bodies`.
            Behaviour::Spring(_)
            | Behaviour::Joint(_)
            | Behaviour::Strut(_)
            | Behaviour::Weld(_) => {}
            Behaviour::Bolt(_) => {
                let own = material_of_bolt(job.a, job.study, job.source, c)
                    .ok_or_else(|| lacks(&c.name))?;
                let size = axis_of_bolt(job.a, c, job.source)
                    .zip(diameter_of(c))
                    .zip(bearing_of(c));
                let ((axis, diameter), bearing) = size.ok_or_else(|| {
                    AnalysisError::Condition(format!("{} has no diameter", c.name))
                })?;
                let own = heat_material(&own, needs_capacity(job.study))?;
                let room = ZERO_CELSIUS + 20.0;
                out.bolts.push(HeatBolt {
                    name: c.name.clone(),
                    ends: [first, second],
                    axis,
                    diameter,
                    bearing,
                    conductivity: super::heat_material::along(&own, room),
                    capacity: own.capacity.map_or(0.0, |c| c.at(room)),
                });
            }
            _ => out.contacts.extend(pass(c.heat).map(|pass| HeatContact {
                name: c.name.clone(),
                first,
                second,
                pass,
                reach: c.reach.filter(|r| *r > 0.0),
            })),
        }
    }
    Ok(out)
}

/// How heat passes a connection; `None`: not at all.
fn pass(heat: HeatPass) -> Option<Pass> {
    Some(match heat {
        HeatPass::Perfect => Pass::Perfect,
        HeatPass::Conductance(h) if h > 0.0 => Pass::Conductance(h * PER_AREA),
        HeatPass::Conductance(_) => return None,
        HeatPass::Air(added) => Pass::Gap {
            filling: Curve::air(),
            width: None,
            added,
        },
        HeatPass::Radiation { emissivity, air } => Pass::Radiating {
            emissivity: emissivity.map(Curve::from),
            filling: air.then(Curve::air),
            width: None,
        },
        HeatPass::Filled { thick, conducts } => Pass::Gap {
            filling: conducts.into(),
            width: Some(thick),
            added: 0.0,
        },
        HeatPass::Pressed(p) => Pass::Pressed(Pressed {
            pressure: p.pressure,
            hardness: p.hardness,
            roughness: p.roughness,
            slope: [p.slope; 2],
            between: p.air.then(|| Between {
                conductivity: Curve::air(),
                gas: Some(Molecules::AIR),
            }),
        }),
    })
}

/// The temperatures the study starts at; `from` are the meshes of the study
/// they come from.
fn start(job: &Job, from: &[&Meshed], to: &[&Meshed]) -> Result<Start, AnalysisError> {
    let StudyKind::HeatOverTime(span) = job.study.kind else {
        return Ok(Start::Steady);
    };
    match job.temperatures() {
        Some(fed) => carried(fed, from, to, &|_, kelvin| Ok(kelvin)).map(Start::Given),
        None => Ok(Start::Even(span.start + ZERO_CELSIUS)),
    }
}

fn compute(case: &Case, start: Start, watch: &mut Watch) -> Outcome {
    match case.job.study.kind {
        StudyKind::HeatOverTime(span) => {
            let span = TimeSpan {
                end: span.end,
                start,
                size: StepSize {
                    accuracy: Some(span.accuracy),
                    ..StepSize::default()
                },
                keep: Keep::Even(span.kept as usize),
                ends: Ends {
                    settled: span.settles,
                    highest: span.until.map(|t| t + ZERO_CELSIUS),
                },
            };
            over_time(case, &span, watch)
        }
        _ => steady(case, watch),
    }
}

fn quality(q: &HeatQuality) -> HeatQualityValues {
    HeatQualityValues {
        into: q.balance.into / MILLI,
        out: q.balance.out / MILLI,
        stored: q.balance.stored / MILLI,
        balance_error: q.balance.error,
        remainder: q.remainder,
        flux_error: q.flux_error,
        step_error: q.steps.map(|s| s.largest_error),
        steps: q.steps.map(|s| s.steps),
        view_error: q.view_error,
        critical: q.critical.iter().map(|c| c.at).collect(),
    }
}

fn celsius(kelvin: f64) -> f64 {
    kelvin - ZERO_CELSIUS
}

/// The skin of a result.
fn skin(case: &Case, nodes: Vec<DVec3>, triangles: Vec<[u32; 3]>) -> Arc<Skin> {
    Arc::new(Skin {
        nodes,
        triangles,
        // The sides of a slice are cut into flat pieces.
        parabolic: case.slice.is_none() && case.job.parabolic(),
        faces: Vec::new(),
    })
}

fn steady(case: &Case, watch: &mut Watch) -> Outcome {
    // Of a current: its state in the last round.
    let mut electric = None;
    let mut part = |structure: &HeatStructure, watch: &mut Watch| match (&case.driven, case.slice) {
        (_, Some(section)) => compute_heat_slice(structure, section, watch),
        (None, None) => compute_heat_on(structure, case.meshed, watch),
        (Some(d), None) => {
            let both = compute_heated_on(structure, &d.bodies, case.meshed, watch)?;
            electric = Some(both.electric);
            Ok(both.heat)
        }
    };
    let r = match case.wet.as_ref().filter(|w| w.both_ways) {
        Some(wet) => {
            let (job, meshed) = (case.job, case.meshed);
            settled(job, &case.structure, wet, meshed, watch, &mut part)?
        }
        None => part(&case.structure, watch)?,
    };
    let state = case.driven.as_ref().zip(electric);
    let counts = counts(&r.bodies);
    let mut notes = case.boiling([&r.temperature[..]].into_iter());
    notes.extend(heat_said::steady(&case.structure, &r));
    notes.extend(r.notes);
    for item in &case.acting.items {
        let into = r.flows.conditions[item.conditions.clone()]
            .iter()
            .sum::<f64>()
            / MILLI;
        notes.extend(item.said(into, case.meshed, &r.temperature)?);
    }
    let notes = case.notes(notes, &highest(&r.temperature, &counts));
    let mut step = Step {
        temperature: r.temperature,
        // mW/mm² to W/m².
        flux: r.flux.iter().map(|q| *q / PER_AREA).collect(),
        ..Step::default()
    };
    let electric = state.map(|(d, state)| {
        fill(&mut step, &state, &counts);
        d.values(&state, &step.current, &r.nodes, None)
    });
    let passed = Passed {
        conditions: &r.flows.conditions,
        sources: &r.flows.sources,
        enclosures: &r.flows.enclosures,
        made: r.flows.contacts.iter().map(|c| c.made).collect(),
    };
    Ok(Computed {
        values: Values::Heat(HeatValues {
            highest: celsius(r.highest.value),
            highest_at: r.highest.at.into(),
            lowest: celsius(r.lowest.value),
            lowest_at: r.lowest.at.into(),
            max_flux: Some(r.max_flux.value / PER_AREA),
            max_flux_at: Some(r.max_flux.at.into()),
            flows: case.flows(&passed),
            electric,
            quality: quality(&r.quality),
            moments: Vec::new(),
        }),
        elements: r.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(&case.bodies, &r.bodies),
            joints: Vec::new(),
            notes,
        },
        fields: Fields {
            skin: skin(case, r.nodes, r.skin),
            steps: vec![step],
        },
    })
}

fn over_time(case: &Case, span: &TimeSpan, watch: &mut Watch) -> Outcome {
    let go = &mut |_: &StepSummary| true;
    let (r, state) = match (&case.driven, case.slice) {
        (_, Some(section)) => {
            let own = compute_heat_slice_steps(&case.structure, section, span, watch)?;
            (own, None)
        }
        (None, None) => {
            let own = compute_heat_steps_on(&case.structure, case.meshed, span, watch, go)?;
            (own, None)
        }
        (Some(d), None) => {
            let (all, on) = (&case.structure, case.meshed);
            let both = compute_heated_steps_on(all, &d.bodies, on, span, watch, go)?;
            (both.heat, Some((d, both.electric)))
        }
    };
    let mut steps: Vec<Step> = (r.temperature.steps().iter().enumerate())
        .map(|(i, s)| Step {
            at: s.value,
            temperature: r.temperature.values(i).into_owned(),
            ..Step::default()
        })
        .collect();
    let counts = counts(&r.bodies);
    let electric = state.zip(steps.last_mut()).map(|((d, state), last)| {
        fill(last, &state, &counts);
        d.values(&state, &last.current, &r.nodes, Some(r.current))
    });
    let mut most = vec![0.0f64; counts.len()];
    for s in &steps {
        for (m, own) in most.iter_mut().zip(highest(&s.temperature, &counts)) {
            *m = kangal_field::larger(*m, own);
        }
    }
    let mut notes = case.boiling(steps.iter().map(|s| &s.temperature[..]));
    notes.extend(heat_said::over_time(&case.structure, &r));
    notes.extend(r.notes);
    let notes = case.notes(notes, &most);
    let passed = Passed {
        conditions: &r.conditions,
        sources: &r.sources,
        enclosures: &r.enclosures,
        made: r.rubbed,
    };
    let moments: Vec<(MomentValue, [Extreme; 2])> =
        steps.iter().map(|s| moment(s, &r.nodes)).collect();
    let none = AnalysisError::Solve("no moment was kept".into());
    let warmest = moments
        .iter()
        .map(|m| m.1[1])
        .reduce(|a, b| if b.value > a.value { b } else { a });
    let coldest = moments
        .iter()
        .map(|m| m.1[0])
        .reduce(|a, b| if b.value < a.value { b } else { a });
    let (warmest, coldest) = warmest.zip(coldest).ok_or(none)?;
    Ok(Computed {
        values: Values::Heat(HeatValues {
            highest: celsius(warmest.value),
            highest_at: warmest.at.into(),
            lowest: celsius(coldest.value),
            lowest_at: coldest.at.into(),
            max_flux: None,
            max_flux_at: None,
            flows: case.flows(&passed),
            electric,
            quality: quality(&r.quality),
            moments: moments.iter().map(|m| m.0).collect(),
        }),
        elements: r.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(&case.bodies, &r.bodies),
            joints: Vec::new(),
            notes,
        },
        fields: Fields {
            skin: skin(case, r.nodes, r.skin),
            steps,
        },
    })
}

/// The coldest and the warmest node of `step`.
fn moment(step: &Step, nodes: &[DVec3]) -> (MomentValue, [Extreme; 2]) {
    let first = Extreme {
        value: step.temperature.first().copied().unwrap_or(0.0),
        at: nodes.first().copied().unwrap_or(DVec3::ZERO),
    };
    let (mut low, mut high) = (first, first);
    for (&value, &at) in step.temperature.iter().zip(nodes) {
        if value < low.value {
            low = Extreme { value, at };
        }
        if value > high.value {
            high = Extreme { value, at };
        }
    }
    let value = MomentValue {
        time: step.at,
        lowest: celsius(low.value),
        highest: celsius(high.value),
    };
    (value, [low, high])
}
