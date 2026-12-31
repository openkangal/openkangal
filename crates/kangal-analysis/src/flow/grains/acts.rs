// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the grains of a flow do beside flying: how many there are, whether the flow feels
//! them, what they eat off the walls, and what drops of a liquid become
//! (docs/design/flow-sprays.md).

use super::Grains;
use crate::flow::case::{FlowCase, Warmth};
use crate::structure::BodyFace;
use crate::AnalysisError;
use kangal_flow::spray::{Liquid, NozzleShape, Wear};
use kangal_flow::Strike;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acts {
    /// kg of grains for each kg of fluid that enters; what comes out of nozzles is not in it.
    pub amount: f64,
    /// The flow feels them.
    pub pushes: bool,
    /// Heat a grain holds, J/(kg K); a drop has that of its liquid.
    pub capacity: f64,
    /// Of all walls, where they are eaten away.
    pub wear: Option<Wear>,
    pub drops: Option<Drops>,
}

impl Acts {
    /// Grains nothing is asked of but where they go.
    pub(super) const NOTHING: Acts = Acts {
        amount: 0.0,
        pushes: false,
        capacity: 800.0,
        wear: None,
        drops: None,
    };
}

/// The grains are drops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drops {
    pub liquid: Liquid,
    pub dries: bool,
    pub breaks: bool,
    /// Two that meet below this Weber number are one after.
    pub joins: Option<f64>,
}

/// Grains or drops come out of the middle of a face, square to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Jet {
    pub faces: Vec<BodyFace>,
    pub shape: NozzleShape,
    /// From side to side, and how far a flat one is turned, rad.
    pub opening: f64,
    pub turned: f64,
    /// Diameter of the hole, mm.
    pub hole: f64,
    /// m/s, kg/s, °C.
    pub speed: f64,
    pub rate: f64,
    pub temperature: f64,
}

impl FlowCase<'_> {
    /// What the flow carries spreads so fast, m²/s: a substance, or the vapour of drops.
    pub(in crate::flow) fn carries(&self) -> Option<f64> {
        let drops = self.grains.as_ref().and_then(|g| g.acts?.drops);
        let vapour = drops.filter(|d| d.dries).map(|d| d.liquid.spreads);
        self.carried.or(vapour)
    }
}

/// A flow takes back what flies in it only where that is computed.
pub(in crate::flow) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    let Some(g) = &case.grains else {
        return Ok(());
    };
    let refused = |why: &str| Err(AnalysisError::Condition(why.to_owned()));
    let wets = |s: &Strike| matches!(s, Strike::Wets { .. });
    let films = wets(&g.walls) || g.at_faces.iter().any(|f| wets(&f.1));
    if films && g.acts.is_none_or(|a| a.drops.is_none()) {
        return refused(
            "only drops make a film on a wall: say of which liquid they are, or let the walls \
             do something else with the grains",
        );
    }
    let Some(acts) = g.acts else {
        return Ok(());
    };
    let drops = acts.drops;
    let alone = case.time.is_none() && case.gas.is_none() && case.fire.is_none();
    if acts.pushes && !alone {
        return refused(
            "grains push back on a steady flow only that is neither pressed together nor burns: \
             switch off that the flow feels them, or the other",
        );
    }
    if (acts.pushes || drops.is_some_and(|d| d.dries))
        && (case.air.mixture.is_some() || case.air.age)
    {
        return refused(
            "grains that push the flow or dry in it are computed without gases that mix and \
             without the age of the air: switch one of them off",
        );
    }
    if !(acts.amount > 0.0 || g.nozzles.iter().any(|j| j.rate > 0.0)) {
        return refused("say how many grains there are, or let a Spray Nozzle bring them");
    }
    if drops.is_some_and(|d| d.dries) {
        if case.warmth == Warmth::None {
            return refused("drops dry by the heat of the gas: let the flow carry heat");
        }
        if case.gas.is_some() || case.fire.is_some() {
            return refused(
                "drops dry in a slow gas that does not burn: switch off that they dry, or the \
                 other",
            );
        }
        if case.fluid.density > 50.0 {
            return refused("drops dry in a gas, and this flow is one of a liquid");
        }
    }
    Ok(())
}

impl Grains {
    pub(super) fn does(&self) -> Acts {
        self.acts.unwrap_or(Acts::NOTHING)
    }

    /// What a reader must know of what they do.
    pub(super) fn of_acts(&self) -> Vec<String> {
        let Some(acts) = self.acts else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(w) = acts.wear {
            let own = match w.constant == 1.0 {
                true => "it is told for a constant of the pair of 1, so multiply it by yours",
                false => "the constant of the pair is typed, not confirmed",
            };
            out.push(format!(
                "Wear is that of a wall of {} GPa Vickers hardness struck by hard mineral grains: \
                 {own}. Softer grains wear far less, which the law does not know",
                w.hardness
            ));
        }
        if let Some(d) = acts.drops {
            if let Some(weber) = d.joins {
                out.push(format!(
                    "Drops that meet below a Weber number of {weber} join. This limit is typed, \
                     not confirmed"
                ));
            }
            if d.breaks {
                out.push(
                    "Drops are stripped above a Weber number of 12 by their diameter; what comes \
                     off goes on without a speed sideways, so the spray looks a little narrower"
                        .into(),
                );
            }
            if d.dries && !acts.pushes {
                out.push(
                    "The gas is not cooled or wetted by the drops, for it does not feel them: \
                     where there are many they dry too fast"
                        .into(),
                );
            }
        }
        let wets =
            (self.at_faces.iter().map(|f| &f.1).chain([&self.walls])).find_map(|s| match s {
                Strike::Wets { splashes, thrown } => Some((*splashes, *thrown)),
                _ => None,
            });
        if let Some((splashes, thrown)) = wets {
            out.push(format!(
                "A drop splashes above a Weber number of {splashes} and {} % of it come back: both \
                 are typed, not confirmed. The film runs steadily, without waves, rivulets, \
                 drying or being torn off",
                100.0 * thrown
            ));
        }
        out
    }
}
