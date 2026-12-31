// SPDX-License-Identifier: AGPL-3.0-or-later
//! What makes one number of a stress tensor that changes
//! (docs/design/fatigue.md, "Which stress").

use crate::error::FatigueError;
use glam::DVec3;
use kangal_post::{principal, von_mises, Principal, Shear};

/// The stress that is counted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Measure {
    /// The von Mises stress with a sign: that of the principal stress
    /// farthest from zero where it is largest, and the opposite one where the
    /// state has turned over. For ductile metals and one load; it does not
    /// see principal directions that turn.
    SignedVonMises,
    /// The normal stress along the principal direction farthest from zero.
    /// For brittle materials and one load.
    LargestPrincipal,
    /// The normal stress on the plane with this normal: across a weld.
    Direction(DVec3),
    /// The shear stress on the plane with the normal `across`, along `along`:
    /// of a weld that is pushed along its length.
    ShearAlong { across: DVec3, along: DVec3 },
    /// The normal stress on the plane where it does the most damage. For
    /// brittle materials and several loads.
    CriticalNormal,
    /// Shear amplitude plus this part of the largest normal stress, on the
    /// plane where that does the most damage (Findley). For ductile metals
    /// and several loads; about 0.3 for steel. It counts the mean stress
    /// itself, by the normal stress.
    CriticalShear(f64),
}

/// The part of the normal stress proposed for steel.
const FINDLEY: f64 = 0.3;

impl Measure {
    /// The one proposed for a ductile metal: with several stress fields the
    /// principal directions turn, so the planes are searched.
    pub fn proposed(fields: usize) -> Measure {
        if fields > 1 {
            Measure::CriticalShear(FINDLEY)
        } else {
            Measure::SignedVonMises
        }
    }

    pub(crate) fn check(&self) -> Result<(), FatigueError> {
        let unusable = |d: DVec3| !(d.is_finite() && d.length() > 1e-12);
        match *self {
            Measure::Direction(d) if unusable(d) => {
                Err(FatigueError::BadInput("a direction across the plane"))
            }
            Measure::ShearAlong { across, along }
                if unusable(across)
                    || unusable(along)
                    || across.normalize().dot(along.normalize()).abs() > 1e-6 =>
            {
                Err(FatigueError::BadInput(
                    "directions across and along the plane, square to each other",
                ))
            }
            Measure::CriticalShear(k) if !(0.0..=2.0).contains(&k) => Err(FatigueError::BadInput(
                "a part of the normal stress from 0 to 2",
            )),
            _ => Ok(()),
        }
    }

    /// The part of the normal stress, for planes judged by their shear.
    pub(crate) fn shear(&self) -> Option<f64> {
        match *self {
            Measure::CriticalShear(k) => Some(k),
            _ => None,
        }
    }

    /// The number of every step in `groups`; `None` when the plane has to be
    /// searched first.
    pub(crate) fn scalars(&self, groups: &[Vec<[f64; 6]>]) -> Option<Vec<Vec<f64>>> {
        let all = |f: &dyn Fn(&[f64; 6]) -> f64| {
            let steps = |g: &Vec<[f64; 6]>| g.iter().map(f).collect();
            Some(groups.iter().map(steps).collect())
        };
        match *self {
            Measure::SignedVonMises => {
                let peak = largest(groups, von_mises);
                let sign = farthest(&principals(&peak)).0.signum();
                all(&|s| {
                    let turned = deviator_product(s, &peak) < 0.0;
                    von_mises(s) * if turned { -sign } else { sign }
                })
            }
            Measure::LargestPrincipal => {
                let size = |s: &[f64; 6]| farthest(&principals(s)).0.abs();
                let along = farthest(&principals(&largest(groups, size))).1;
                all(&|s| normal_stress(s, along))
            }
            Measure::Direction(d) => {
                let along = d.normalize();
                all(&|s| normal_stress(s, along))
            }
            Measure::ShearAlong { across, along } => {
                let (across, along) = (across.normalize(), along.normalize());
                all(&|s| traction(s, across).dot(along))
            }
            Measure::CriticalNormal | Measure::CriticalShear(_) => None,
        }
    }
}

/// Pull and push this near each other, against the larger one, are as good as
/// the same: the sign of the stress that is counted hangs on little.
const ALIKE: f64 = 0.05;

impl Measure {
    /// Nearly pure shear that [`Measure::scalars`] takes for a push: its
    /// numbers when it is taken for the pull that is nearly as large.
    pub(crate) fn as_a_pull(&self, groups: &[Vec<[f64; 6]>]) -> Option<Vec<Vec<f64>>> {
        let peak = match self {
            Measure::SignedVonMises => largest(groups, von_mises),
            Measure::LargestPrincipal => largest(groups, |s| farthest(&principals(s)).0.abs()),
            _ => return None,
        };
        let own = principals(&peak);
        let [pull, _, push] = own.values;
        if farthest(&own).0 >= 0.0 || pull < -push * (1.0 - ALIKE) {
            return None;
        }
        if let Measure::LargestPrincipal = self {
            let one = |s: &[f64; 6]| normal_stress(s, own.directions[0]);
            let of = |g: &Vec<[f64; 6]>| g.iter().map(one).collect();
            return Some(groups.iter().map(of).collect());
        }
        let mut all = self.scalars(groups)?;
        all.iter_mut().flatten().for_each(|v| *v = -*v);
        Some(all)
    }
}

/// The first of the states with the largest `size`.
pub(crate) fn largest(groups: &[Vec<[f64; 6]>], size: impl Fn(&[f64; 6]) -> f64) -> [f64; 6] {
    let mut best = ([0.0; 6], 0.0);
    for s in groups.iter().flatten() {
        let v = size(s);
        if v > best.1 {
            best = (*s, v);
        }
    }
    best.0
}

pub(crate) fn principals(s: &[f64; 6]) -> Principal {
    principal(s, Shear::Tensor)
}

/// The principal stress farthest from zero and its direction. In pure shear
/// both are as far: then the pull, whatever the rounding says.
fn farthest(p: &Principal) -> (f64, DVec3) {
    let [first, _, third] = p.values;
    if first >= -third * (1.0 - 1e-6) {
        (first, p.directions[0])
    } else {
        (third, p.directions[2])
    }
}

fn deviator_product(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    let third = |s: &[f64; 6]| (s[0] + s[1] + s[2]) / 3.0;
    let (ma, mb) = (third(a), third(b));
    let normal: f64 = (0..3).map(|i| (a[i] - ma) * (b[i] - mb)).sum();
    let shear: f64 = (3..6).map(|i| a[i] * b[i]).sum();
    normal + 2.0 * shear
}

/// The force per area on the plane with the normal `n`.
pub(crate) fn traction(s: &[f64; 6], n: DVec3) -> DVec3 {
    let [xx, yy, zz, yz, xz, xy] = *s;
    DVec3::new(
        xx * n.x + xy * n.y + xz * n.z,
        xy * n.x + yy * n.y + yz * n.z,
        xz * n.x + yz * n.y + zz * n.z,
    )
}

pub(crate) fn normal_stress(s: &[f64; 6], n: DVec3) -> f64 {
    traction(s, n).dot(n)
}
