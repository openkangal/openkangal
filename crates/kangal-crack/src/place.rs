// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where in a part a crack would sit, read from a stress that was computed
//! without it: the place that is pulled hardest, the way through the wall
//! there and the stress along it (docs/design/cracks.md, "In a part").

use crate::error::CrackError;
use crate::stress::Stress;
use glam::{DMat3, DMat4, DVec3, DVec4};
use kangal_geom::geom::{ray_triangle, Ray, Tri};
use kangal_geom::measure::principal_axes;
use kangal_geom::triangle::closest_on_triangle;

/// So many nodes around a point give the stress there.
const AROUND: usize = 16;
/// Places through the wall, closer to each other near the face.
const THROUGH: usize = 33;

/// A part with its stress, MPa: xx, yy, zz, yz, xz, xy at each node.
#[derive(Clone, Copy, Debug)]
pub struct Stressed<'a> {
    pub nodes: &'a [DVec3],
    pub stress: &'a [[f64; 6]],
    /// The skin, outwards.
    pub triangles: &'a [[u32; 3]],
}

/// A point of the skin and the way into the part there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub point: DVec3,
    pub inwards: DVec3,
}

/// The wall under a [`Spot`] as a crack there would find it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub spot: Spot,
    /// Square to the plane of the crack.
    pub opens: DVec3,
    /// Along the wall, in the plane of the crack.
    pub along: DVec3,
    /// mm, measured in the middle of the wall.
    pub thickness: f64,
    pub width: f64,
    /// Square to the crack, over the depth.
    pub stress: Stress,
}

fn tensor(s: &[f64; 6]) -> DMat3 {
    DMat3::from_cols(
        DVec3::new(s[0], s[5], s[4]),
        DVec3::new(s[5], s[1], s[3]),
        DVec3::new(s[4], s[3], s[2]),
    )
}

/// The largest principal stress and its direction.
fn pulled(s: &[f64; 6]) -> (f64, DVec3) {
    let (values, axes) = principal_axes(&tensor(s));
    (values[2], axes[2])
}

