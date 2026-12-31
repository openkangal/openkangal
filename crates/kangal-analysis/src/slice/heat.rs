// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures of bodies from their slice, as a heat computation of the whole
//! bodies gives them.

use super::{refuse, Section, Shown};
use crate::compute::start;
use crate::heat::{
    heat_error, in_words, options, Conductivity, Flows, HeatQuality, HeatResult, HeatSteps,
    HeatStructure, Pass, Start, StepQuality, Strength, TimeSpan,
};
use crate::{AnalysisError, Extreme, Stage, Watch};
use glam::DVec3;
use kangal_field::{FieldInfo, FieldKind, FieldLocation, FieldSeries, Precision, Step, StepKind};
use kangal_heat::flat::{flux_error, over_time, steady, SliceBody, SliceCondition, SliceModel};
use kangal_heat::{HeatMaterial, HeatSource};

/// Smaller parts of a direction are rounding.
const TINY: f64 = 1e-6;

/// The material `m` with its directions in the axes of the slice.
fn laid(section: &Section, name: &str, m: &HeatMaterial) -> Result<HeatMaterial, AnalysisError> {
    let of = |v: [f64; 3]| section.parts(DVec3::from(v));
    let conductivity = match &m.conductivity {
        Conductivity::Same(k) => Conductivity::Same(k.clone()),
        Conductivity::Along { .. } if section.is_round() => {
            return refuse(
                name,
                "its conductivity has straight directions, which are not round; give them round \
                 the axis, or compute the whole body",
            );
        }
        Conductivity::Along { axes, values } => Conductivity::Along {
            axes: axes.map(of),
            values: values.clone(),
        },
        Conductivity::Round {
            point,
            direction,
            turn,
            values,
        } => {
            let point = section.parts(DVec3::from(*point) - section.frame.origin);
            let direction = of(*direction);
            let off = point[0].hypot(point[2]) > TINY * section.mesh.size()
                || direction[0].hypot(direction[2]) > TINY * direction[1].abs();
            if section.is_round() && off {
                return refuse(name, "its material turns about another axis than the slice");
            }
            Conductivity::Round {
                point,
                direction,
                turn: *turn,
                values: values.clone(),
            }
        }
    };
    Ok(HeatMaterial {
        conductivity,
        capacity: m.capacity.clone(),
    })
}

fn model<'m>(
    structure: &HeatStructure,
    section: &'m Section,
) -> Result<SliceModel<'m>, AnalysisError> {
    const WHOLE: &str = "it needs the whole bodies";
    if let Some(b) = structure.bolts.first() {
        return refuse(&b.name, WHOLE);
    }
    if let Some(e) = structure.enclosures.first() {
        return refuse(&e.name, "faces that see each other need the whole bodies");
    }
    if let Some(f) = structure.frictions.first() {
        return refuse(&f.name, WHOLE);
    }
    if let Some(c) = structure.coats.first() {
        return refuse(&c.name, WHOLE);
    }
    if let Some(s) = structure.switches.first() {
        return refuse(&s.name, WHOLE);
    }
    if let Some(c) = structure.contacts.iter().find(|c| c.pass != Pass::Perfect) {
        return refuse(
            &c.name,
            "a slice joins bodies that touch as one; a resistance between them needs the whole \
             bodies",
        );
    }
    let bodies = structure.bodies.iter().map(|b| {
        Ok(SliceBody {
            name: b.name.clone(),
            material: laid(section, &b.name, &b.material)?,
        })
    });
    let bodies = bodies.collect::<Result<Vec<_>, AnalysisError>>()?;
    let mut conditions = Vec::with_capacity(structure.conditions.len());
    for c in &structure.conditions {
        let (lines, missed) = section.lines(&c.faces);
        if lines.is_empty() || !missed.is_empty() {
            return refuse(&c.name, "the slice does not meet one of its faces");
        }
        conditions.push(SliceCondition {
            name: c.name.clone(),
            lines,
            action: c.action.clone(),
        });
    }
    let mut sources = Vec::with_capacity(structure.sources.len());
    for s in &structure.sources {
        if matches!(s.strength, Strength::AtNodes(_)) {
            return refuse(&s.name, WHOLE);
        }
        let bodies = match s.bodies.is_empty() {
            true => (0..structure.bodies.len()).collect(),
            false => s.bodies.clone(),
        };
        sources.push(HeatSource {
            name: s.name.clone(),
            bodies,
            strength: s.strength.clone(),
        });
    }
    Ok(SliceModel {
        mesh: &section.mesh,
        extent: section.extent.clone(),
        bodies,
        conditions,
        sources,
    })
}

fn notes(section: &Section, own: &[kangal_heat::Note]) -> Vec<String> {
    let mut out = section.notes.clone();
    if section.touching() {
        out.push("Bodies that touch pass heat to each other as one in the slice".into());
    }
    out.extend(own.iter().map(in_words));
    out
}

