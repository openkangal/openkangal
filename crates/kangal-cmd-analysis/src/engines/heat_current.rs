// SPDX-License-Identifier: AGPL-3.0-or-later
//! The electric side of a study of heat (docs/design/heat.md, "In the
//! window"): its voltages and currents as terminals on the bodies that
//! conduct, and what flows between them.

use super::heat::body_faces;
use super::heat_loads::{amount, Site, MILLI};
use super::heat_material::electric;
use super::Job;
use crate::analysis::{ElectricValues, ItemId, Load, Settings, TerminalValue, SEEBECK_VALUES};
use crate::analysis_bodies::{joining, taking};
use crate::analysis_fields::Step;
use crate::material::Material;
use glam::DVec3;
use kangal_analysis::heat::{
    Curve, Drive, ElectricBodies, ElectricJoint, ElectricState, ElectricTerminal, HeatContact,
    HeatStructure, Pass,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Extreme};

/// The circuit of a study and the loads its terminals stand for.
pub(super) struct Driven {
    pub bodies: ElectricBodies,
    items: Vec<ItemId>,
}

/// V/K over K.
fn seebeck_of(s: &Settings) -> Curve {
    /// Rows of the curve: every 10 K from -200 °C to 1000 °C.
    const ROWS: usize = 121;
    const ZERO: f64 = 273.15;
    let [value, slope, bend] = ["value", "slope", "bend"].map(|id| 1e-6 * s.get(id));
    if slope == 0.0 && bend == 0.0 {
        return Curve::constant(value);
    }
    let row = |i: usize| {
        let t = -200.0 + 10.0 * i as f64;
        [t + ZERO, value + slope * t + bend * t * t]
    };
    Curve::new((0..ROWS).map(row).collect()).unwrap_or(Curve::constant(value))
}

/// The Seebeck values of each of `count` bodies; empty when none has any.
fn seebeck(job: &Job, site: &Site, count: usize) -> Result<Vec<Option<Curve>>, AnalysisError> {
    let mut out: Vec<Option<Curve>> = Vec::new();
    for l in &job.study.loads {
        let Load::Form(form) = &l.what else { continue };
        if form.of.id != SEEBECK_VALUES.id {
            continue;
        }
        out.resize(count, None);
        let faces = (site.faces)(&job.a.with_groups(&l.supports, &l.groups));
        let mut bodies: Vec<usize> = faces.iter().map(|f| f.body).collect();
        bodies.sort_unstable();
        bodies.dedup();
        for body in bodies {
            if out[body].is_some() {
                return Err(AnalysisError::Condition(format!(
                    "{}: a body of it has Seebeck values already",
                    l.name
                )));
            }
            out[body] = Some(seebeck_of(&form.settings));
        }
    }
    Ok(out)
}

