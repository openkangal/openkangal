// SPDX-License-Identifier: AGPL-3.0-or-later
//! The gap between a body that turns and one that stands still, as both
//! deform (docs/design/running-gap.md).
//!
//! What turns passes every angle, so both sides are laid into one half plane:
//! along the axis, and away from it. There each node of one side looks at the
//! nearest wall of the other as drawn; that way is kept, and the gap is where it
//! meets the wall once both have moved. So round, flat and conical gaps are the
//! same thing. Below zero the two would overlap.
//!
//! The nodes count where the drawn faces are, not where the mesh has them: a
//! middle node of a coarse round edge may stand on its chord, a millimetre inside,
//! and the wall would reach into the gap there.

mod plane;

use crate::structure::{BodyFace, Structure};
use crate::supports::set;
use crate::{AnalysisError, Meshed};
use glam::{DVec2, DVec3};
use kangal_geom::surface::Surface;
use plane::Walls;
use std::collections::BTreeSet;

/// The line the turning side goes round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurningLine {
    pub point: DVec3,
    /// Of length 1.
    pub along: DVec3,
}

impl TurningLine {
    /// Along the axis, and away from it.
    fn laid(&self, p: DVec3) -> DVec2 {
        let from = p - self.point;
        let along = from.dot(self.along);
        DVec2::new(along, (from - along * self.along).length())
    }

    /// A direction at `p` in the same plane.
    fn laid_way(&self, p: DVec3, way: DVec3) -> DVec2 {
        let from = p - self.point;
        let out = (from - from.dot(self.along) * self.along).normalize_or_zero();
        DVec2::new(way.dot(self.along), way.dot(out))
    }
}

/// A node that looks at the other side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GapPlace {
    /// Its number, the nodes of the bodies one after the other.
    pub node: usize,
    /// Is it of the side that turns?
    pub turns: bool,
    /// The gap as drawn, mm.
    pub drawn: f64,
    /// Along the axis and away from it, length 1, towards the other side.
    pub way: DVec2,
}

/// One side: triangles of node numbers, seen from outside the body.
struct Side {
    triangles: Vec<[usize; 3]>,
    nodes: Vec<usize>,
}

/// Puts the nodes `these` onto the drawn `surface`.
fn onto(surface: &Surface, these: impl Iterator<Item = usize>, nodes: &mut [DVec3]) {
    for n in these.collect::<BTreeSet<_>>() {
        nodes[n] = surface.closest(nodes[n]).1;
    }
}

impl Side {
    /// `nodes`: those of all bodies; the ones on `faces` are put onto them.
    fn of(
        structure: &Structure,
        meshed: &[&Meshed],
        faces: &[BodyFace],
        nodes: &mut [DVec3],
    ) -> Result<Side, AnalysisError> {
        const GONE: AnalysisError = AnalysisError::BadInput("a face of the gap");
        let mut triangles = Vec::new();
        for f in faces {
            let on = meshed.get(f.body).ok_or(GONE)?;
            let first: usize = meshed[..f.body].iter().map(|m| m.nodes()).sum();
            let sides = on.mesh.side_sets.get(&set(f.face)).ok_or(GONE)?;
            let solid = structure.bodies.get(f.body).ok_or(GONE)?.solid;
            let from = triangles.len();
            for &(element, side) in sides {
                let flat = on.mesh.face_triangles(element as usize, side as usize);
                triangles.extend(flat.into_iter().map(|t| t.map(|n| first + n as usize)));
            }
            let own = triangles[from..].iter().flatten().copied();
            onto(&solid.faces[f.face].surface, own, nodes);
        }
        let nodes: BTreeSet<usize> = triangles.iter().flatten().copied().collect();
        Ok(Side {
            triangles,
            nodes: nodes.into_iter().collect(),
        })
    }
}

/// Both sides, and how every node looks at the other one.
pub struct GapWatch {
    line: TurningLine,
    /// As drawn; those of both sides on their faces.
    nodes: Vec<DVec3>,
    turning: Side,
    standing: Side,
    places: Vec<GapPlace>,
}

