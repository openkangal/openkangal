// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat computed on the meshes of solids: the faces become the side sets of
//! their meshes, the fields of the bodies one field
//! (docs/design/heat.md).

use super::input::{HeatBolt, HeatSensor, HeatStructure, HeatSwitch};
use super::result::{HeatResult, HeatSteps};
use crate::compute::start;
use crate::structure::{add_skin, places, BodyFace, BodyRange, CARRYING_THREAD, USUAL_BEARING};
use crate::supports::set;
use crate::{AnalysisError, Extreme, Meshed, Stage, Watch};
use glam::DVec3;
use kangal_field::{FieldSeries, Precision};
use kangal_geom::surface::Surface;
use kangal_heat::{
    Coat, Condition, Enclosure, Face, HeatBody, HeatError, HeatHistory, HeatModel, HeatState, Note,
    Radiator, Rod, RodEnd, Sensor, SolveOptions, Start, StepSummary, Switch, TimeSpan, Zone,
};
use std::borrow::Cow;

/// A bolt and its faces exchange heat as well as through this part of its
/// diameter: the way the heat takes inside the head and the thread.
const HEAD: f64 = 0.25;

/// The steady state on the meshes of the bodies, in their order.
/// [`Stage::Solve`] and [`Stage::Stress`] come once each.
pub fn compute_heat_on(
    structure: &HeatStructure,
    meshed: &[&Meshed],
    watch: &mut Watch,
) -> Result<HeatResult, AnalysisError> {
    let model = model_of(structure, meshed)?;
    start(watch, Stage::Solve)?;
    let state = kangal_heat::steady(&model, &options(&watch.stopped)).map_err(heat_error)?;
    start(watch, Stage::Stress)?;
    Ok(steady_result(meshed, state))
}

/// The temperatures over time. [`Stage::Solve`] comes once; `step` hears of
/// every step and ends the computation with `false`.
pub fn compute_heat_steps_on(
    structure: &HeatStructure,
    meshed: &[&Meshed],
    span: &TimeSpan,
    watch: &mut Watch,
    step: &mut dyn FnMut(&StepSummary) -> bool,
) -> Result<HeatSteps, AnalysisError> {
    let model = model_of(structure, meshed)?;
    start(watch, Stage::Solve)?;
    let history =
        kangal_heat::over_time(&model, span, &options(&watch.stopped), step).map_err(heat_error)?;
    steps_result(meshed, history)
}

pub(super) fn steps_result(
    meshed: &[&Meshed],
    history: HeatHistory,
) -> Result<HeatSteps, AnalysisError> {
    let laid = Laid::of(meshed);
    Ok(HeatSteps {
        temperature: together(&history.temperature).map_err(AnalysisError::Solve)?,
        nodes: laid.nodes,
        skin: laid.skin,
        bodies: laid.bodies,
        elements: laid.elements,
        steps: history.steps,
        conditions: history.conditions,
        sources: history.sources,
        enclosures: history.enclosures,
        rubbed: history.rubbed,
        current: history.current,
        stored: history.stored,
        switches: history.switches,
        ended: history.ended,
        outside: history.outside,
        leaves: history.leaves,
        quality: history.quality,
        notes: history.notes.iter().map(in_words).collect(),
    })
}

impl HeatSteps {
    /// The flux (mW/mm²) at the nodes at the kept step `step`.
    pub fn flux(
        &self,
        structure: &HeatStructure,
        meshed: &[&Meshed],
        step: usize,
    ) -> Result<Vec<DVec3>, AnalysisError> {
        if step >= self.temperature.len() {
            return Err(AnalysisError::BadInput("the step"));
        }
        let model = model_of(structure, meshed)?;
        let t = self.temperature.values(step);
        let mut out = Vec::with_capacity(t.len());
        for (b, body) in self.bodies.iter().enumerate() {
            let own = kangal_heat::flux(&model, b, &t[body.nodes.clone()]).map_err(heat_error)?;
            out.extend(own.into_iter().map(DVec3::from));
        }
        Ok(out)
    }

