// SPDX-License-Identifier: AGPL-3.0-or-later
//! The field at one frequency. Iron with a curve is straight in each element;
//! how steep is found in rounds, until the peak of the flux density there and
//! the curve agree.

use super::circuits;
use super::drives::Sides;
use super::faces::{self, Behind};
use super::model::AlternatingModel;
use super::result::{collected, AlternatingState, Swing};
use super::system::{Answers, Parts, Plan, System};
use super::wound::WireLoss;
use crate::magnetic::equations::Equations;
use crate::magnetic::gauge::Metal;
use crate::magnetic::laws::{even, Law, Slope};
use crate::magnetic::potential::gradients;
use crate::magnetic::{MagneticMaterial, MagneticModel};
use crate::{ElectroError, Order, SolveOptions};
use kangal_field::edge::EdgeOrder;
use kangal_field::vec3::V3;
use kangal_linsolve::c64;
use std::f64::consts::SQRT_2;

const ROUNDS: usize = 100;
/// How far the slope of the iron may still be off, weighted by the energy.
const SETTLED: f64 = 2e-3;

/// The field of `model`.
pub fn solve_alternating(
    model: &AlternatingModel,
    options: &SolveOptions,
) -> Result<AlternatingState, ElectroError> {
    solve_alternating_on(model, None, options)
}

/// The same for small currents on top of a steady field: `steady_slopes` says how
/// each element answers a small change of it ([`crate::magnetic::MagneticState::slopes`]),
/// and the materials of `model` are not asked.
pub fn solve_alternating_on(
    model: &AlternatingModel,
    steady_slopes: Option<&[Slope]>,
    options: &SolveOptions,
) -> Result<AlternatingState, ElectroError> {
    model.check()?;
    if steady_slopes.is_some_and(|s| s.len() != model.mesh.tets.len()) {
        return Err(ElectroError::BadValue(
            "the slopes of a steady field".into(),
        ));
    }
    let is_known = |m: &MagneticMaterial| matches!(m.law, Law::Straight(_) | Law::Curve(_));
    if steady_slopes.is_none() && !model.materials.iter().all(is_known) {
        return Err(ElectroError::BadValue(
            "stacks and grain steel in an alternating field without a steady one".into(),
        ));
    }
    let order = match options.order {
        Order::Second => EdgeOrder::SecondWithGradients,
        Order::First => EdgeOrder::First,
    };
    let is_metal = model.is_metal();
    let steady = MagneticModel {
        mesh: model.mesh,
        materials: model.materials.clone(),
        windings: Vec::new(),
        outside: model.outside,
    };
    steady.check()?;
    let (carrying, by_skin) = faces::carrying(model)?;
    let along: Vec<[u32; 3]> = carrying.iter().map(|f| f.nodes).collect();
    let hollow = model.is_hollow();
    let own = Metal {
        is: &is_metal,
        ends: &model.ends,
        faces: &along,
        hollow: &hollow,
    };
    let mut equations = Equations::new(&steady, order, own)?;
    let sides = Sides::of(model, &equations, &carrying)?;
    let metal = equations.metal(&|r| model.inside(r))?;
    let metal = faces::matrix(&carrying, Behind::Coat, &equations, metal)?;
    let skin = match by_skin.is_empty() {
        true => None,
        false => {
            let empty = equations.empty();
            Some(faces::matrix(&carrying, Behind::Skin, &equations, empty)?)
        }
    };
    // With the currents the circuits let flow.
    let mut model = model.clone();
    let count = model.mesh.tets.len();
    // Where nothing is computed there is no energy either.
    let first = |t: usize| match hollow[t] {
        true => 0.0,
        false => slope_at(&steady, t, 0.0),
    };
    let mut slopes: Vec<f64> = (0..count).map(first).collect();
    let nothing = vec![0.0; equations.space.size()];
    let mut plan = None;
    let (mut part, mut before, mut rounds) = (0.5, f64::INFINITY, 0);
    loop {
        if (options.stopped)() {
            return Err(ElectroError::Stopped);
        }
        equations.frozen = Some(match steady_slopes {
            Some(own) => (own.iter().zip(&hollow))
                .map(|(s, hollow)| if *hollow { even(0.0) } else { *s })
                .collect(),
            None => slopes.iter().map(|s| even(*s)).collect(),
        });
        let curls = equations.slope(&nothing)?;
        if plan.is_none() {
            plan = Some(Plan::of(&curls, &equations, options)?);
        }
        let Some(plan) = &plan else {
            return Err(ElectroError::TooLarge);
        };
        let parts = Parts {
            curls: &curls,
            metal: &metal,
            skin: skin.as_ref(),
        };
        let system = System::new(plan, &parts, model.turning(), &equations, options)?;
        let answers = Answers::of(&model, &equations, &system, &sides, options)?;
        let mut taken = Vec::new();
        if !model.circuits.is_empty() {
            let mut z = answers.impedance.clone();
            if let Some(more) = WireLoss::of(&model, &equations, &answers)? {
                more.add_to(&mut z);
            }
            let (currents, states) = circuits::currents(&model, &z)?;
            for (d, current) in model.drives.iter_mut().zip(currents) {
                d.current = current;
            }
            taken = states;
        }
        let swing = Swing::of(&model, &equations, &answers);
        rounds += 1;
        if steady_slopes.is_some() || !steady.is_curved() {
            let mut out = collected(&model, &equations, answers, &swing, &carrying)?;
            (out.rounds, out.by_skin, out.circuits) = (rounds, by_skin, taken);
            return Ok(out);
        }
        let (wanted, off) = wanted(&steady, &equations, &swing, &slopes)?;
        if off <= SETTLED {
            let mut out = collected(&model, &equations, answers, &swing, &carrying)?;
            (out.rounds, out.by_skin, out.circuits) = (rounds, by_skin, taken);
            return Ok(out);
        }
        if rounds == ROUNDS {
            return Err(ElectroError::NotSettled(off));
        }
        // The steeper the curve bends, the shorter the steps have to be.
        part = if off > before {
            0.5 * part
        } else {
            f64::min(1.2 * part, 1.0)
        };
        before = off;
        for (s, w) in slopes.iter_mut().zip(wanted) {
            if *s > 0.0 {
                *s *= (w / *s).powf(part);
            }
        }
    }
}

