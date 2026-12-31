// SPDX-License-Identifier: AGPL-3.0-or-later
//! The same cases for a gas whose density follows its pressure, up to the speed of
//! sound and beyond (docs/design/flow-gas.md). Pressures and temperatures of a case
//! count from those around and from 0 °C; the solver takes absolute ones.

use super::case::{EndMore, FlowCase, FluidPlace, Passes, Warmth};
use super::KELVIN;
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::{
    ByPlace, Case, Condition, Flow, Gas, GasCase, GasCondition, GasEntering, GasFlow, OpeningValue,
    Place, Start, Wall, WallHeat,
};
use std::sync::Arc;

/// A gas that is pressed together, and the pressure around it, Pa absolute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FastGas {
    pub gas: Gas,
    pub around: f64,
    /// Over time: open ends let waves out, and hold their pressure by this part of what a wave
    /// across the room would do.
    pub quiet: Option<f64>,
}

fn refused(why: &str) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// What the solver of gases cannot do yet, by name.
pub(super) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    if case.gas.is_none() {
        return Ok(());
    }
    if !case.matter.is_even() {
        return Err(refused(
            "a gas that is pressed together follows its temperature by itself, and is the only \
             fluid: switch off what else its values follow, its friction heat and other fluids",
        ));
    }
    if !case.zones.is_empty() {
        return Err(refused("a gas that is pressed together takes no zones yet"));
    }
    if case.ends.iter().any(|e| e.more != EndMore::default()) {
        return Err(refused(
            "a gas that is pressed together takes no stir, swirl, grille or mean pressure at its \
             ends yet",
        ));
    }
    if case.time.is_some_and(|t| t.by_error.is_some()) {
        return Err(refused(
            "a gas that is pressed together is followed over time in steps that are all alike; one \
             that does not settle is made of shorter ones by itself",
        ));
    }
    if case.carried.is_some() {
        return Err(refused(
            "a gas that is pressed together carries no substance yet",
        ));
    }
    let solid = case.warmth.heating().is_some_and(|h| h.solid.is_some());
    if solid || matches!(case.warmth, Warmth::Rising(..)) {
        return Err(refused(
            "beside a gas that is pressed together no heat is computed in the bodies, and none \
             rises: take the heat it carries",
        ));
    }
    let leaves = |p: &Passes| matches!(p, Passes::Speed(v) | Passes::Volume(v) | Passes::Mass(v) if *v < 0.0);
    if case.ends.iter().any(|e| leaves(&e.passes)) {
        return Err(refused(
            "a gas that is pressed together leaves against a pressure: make the inlet that draws \
             it out an opening",
        ));
    }
    Ok(())
}

/// The conditions of a liquid as those of the gas. `areas`: that of each opening,
/// m², by its number.
pub(super) fn gas_case(case: &FlowCase, fast: &FastGas, of: &Case, areas: &[f64]) -> GasCase {
    let mut out = GasCase::new(fast.gas);
    (out.turbulence, out.corrections) = (of.turbulence, of.corrections);
    let area = |p: &Place| match p {
        Place::Opening(i) => areas.get(*i as usize).copied().unwrap_or(0.0),
        _ => 0.0,
    };
    for (place, c) in &of.conditions {
        let own = match c {
            Condition::Wall(w) if w.motion == kangal_flow::Motion::Slip => GasCondition::Symmetry,
            Condition::Wall(w) => GasCondition::Wall(wall(w)),
            Condition::Symmetry => GasCondition::Symmetry,
            _ if matches!(place, Place::Side(_)) => far(case, fast),
            Condition::Velocity(kangal_flow::Velocity::Normal(v), e) => {
                let rate = v * area(place) * case.fluid.density;
                GasCondition::MassFlow(rate, None, GasEntering::at(e.temperature + KELVIN))
            }
            Condition::VolumeFlow(q, e) => {
                let rate = q * case.fluid.density;
                GasCondition::MassFlow(rate, None, GasEntering::at(e.temperature + KELVIN))
            }
            Condition::OpenAir(p, e) | Condition::Pressure(p, e) => {
                let e = GasEntering::at(e.temperature + KELVIN);
                match fast.quiet.filter(|_| case.time.is_some()) {
                    Some(part) => GasCondition::Quiet(fast.around + p, part, e),
                    None => GasCondition::Pressure(fast.around + p, e),
                }
            }
            Condition::PressureBy(ByPlace(of), e) => {
                let (of, around) = (of.clone(), fast.around);
                let by = ByPlace(Arc::new(move |p| around + of(p)));
                GasCondition::PressureBy(by, GasEntering::at(e.temperature + KELVIN))
            }
            // Openings have none other; what is refused above is not here.
            Condition::Velocity(..) | Condition::Grille { .. } | Condition::MeanPressure(..) => {
                far(case, fast)
            }
        };
        out.conditions.push((*place, own));
    }
    out
}