    /// What starts another computation over time from the kept step `step`.
    pub fn start_from(&self, step: usize) -> Option<Start> {
        let t = (step < self.temperature.len()).then(|| self.temperature.values(step))?;
        let own = self.bodies.iter().map(|b| t[b.nodes.clone()].to_vec());
        Some(Start::Given(own.collect()))
    }
}

pub(crate) fn options<'a>(stopped: &'a fn() -> bool) -> SolveOptions<'a> {
    SolveOptions {
        stopped,
        ..SolveOptions::default()
    }
}

/// The meshes of the bodies laid one after the other.
struct Laid {
    nodes: Vec<DVec3>,
    skin: Vec<[u32; 3]>,
    bodies: Vec<BodyRange>,
    elements: usize,
}

impl Laid {
    fn of(meshed: &[&Meshed]) -> Laid {
        let mut out = Laid {
            nodes: Vec::new(),
            skin: Vec::new(),
            bodies: Vec::new(),
            elements: 0,
        };
        for m in meshed {
            let first = out.nodes.len();
            let skin = add_skin(&mut out.skin, &m.mesh, first);
            out.nodes.extend(places(&m.mesh));
            let nodes = first..out.nodes.len();
            out.bodies.push(BodyRange { nodes, skin });
            out.elements += m.elements();
        }
        out
    }
}

pub(super) fn steady_result(meshed: &[&Meshed], state: HeatState) -> HeatResult {
    let laid = Laid::of(meshed);
    let temperature: Vec<f64> = state.temperature.into_iter().flatten().collect();
    let flux: Vec<DVec3> = (state.flux.into_iter().flatten())
        .map(DVec3::from)
        .collect();
    let most = |by: &dyn Fn(usize) -> f64| {
        let all = 0..laid.nodes.len();
        let k = all.max_by(|a, b| by(*a).total_cmp(&by(*b))).unwrap_or(0);
        (k, laid.nodes[k])
    };
    let extreme = |(k, at): (usize, DVec3)| Extreme {
        value: temperature[k],
        at,
    };
    let (k, at) = most(&|i| flux[i].length());
    HeatResult {
        highest: extreme(most(&|i| temperature[i])),
        lowest: extreme(most(&|i| -temperature[i])),
        max_flux: Extreme {
            value: flux[k].length(),
            at,
        },
        nodes: laid.nodes,
        skin: laid.skin,
        bodies: laid.bodies,
        elements: laid.elements,
        temperature,
        flux,
        flows: state.flows,
        steps: state.iterations,
        shares: state.shares,
        outside: state.outside,
        leaves: state.leaves,
        quality: state.quality,
        notes: state.notes.iter().map(in_words).collect(),
    }
}

