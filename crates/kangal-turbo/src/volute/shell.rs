// SPDX-License-Identifier: AGPL-3.0-or-later
//! A solid put together face by face from the half plane of the axis: where
//! a point of it stands in space, whichever way the flow turns, and the
//! faces with their outward sides (docs/design/volute.md, section 3).

use super::Shaped;
use crate::wheel::WheelError;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{reversed_loop, CoEdge, Curve, EdgeId, Solid, Surface, VertexId};
use kangal_kernel::check_solid;
use kangal_kernel::curve::{Circle, Line};
use kangal_kernel::geom::Plane;

/// Which way the volute winds, and whether back and front are exchanged.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// +1: the angle grows with +Z's turning.
    pub sense: f64,
    /// The sum of the heights of a point and of its image.
    pub turned_over: Option<f64>,
}

impl Place {
    /// The image of a point `(r, z)` of the half plane at `angle`.
    pub fn at(&self, q: DVec2, angle: f64) -> DVec3 {
        let (s, c) = angle.sin_cos();
        self.point(DVec3::new(q.x * c, q.x * s, q.y))
    }

    pub fn point(&self, p: DVec3) -> DVec3 {
        let z = self.turned_over.map_or(p.z, |sum| sum - p.z);
        DVec3::new(p.x, self.sense * p.y, z)
    }

    pub fn direction(&self, d: DVec3) -> DVec3 {
        let z = if self.turned_over.is_some() {
            -d.z
        } else {
            d.z
        };
        DVec3::new(d.x, self.sense * d.y, z)
    }

    fn mirrors(&self) -> bool {
        (self.sense < 0.0) != self.turned_over.is_some()
    }
}

pub fn forward(edges: &[EdgeId]) -> Vec<CoEdge> {
    edges.iter().map(|&e| CoEdge::fwd(e)).collect()
}

/// The path run back.
pub fn back(path: &[CoEdge]) -> Vec<CoEdge> {
    path.iter()
        .rev()
        .map(|c| CoEdge {
            edge: c.edge,
            reversed: !c.reversed,
        })
        .collect()
}

pub struct Shell {
    pub solid: Solid,
    faces: Vec<u32>,
    pub place: Place,
}

impl Shell {
    pub fn new(place: Place) -> Shell {
        Shell {
            solid: Solid::default(),
            faces: Vec::new(),
            place,
        }
    }

    pub fn vertex(&mut self, q: DVec2, angle: f64) -> VertexId {
        self.solid.add_vertex(self.place.at(q, angle))
    }

    pub fn line(&mut self, a: VertexId, b: VertexId) -> EdgeId {
        let (p, q) = (self.solid.vertices[a], self.solid.vertices[b]);
        let line = Curve::Line(Line::through(p, q));
        self.solid.add_edge(line, [0.0, p.distance(q)], a, b, false)
    }

    /// The arc from `a` to `b` over `sweep` about `center`, on a circle that
    /// starts along `x` and turns towards `y`; all of it before the place.
    pub fn arc(
        &mut self,
        [a, b]: [VertexId; 2],
        [center, x, y]: [DVec3; 3],
        radius: f64,
        sweep: f64,
    ) -> EdgeId {
        let circle = Curve::Circle(Circle {
            center: self.place.point(center),
            x: self.place.direction(x),
            y: self.place.direction(y),
            radius,
        });
        self.solid.add_edge(circle, [0.0, sweep], a, b, false)
    }

    /// Adds a face whose loop runs left about its outward side, both given
    /// before the place: `out` is that side at the point `at`.
    pub fn face(&mut self, number: u32, surface: Surface, at: DVec3, out: DVec3, lp: Vec<CoEdge>) {
        let (at, out) = (self.place.point(at), self.place.direction(out));
        let reversed = surface.normal(surface.project(at)).dot(out) < 0.0;
        let lp = match self.place.mirrors() {
            true => reversed_loop(&lp),
            false => lp,
        };
        self.solid.add_face(surface, reversed, vec![lp]);
        self.faces.push(number);
    }

    /// A flat face; `x` and `y` span it.
    pub fn flat(
        &mut self,
        number: u32,
        at: DVec3,
        [x, y]: [DVec3; 2],
        out: DVec3,
        lp: Vec<CoEdge>,
    ) {
        let plane = Surface::Plane(Plane {
            origin: self.place.point(at),
            x: self.place.direction(x),
            y: self.place.direction(y),
        });
        self.face(number, plane, at, out, lp);
    }

    /// One lump of all faces, checked.
    pub fn finish(mut self) -> Result<Shaped, WheelError> {
        self.solid.add_lump((0..self.solid.faces.len()).collect());
        check_solid(&self.solid).map_err(WheelError::Invalid)?;
        Ok(Shaped {
            solid: self.solid,
            faces: self.faces,
        })
    }
}
