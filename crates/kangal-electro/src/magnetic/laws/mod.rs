// SPDX-License-Identifier: AGPL-3.0-or-later
//! How materials answer a flux density. Each law gives the field as the slope
//! of an energy that is a bowl over the flux density, so how the field changes
//! with it is a symmetric tensor without a way down, and Newton's method finds
//! the one lowest place (docs/design/electro.md, "Laws").

mod grain;
mod magnet;
mod stack;
#[cfg(test)]
mod tests;

pub use grain::Grain;
pub use magnet::MagnetCurve;
pub use stack::Stack;

use super::curve::{At, BhCurve};
use crate::MU_0;
use kangal_field::vec3::{add, cross, dot, norm, V3};

/// `dH/dB` by rows, mm/(V·s) times A.
pub type Slope = [V3; 3];

#[derive(Clone, Debug, PartialEq)]
pub enum Law {
    /// The permeability over that of empty space.
    Straight(f64),
    Curve(BhCurve),
    /// Steel that is easier to magnetise along its grain.
    Grain(Grain),
    Stack(Stack),
    /// Along the remanence of its material; across it a straight line.
    Magnet(MagnetCurve),
}

/// What the material does at a flux density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::magnetic) struct Answer {
    /// A/mm.
    pub h: V3,
    pub slope: Slope,
    /// `∫ H dB`, J/mm³.
    pub energy: f64,
}

/// `k` in every direction.
pub(in crate::magnetic) fn even(k: f64) -> Slope {
    [[k, 0.0, 0.0], [0.0, k, 0.0], [0.0, 0.0, k]]
}

pub(in crate::magnetic) fn times(slope: &Slope, v: V3) -> V3 {
    slope.map(|row| dot(row, v))
}

/// Of a straight line through nothing with this slope.
pub(in crate::magnetic) fn straight(slope: &Slope, b: V3) -> Answer {
    let h = times(slope, b);
    Answer {
        h,
        slope: *slope,
        energy: 0.5 * dot(h, b),
    }
}

/// Adds `k a bᵀ`.
fn add_product(slope: &mut Slope, k: f64, a: V3, b: V3) {
    for (row, a) in slope.iter_mut().zip(a) {
        add(row, k * a, b);
    }
}

/// A slope told along three axes, along those of space.
fn turned(own: &Slope, axes: &[V3; 3]) -> Slope {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            // Rounding leaves the two halves apart.
            let k = 0.5 * (own[i][j] + own[j][i]);
            add_product(&mut out, k, axes[i], axes[j]);
        }
    }
    out
}

/// `v` with the length 1; none for one that has no direction.
fn unit(v: V3) -> Option<V3> {
    let size = norm(v);
    (size > 0.0 && size.is_finite()).then(|| v.map(|p| p / size))
}

/// Two directions that stand on `a`, which has the length 1, and on each other.
fn beside(a: V3) -> [V3; 2] {
    let small = (0..3).fold(0, |i, k| if a[k].abs() < a[i].abs() { k } else { i });
    let mut other = [0.0; 3];
    other[small] = 1.0;
    let first = unit(cross(a, other)).unwrap_or([0.0, 1.0, 0.0]);
    [first, cross(a, first)]
}

fn round(curve: &BhCurve, b: V3) -> Answer {
    let size = norm(b);
    let At { h, slope, energy } = curve.at(size);
    if !(size > 0.0) {
        return straight(&even(slope), b);
    }
    let level = h / size;
    let mut own = even(level);
    add_product(&mut own, (slope - level) / (size * size), b, b);
    Answer {
        h: b.map(|v| level * v),
        slope: own,
        energy,
    }
}

impl Law {
    /// Of all but a magnet, which needs its direction.
    pub(in crate::magnetic) fn answer(&self, b: V3) -> Answer {
        match self {
            Law::Straight(permeability) => straight(&even(1.0 / (MU_0 * permeability)), b),
            Law::Curve(curve) => round(curve, b),
            Law::Grain(grain) => grain.answer(b),
            Law::Stack(stack) => stack.answer(b),
            Law::Magnet(m) => straight(&even(1.0 / (MU_0 * m.permeability)), b),
        }
    }

    pub(in crate::magnetic) fn is_usable(&self) -> bool {
        match self {
            Law::Straight(p) => *p > 0.0 && p.is_finite(),
            _ => true,
        }
    }

    /// Is the field anything else than so many times the flux density?
    pub(in crate::magnetic) fn is_curved(&self) -> bool {
        match self {
            Law::Straight(_) => false,
            Law::Stack(s) => s.steel().is_curved(),
            Law::Curve(_) | Law::Grain(_) | Law::Magnet(_) => true,
        }
    }

    /// The flux density inside the steel where the mean is `b`.
    pub fn in_steel(&self, b: V3) -> V3 {
        match self {
            Law::Stack(s) => s.in_steel(b),
            _ => b,
        }
    }

    /// Is the iron fuller at a mean flux density than its curves tell?
    pub(in crate::magnetic) fn is_beyond(&self, b: V3) -> bool {
        match self {
            Law::Straight(_) | Law::Magnet(_) => false,
            Law::Curve(c) => norm(b) > c.end(),
            Law::Grain(g) => g.is_beyond(b),
            Law::Stack(s) => s.steel().is_beyond(s.in_steel(b)),
        }
    }
}