/// The circuit of the study; `None` when nothing drives a current.
/// `materials` are those of the bodies of `structure`.
pub(super) fn driven(
    job: &Job,
    site: &Site,
    structure: &HeatStructure,
    materials: &[&Material],
) -> Result<Option<Driven>, AnalysisError> {
    let loads = || job.study.loads.iter().filter(|l| l.what.is_electric());
    let seebeck = seebeck(job, site, structure.bodies.len())?;
    if loads().next().is_none() {
        return match seebeck.is_empty() {
            true => Ok(None),
            false => Err(AnalysisError::Condition(
                "bodies have Seebeck values, but no Voltage or Electric Current stands on them"
                    .into(),
            )),
        };
    }
    let conductivity: Vec<_> = materials.iter().map(|m| electric(m)).collect();
    let conducts = |f: &BodyFace| conductivity.get(f.body).is_some_and(Option::is_some);
    let mut terminals = Vec::new();
    let mut items = Vec::new();
    for l in loads() {
        let faces = (site.faces)(&job.a.with_groups(&l.supports, &l.groups));
        if let Some(f) = faces.iter().find(|f| !conducts(f)) {
            let on = structure.bodies.get(f.body).map_or("", |b| &b.name);
            return Err(AnalysisError::Condition(format!(
                "{}: the material of {on} has no electrical resistivity",
                l.name
            )));
        }
        let size = |v| amount(job, l, v, |v| v);
        let drive = match l.what {
            Load::Voltage(v) => Drive::Voltage(size(v)),
            Load::Current {
                amps,
                one_voltage: true,
            } => Drive::CurrentAtOneVoltage(size(amps)),
            Load::Current { amps, .. } => Drive::Current(size(amps)),
            _ => continue,
        };
        items.push(l.id);
        terminals.push(ElectricTerminal {
            name: l.name.clone(),
            faces,
            drive,
        });
    }
    let on = taking(job.a, job.source);
    let joined = joining(job.a, &on);
    // Two connections can have one name, but not the same faces too.
    let resistance = |c: &HeatContact| {
        let own = joined
            .iter()
            .find(|j| j.connection.name == c.name && body_faces(&j.sides[0]) == c.first);
        own?.connection.contact_resistance.filter(|r| *r > 0.0)
    };
    let joints = structure.contacts.iter().filter_map(|c| {
        // Air between the faces insulates them.
        if !matches!(c.pass, Pass::Perfect | Pass::Conductance(_)) {
            return None;
        }
        let side = |faces: &[BodyFace]| {
            let own: Vec<BodyFace> = faces.iter().filter(|f| conducts(f)).copied().collect();
            (!own.is_empty()).then_some(own)
        };
        Some(ElectricJoint {
            name: c.name.clone(),
            first: side(&c.first)?,
            second: side(&c.second)?,
            conductance: resistance(c).map(|r| 1.0 / r),
            reach: c.reach,
        })
    });
    let joints = joints.collect();
    Ok(Some(Driven {
        bodies: ElectricBodies {
            conductivity,
            terminals,
            joints,
            seebeck,
        },
        items,
    }))
}

impl Driven {
    /// The numbers of `state` for the document; `density` is that of
    /// [`fill`], at `nodes`. `made`: all the heat over time, mJ.
    pub(super) fn values(
        &self,
        state: &ElectricState,
        density: &[DVec3],
        nodes: &[DVec3],
        made: Option<f64>,
    ) -> ElectricValues {
        let sizes = density.iter().zip(nodes).map(|(d, at)| Extreme {
            value: d.length(),
            at: *at,
        });
        let most = sizes.reduce(|a, b| if b.value > a.value { b } else { a });
        let levels = self.items.iter().zip(&state.levels).zip(&state.currents);
        ElectricValues {
            terminals: levels
                .map(|((&item, &voltage), &current)| TerminalValue {
                    item,
                    voltage,
                    current,
                })
                .collect(),
            power: state.heat.iter().flatten().sum::<f64>() / MILLI,
            density: most.map_or(0.0, |m| m.value),
            density_at: most.map_or([0.0; 3], |m| m.at.into()),
            made: made.map(|mj| mj / MILLI),
        }
    }
}

/// Puts the voltage and the current density of `state` into `step`; `counts`
/// are the nodes of each body. What does not conduct has zeros.
pub(super) fn fill(step: &mut Step, state: &ElectricState, counts: &[usize]) {
    for (body, count) in counts.iter().enumerate() {
        let own = state.voltage.get(body).filter(|v| v.len() == *count);
        match own {
            Some(v) => step.voltage.extend(v),
            None => step.voltage.resize(step.voltage.len() + count, 0.0),
        }
        let own = state.density.get(body).filter(|v| v.len() == *count);
        match own {
            Some(d) => step.current.extend(d.iter().map(|d| DVec3::from(*d))),
            None => (step.current).resize(step.current.len() + count, DVec3::ZERO),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_insulator_has_zeros_in_its_place() {
        let state = ElectricState {
            voltage: vec![vec![], vec![1.0, 2.0]],
            density: vec![vec![], vec![[1.0, 0.0, 0.0], [0.0, 3.0, 4.0]]],
            ..ElectricState::default()
        };
        let mut step = Step::default();
        fill(&mut step, &state, &[3, 2]);
        assert_eq!(step.voltage, [0.0, 0.0, 0.0, 1.0, 2.0]);
        assert_eq!(step.current.len(), 5);
        assert_eq!(step.current[4].length(), 5.0);
    }
}
