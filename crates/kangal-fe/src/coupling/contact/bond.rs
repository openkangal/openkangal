// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thin layer of glue between two faces: elastic, and it lets go where it
//! is torn or sheared too much. What went stays gone; the faces then touch
//! like others. Design: `docs/design/mesh-connections.md`, "Glue".

use super::law::Response;

/// Where glue breaks at once, only nodes that use nearly as much of it as the
/// worst one break in the same round: the others may hold once these are gone.
const TOGETHER: f64 = 0.9;

/// A layer of glue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glue {
    /// Its stiffness across and along the faces, MPa/mm: the moduli over the
    /// thickness.
    pub stiffness: [f64; 2],
    /// The pull and the shear it stands, MPa. Together they count by the
    /// squares of their parts.
    pub strength: [f64; 2],
    /// The work it takes to tear and to shear off each mm², N/mm. Then it
    /// gives way little by little, and the result does not depend on the
    /// size of the elements. `None`: it breaks at once.
    pub toughness: Option<[f64; 2]>,
    /// How the work for both together follows from those for each: with the share
    /// `b` of the work that shears it is `tear + (shear - tear) b^mix`
    /// (Benzeggagh and Kenane 1996). `None`: the parts of each used add up to 1.
    pub mix: Option<f64>,
    /// Friction where it let go.
    pub friction: f64,
}

impl Glue {
    /// A layer from its material: moduli in MPa, thickness in mm.
    pub fn layer(young: f64, poisson: f64, thickness: f64, strength: [f64; 2]) -> Glue {
        // Between stiff parts it cannot narrow while it is pulled.
        let across = young * (1.0 - poisson) / ((1.0 + poisson) * (1.0 - 2.0 * poisson));
        Glue {
            stiffness: [across, young / (2.0 * (1.0 + poisson))].map(|e| e / thickness),
            strength,
            toughness: None,
            mix: None,
            friction: 0.0,
        }
    }

    pub fn is_usable(&self) -> bool {
        let good = |v: &f64| *v > 0.0 && v.is_finite();
        self.stiffness.iter().all(good)
            && self.strength.iter().all(good)
            && self.toughness.iter().flatten().all(good)
            && self.mix.iter().all(good)
            && self.friction >= 0.0
            && self.friction.is_finite()
    }

    /// How much of the strength an undamaged layer uses at this `overlap`
    /// and `slip`; from 1 on it gives way.
    pub fn used(&self, overlap: f64, slip: [f64; 2]) -> f64 {
        let pull = self.stiffness[0] * (-overlap).max(0.0) / self.strength[0];
        let shear = self.stiffness[1] * slip[0].hypot(slip[1]) / self.strength[1];
        pull.hypot(shear)
    }

    /// The part of the layer that is gone when it was led straight to this
    /// `overlap` and `slip`: from 0 to 1.
    pub fn gone(&self, overlap: f64, slip: [f64; 2]) -> f64 {
        let used = self.used(overlap, slip);
        if used <= 1.0 {
            return 0.0;
        }
        let Some(toughness) = self.toughness else {
            return 1.0;
        };
        // Along the way there the stress rises until `start` and falls to
        // zero at `end`, both as parts of the way; the work on it, split
        // between pull and shear, uses up the toughness.
        let pull = self.stiffness[0] * overlap.min(0.0).powi(2);
        let shear = self.stiffness[1] * (slip[0].powi(2) + slip[1].powi(2));
        let [tear, slide] = toughness;
        let parts = match self.mix {
            Some(mix) => {
                let both = pull + shear;
                both / (tear + (slide - tear) * (shear / both).powf(mix))
            }
            None => pull / tear + shear / slide,
        };
        let start = 1.0 / used;
        let end = 2.0 * used / parts;
        if end <= start.max(1.0) {
            return 1.0;
        }
        end * (1.0 - start) / (end - start)
    }
}

/// The glue at one node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bond {
    pub glue: Glue,
    /// The part that is gone.
    pub gone: f64,
}

impl Bond {
    pub fn new(glue: Glue) -> Bond {
        Bond { glue, gone: 0.0 }
    }

    /// The forces of the layer; what is gone still carries pressure.
    pub fn respond(&self, overlap: f64, slip: [f64; 2]) -> Response {
        let left = 1.0 - self.gone;
        let [across, along] = self.glue.stiffness;
        let across = if overlap < 0.0 { left * across } else { across };
        let along = left * along;
        Response {
            pressure: across * overlap,
            friction: slip.map(|s| along * s),
            stiffness: [across, along, 0.0, along],
            slides: false,
            bonded: true,
        }
    }
}

/// The nodes whose glue gives way where they were led, with the part of it that
/// was gone before and that is gone then. `led`: the glue of each node, its
/// overlap and its slip. Less growth than `little` does not count.
pub(crate) fn weakened(
    led: &[(Option<Bond>, (f64, [f64; 2]))],
    little: f64,
) -> Vec<(usize, f64, f64)> {
    let glued = || {
        let all = led.iter().enumerate();
        all.filter_map(|(i, (bond, at))| Some((i, (*bond)?, *at)))
    };
    let used = |b: &Bond, at: &(f64, [f64; 2])| b.glue.used(at.0, at.1);
    let worst = glued().map(|(_, b, at)| used(&b, &at)).fold(1.0, f64::max);
    glued()
        .filter(|(_, b, at)| b.glue.toughness.is_some() || used(b, at) >= TOGETHER * worst)
        .map(|(i, b, at)| (i, b.gone, b.glue.gone(at.0, at.1)))
        .filter(|(_, before, now)| *now > before + little)
        .collect()
}

/// What became of a layer of glue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bonding {
    /// The area that still holds, wholly or in part, and the area that let
    /// go.
    pub holds: f64,
    pub gone: f64,
    /// How much of its strength the layer uses where it holds: the largest
    /// value, 1 where it gives way.
    pub used: f64,
}

#[cfg(test)]
#[path = "bond_tests.rs"]
mod tests;
