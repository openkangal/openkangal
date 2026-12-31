// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flow of air in which a gaseous fuel burns (docs/design/burning.md): what cannot be
//! computed with it yet, and what is told of it.

use super::case::{AtWall, Does, FlowCase, Warmth};
use super::KELVIN;
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::{Burning, Flow};

pub use kangal_burn::{Fuel, Steps};

/// The fuel, and how it burns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fire {
    pub fuel: Fuel,
    /// Nitrogen in the stream of fuel, as a part of its mass.
    pub idle: f64,
    /// Oxygen in the air by amount.
    pub oxygen: f64,
    /// Around, absolute, Pa.
    pub around: f64,
    /// How fast the mixed gases react; `None`: at once.
    pub steps: Option<Steps>,
    /// How much light the walls take up; `None`: the gas gives off none.
    pub shine: Option<f64>,
}

/// What came of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Burnt {
    /// The heat of the fuel that enters, W, and what burning gives of it.
    pub fed: f64,
    pub power: f64,
    /// Of all that leaves: the fuel in it as a part of that which enters, carbon
    /// monoxide and oxygen as parts of the dry gas.
    pub unburnt: f64,
    pub monoxide: f64,
    pub oxygen: f64,
    /// The hottest gas, °C, and that of what leaves.
    pub hottest: f64,
    pub hottest_out: f64,
    /// How far what leaves is off its mean temperature on the average, K.
    pub uneven: f64,
}

fn refused(why: &str) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// What is not computed together, by name.
pub(super) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    if case.fire.is_none() {
        return Ok(());
    }
    if case.gas.is_some() {
        return Err(refused(
            "a gas that burns is slow beside sound: switch off that it is pressed together",
        ));
    }
    if !case.matter.is_even() {
        return Err(refused(
            "a gas that burns follows its temperature by itself, and is the only fluid: switch off \
             what else its values follow, its friction heat and other fluids",
        ));
    }
    if case.time.is_some() {
        return Err(refused(
            "a gas that burns is computed steady only: switch the time off",
        ));
    }
    if case.carried.is_some() {
        return Err(refused("beside the gases that burn no other is carried"));
    }
    if case.warmth.heating().is_some_and(|h| h.solid.is_some()) {
        return Err(refused(
            "beside a gas that burns no heat is computed in the bodies: hand the heat of the \
             walls to a thermal case",
        ));
    }
    let blown = |w: &AtWall| matches!(w.does, Does::Blows(b) if b.share > 0.0);
    let enters = case.ends.iter().any(|e| e.share > 0.0) || case.walls.iter().any(blown);
    if !enters {
        return Err(refused(
            "no fuel enters: say at an inlet how much of it is the stream of fuel (1: all)",
        ));
    }
    Ok(())
}

impl Fire {
    /// In the terms of the solver.
    pub(super) fn burning(&self, warmth: &Warmth) -> Burning {
        Burning {
            fuel: self.fuel,
            idle: self.idle,
            oxygen: self.oxygen,
            pressure: self.around,
            zero: KELVIN,
            gravity: match warmth {
                Warmth::Rising(_, gravity) => *gravity,
                _ => DVec3::ZERO,
            },
            steps: self.steps,
            shine: self.shine,
        }
    }

    /// Of a gas that enters, kg/m³. `share`: that of the stream of fuel.
    pub(super) fn density(&self, share: f64, celsius: f64) -> f64 {
        self.burning(&Warmth::None).density(share, celsius)
    }

    /// What a reader of the numbers must know of the method.
    pub(super) fn remarks(&self, burnt: &Burnt) -> Vec<String> {
        let mut out = vec![
            "Gases that fall apart in the heat are left out: where fuel and air just match, the \
             flame is some 100 K too hot, with pure oxygen far more"
                .to_owned(),
            "Carbon monoxide and unburnt fuel show which design burns better; their amounts are \
             no values to rely on. Soot is not computed: it shines much more than the gas"
                .to_owned(),
            // `flame-in-a-chamber` of the problems: 1175 K for 1600 K measured.
            "Far behind the burner the gas comes out too cool, by a quarter in a chamber that was \
             measured: do not take from it what the walls must bear"
                .to_owned(),
        ];
        if self.steps.is_none() {
            out.push(
                "The gases burn as soon as they mix: whether the flame stays alight is not \
                 told"
                    .to_owned(),
            );
        } else if burnt.power < 0.05 * burnt.fed {
            out.push("The flame went out: hardly any of the fuel burns".to_owned());
        }
        out
    }
}

/// Of a computed flow.
pub(super) fn burnt(flow: &Flow) -> Option<Burnt> {
    let b = flow.burnt.as_ref()?;
    let mut out = Burnt {
        fed: b.fed,
        power: b.power,
        hottest: flow.temperature.iter().copied().fold(f64::MIN, f64::max),
        hottest_out: f64::MIN,
        ..Burnt::default()
    };
    let (mut fuel_enters, mut leaves) = (0.0, 0.0);
    for o in &b.openings {
        fuel_enters += o.fuel_enters;
        let mass = (-o.mass_flow).max(0.0);
        if mass == 0.0 {
            continue;
        }
        leaves += mass;
        out.unburnt += mass * o.unburnt;
        out.monoxide += mass * o.dry_monoxide;
        out.oxygen += mass * o.dry_oxygen;
        out.uneven += mass * o.uneven.powi(2);
        out.hottest_out = out.hottest_out.max(o.hottest);
    }
    if leaves > 0.0 {
        out.monoxide /= leaves;
        out.oxygen /= leaves;
        out.uneven = (out.uneven / leaves).sqrt();
    } else {
        out.hottest_out = out.hottest;
    }
    if fuel_enters > 0.0 {
        out.unburnt /= fuel_enters;
    }
    Some(out)
}
