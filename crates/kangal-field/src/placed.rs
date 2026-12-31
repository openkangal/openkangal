// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat that another computation made in bodies, by place: what a study of
//! heat takes as its source (docs/design/heat.md, "Heat from losses").

use crate::vec3::V3;

/// Small amounts of heat in bodies and in their skins.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlacedHeat {
    /// The body each belongs to, in the order of the study.
    pub body: Vec<u32>,
    /// mm.
    pub at: Vec<V3>,
    /// W.
    pub heat: Vec<f64>,
}

impl PlacedHeat {
    /// Leaves out what is nothing.
    pub fn add(&mut self, body: u32, at: V3, heat: f64) {
        if heat != 0.0 {
            self.body.push(body);
            self.at.push(at);
            self.heat.push(heat);
        }
    }

    /// W, in all bodies.
    pub fn total(&self) -> f64 {
        self.heat.iter().sum()
    }

    pub fn is_sound(&self) -> bool {
        let count = self.body.len();
        let places = self.at.iter().flatten();
        self.at.len() == count
            && self.heat.len() == count
            && places.chain(&self.heat).all(|v| v.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_there_is_kept() {
        let mut heat = PlacedHeat::default();
        heat.add(0, [0.0; 3], 0.0);
        heat.add(1, [1.0, 2.0, 3.0], 0.5);
        heat.add(1, [2.0, 2.0, 3.0], 0.25);
        assert_eq!((heat.body.len(), heat.total()), (2, 0.75));
        assert!(heat.is_sound());
        heat.heat[1] = f64::NAN;
        assert!(!heat.is_sound());
    }
}
