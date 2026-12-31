// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface of a rigid tool and the place on it nearest to a point.

use crate::{FormingError, Tool};
use glam::DVec3;
use std::collections::HashMap;

pub(crate) struct Facet {
    pub corners: [DVec3; 3],
    pub normal: DVec3,
}

/// Where a tool is met.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Near {
    /// From the surface to the point, below zero inside the tool.
    pub distance: f64,
    /// Out of the tool, of length 1.
    pub away: DVec3,
}

pub(crate) struct Surface {
    pub facets: Vec<Facet>,
    /// The facets within reach of a cell.
    cells: HashMap<[i32; 3], Vec<u32>>,
    size: f64,
    reach: f64,
}

/// The place in a triangle nearest to `p` (Ericson, Real-Time Collision
/// Detection, 2005, section 5.1.5).
pub(crate) fn nearest_in([a, b, c]: &[DVec3; 3], p: DVec3) -> DVec3 {
    let (ab, ac, ap) = (*b - *a, *c - *a, p - *a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return *a;
    }
    let bp = p - *b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return *b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return *a + ab * (d1 / (d1 - d3));
    }
    let cp = p - *c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return *c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return *a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return *b + (*c - *b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let whole = va + vb + vc;
    *a + ab * (vb / whole) + ac * (vc / whole)
}

/// So many cells are looked at when the facets are sorted into them.
const MOST_CELLS: f64 = 5e7;

impl Surface {
    /// Points farther than `reach` from the tool are not looked at.
    pub fn new(tool: &Tool, reach: f64) -> Result<Surface, FormingError> {
        let count = tool.points.len() as u32;
        let finite = tool.points.iter().flatten().all(|v| v.is_finite());
        if !finite || tool.triangles.iter().flatten().any(|n| *n >= count) {
            return Err(FormingError::input("a tool has no usable mesh"));
        }
        let at = |n: u32| DVec3::from_array(tool.points[n as usize]);
        let facet = |t: &[u32; 3]| {
            let corners = t.map(at);
            let [a, b, c] = corners;
            let normal = (b - a).cross(c - a).try_normalize()?;
            Some(Facet { corners, normal })
        };
        let facets: Vec<Facet> = tool.triangles.iter().filter_map(facet).collect();
        if facets.is_empty() {
            return Err(FormingError::input("a tool has no faces"));
        }
        let mean = facets
            .iter()
            .map(|f| (f.corners[1] - f.corners[0]).length())
            .sum::<f64>()
            / facets.len() as f64;
        let size = mean.max(2.0 * reach);
        let mut cells: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        let mut looked = 0.0;
        for (n, f) in facets.iter().enumerate() {
            let [a, b, c] = f.corners;
            let lo = cell(a.min(b).min(c) - DVec3::splat(reach), size);
            let hi = cell(a.max(b).max(c) + DVec3::splat(reach), size);
            looked += [0, 1, 2]
                .map(|k| f64::from(hi[k]) - f64::from(lo[k]) + 1.0)
                .iter()
                .product::<f64>();
            if looked > MOST_CELLS {
                return Err(FormingError::input(
                    "a tool has faces of too different sizes: mesh it more evenly",
                ));
            }
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        // A slanted facet passes by many cells of its box.
                        let half = 0.5 * size;
                        let middle =
                            DVec3::new(x as f64, y as f64, z as f64) * size + DVec3::splat(half);
                        let far = half * 3f64.sqrt() + reach;
                        if (middle - a).dot(f.normal).abs() <= far {
                            cells.entry([x, y, z]).or_default().push(n as u32);
                        }
                    }
                }
            }
        }
        Ok(Surface {
            facets,
            cells,
            size,
            reach,
        })
    }

    /// The surface near `p`; none beyond the reach, and none past the rim of
    /// an open surface.
    pub fn near(&self, p: DVec3) -> Option<Near> {
        let list = self.cells.get(&cell(p, self.size))?;
        // Squared distance, the place, the share of the way along the normal.
        let mut best: Option<(f64, DVec3, f64, DVec3)> = None;
        for n in list {
            let f = &self.facets[*n as usize];
            let q = nearest_in(&f.corners, p);
            let way = p - q;
            let far = way.length_squared();
            let along = way.dot(f.normal);
            // At a common edge or corner the facet that sees the point best
            // tells its side.
            let better = best.as_ref().is_none_or(|b| {
                let same = (far - b.0).abs() <= 1e-9 * (far + b.0) + 1e-18;
                match same {
                    true => along.abs() > b.2.abs(),
                    false => far < b.0,
                }
            });
            if better {
                best = Some((far, way, along, f.normal));
            }
        }
        let (far, way, along, normal) = best?;
        let length = far.sqrt();
        if length > self.reach {
            return None;
        }
        if length < 1e-9 {
            return Some(Near {
                distance: 0.0,
                away: normal,
            });
        }
        // Past the rim the way runs along the tool, not away from it.
        if along.abs() < 0.5 * length {
            return None;
        }
        let side = along.signum();
        Some(Near {
            distance: side * length,
            away: way * (side / length),
        })
    }

    /// How far it reaches along z, or against it with `along` -1: the smallest
    /// and the largest.
    pub fn heights(&self, along: f64) -> [f64; 2] {
        let all = self.facets.iter().flat_map(|f| f.corners);
        all.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], p| {
            [lo.min(along * p.z), hi.max(along * p.z)]
        })
    }
}

fn cell(p: DVec3, size: f64) -> [i32; 3] {
    (p / size).floor().to_array().map(|v| v as i32)
}
