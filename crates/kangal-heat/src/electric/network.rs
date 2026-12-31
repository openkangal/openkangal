// SPDX-License-Identifier: AGPL-3.0-or-later
//! The conductors as a system of equations for the potential.

use super::model::{Circuit, Drive, ElectricState, Joint};
use super::shoes::{lift, shoes, Shoe};
use super::warm_side::rise;
use crate::curve::{Curve, Moment};
use crate::error::HeatError;
use crate::model::{
    Condition, Conductivity, Face, FaceAction, HeatBody, HeatContact, HeatMaterial, HeatModel, Pass,
};
use crate::recover::{node_flux_with, FluxError};
use crate::settle::{Feed, Settler};
use crate::steady::BEGINNING;
use crate::system::System;
use crate::SolveOptions;
use std::borrow::Cow;

/// The conductors as bodies whose temperature is the potential, and the
/// number each one has among all `bodies`.
pub(crate) fn conductors<'a>(
    bodies: &'a [HeatBody],
    circuit: &Circuit,
) -> Result<(HeatModel<'a>, Vec<usize>), HeatError> {
    if circuit.conductivity.len() != bodies.len() {
        return Err(HeatError::BadValue(
            "the number of electric conductivities".into(),
        ));
    }
    let good = |c: &Curve| c.least().is_finite() && c.most().is_finite();
    if !(circuit.seebeck.is_empty() || circuit.seebeck.len() == bodies.len())
        || !circuit.seebeck.iter().flatten().all(good)
    {
        return Err(HeatError::BadValue("the Seebeck values".into()));
    }
    let of: Vec<usize> = (0..bodies.len())
        .filter(|b| circuit.conductivity[*b].is_some())
        .collect();
    let own = |name: &str, faces: &[Face]| -> Result<Vec<Face>, HeatError> {
        let one = |f: &Face| {
            let body = of.iter().position(|b| *b == f.body);
            let body = body.ok_or_else(|| {
                let of = bodies.get(f.body).map_or("a body", |b| b.name.as_str());
                HeatError::BadValue(format!("{name}: {of}, which does not conduct,"))
            })?;
            Ok(Face::new(body, f.set.clone()))
        };
        faces.iter().map(one).collect()
    };
    let solid = |b: &usize| HeatBody {
        name: bodies[*b].name.clone(),
        mesh: Cow::Borrowed(&*bodies[*b].mesh),
        material: HeatMaterial {
            conductivity: Conductivity::Same(
                (circuit.conductivity[*b].clone()).unwrap_or_else(|| 0.0.into()),
            ),
            capacity: None,
        },
    };
    let condition = |t: &super::Terminal| {
        Ok(Condition {
            name: t.name.clone(),
            faces: own(&t.name, &t.faces)?,
            action: match &t.drive {
                Drive::Voltage(v) => FaceAction::Temperature(v.clone()),
                Drive::Current(i) => FaceAction::Flow(i.clone()),
                // Lifted from zero later.
                Drive::CurrentAtOneVoltage(_) => FaceAction::Temperature(0.0.into()),
            },
        })
    };
    let contact = |c: &super::ElectricContact| {
        Ok(HeatContact {
            name: c.name.clone(),
            first: own(&c.name, &c.first)?,
            second: own(&c.name, &c.second)?,
            pass: c.conductance.map_or(Pass::Perfect, Pass::Conductance),
            reach: c.reach,
        })
    };
    let model = HeatModel {
        bodies: of.iter().map(solid).collect(),
        conditions: circuit
            .terminals
            .iter()
            .map(condition)
            .collect::<Result<_, HeatError>>()?,
        contacts: circuit
            .contacts
            .iter()
            .map(contact)
            .collect::<Result<_, HeatError>>()?,
        ..HeatModel::default()
    };
    crate::check::check_signed(&model)?;
    Ok((model, of))
}

pub(crate) struct Network<'s, 'o> {
    settler: Settler<'s, 'o>,
    shoes: Vec<Shoe>,
    /// Of each conductor; empty: nothing anywhere.
    seebeck: Vec<Option<Curve>>,
}

impl<'s, 'o> Network<'s, 'o> {
    pub fn new(
        system: &'s System<'s>,
        (circuit, of): (&Circuit, &[usize]),
        options: &SolveOptions<'o>,
    ) -> Result<Network<'s, 'o>, HeatError> {
        let seebeck = match circuit.is_driven_by_warmth() {
            true => of.iter().map(|b| circuit.seebeck[*b].clone()).collect(),
            false => Vec::new(),
        };
        Ok(Network {
            seebeck,
            settler: Settler::new(system, options)?,
            shoes: shoes(circuit),
        })
    }