/// The least and the largest of `values`.
fn ends(values: &[f64], nodes: &[DVec3]) -> [Extreme; 2] {
    let first = Extreme {
        value: values.first().copied().unwrap_or(f64::NAN),
        at: nodes.first().copied().unwrap_or(DVec3::ZERO),
    };
    let mut out = [first; 2];
    for (&value, &at) in values.iter().zip(nodes) {
        if value < out[0].value {
            out[0] = Extreme { value, at };
        }
        if value > out[1].value {
            out[1] = Extreme { value, at };
        }
    }
    out
}

/// The temperatures at the nodes of the slice where they are drawn.
fn drawn(section: &Section, shown: &Shown, t: &[f64]) -> Vec<f64> {
    shown.values(|n, k| t[section.mesh.triangles[n][k] as usize])
}

/// The steady state. [`Stage::Solve`] and [`Stage::Stress`] come once each.
pub fn compute_heat_slice(
    structure: &HeatStructure,
    section: &Section,
    watch: &mut Watch,
) -> Result<HeatResult, AnalysisError> {
    let model = model(structure, section)?;
    start(watch, Stage::Solve)?;
    let r = steady(&model, &options(&watch.stopped)).map_err(heat_error)?;
    start(watch, Stage::Stress)?;
    let shown = section.shown();
    let temperature = drawn(section, &shown, &r.temperature);
    let flux = shown.vectors(|t, k| r.flux[t][k]);
    let [lowest, highest] = ends(&temperature, &shown.nodes);
    let sizes: Vec<f64> = flux.iter().map(|q| q.length()).collect();
    let [_, max_flux] = ends(&sizes, &shown.nodes);
    let quality = HeatQuality {
        balance: r.balance,
        remainder: 0.0,
        flux_error: flux_error(&model, &r.temperature, &r.flux),
        critical: Vec::new(),
        view_error: None,
        steps: None,
    };
    Ok(HeatResult {
        nodes: shown.nodes,
        skin: shown.skin,
        bodies: shown.bodies,
        elements: section.mesh.triangles.len(),
        temperature,
        flux,
        highest,
        lowest,
        max_flux,
        flows: Flows {
            conditions: r.conditions,
            sources: r.sources,
            ..Flows::default()
        },
        steps: r.iterations,
        shares: Vec::new(),
        outside: Vec::new(),
        leaves: Vec::new(),
        quality,
        notes: notes(section, &r.notes),
    })
}

/// The temperatures over time. A given start ([`Start::Given`]) is one list for
/// all nodes that are drawn ([`Section::shown`]).
pub fn compute_heat_slice_steps(
    structure: &HeatStructure,
    section: &Section,
    span: &TimeSpan,
    watch: &mut Watch,
) -> Result<HeatSteps, AnalysisError> {
    let model = model(structure, section)?;
    let shown = section.shown();
    let mut span = span.clone();
    if let Start::Given(all) = &span.start {
        let own = section.read(&shown, &shown.nodes, &all.concat())?;
        let mut t = vec![0.0; section.mesh.nodes.len()];
        for (nodes, own) in section.mesh.triangles.iter().zip(own) {
            for (n, v) in nodes.iter().zip(own) {
                t[*n as usize] = v;
            }
        }
        span.start = Start::Given(vec![t]);
    }
    start(watch, Stage::Solve)?;
    let opts = options(&watch.stopped);
    let r = over_time(&model, &span, &opts, &mut |_| true).map_err(heat_error)?;
    let info = FieldInfo {
        name: "temperature".into(),
        unit: "K".into(),
        location: FieldLocation::Node,
        kind: FieldKind::Scalar,
    };
    let count = shown.nodes.len();
    let mut temperature = FieldSeries::new(info, StepKind::Time, count, Precision::Single);
    for (time, t) in r.times.iter().zip(&r.temperature) {
        let values = drawn(section, &shown, t);
        let pushed = temperature.push(Step::new(*time, ""), &values);
        pushed.map_err(|e| AnalysisError::Solve(e.to_string()))?;
    }
    let mut worst = 0.0;
    for t in &r.temperature {
        let own = kangal_heat::flat::flux(&model, t).map_err(heat_error)?;
        worst = kangal_field::larger(worst, flux_error(&model, t, &own));
    }
    let quality = HeatQuality {
        balance: r.balance,
        remainder: 0.0,
        flux_error: worst,
        critical: Vec::new(),
        view_error: None,
        steps: Some(StepQuality {
            largest_error: r.largest_error,
            at: 0.0,
            accuracy: span.size.accuracy.unwrap_or(r.largest_error),
            steps: r.steps,
            repeated: 0,
        }),
    };
    Ok(HeatSteps {
        nodes: shown.nodes,
        skin: shown.skin,
        bodies: shown.bodies,
        elements: section.mesh.triangles.len(),
        temperature,
        steps: Vec::new(),
        conditions: r.conditions,
        sources: r.sources,
        enclosures: Vec::new(),
        rubbed: Vec::new(),
        current: 0.0,
        stored: r.stored,
        switches: Vec::new(),
        ended: None,
        outside: Vec::new(),
        leaves: Vec::new(),
        quality,
        notes: notes(section, &r.notes),
    })
}
