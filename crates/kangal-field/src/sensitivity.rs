// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a result changes where the skin of a solid is moved, as an engine
//! hands it over (docs/design/adjoint.md). It stands on the pieces of the
//! skin ([`WallPiece`]), whatever mesh or grid the engine has.
//!
//! Moving every piece `i` outward by `h_i` mm changes the result by
//! `sum(raw_i * area_i * h_i)`, to first order. Outward is out of the solid:
//! material is added. Units: mm, and the result in the unit it says.

use crate::box_tree::BoxTree;
use crate::shape::Aabb;
use crate::vec3::{dot, norm, sub};
use crate::WallPiece;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sensitivity {
    pub pieces: Vec<WallPiece>,
    /// Of each piece the change of the result for 1 mm outward and 1 mm² of
    /// skin: the unit of the result over mm³. Not smoothed.
    pub raw: Vec<f64>,
    /// The result as it is.
    pub value: f64,
    /// Its unit in symbols, such as `Pa`; empty for a bare number.
    pub unit: &'static str,
    /// The faces, by body and face, that must not move or whose movement the
    /// engine cannot tell: inlets, outlets, supports. Their pieces have 0 or
    /// are left out.
    pub held: Vec<(u32, u32)>,
    /// What was held as it is though it would change with the shape, such as
    /// the swirls of a flow: a sentence each, always shown.
    pub frozen: Vec<String>,
    /// What else has to be said of it, a sentence each.
    pub remarks: Vec<String>,
}

impl Sensitivity {
    /// Is there a finite number for every piece?
    pub fn is_sound(&self) -> bool {
        let finite = |v: &[f64; 3]| v.iter().all(|x| x.is_finite());
        self.raw.len() == self.pieces.len()
            && self.value.is_finite()
            && self.raw.iter().all(|v| v.is_finite())
            && self
                .pieces
                .iter()
                .all(|p| finite(&p.centre) && finite(&p.area))
    }

    /// The change of the result when piece `i` moves outward by `way(i)` mm.
    pub fn change(&self, way: impl Fn(usize) -> f64) -> f64 {
        let pieces = self.pieces.iter().zip(&self.raw).enumerate();
        pieces
            .map(|(i, (p, raw))| raw * norm(p.area) * way(i))
            .sum()
    }

    /// The side of a piece of mean size, mm; 0 without pieces.
    pub fn spacing(&self) -> f64 {
        let whole: f64 = self.pieces.iter().map(|p| norm(p.area)).sum();
        (whole / self.pieces.len().max(1) as f64).sqrt()
    }
}

/// Reads a [`Sensitivity`] at any place of the skin.
pub struct SensitivityMap<'a> {
    of: &'a Sensitivity,
    tree: BoxTree,
}

impl SensitivityMap<'_> {
    pub fn new(of: &Sensitivity) -> SensitivityMap<'_> {
        let point = |p: &WallPiece| {
            let mut b = Aabb::EMPTY;
            b.add(p.centre);
            b
        };
        SensitivityMap {
            of,
            tree: BoxTree::new(of.pieces.iter().map(point).collect()),
        }
    }

    /// The change of the result for each mm the skin of `body` is raised at
    /// `p` into the unit direction `outward`, as a smooth hump that ends
    /// `radius` mm away: `(1 - (d / radius)²)²` high. What faces the other
    /// way, such as the back of a thin wall, does not move with it.
    ///
    /// On a flat skin the hump moves a third of the circle it covers. The
    /// radius has to span some pieces ([`Sensitivity::spacing`]).
    pub fn raised(&self, body: u32, p: [f64; 3], outward: [f64; 3], radius: f64) -> f64 {
        let mut sum = 0.0;
        self.tree.at_point(p, radius, |i| {
            let piece = &self.of.pieces[i as usize];
            let way = sub(piece.centre, p);
            let off = dot(way, way) / (radius * radius);
            if piece.body == body && off < 1.0 {
                // Out of the piece's own side, times its area.
                let along = dot(piece.area, outward).max(0.0);
                sum += self.of.raw[i as usize] * along * (1.0 - off).powi(2);
            }
        });
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plate of 20 mm × 20 mm, 1 mm thick, in pieces of 0.25 mm × 0.25 mm:
    /// its upper and its lower side.
    fn plate(raw: impl Fn(&WallPiece) -> f64) -> Sensitivity {
        let mut pieces = Vec::new();
        for i in 0..80 {
            for j in 0..80 {
                let at = |k: i32| 0.25 * (f64::from(k) + 0.5) - 10.0;
                for (face, z, side) in [(0, 1.0, 1.0), (1, 0.0, -1.0)] {
                    pieces.push(WallPiece {
                        body: 0,
                        face,
                        centre: [at(i), at(j), z],
                        area: [0.0, 0.0, 0.0625 * side],
                    });
                }
            }
        }
        Sensitivity {
            raw: pieces.iter().map(raw).collect(),
            pieces,
            value: 1.0,
            unit: "Pa",
            ..Sensitivity::default()
        }
    }

    #[test]
    fn a_hump_moves_a_third_of_its_circle_on_one_side_only() {
        let s = plate(|p| if p.face == 0 { 2.0 } else { 100.0 });
        assert!(s.is_sound());
        assert!((s.spacing() - 0.25).abs() < 1e-12);
        let map = SensitivityMap::new(&s);
        let up = [0.0, 0.0, 1.0];
        let v = map.raised(0, [0.0, 0.0, 1.0], up, 3.0);
        let exact = 2.0 * std::f64::consts::PI * 9.0 / 3.0;
        assert!((v / exact - 1.0).abs() < 2e-3, "{v} {exact}");
        // Another body has no pieces there.
        assert_eq!(map.raised(1, [0.0, 0.0, 1.0], up, 3.0), 0.0);
    }

    #[test]
    fn a_movement_adds_up_over_the_skin() {
        // The volume grows by the area times the way: raw is 1.
        let s = plate(|_| 1.0);
        let up = s.change(|i| if s.pieces[i].face == 0 { 0.5 } else { 0.0 });
        assert!((up - 200.0).abs() < 1e-9, "{up}");
        assert_eq!(Sensitivity::default().change(|_| 1.0), 0.0);
    }

    #[test]
    fn a_missing_or_broken_number_is_not_sound() {
        let mut s = plate(|_| 1.0);
        s.raw[3] = f64::NAN;
        assert!(!s.is_sound());
        s.raw.pop();
        assert!(!s.is_sound());
    }
}
