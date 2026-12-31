// SPDX-License-Identifier: AGPL-3.0-or-later
//! Up to which frequency a mesh carries an answer: by the number of elements
//! in the length of a wave. Design: `docs/design/sound.md`, "How fine".

use kangal_field::vec3::{norm, sub};
use kangal_field::{ElementType, Mesh, TET_EDGES};

/// The size of the elements of a mesh and what their kind needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fineness {
    /// The longest edge of an element.
    pub longest: f64,
    /// Elements in a wave length below which results are not to be trusted,
    /// and from which on they are good.
    pub least: f64,
    pub good: f64,
}

/// What a number of elements per wave length is worth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    TooCoarse,
    Rough,
    Good,
}

impl Fineness {
    /// Of a mesh of tetrahedra. The error of the wave length with linear
    /// elements is about `(k h)² / 24`, that with parabolic ones about
    /// `(k h)⁴ / 1440` (for a line of them), so ten and four in a wave
    /// length leave 1.6 % and 0.4 %; six and three are the least.
    pub fn of(mesh: &Mesh) -> Fineness {
        let mut longest = 0.0f64;
        let mut linear = true;
        for block in &mesh.blocks {
            linear &= block.ty == ElementType::Tet4;
            for e in 0..block.len() {
                let c = block.element(e);
                for (a, b) in TET_EDGES {
                    let [a, b] = [a, b].map(|i| mesh.nodes[c[i] as usize]);
                    longest = longest.max(norm(sub(a, b)));
                }
            }
        }
        let (least, good) = if linear { (6.0, 10.0) } else { (3.0, 4.0) };
        Fineness {
            longest,
            least,
            good,
        }
    }

    /// Elements in the length of a wave.
    pub fn per_wave(&self, frequency: f64, speed: f64) -> f64 {
        speed / (frequency * self.longest)
    }

    pub fn verdict(&self, frequency: f64, speed: f64) -> Verdict {
        let n = self.per_wave(frequency, speed);
        if n >= self.good {
            Verdict::Good
        } else if n >= self.least {
            Verdict::Rough
        } else {
            Verdict::TooCoarse
        }
    }

    /// The highest frequency with good results.
    pub fn highest(&self, speed: f64) -> f64 {
        speed / (self.good * self.longest)
    }

    /// The longest edge that gives good results up to `frequency`.
    pub fn size_for(&self, frequency: f64, speed: f64) -> f64 {
        speed / (self.good * frequency)
    }
}

#[cfg(test)]
#[path = "waves_tests.rs"]
mod tests;