/// `H / B` of element `t` that holds the energy of its curve at the peak `b`.
fn slope_at(model: &MagneticModel, t: usize, b: f64) -> f64 {
    let material = &model.materials[model.mesh.region[t] as usize];
    let answer = material.answer([b, 0.0, 0.0], [0.0; 3], 1.0);
    match material.law {
        Law::Curve(_) if b > 0.0 => 2.0 * answer.energy / (b * b),
        _ => answer.slope[0][0],
    }
}

/// The slopes the flux densities ask for, and how far they are from `now`.
fn wanted(
    model: &MagneticModel,
    equations: &Equations,
    swing: &Swing,
    now: &[f64],
) -> Result<(Vec<f64>, f64), ElectroError> {
    let mut out = Vec::with_capacity(now.len());
    let (mut off, mut all) = (0.0, 0.0);
    for (t, now) in now.iter().enumerate() {
        if *now == 0.0 {
            out.push(0.0);
            continue;
        }
        let (g, volume) = gradients(model.mesh, t)?;
        let square = |a: &[f64]| -> f64 {
            let b: V3 = equations.flux_at(t, &g, &[0.25; 4], a);
            b.iter().map(|v| v * v).sum()
        };
        let square = square(&swing.potential[0]) + square(&swing.potential[1]);
        let wanted = slope_at(model, t, SQRT_2 * square.sqrt());
        let energy = volume * now * square;
        off += energy * (wanted / now).ln().powi(2);
        all += energy;
        out.push(wanted);
    }
    let off = if all > 0.0 { (off / all).sqrt() } else { 0.0 };
    Ok((out, off))
}

/// The real and the other part of a list.
pub(super) fn parted(all: &[c64]) -> [Vec<f64>; 2] {
    [
        all.iter().map(|v| v.re).collect(),
        all.iter().map(|v| v.im).collect(),
    ]
}
