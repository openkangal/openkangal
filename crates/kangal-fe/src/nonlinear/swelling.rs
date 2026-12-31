// SPDX-License-Identifier: AGPL-3.0-or-later
//! The change of volume of the pieces of a body and the pressure against it.
//! The energy per volume is `K/2 (1/2 (J² - 1) - ln J)` for the ratio `J` of
//! the volumes, `K/2 (J - 1)²` with small displacements: next to the same for
//! metals, and rubber cannot be pressed to nothing. Design:
//! `docs/design/nonlinear.md`, "Elements".

use super::kind::MOST_POINTS;
use super::parallel;
use super::solid::Solid;
use super::warming::FreeStrain;

/// What the pieces of a body answer to their change of volume.
pub(super) struct Swelling {
    /// The present volume over the undeformed one.
    pub ratio: Vec<f64>,
    /// The mean stress, positive when pulled.
    pub mean: Vec<f64>,
    /// The change of the mean stress with the volume, per undeformed volume.
    pub stiff: Vec<f64>,
    pub energy: f64,
    /// The change of the energy with the free strain of each piece.
    pub heat: Vec<f64>,
    /// The body wants to take the same strain everywhere. Else the points of an
    /// element share all of their change of volume: how far each wants to go
    /// beside the others is not known.
    pub even: bool,
    /// The strain each point wants to take, for a law that answers to the
    /// change of volume itself; else empty.
    free: Vec<f64>,
}

impl Swelling {
    /// The strain that the law of the points of `piece` takes off by itself.
    pub fn wanted(&self, piece: Option<usize>) -> f64 {
        let own = piece.and_then(|i| self.free.get(i));
        own.copied().unwrap_or(0.0)
    }
}

/// A place where the body is turned inside out.
#[derive(Clone, Copy, Debug)]
pub(super) struct InsideOut {
    pub element: usize,
}

impl Solid {
    /// The answer to the displacements `u` when the body wants to take the
    /// strain `free`.
    pub fn swell(&self, u: &[f64], free: &FreeStrain, large: bool) -> Result<Swelling, InsideOut> {
        let mut now = Vec::with_capacity(self.count());
        let mut bad = None;
        parallel::in_order(
            self.elements(),
            |e| {
                let moved = self.moved(u, e);
                let mut out = [0.0; MOST_POINTS];
                for (p, v) in out[..self.points(e).len()].iter_mut().enumerate() {
                    *v = Solid::swelling(&self.place(e, p).gradient(&moved), large);
                }
                out
            },
            |e, ratios| {
                let own = &self.of_points[self.points(e)];
                let ratios = &ratios[..own.len()];
                if large && !ratios.iter().all(|j| *j > 0.0) {
                    bad.get_or_insert(InsideOut { element: e });
                }
                now.extend(own.iter().zip(ratios).map(|(v, j)| v * j));
            },
        );
        if let Some(bad) = bad {
            return Err(bad);
        }
        let bulk = self.law.bulk_beside();
        let by_law = bulk == 0.0;
        let now = self.shared(&now);
        let mut out = Swelling {
            ratio: Vec::with_capacity(now.len()),
            mean: Vec::with_capacity(now.len()),
            stiff: Vec::with_capacity(now.len()),
            energy: 0.0,
            heat: Vec::with_capacity(now.len()),
            even: free.is_even(),
            free: Vec::new(),
        };
        for (i, (v, &whole)) in now.iter().zip(&self.volumes).enumerate() {
            // Nodes without elements that share there.
            if whole == 0.0 {
                out.ratio.push(1.0);
                out.mean.push(0.0);
                out.stiff.push(0.0);
                out.heat.push(0.0);
                continue;
            }
            let [times, before] = self.special(i);
            let (ratio, free) = (v / whole, free.of(i) - before);
            let bulk = times * bulk;
            if by_law {
                out.free.push(free);
            }
            let one = if large {
                finite(ratio, free, bulk)
            } else {
                small(ratio, free, bulk)
            };
            out.ratio.push(ratio);
            out.mean.push(one.mean);
            out.stiff.push(one.stiff / whole);
            out.energy += whole * one.energy;
            out.heat.push(whole * one.heat);
        }
        Ok(out)
    }
}

/// Energy per volume and its derivatives.
pub(super) struct One {
    pub energy: f64,
    pub mean: f64,
    stiff: f64,
    heat: f64,
}

fn small(ratio: f64, free: f64, bulk: f64) -> One {
    let strain = ratio - 1.0 - 3.0 * free;
    One {
        energy: 0.5 * bulk * strain * strain,
        mean: bulk * strain,
        stiff: bulk,
        heat: -3.0 * bulk * strain,
    }
}

pub(super) fn finite(ratio: f64, free: f64, bulk: f64) -> One {
    let wanted = (1.0 + free).powi(3);
    let j = ratio / wanted;
    let slope = 0.5 * bulk * (j - 1.0 / j);
    One {
        energy: 0.5 * bulk * (0.5 * (j * j - 1.0) - j.ln()),
        mean: slope / wanted,
        stiff: 0.5 * bulk * (1.0 + 1.0 / (j * j)) / (wanted * wanted),
        heat: -3.0 * slope * j / (1.0 + free),
    }
}
