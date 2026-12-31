// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of the eddies cells can follow, told from an averaged flow before, and a flow to
//! begin that from (docs/design/flow-large-eddies.md).

use super::Chance;
use crate::swarm::{Swarm, LONG};
use crate::{Flow, Mesh, Start};
use glam::DVec3;

/// `k` times `omega` times this dies away.
const DIES: f64 = 0.09;

/// The length of the large eddies in each cell, m; empty for a flow without equations of its
/// turbulence.
fn lengths(flow: &Flow) -> Vec<f64> {
    let Some(t) = &flow.turbulence else {
        return Vec::new();
    };
    (t.k.iter().zip(&t.omega))
        .map(|(k, omega)| k.max(0.0).sqrt() / (DIES * omega.max(f64::MIN_POSITIVE)))
        .collect()
}

impl Flow {
    /// The length of the large eddies of an averaged flow, m: the mean over the energy they
    /// hold.
    pub fn eddy_length(&self, mesh: &Mesh) -> Option<f64> {
        let (mut sum, mut whole) = (0.0, 0.0);
        let k = &self.turbulence.as_ref()?.k;
        for ((long, k), volume) in lengths(self).iter().zip(k).zip(&mesh.volume) {
            sum += long * k * volume;
            whole += k * volume;
        }
        (sum > 0.0 && whole > 0.0).then(|| sum / whole)
    }

    /// The part of the energy of the eddies that each cell could follow, 0 to 1, by the usual
    /// spectrum: four fifths want eleven cells in a large eddy.
    pub fn could_follow(&self, mesh: &Mesh) -> Vec<f64> {
        let part = |(long, volume): (&f64, &f64)| {
            let part = 1.0 - (volume.cbrt() / long.max(f64::MIN_POSITIVE)).powf(2.0 / 3.0);
            part.max(0.0)
        };
        lengths(self).iter().zip(&mesh.volume).map(part).collect()
    }

    /// This averaged flow with eddies of its energy and of the length `long`, m, thrown into it,
    /// so that large ones need not grow from nothing.
    pub fn stirred_up(&self, mesh: &Mesh, long: f64, seed: u64) -> Start {
        let mut out = self.as_start();
        (out.k, out.omega) = (Vec::new(), Vec::new());
        let centre = &mesh.centre[..mesh.fluid];
        let (Some(t), true) = (&self.turbulence, long > 0.0) else {
            return out;
        };
        let ends = [
            centre.iter().fold(DVec3::INFINITY, |l, c| l.min(*c)),
            centre.iter().fold(DVec3::NEG_INFINITY, |h, c| h.max(*c)),
        ];
        let swarm = Swarm::new(ends, long / LONG, Chance::of(seed, 0));
        for ((u, k), c) in out.velocity.iter_mut().zip(&t.k).zip(centre) {
            *u += swarm.at(*c) * (2.0 / 3.0 * k.max(0.0)).sqrt();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{blocks, TurbulentFields};

    /// 16 cells of 0.1 m a side; eddies of 1.1 m.
    #[test]
    fn eleven_cells_in_an_eddy_follow_four_fifths() {
        let mesh = blocks([16; 3], [true; 3], |p| p * 1.6);
        let n = mesh.fluid;
        let flow = Flow {
            velocity: vec![DVec3::X; n],
            pressure: vec![0.0; n],
            turbulence: Some(TurbulentFields {
                k: vec![1.5; n],
                omega: vec![1.5f64.sqrt() / (0.09 * 1.1); n],
                ..TurbulentFields::default()
            }),
            ..Flow::default()
        };
        assert!((flow.eddy_length(&mesh).unwrap() - 1.1).abs() < 1e-9);
        let part = flow.could_follow(&mesh);
        assert!(part.iter().all(|p| (p - 0.798).abs() < 1e-3), "{}", part[0]);
        let start = flow.stirred_up(&mesh, 0.15, 5);
        assert!(start.k.is_empty());
        let off = start.velocity.iter().map(|u| *u - DVec3::X);
        let swings = off.map(|u| u.length_squared()).sum::<f64>() / n as f64;
        // Twice the energy; one state of some eight hundred independent places.
        assert!((swings - 3.0).abs() < 0.4, "{swings}");
        assert_eq!(Flow::default().eddy_length(&mesh), None);
    }
}