    /// The potential at `moment` while the nodes have the temperatures
    /// `warm`, and the heat (mW) at each of them.
    pub fn at(
        &mut self,
        moment: Moment,
        warm: Vec<f64>,
    ) -> Result<(Vec<f64>, Vec<f64>), HeatError> {
        let system = self.settler.system;
        let even: Vec<usize> = self.shoes.iter().map(|s| s.terminal).collect();
        system
            .need_level_beside(moment, &even)
            .map_err(|e| match e {
                HeatError::NoLevel(bodies) => HeatError::NoVoltage(bodies),
                e => e,
            })?;
        let rise = self.rise(&warm);
        self.settler.feed = rise.as_ref().map(|rise| {
            let driven = system.driven(rise, &warm);
            Box::new(move |_: Moment, _: &[f64]| Ok(driven.clone())) as Feed
        });
        let mut volts = vec![0.0; system.size()];
        self.settler.laws = Some(warm);
        self.settler.settle(moment, None, &mut volts)?;
        lift(&mut self.settler, &self.shoes, moment, &mut volts)?;
        let warm = self.settler.laws.as_deref().unwrap_or(&[]);
        let heat = match rise {
            Some(rise) => system.carried(&self.seebeck, &volts, &rise, warm),
            None => system.joule(&volts, warm),
        };
        Ok((volts, heat))
    }

    /// See [`rise`]; `None` where the temperatures drive nothing.
    fn rise(&self, warm: &[f64]) -> Option<Vec<f64>> {
        (!self.seebeck.is_empty()).then(|| rise(self.settler.system, &self.seebeck, warm))
    }
}

/// Steady currents in the conductors among `bodies` at time 0, the nodes of
/// each body having the temperatures `warm` (K).
pub fn solve(
    bodies: &[HeatBody],
    circuit: &Circuit,
    warm: &[Vec<f64>],
    options: &SolveOptions,
) -> Result<ElectricState, HeatError> {
    state_at(bodies, circuit, warm, BEGINNING, options)
}

pub(crate) fn state_at(
    bodies: &[HeatBody],
    circuit: &Circuit,
    warm: &[Vec<f64>],
    moment: Moment,
    options: &SolveOptions,
) -> Result<ElectricState, HeatError> {
    let fit = warm.len() == bodies.len()
        && (warm.iter().zip(bodies)).all(|(t, b)| t.len() == b.mesh.nodes.len());
    if !fit {
        return Err(HeatError::BadValue("the number of temperatures".into()));
    }
    let (model, of) = conductors(bodies, circuit)?;
    let system = System::new(&model, options.stopped)?;
    let mut network = Network::new(&system, (circuit, &of), options)?;
    let own: Vec<f64> = of.iter().flat_map(|b| &warm[*b]).copied().collect();
    let (volts, heat) = network.at(moment, own.clone())?;
    let flows = network.settler.flows(moment, &volts, None)?;
    // What drives the current, with the part of the temperatures.
    let whole = match network.rise(&own) {
        Some(rise) => volts.iter().zip(rise).map(|(v, r)| v + r).collect(),
        None => volts.clone(),
    };

    let mut out = ElectricState {
        voltage: vec![Vec::new(); bodies.len()],
        density: vec![Vec::new(); bodies.len()],
        heat: bodies
            .iter()
            .map(|b| vec![0.0; b.mesh.nodes.len()])
            .collect(),
        ..ElectricState::default()
    };
    let mut error = FluxError::default();
    let parts = system
        .by_body(&volts)
        .into_iter()
        .zip(system.by_body(&whole))
        .zip(system.by_body(&heat));
    for (k, ((v, whole), q)) in parts.enumerate() {
        let (b, body) = (of[k], &model.bodies[k]);
        let density = node_flux_with(body, &whole, &warm[b]);
        error.add_with(k, body, &whole, &warm[b], &density);
        out.density[b] = density;
        out.voltage[b] = v;
        out.heat[b] = q;
    }
    out.density_error = error.result().0;
    for (k, (faces, area)) in system.surfaces.iter().enumerate() {
        // A terminal of one voltage has that of the nodes it holds: an edge
        // it shares may stand at the voltage of its neighbour.
        let held = system.holds.iter().position(|h| *h == Some(k as u32));
        let mean = |f: &crate::surface::SurfaceFace| {
            let here = f.pick(&volts);
            f.points
                .iter()
                .map(|p| p.area * p.value(&here))
                .sum::<f64>()
        };
        out.levels.push(held.map_or_else(
            || faces.iter().map(mean).sum::<f64>() / area,
            |node| volts[node],
        ));
    }
    out.power = out
        .levels
        .iter()
        .zip(&flows.conditions)
        .map(|(v, i)| v * i)
        .sum();
    out.currents = flows.conditions;
    out.contacts = (flows.contacts.iter())
        .map(|c| Joint {
            current: c.heat,
            drop: c.drop,
            area: c.area,
        })
        .collect();
    Ok(out)
}
