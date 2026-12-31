// SPDX-License-Identifier: AGPL-3.0-or-later
//! The even material that sends back and lets through what a pattern does (D.
//! R. Smith, S. Schultz, P. Markoš, C. M. Soukoulis, Phys. Rev. B 65 (2002)
//! 195104), for a wave straight through it.

use crate::vector::{J, ONE};
use faer::c64;
use std::f64::consts::TAU;

/// With less than this let through the wave length inside is not to be had.
const LEAST: f64 = 1e-4;

/// What a pattern does at one wave number, seen from its two faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub wave_number: f64,
    pub back: c64,
    pub through: c64,
}

/// Permittivity and permeability over those of empty space; what is lost is
/// negative imaginary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff {
    pub permittivity: c64,
    pub permeability: c64,
}

/// For a pattern `thick` mm thick, at rising wave numbers. At the first one
/// it must be thinner than half a wave inside; from there on the values
/// follow without a jump. `None` where hardly anything gets through.
pub fn stuff(seen: &[Seen], thick: f64) -> Vec<Option<Stuff>> {
    // The index at the last wave number that had one.
    let mut last: Option<c64> = None;
    let one = |s: &Seen| {
        if !(s.through.norm() > LEAST) {
            return None;
        }
        let (r, t) = (s.back, s.through);
        let over = (ONE - r) * (ONE - r) - t * t;
        let mut z = (((ONE + r) * (ONE + r) - t * t) / over).sqrt();
        if z.re < 0.0 {
            z = -z;
        }
        let kd = s.wave_number * thick;
        let x = t / (ONE - r * (z - ONE) / (z + ONE));
        let whole = J * x.ln() / kd;
        // Which of the many: that nearest to the one before.
        let turn = TAU / kd;
        let near = last.map_or(0.0, |l| l.re);
        let n = whole + turn * ((near - whole.re) / turn).round();
        last = Some(n);
        Some(Stuff {
            permittivity: n / z,
            permeability: n * z,
        })
    };
    seen.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::NOTHING;

    /// A slab, seen straight on.
    fn slab(permittivity: c64, permeability: c64, k: f64, thick: f64) -> Seen {
        let mut n = (permittivity * permeability).sqrt();
        if n.im > 0.0 {
            n = -n;
        }
        let z = permeability / n;
        let r = (z - ONE) / (z + ONE);
        let p = (J * (-k * thick) * n).exp();
        let over = ONE - r * r * p * p;
        Seen {
            wave_number: k,
            back: r * (ONE - p * p) / over,
            through: p * (ONE - r * r) / over,
        }
    }

    #[track_caller]
    fn same(found: Option<Stuff>, permittivity: c64, permeability: c64) {
        let found = found.unwrap();
        assert!(
            (found.permittivity - permittivity).norm() < 1e-9,
            "{found:?}"
        );
        assert!(
            (found.permeability - permeability).norm() < 1e-9,
            "{found:?}"
        );
    }

    #[test]
    fn a_slab_gives_its_own_values_back() {
        let (e, m) = (c64::new(4.0, -0.1), c64::new(1.5, 0.0));
        let thin = slab(e, m, TAU, 0.1);
        assert!((thin.back - c64::new(-0.446917, -0.002583)).norm() < 2e-6);
        assert!((thin.through - c64::new(0.029646, -0.875001)).norm() < 2e-6);
        same(stuff(&[thin], 0.1)[0], e, m);
        // Both below 0: the wave runs backwards.
        let (e, m) = (c64::new(-2.0, -0.05), c64::new(-1.3, -0.02));
        let back = slab(e, m, TAU, 0.08);
        assert!((back.through - c64::new(0.661905, 0.710928)).norm() < 2e-6);
        same(stuff(&[back], 0.08)[0], e, m);
    }

    /// Thicker than half a wave inside only the values before it tell which
    /// are right.
    #[test]
    fn thick_ones_follow_from_thin_ones() {
        let (e, m) = (c64::new(4.0, -0.1), c64::new(1.5, 0.0));
        let at = |part: f64| slab(e, m, TAU * part, 0.6);
        let alone = stuff(&[at(1.0)], 0.6)[0].unwrap();
        assert!((alone.permittivity - c64::new(1.2781, -0.0660)).norm() < 1e-3);
        let all: Vec<Seen> = (1..=10).map(|i| at(0.1 * f64::from(i))).collect();
        for found in stuff(&all, 0.6) {
            same(found, e, m);
        }
        let shut = Seen {
            wave_number: 1.0,
            back: -ONE,
            through: NOTHING,
        };
        assert_eq!(stuff(&[shut], 1.0), [None]);
    }
}
