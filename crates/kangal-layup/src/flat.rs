// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flat pattern of a draped ply: what is cut from the roll, with the warp
//! along x and the seed at the origin.

use crate::area::Area;
use crate::draft::Outline;
use crate::error::LayupError;
use crate::net::{Net, EDGE};
use glam::{DVec2, DVec3};

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    /// Contours as sides of points, in the order of those of the ply; the
    /// inside lies to the left.
    pub loops: Outline,
}

/// Area of cloth and the middle of its mass on the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cloth {
    pub area: f64,
    pub centre: DVec3,
}

/// Twice the area of a polygon with sign, and its centre times that.
pub(crate) fn moments(points: &[DVec2]) -> (f64, DVec2) {
    let mut sum = (0.0, DVec2::ZERO);
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let twice = a.perp_dot(*b);
        sum.0 += twice;
        sum.1 += (*a + *b) / 3.0 * twice;
    }
    sum
}

impl Pattern {
    /// The points of a contour, none twice.
    pub fn around(l: &[Vec<DVec2>]) -> Vec<DVec2> {
        l.iter()
            .flat_map(|s| s[..s.len() - 1].iter().copied())
            .collect()
    }

    /// Of the cloth, mm².
    pub fn area(&self) -> f64 {
        let own = |l: &Vec<Vec<DVec2>>| 0.5 * moments(&Pattern::around(l)).0;
        self.loops.iter().map(own).sum()
    }

    /// Lowest and highest place along warp and weft.
    pub fn bounds(&self) -> [DVec2; 2] {
        let points = self.loops.iter().flatten().flatten();
        points.fold(
            [DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)],
            |[low, high], p| [low.min(*p), high.max(*p)],
        )
    }

    /// Does it fit onto a roll of this width, the warp along the roll?
    pub fn fits(&self, width: f64) -> bool {
        let [low, high] = self.bounds();
        high.y - low.y <= width
    }
}

impl Net {
    /// The outline of an area in the plane, point by point.
    pub(crate) fn outline(&self, area: &Area) -> Result<Outline, LayupError> {
        let mut near: Option<[i32; 2]> = None;
        let mut place = |p: DVec3| {
            let quick = near.and_then(|n| self.flat_near(p, n));
            let found = quick.or_else(|| self.flat(p));
            let (cell, at) = found.ok_or(LayupError::NotCovered { at: p })?;
            near = Some(cell.at);
            Ok(at)
        };
        let mut loops = Vec::new();
        for l in &area.loops {
            let mut sides = Vec::new();
            for side in &l.sides {
                let flat = side.points.iter().map(|p| place(*p));
                sides.push(flat.collect::<Result<Vec<_>, LayupError>>()?);
            }
            loops.push(sides);
        }
        Ok(loops)
    }

    /// The place on the net of a place in the flat pattern. As far beyond the
    /// last mesh as an outline may lie, that mesh goes on.
    pub fn lifted(&self, flat: DVec2) -> Option<DVec3> {
        let at = flat / self.mesh();
        let on = |at: DVec2, own: DVec2| {
            let cell = self.cell([own.x as i32, own.y as i32])?;
            Some(cell.point(at - own))
        };
        let beyond = [
            (0, 0),
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ];
        beyond.into_iter().find_map(|(x, y)| {
            let shift = DVec2::new(f64::from(x), f64::from(y)) * EDGE;
            on(at, (at + shift).floor())
        })
    }

    /// The cloth of a pattern cut along the threads into meshes.
    pub(crate) fn pieces(&self, pattern: &Pattern) -> Vec<CutMesh> {
        let mesh = self.mesh();
        let [low, high] = pattern.bounds();
        let number = |v: f64| (v / mesh).floor() as i32;
        let rings: Vec<Vec<DVec2>> = pattern.loops.iter().map(|l| Pattern::around(l)).collect();
        let mut out = Vec::new();
        for j in number(low.y)..=number(high.y) {
            let y = f64::from(j) * mesh;
            // One row at a time keeps the polygons short.
            let row: Vec<Vec<DVec2>> = rings
                .iter()
                .map(|r| clipped(&clipped(r, DVec2::Y, y), -DVec2::Y, -(y + mesh)))
                .collect();
            for i in number(low.x)..=number(high.x) {
                let x = f64::from(i) * mesh;
                // Holes count against the ring around them.
                let (mut twice, mut first) = (0.0, DVec2::ZERO);
                for ring in &row {
                    let own = clipped(&clipped(ring, DVec2::X, x), -DVec2::X, -(x + mesh));
                    let (area, centre) = moments(&own);
                    twice += area;
                    first += centre;
                }
                if twice.abs() > 1e-9 * mesh * mesh {
                    out.push(CutMesh {
                        area: 0.5 * twice,
                        centre: first / twice,
                    });
                }
            }
        }
        out
    }

    /// Area and centre of the cloth of a pattern, mesh by mesh. The cloth
    /// keeps its area when it shears: what the part shows less of it is thicker.
    pub fn cloth(&self, pattern: &Pattern) -> Result<Cloth, LayupError> {
        let (mut area, mut first) = (0.0, DVec3::ZERO);
        for piece in self.pieces(pattern) {
            let missed = LayupError::NotCovered { at: self.seed() };
            area += piece.area;
            first += self.lifted(piece.centre).ok_or(missed)? * piece.area;
        }
        if area <= 0.0 {
            return Err(LayupError::NoArea);
        }
        Ok(Cloth {
            area,
            centre: first / area,
        })
    }
}

/// The part of a mesh that lies in the pattern.
pub(crate) struct CutMesh {
    pub area: f64,
    pub centre: DVec2,
}

/// The part of a polygon where `p · n >= d`.
pub(crate) fn clipped(points: &[DVec2], n: DVec2, d: f64) -> Vec<DVec2> {
    let mut out = Vec::with_capacity(points.len() + 2);
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let (da, db) = (a.dot(n) - d, b.dot(n) - d);
        if da >= 0.0 {
            out.push(*a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            out.push(a.lerp(*b, da / (da - db)));
        }
    }
    out
}
