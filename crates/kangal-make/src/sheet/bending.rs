// SPDX-License-Identifier: AGPL-3.0-or-later
//! What bending asks of the metal and of the press
//! (docs/design/manufacturability.md, "Sheet metal").

use crate::shop::{Limit, Shop};
use glam::DVec3;
use kangal_base::workshop::bent::press_to;
use kangal_kernel::sheet::SheetPart;

/// What is known of the metal of a sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Metal {
    /// The least inside radius over the thickness, as its data sheet has it.
    pub least_bend: Option<f64>,
    /// The true strain at which it breaks.
    pub breaking_strain: Option<f64>,
    /// MPa.
    pub tensile: Option<f64>,
    /// Yield strength and Young's modulus, MPa: how it springs back.
    pub yields: Option<[f64; 2]>,
}

/// What the least radius rests on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Basis {
    /// The metal's own value.
    Metal,
    /// Worked out from its breaking strain.
    Strain,
    /// The one ratio of the shop: of the metal nothing is known.
    #[default]
    Shop,
}

/// The least inside radius over the thickness for a breaking strain (true).
/// The outer fibre of a bend is longer than the middle by t / (2R + t), and it
/// breaks where the logarithm of that length, seen from the narrowed section,
/// reaches the strain: R/t = 1 / (2 (1 - e^-strain)) - 1. With the
/// reduction of area r in percent that is the rule 50/r - 1.
pub fn ratio_of_strain(strain: f64) -> f64 {
    let narrowed = 1.0 - (-strain).exp();
    (0.5 / narrowed.max(f64::MIN_POSITIVE) - 1.0).max(0.0)
}

impl Metal {
    /// The least radius over the thickness, and what it rests on. A shop that
    /// typed a larger ratio of its own keeps to that.
    pub fn least(&self, shop: &Shop) -> (f64, Basis) {
        let usual = shop.get(Limit::SheetRadius);
        let known = match (self.least_bend, self.breaking_strain) {
            (Some(own), _) => Some((own, Basis::Metal)),
            (None, Some(strain)) => Some((ratio_of_strain(strain), Basis::Strain)),
            _ => None,
        };
        match known {
            Some((own, _)) if shop.is_changed(Limit::SheetRadius) && usual > own => {
                (usual, Basis::Shop)
            }
            Some(own) => own,
            None => (usual, Basis::Shop),
        }
    }
}

/// A bend as the press sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bent {
    /// Inside, mm.
    pub radius: f64,
    /// Radians.
    pub angle: f64,
    /// Along the bend, mm.
    pub length: f64,
    /// The opening of the die, mm.
    pub die: f64,
    /// N; none when the tensile strength is not known.
    pub force: Option<f64>,
    /// The angle the press turns it to, so that it springs back to its own;
    /// none when the metal's yield strength is not known.
    pub press: Option<f64>,
    /// When it is made, from 1, and which of [`Shop::punches`] makes it; none
    /// when no order was found.
    pub step: Option<usize>,
    pub punch: Option<usize>,
    /// A point to look at.
    pub at: DVec3,
}

/// The force (N) that bends `length` of sheet in air over a die of the opening
/// `die`: that of a beam on two supports, with what the friction and
/// the narrow die add, F = (1 + 4 t / V) Rm t² b / V.
pub fn air_force(tensile: f64, thickness: f64, length: f64, die: f64) -> f64 {
    (1.0 + 4.0 * thickness / die) * tensile * thickness * thickness * length / die
}

/// The bends of a sheet one by one.
pub fn bends(sheet: &SheetPart, shop: &Shop, metal: &Metal) -> Vec<Bent> {
    let one = |b: &kangal_kernel::sheet::BendRecord| {
        let die = shop.die_for(b.thickness);
        let middle = 0.5 * (b.edge_points[0] + b.edge_points[1]);
        Bent {
            radius: b.radius,
            angle: b.angle,
            length: b.length(),
            die,
            force: (metal.tensile).map(|rm| air_force(rm, b.thickness, b.length(), die)),
            press: (metal.yields).and_then(|[y, e]| press_to(b.angle, b.radius, b.thickness, y, e)),
            step: None,
            punch: None,
            at: sheet.walls[b.parent].plane.point(middle, sheet.offset),
        }
    };
    sheet.bends.iter().map(one).collect()
}