/// The stream far away from the bodies, on whatever side.
fn far(case: &FlowCase, fast: &FastGas) -> GasCondition {
    let (velocity, celsius) = match case.place {
        FluidPlace::Around(s) => (s.velocity, s.temperature),
        _ => (DVec3::ZERO, 20.0),
    };
    // Little swirls far away.
    let enters = GasEntering {
        turbulence: 0.01,
        viscosity_ratio: 1.0,
        ..GasEntering::at(celsius + KELVIN)
    };
    GasCondition::Stream(velocity, fast.around, enters)
}

fn wall(w: &Wall) -> Wall {
    Wall {
        heat: match &w.heat {
            WallHeat::Temperature(t) => WallHeat::Temperature(t + KELVIN),
            WallHeat::TemperatureBy(ByPlace(of)) => {
                let of = of.clone();
                WallHeat::TemperatureBy(ByPlace(Arc::new(move |p| of(p) + KELVIN)))
            }
            WallHeat::Film(film, t) => WallHeat::Film(*film, t + KELVIN),
            other => other.clone(),
        },
        ..w.clone()
    }
}

/// A state to begin from, in the terms of a case, as the solver of gases takes it.
pub(super) fn absolute(start: &mut Start, fast: &FastGas) {
    start.pressure.iter_mut().for_each(|p| *p += fast.around);
    start.temperature.iter_mut().for_each(|t| *t += KELVIN);
}

/// The flow of the gas in the terms of a case: pressures over that around, °C, and
/// volumes at the density of the fluid of the case.
pub(super) fn as_flow(found: GasFlow, fast: &FastGas, density: f64) -> Flow {
    let opening = |o: &kangal_flow::GasOpening| OpeningValue {
        place: o.place,
        area: o.area,
        volume_flow: o.mass_flow / density,
        mass_flow: o.mass_flow,
        pressure: o.pressure - fast.around,
        total_pressure: o.total_pressure - fast.around,
        temperature: o.total_temperature - KELVIN,
        heat: o.energy,
        substance: [0.0; 2],
        gases: [0.0; kangal_flow::GASES],
        age: 0.0,
    };
    Flow {
        openings: found.openings.iter().map(opening).collect(),
        pressure: found.pressure.iter().map(|p| p - fast.around).collect(),
        temperature: found.temperature.iter().map(|t| t - KELVIN).collect(),
        velocity: found.velocity,
        substance: Vec::new(),
        gases: Vec::new(),
        clipped: None,
        age: Vec::new(),
        dew: Vec::new(),
        turbulence: found.turbulence,
        unseen: Vec::new(),
        burnt: None,
        burnt_start: Vec::new(),
        discs: Vec::new(),
        walls: (found.walls.into_iter())
            .map(|mut w| {
                w.pressure -= fast.around;
                w.temperature -= KELVIN;
                w.fluid_temperature -= KELVIN;
                w
            })
            .collect(),
        rounds: found.rounds,
        converged: found.converged,
        choked: found.choked,
        pressed: None,
        shone: None,
        mass_error: found.mass_error,
        heat_error: found.energy_error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_are_told_in_kelvin() {
        let warm = |heat| Wall {
            heat,
            ..Wall::default()
        };
        let WallHeat::Film(film, around) = wall(&warm(WallHeat::Film(5.0, 20.0))).heat else {
            panic!("no film");
        };
        assert_eq!((film, around), (5.0, 293.15));
        let by = WallHeat::TemperatureBy(ByPlace(Arc::new(|p| p.x)));
        let WallHeat::TemperatureBy(of) = wall(&warm(by)).heat else {
            panic!("no temperatures");
        };
        assert_eq!((of.0)(DVec3::X), 274.15);
        let WallHeat::Flux(q) = wall(&warm(WallHeat::Flux(3.0))).heat else {
            panic!("no flux");
        };
        assert_eq!(q, 3.0);
    }
}