impl GapWatch {
    /// `turning` and `standing` are the faces on both sides of the gap, on the
    /// meshes of the bodies of `structure` in their order.
    pub fn new(
        structure: &Structure,
        meshed: &[&Meshed],
        turning: &[BodyFace],
        standing: &[BodyFace],
        line: TurningLine,
    ) -> Result<GapWatch, AnalysisError> {
        let nodes = meshed.iter().flat_map(|m| &m.mesh.nodes);
        let mut nodes: Vec<DVec3> = nodes.map(|p| DVec3::from(*p)).collect();
        let turning = Side::of(structure, meshed, turning, &mut nodes)?;
        let standing = Side::of(structure, meshed, standing, &mut nodes)?;
        let mut out = GapWatch {
            line,
            nodes,
            turning,
            standing,
            places: Vec::new(),
        };
        out.places = [true, false]
            .into_iter()
            .flat_map(|turns| out.look(turns))
            .collect();
        if out.places.is_empty() {
            return Err(AnalysisError::Condition(
                "no face of one side looks at the other: pick the faces on both sides of the gap, \
                 and draw the bodies with a gap between them"
                    .into(),
            ));
        }
        Ok(out)
    }

    pub fn places(&self) -> &[GapPlace] {
        &self.places
    }

    fn side(&self, turns: bool) -> &Side {
        match turns {
            true => &self.turning,
            false => &self.standing,
        }
    }

    fn walls(&self, turns: bool, laid: &[DVec2]) -> Walls {
        let of = |t: &[usize; 3]| {
            let [a, b, c] = t.map(|n| self.nodes[n]);
            let out = (b - a).cross(c - a);
            (*t, self.line.laid_way((a + b + c) / 3.0, out))
        };
        Walls::new(self.side(turns).triangles.iter().map(of), laid)
    }

    /// Which way the nodes of one side look, as drawn.
    fn look(&self, turns: bool) -> Vec<GapPlace> {
        let laid: Vec<DVec2> = self.nodes.iter().map(|p| self.line.laid(*p)).collect();
        let own = self.side(turns);
        let mut faces = vec![DVec2::ZERO; self.nodes.len()];
        for t in &own.triangles {
            let [a, b, c] = t.map(|n| self.nodes[n]);
            let out = (b - a).cross(c - a);
            for n in t {
                faces[*n] += self.line.laid_way(self.nodes[*n], out);
            }
        }
        let walls = self.walls(!turns, &laid);
        let place = |node: &usize| {
            let to = walls.nearest_to(laid[*node], faces[*node])?;
            let drawn = to.length();
            Some(GapPlace {
                node: *node,
                turns,
                drawn,
                way: to / drawn,
            })
        };
        own.nodes.iter().filter_map(place).collect()
    }

    /// The gap at each of the places with these displacements of the nodes, mm,
    /// when the turning side runs `off` mm out of the middle.
    pub fn at(&self, displacement: &[DVec3], off: f64) -> Vec<f64> {
        let now = self.nodes.iter().zip(displacement);
        let now: Vec<DVec2> = now.map(|(p, u)| self.line.laid(*p + *u)).collect();
        let most = |side: &Side| {
            let sizes = side.nodes.iter().map(|n| displacement[*n].length());
            sizes.fold(0.0, kangal_field::larger)
        };
        let moved = most(&self.turning) + most(&self.standing);
        let walls = [true, false].map(|turns| self.walls(turns, &now));
        let gap = |p: &GapPlace| {
            let other = &walls[usize::from(p.turns)];
            other.along(now[p.node], p.way, p.drawn, moved) - off * p.way.y.abs()
        };
        self.places.iter().map(gap).collect()
    }

    /// How far place `i` has moved towards the other side, mm.
    pub fn closes(&self, i: usize, displacement: &[DVec3]) -> f64 {
        let p = &self.places[i];
        let drawn = self.nodes[p.node];
        let now = self.line.laid(drawn + displacement[p.node]);
        (now - self.line.laid(drawn)).dot(p.way)
    }
}

#[cfg(test)]
mod tests;