/// The series of the bodies as one.
fn together(parts: &[FieldSeries]) -> Result<FieldSeries, String> {
    let first = parts.first().ok_or("there is no body")?;
    let items = parts.iter().map(FieldSeries::items).sum();
    let mut out = FieldSeries::new(
        first.info().clone(),
        first.step_kind(),
        items,
        Precision::Single,
    );
    for (k, step) in first.steps().iter().enumerate() {
        let values: Vec<f64> = parts
            .iter()
            .flat_map(|p| p.values(k).into_owned())
            .collect();
        out.push(step.clone(), &values).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

pub(crate) fn model_of<'a>(
    structure: &HeatStructure,
    meshed: &[&'a Meshed],
) -> Result<HeatModel<'a>, AnalysisError> {
    if meshed.len() != structure.bodies.len() {
        return Err(AnalysisError::BadInput("not every body has its mesh"));
    }
    let bodies = structure.bodies.iter().zip(meshed).map(|(b, m)| HeatBody {
        name: b.name.clone(),
        mesh: Cow::Borrowed(&*m.mesh),
        material: b.material.clone(),
    });
    let conditions = structure.conditions.iter().map(|c| Condition {
        name: c.name.clone(),
        faces: faces(&c.faces),
        action: c.action.clone(),
    });
    let sources = structure.sources.iter().map(|s| kangal_heat::HeatSource {
        name: s.name.clone(),
        bodies: match s.bodies.is_empty() {
            true => (0..structure.bodies.len()).collect(),
            false => s.bodies.clone(),
        },
        strength: s.strength.clone(),
    });
    let contacts = structure.contacts.iter().map(|c| kangal_heat::HeatContact {
        name: c.name.clone(),
        first: faces(&c.first),
        second: faces(&c.second),
        pass: c.pass.clone(),
        reach: c.reach,
    });
    let enclosures = structure.enclosures.iter().map(|e| Enclosure {
        name: e.name.clone(),
        faces: (e.faces.iter())
            .map(|(on, emissivity)| Radiator {
                faces: faces(on),
                emissivity: emissivity.clone(),
            })
            .collect(),
        surroundings: e.surroundings.clone(),
        mirrors: e.mirrors.clone(),
        patches: None,
    });
    let coats = structure.coats.iter().map(|c| Coat {
        name: c.name.clone(),
        faces: faces(&c.faces),
        layers: c.layers.clone(),
        conditions: c.conditions.clone(),
    });
    let switches = structure.switches.iter().map(|s| switch(s, meshed));
    let rods: Result<Vec<Rod>, AnalysisError> =
        structure.bolts.iter().map(|b| rod(structure, b)).collect();
    Ok(HeatModel {
        bodies: bodies.collect(),
        conditions: conditions.collect(),
        sources: sources.collect(),
        contacts: contacts.collect(),
        rods: rods?,
        enclosures: enclosures.collect(),
        frictions: structure.frictions.clone(),
        coats: coats.collect(),
        switches: switches.collect(),
    })
}

fn switch(of: &HeatSwitch, meshed: &[&Meshed]) -> Switch {
    let all = || (0..meshed.len()).collect();
    Switch {
        name: of.name.clone(),
        feels: match &of.feels {
            HeatSensor::Mean(on) => Sensor::Mean(faces(on)),
            HeatSensor::Highest(bodies) if bodies.is_empty() => Sensor::Highest(all()),
            HeatSensor::Highest(bodies) => Sensor::Highest(bodies.clone()),
            HeatSensor::Point(at) => Sensor::Point {
                body: around(*at, meshed),
                place: (*at).into(),
            },
        },
        rule: of.rule.clone(),
        conditions: of.conditions.clone(),
        sources: of.sources.clone(),
    }
}

/// The body with the node nearest to `at`; whether the place lies in it is seen
/// where its element is looked for.
fn around(at: DVec3, meshed: &[&Meshed]) -> usize {
    let near = |m: &&Meshed| {
        let off = places(&m.mesh).into_iter().map(|p| p.distance_squared(at));
        off.fold(f64::MAX, f64::min)
    };
    let all: Vec<f64> = meshed.iter().map(near).collect();
    (0..all.len())
        .min_by(|a, b| all[*a].total_cmp(&all[*b]))
        .unwrap_or(0)
}

pub(super) fn faces(of: &[BodyFace]) -> Vec<Face> {
    of.iter().map(|f| Face::new(f.body, set(f.face))).collect()
}

/// A bolt as a rod that holds on to the same places as the bolt of a static
/// case.
fn rod(structure: &HeatStructure, bolt: &HeatBolt) -> Result<Rod, AnalysisError> {
    let along = bolt.axis[1] - bolt.axis[0];
    let Some(axis) = along.try_normalize() else {
        return Err(AnalysisError::Condition(format!(
            "{}: the bolt has no length",
            bolt.name
        )));
    };
    let round = |f: &BodyFace| {
        let solid = structure.bodies.get(f.body).map(|b| b.solid);
        let face = solid.and_then(|s| s.faces.get(f.face));
        face.is_some_and(|f| matches!(f.surface, Surface::Cylinder(_)))
    };
    let end = |i: usize| {
        let (radius, reach) = if bolt.ends[i].iter().all(round) {
            (f64::INFINITY, CARRYING_THREAD * bolt.diameter)
        } else if bolt.bearing[i] > 0.0 {
            (bolt.bearing[i], f64::INFINITY)
        } else {
            (USUAL_BEARING * bolt.diameter, f64::INFINITY)
        };
        RodEnd {
            faces: faces(&bolt.ends[i]),
            zone: Some(Zone {
                point: bolt.axis[i].into(),
                axis: axis.into(),
                radius,
                reach,
            }),
            conductance: bolt.conductivity / (HEAD * bolt.diameter),
        }
    };
    Ok(Rod {
        name: bolt.name.clone(),
        ends: [end(0), end(1)],
        conductivity: bolt.conductivity,
        section: 0.25 * std::f64::consts::PI * bolt.diameter * bolt.diameter,
        length: along.length(),
        capacity: bolt.capacity,
    })
}

pub(crate) fn heat_error(e: HeatError) -> AnalysisError {
    match e {
        HeatError::Stopped => AnalysisError::Stopped,
        HeatError::Solve(why) => AnalysisError::Solve(why),
        HeatError::TooLarge => AnalysisError::TooLarge(e.to_string()),
        HeatError::NotSettled { .. } | HeatError::BadElement { .. } => {
            AnalysisError::Solve(e.to_string())
        }
        e => AnalysisError::Condition(e.to_string()),
    }
}

pub(crate) fn in_words(note: &Note) -> String {
    let celsius = |t: f64| t - kangal_heat::ZERO_CELSIUS;
    match note {
        Note::OutsideMaterial {
            body,
            given,
            reached,
        } => format!(
            "{body} reaches {:.0} to {:.0} °C, but its material is known from {:.0} to {:.0} °C; \
             beyond, the values of the ends were used",
            celsius(reached[0]),
            celsius(reached[1]),
            celsius(given[0]),
            celsius(given[1])
        ),
        Note::OutsideFormula {
            condition,
            number,
            given,
            reached,
        } => {
            let range = if given[1].is_finite() {
                format!("from {:.0e} to {:.0e}", given[0], given[1])
            } else {
                format!("from {} on", given[0])
            };
            let value = if given[1].is_finite() {
                format!("{reached:.1e}")
            } else {
                format!("{reached:.2}")
            };
            format!(
                "{condition}: the formula for the natural convection is known for {number} numbers \
                 {range}, and here it is {value}; its film coefficient is an estimate"
            )
        }
        Note::OutsideFluid {
            condition,
            given,
            reached,
        } => format!(
            "{condition}: the fluid is at {:.0} to {:.0} °C beside the surface, but it is known \
             from {:.0} to {:.0} °C; beyond, the values of the ends were used",
            celsius(reached[0]),
            celsius(reached[1]),
            celsius(given[0]),
            celsius(given[1])
        ),
        Note::TwoTemperatures { first, second } => format!(
            "{first} and {second} give other temperatures to a common edge; there {second} counts"
        ),
        Note::PartlyCovered { contact, part } => format!(
            "{contact}: {:.0} % of the smaller side lies on the other",
            100.0 * part
        ),
        Note::OutsideTable {
            source,
            given,
            reached,
        } => format!(
            "{source}: its table is given from {:.0} to {:.0} °C, but it gets {:.0} to {:.0} °C; \
             beyond, the values of the ends were used",
            celsius(given[0]),
            celsius(given[1]),
            celsius(reached[0]),
            celsius(reached[1])
        ),
        Note::StepsAtLeast { time } => {
            format!("at {time:.3} s the steps could not become as small as the accuracy asks for")
        }
    }
}
