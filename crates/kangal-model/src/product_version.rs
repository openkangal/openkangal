// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which part of an older product is which of a newer one that comes from
//! outside (docs/design/hand-over.md, "A new version of a product"). Files of
//! another program carry no ids that last, so parts are told by name, volume,
//! main moments of inertia and area, all at once: the pairing with the least
//! sum of differences wins.

use crate::matching::assign;
use crate::measure::solid_mass_properties;
use kangal_kernel::brep::Solid;
use kangal_kernel::measure::{principal_axes, MassSum};

/// What a part without a partner costs. A pair is taken up to twice as much.
const ALONE: f64 = 8.0;
/// What another name costs.
const OTHER_NAME: f64 = 4.0;
/// The largest share of the volume, and of the moments.
const CAP: f64 = 9.0;
/// Another volume by a twentieth, or a moment by a tenth, counts 1.
const VOLUME: f64 = 0.05;
const MOMENT: f64 = 0.1;
/// Shapes that differ by less are the same, until they are laid on each other.
const SAME: f64 = 1e-6;
const FORBIDDEN: f64 = 1e6;

/// The size of all solids of a part together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub volume: f64,
    /// The main moments of inertia about its centre, the smallest first.
    pub moments: [f64; 3],
    pub area: f64,
}

impl Size {
    /// `None` without a solid that has a volume.
    pub fn of<'a>(solids: impl IntoIterator<Item = &'a Solid>) -> Option<Size> {
        let mut sum = MassSum::default();
        for s in solids {
            sum.add(&solid_mass_properties(s)?, 1.0);
        }
        (sum.volume > 0.0).then(|| Size {
            volume: sum.volume,
            moments: principal_axes(&sum.inertia()).0,
            area: sum.area,
        })
    }
}

/// A part as the pairing sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub name: String,
    /// `None`: it has surfaces or curves only.
    pub size: Option<Size>,
}

/// How far `new` is from being `old`, in squared deviations; `None`: it cannot
/// be.
pub fn cost(old: &Kind, new: &Kind) -> Option<f64> {
    let name = match old.name == new.name {
        true => 0.0,
        false => OTHER_NAME,
    };
    let off = |a: f64, b: f64, by: f64| ((b / a).ln() / by).powi(2);
    match (&old.size, &new.size) {
        (Some(a), Some(b)) => {
            let volume = off(a.volume, b.volume, VOLUME).min(CAP);
            let moments = a.moments.iter().zip(&b.moments);
            let moments: f64 = moments.map(|(a, b)| off(*a, *b, MOMENT)).sum();
            Some(name + volume + moments.min(CAP)).filter(|c| c.is_finite())
        }
        // Without a volume the name alone tells.
        (None, None) if name == 0.0 => Some(0.0),
        _ => None,
    }
}

/// The part `new` seems to have the very shape of `old`, whatever its name.
pub fn looks_same(old: &Kind, new: &Kind) -> bool {
    let shape = |k: &Kind| Kind {
        name: String::new(),
        ..k.clone()
    };
    let alike = cost(&shape(old), &shape(new)).is_some_and(|c| c < SAME);
    match (&old.size, &new.size) {
        (Some(a), Some(b)) => alike && (a.area - b.area).abs() <= SAME * a.area,
        _ => false,
    }
}

/// The partner in `new` of every part of `old`, with what the pair costs.
pub fn partners(old: &[Kind], new: &[Kind]) -> Vec<Option<(usize, f64)>> {
    // A column for staying alone behind the new ones, a row behind the old.
    let (n, m) = (old.len(), new.len());
    let of = |i: usize, j: usize| {
        let c = cost(&old[i], &new[j])?;
        (c <= 2.0 * ALONE).then_some(c)
    };
    let table: Vec<Vec<f64>> = (0..n + m)
        .map(|i| {
            let cell = |j: usize| match (i < n, j < m) {
                (true, true) => of(i, j).unwrap_or(FORBIDDEN),
                (false, false) => 0.0,
                _ => ALONE,
            };
            (0..n + m).map(cell).collect()
        })
        .collect();
    let (to, _) = assign(&table);
    (0..n)
        .map(|i| {
            let j = Some(to[i]).filter(|j| *j < m)?;
            Some((j, of(i, j)?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str, volume: f64, moments: [f64; 3]) -> Kind {
        Kind {
            name: name.into(),
            size: Some(Size {
                volume,
                moments,
                area: volume,
            }),
        }
    }

    /// Worked out by hand from the logarithms of the ratios.
    #[test]
    fn parts_find_their_newer_selves() {
        let old = [
            kind("base", 1000.0, [5.0, 6.0, 7.0]),
            kind("cover", 500.0, [2.0, 3.0, 4.0]),
            kind("arm", 300.0, [1.0, 2.0, 2.5]),
            kind("pin", 10.0, [0.1, 0.1, 0.02]),
        ];
        let new = [
            kind("pin-x", 10.0, [0.1, 0.1, 0.02]),
            kind("cover", 520.0, [2.1, 3.1, 4.2]),
            kind("base", 1000.0, [5.0, 6.0, 7.0]),
            kind("arm", 330.0, [1.2, 2.2, 2.7]),
            kind("clip", 2.0, [0.01, 0.01, 0.01]),
        ];
        let found = partners(&old, &new);
        let to: Vec<_> = found.iter().map(|p| p.unwrap().0).collect();
        assert_eq!(to, [2, 1, 3, 0]);
        for (p, want) in found.iter().zip([0.0, 1.199, 8.458, 4.0]) {
            assert!((p.unwrap().1 - want).abs() < 1e-3, "{p:?}");
        }
        assert!(looks_same(&old[3], &new[0]) && looks_same(&old[0], &new[2]));
        assert!(!looks_same(&old[1], &new[1]));
    }

    #[test]
    fn what_is_too_far_stays_alone() {
        let a = [kind("a", 1000.0, [5.0, 6.0, 7.0])];
        let b = [kind("b", 10.0, [0.1, 0.1, 0.1])];
        assert_eq!(partners(&a, &b), [None]);
        assert_eq!(partners(&a, &[]), [None]);
        assert!(partners(&[], &b).is_empty());
        // A skin is told by its name, and is never a solid.
        let skin = |name: &str| Kind {
            name: name.into(),
            size: None,
        };
        assert_eq!(partners(&[skin("s")], &[skin("s")]), [Some((0, 0.0))]);
        assert_eq!(partners(&[skin("a")], &a), [None]);
    }
}
