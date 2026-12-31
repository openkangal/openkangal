// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a flow with cavitation is computed from. SI units.

use super::super::case::{Matter, Pulls, TwoFluids};
use crate::{FlowError, Mesh, Place};

/// A vapour lighter than this part of its liquid counts as one so light: what it weighs does not
/// matter any more, and the equations stay solvable.
const LIGHTEST: f64 = 1e-3;

/// The liquid, its vapour and the ends of the passage.
#[derive(Clone, Debug)]
pub struct Cavity {
    pub liquid: Matter,
    pub vapour: Matter,
    /// The pressure of the vapour, Pa, counted as those of the ends. Without end below nothing:
    /// no vapour comes.
    pub boils: f64,
    pub bubbles: Bubbles,
    pub ends: Vec<(Place, Passage)>,
    /// The liquid sticks to the walls.
    pub sticks: bool,
    /// A turbulent flow: its eddies are at most so large, m. `None`: laminar.
    pub eddies: Option<f64>,
}

/// The small bubbles any liquid holds (Schnerr and Sauer 2001).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bubbles {
    /// In a cubic metre of liquid.
    pub count: f64,
    /// Their diameter before they grow, m.
    pub size: f64,
}

impl Default for Bubbles {
    /// Of water as it usually is.
    fn default() -> Bubbles {
        Bubbles {
            count: 1e13,
            size: 2e-6,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Passage {
    /// Still liquid of this pressure stands behind it, Pa: what enters is sped up from rest,
    /// what leaves blows out against it.
    Pressure(f64),
    /// So much liquid enters, m³/s; negative: leaves.
    Flow(f64),
}

/// How long the flow is followed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rounds {
    /// The room is filled anew so many times at most.
    pub most: f64,
    /// It stands when the mean flow over a filling differs by less than this part from the one
    /// before.
    pub still: f64,
    pub courant: f64,
}

impl Default for Rounds {
    fn default() -> Rounds {
        Rounds {
            most: 12.0,
            still: 2e-3,
            courant: 0.35,
        }
    }
}

impl Cavity {
    /// The vapour as it is computed.
    pub(super) fn light(&self) -> Matter {
        Matter {
            density: (self.vapour.density).max(LIGHTEST * self.liquid.density),
            ..self.vapour
        }
    }

    pub(super) fn two(&self) -> TwoFluids {
        TwoFluids {
            liquid: self.liquid,
            gas: self.light(),
            pulls: Pulls::default(),
            tension: None,
            ends: Vec::new(),
            sticks: self.sticks,
            start: Vec::new(),
            cushion: None,
        }
    }

    pub(super) fn check(&self, mesh: &Mesh, rounds: &Rounds) -> Result<(), FlowError> {
        let bad = |why| Err(FlowError::BadInput(why));
        let good = |v: f64| v > 0.0 && v.is_finite();
        if mesh.fluid == 0 {
            return Err(FlowError::Empty);
        }
        if mesh.sector.is_some() {
            return bad("a part of a ring: a flow with vapour needs the whole room");
        }
        if !(good(self.liquid.density) && good(self.vapour.density))
            || self.vapour.density > 0.5 * self.liquid.density
        {
            return bad("the density of the liquid or its vapour");
        }
        if !(good(self.liquid.viscosity) && good(self.vapour.viscosity)) {
            return bad("the viscosity of the liquid or its vapour");
        }
        if !(good(self.bubbles.count) && good(self.bubbles.size) && self.boils < f64::INFINITY) {
            return bad("the bubbles or the pressure of the vapour");
        }
        if self.eddies.is_some_and(|l| !good(l)) {
            return bad("the size of the eddies");
        }
        if !(good(rounds.most) && good(rounds.still) && good(rounds.courant))
            || rounds.courant > 0.5
        {
            return bad("how long the flow is followed");
        }
        let places = mesh.places();
        for (place, end) in &self.ends {
            if !places.contains(place) {
                return Err(FlowError::UnknownPlace(*place));
            }
            let (Passage::Pressure(v) | Passage::Flow(v)) = end;
            if !v.is_finite() {
                return bad("what holds at an opening");
            }
        }
        if let Some(open) = (places.iter())
            .find(|p| matches!(p, Place::Opening(_)) && !self.ends.iter().any(|e| e.0 == **p))
        {
            return Err(FlowError::NoCondition(*open));
        }
        // The vapour needs room: at least one end has to give way.
        if !(self.ends.iter()).any(|e| matches!(e.1, Passage::Pressure(_))) {
            return Err(FlowError::Unbalanced(0.0));
        }
        Ok(())
    }
}
