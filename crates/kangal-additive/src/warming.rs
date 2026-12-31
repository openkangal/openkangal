// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a layer does when it is laid, layer for layer, and what the heat of
//! the build adds to it (docs/design/additive.md, "Heat first, then stress"): a
//! cube grows and shrinks with its temperature from the one it was laid at.
//! That of the melting itself is in the strain of the layer and counts once.

use crate::build::Shrinking;
use crate::heat::{Heater, Warmth};
use crate::PrintError;

/// A strain for each layer of cubes, such as [`crate::Tracks::of_cubes`], and
/// nothing after it.
pub struct ByTracks<F> {
    pub of_layer: F,
    /// Cubes in a layer.
    pub cubes: usize,
}

impl<F: Fn(usize) -> [f64; 6]> Shrinking for ByTracks<F> {
    fn laid(
        &mut self,
        k: usize,
        strain: &mut [[f32; 6]],
        _stopped: &dyn Fn() -> bool,
    ) -> Result<(), PrintError> {
        strain[k * self.cubes..].fill((self.of_layer)(k).map(|v| v as f32));
        Ok(())
    }
}

/// The strain of the layers with what the heat adds.
pub struct Warming<'a> {
    heater: Heater<'a>,
    /// Cubes in a layer.
    cubes: usize,
    /// How full each cube is.
    share: Vec<f32>,
    /// The strain of layer `k` of cubes that is laid at so many K.
    of_layer: &'a dyn Fn(usize, f64) -> [f64; 6],
    /// How much longer the material is at a temperature than at the room's.
    grows: &'a dyn Fn(f64) -> f64,
    /// The yield strength at a temperature, MPa.
    strength: Option<&'a dyn Fn(f64) -> f64>,
    /// Of each cube there: what it has grown by, and its temperature, K.
    grown: Vec<f64>,
    now: Vec<f64>,
    room: f64,
}

impl<'a> Warming<'a> {
    /// `share`: how full each cube is of part and supports. `room`: the
    /// temperature everything ends at, K.
    pub fn new(
        heater: Heater<'a>,
        (share, cubes): (Vec<f32>, usize),
        of_layer: &'a dyn Fn(usize, f64) -> [f64; 6],
        grows: &'a dyn Fn(f64) -> f64,
        strength: Option<&'a dyn Fn(f64) -> f64>,
        room: f64,
    ) -> Warming<'a> {
        Warming {
            heater,
            cubes,
            share,
            of_layer,
            grows,
            strength,
            grown: Vec::new(),
            now: Vec::new(),
            room,
        }
    }

    /// The temperatures it went through.
    pub fn done(self) -> Warmth {
        self.heater.done()
    }
}

fn add_evenly(strain: &mut [f32; 6], more: f64) {
    for s in &mut strain[..3] {
        *s += more as f32;
    }
}

impl Shrinking for Warming<'_> {
    fn laid(
        &mut self,
        k: usize,
        strain: &mut [[f32; 6]],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), PrintError> {
        let now = self.heater.go_on(stopped)?;
        self.now.clear();
        self.now.extend_from_slice(now);
        let new = k * self.cubes;
        // What its own time leaves of the heat is what it is laid at.
        let (mut sum, mut whole) = (0.0, 0.0);
        for (t, share) in self.now[new..].iter().zip(&self.share[new..]) {
            sum += t * f64::from(*share);
            whole += f64::from(*share);
        }
        let at = if whole > 0.0 { sum / whole } else { self.room };
        let own = (self.of_layer)(k, at).map(|v| v as f32);
        strain[new..].fill(own);
        self.grown.resize(self.now.len(), (self.grows)(at));
        for ((strain, before), t) in strain.iter_mut().zip(&mut self.grown).zip(&self.now) {
            let grown = (self.grows)(*t);
            add_evenly(strain, grown - *before);
            *before = grown;
        }
        Ok(())
    }

    fn finished(&mut self, strain: &mut [[f32; 6]]) -> bool {
        let cold = (self.grows)(self.room);
        for (strain, before) in strain.iter_mut().zip(&mut self.grown) {
            add_evenly(strain, cold - *before);
            *before = cold;
        }
        self.now.fill(self.room);
        true
    }

    fn strength(&self, e: usize, cold: f64) -> f64 {
        self.strength.map_or(cold, |of| of(self.now[e]))
    }
}