impl Stressed<'_> {
    fn corners(&self, t: [u32; 3]) -> [DVec3; 3] {
        t.map(|n| self.nodes[n as usize])
    }

    /// Outwards, as long as twice the area.
    fn normal(&self, t: [u32; 3]) -> DVec3 {
        let [a, b, c] = self.corners(t);
        (b - a).cross(c - a)
    }

    fn check(&self) -> Result<(), CrackError> {
        let count = self.nodes.len();
        let known = self
            .triangles
            .iter()
            .flatten()
            .all(|n| (*n as usize) < count);
        match known && self.stress.len() == count && count >= 4 && !self.triangles.is_empty() {
            true => Ok(()),
            false => Err(CrackError::Input("the stress of the part")),
        }
    }

    /// The node of the skin triangles `on` with the largest pull.
    pub fn hardest_pulled(&self, on: &[usize]) -> Result<Spot, CrackError> {
        self.check()?;
        let own = || on.iter().filter_map(|t| self.triangles.get(*t)).copied();
        let nodes = own()
            .flatten()
            .map(|n| (pulled(&self.stress[n as usize]).0, n));
        let most = nodes.max_by(|a, b| a.0.total_cmp(&b.0));
        let (_, node) = most.ok_or(CrackError::Input("the faces the crack is on"))?;
        let around = own().filter(|t| t.contains(&node)).map(|t| self.normal(t));
        let out = around.sum::<DVec3>().try_normalize();
        Ok(Spot {
            point: self.nodes[node as usize],
            inwards: -out.ok_or(CrackError::Input("the faces the crack is on"))?,
        })
    }

    /// The place on the skin next to `p`.
    pub fn nearest(&self, p: DVec3) -> Result<Spot, CrackError> {
        self.check()?;
        let of = |t: &[u32; 3]| (closest_on_triangle(p, self.corners(*t)), *t);
        let all = self.triangles.iter().map(of);
        let least = all.min_by(|a, b| {
            let far = |c: &(DVec3, [u32; 3])| c.0.distance_squared(p);
            far(a).total_cmp(&far(b))
        });
        let (point, t) = least.ok_or(CrackError::Input("the point of the crack"))?;
        let out = self.normal(t).try_normalize();
        Ok(Spot {
            point,
            inwards: -out.ok_or(CrackError::Input("the point of the crack"))?,
        })
    }

    /// The stress at `p`: a straight course fitted to the nodes around it,
    /// the nearest ones counting most.
    pub fn at(&self, p: DVec3) -> [f64; 6] {
        let mut near: Vec<(f64, usize)> = (self.nodes.iter().enumerate())
            .map(|(i, n)| (n.distance_squared(p), i))
            .collect();
        let count = AROUND.min(near.len());
        if count < near.len() {
            near.select_nth_unstable_by(count - 1, |a, b| a.0.total_cmp(&b.0));
            near.truncate(count);
        }
        let far = near.iter().map(|n| n.0).fold(0.0, f64::max).max(1e-300);
        let mut matrix = DMat4::ZERO;
        let mut right = [DVec4::ZERO; 6];
        let mut plain = [0.0; 6];
        let mut weights = 0.0;
        for (square, i) in near {
            let weight = 1.0 / (square / far + 1e-6);
            let row = ((self.nodes[i] - p) / far.sqrt()).extend(1.0);
            matrix += DMat4::from_cols(row * row.x, row * row.y, row * row.z, row * row.w) * weight;
            weights += weight;
            for c in 0..6 {
                right[c] += row * weight * self.stress[i][c];
                plain[c] += weight * self.stress[i][c];
            }
        }
        // All of them in one plane give no slope across it.
        let scaled = matrix * (1.0 / weights);
        if scaled.determinant().abs() < 1e-10 {
            return plain.map(|v| v / weights);
        }
        let solved = scaled.inverse();
        right.map(|r| (solved * (r / weights)).w)
    }

    /// How far it is from `from` along `way` to the skin.
    fn out_of(&self, from: DVec3, way: DVec3) -> Option<f64> {
        let ray = Ray {
            origin: from,
            dir: way,
        };
        let hits = self.triangles.iter().filter_map(|t| {
            let p = self.corners(*t);
            ray_triangle(
                &ray,
                &Tri {
                    p,
                    normal: DVec3::ZERO,
                    face: 0,
                },
            )
        });
        hits.reduce(f64::min)
    }

    /// The wall under `spot`; the crack opens along `opens`, or along the
    /// largest pull there.
    pub fn wall(&self, spot: Spot, opens: Option<DVec3>) -> Result<Place, CrackError> {
        self.check()?;
        const LOST: CrackError = CrackError::Input("the wall under the crack");
        let (lo, hi) = (self.nodes.iter())
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(*p), hi.max(*p))
            });
        let small = 1e-6 * lo.distance(hi);
        let opens = opens.unwrap_or_else(|| pulled(&self.at(spot.point)).1);
        // It goes straight into the wall.
        let opens = opens.reject_from_normalized(spot.inwards).try_normalize();
        let opens = opens.ok_or(CrackError::Input(
            "the direction of the crack, which lies across the face,",
        ))?;
        let along = opens.cross(spot.inwards);
        // Beside the point itself, which is a corner of triangles.
        let from = spot.point + small * (spot.inwards + 0.37 * along + 0.61 * opens);
        let thickness = small + self.out_of(from, spot.inwards).ok_or(LOST)?;
        let middle = from + 0.5 * thickness * spot.inwards;
        let side = |way: DVec3| self.out_of(middle, way).ok_or(LOST);
        let width = side(along)? + side(-along)?;
        let course = (0..THROUGH).map(|i| {
            let part = i as f64 / (THROUGH - 1) as f64;
            let depth = thickness * part * (0.5 + 0.5 * part);
            let s = self.at(spot.point + depth * spot.inwards);
            [depth, opens.dot(tensor(&s) * opens)]
        });
        Ok(Place {
            spot,
            opens,
            along,
            thickness,
            width,
            stress: Stress::Course(course.collect()),
        })
    }
}
