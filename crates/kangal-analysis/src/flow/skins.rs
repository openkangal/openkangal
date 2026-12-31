// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skins of several bodies as one: the faces of all of them numbered one
//! after the other for the solver, and divided finely enough for a picture.

use super::shadow::Shadow;
use super::{skin, RoomError, PER_MM};
use glam::{DVec2, DVec3};
use kangal_flow::{Joined, Walls};
use kangal_geom::brep::Solid;
use kangal_geom::tess::face_triangles;
use kangal_geom::uv::edge_samples;

/// The faces of all bodies in one row.
pub(super) struct Rows {
    /// The number of the first face of each body, and one past the last.
    first: Vec<u32>,
}

impl Rows {
    pub fn new(bodies: &[&Solid]) -> Rows {
        let mut first = vec![0];
        for b in bodies {
            first.push(first[first.len() - 1] + b.faces.len() as u32);
        }
        Rows { first }
    }

    pub fn wall(&self, body: usize, face: usize) -> Option<u32> {
        let own = self.first.get(body..body + 2)?;
        let wall = own[0] + face as u32;
        (wall < own[1]).then_some(wall)
    }

    /// How many there are: what has this number or a higher one is of no body.
    pub fn count(&self) -> u32 {
        self.first[self.first.len() - 1]
    }

    /// The body and its face `wall` stands for.
    pub fn whose(&self, wall: u32) -> (u32, u32) {
        let body = self.first.partition_point(|f| *f <= wall).max(1) - 1;
        (body as u32, wall - self.first[body])
    }
}

/// The walls all `bodies` make together.
pub(super) fn walls_of(
    bodies: &[&Solid],
    rows: &Rows,
    segments: usize,
) -> Result<Joined, RoomError> {
    let own = |(b, solid): (usize, &&Solid)| -> Result<Box<dyn Walls>, RoomError> {
        Ok(Box::new(skin(
            solid,
            segments,
            rows.first[b],
            |_| true,
            false,
        )?))
    };
    let all = bodies.iter().enumerate().map(own);
    Ok(Joined(all.collect::<Result<_, _>>()?))
}

/// The skins as triangles no longer than a length, mm. Points are not shared
/// between faces: values jump at an edge.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skins {
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The face each triangle lies on, by its number in its body, and the body.
    pub faces: Vec<u32>,
    pub body: Vec<u32>,
    /// Of each body the first node and the one past its last, and the same of
    /// its triangles.
    pub of_bodies: Vec<[[usize; 2]; 2]>,
}

impl Skins {
    /// Triangles of about `length` mm, but no more than `most` in all.
    pub(crate) fn new(
        bodies: &[&Solid],
        segments: usize,
        length: f64,
        most: usize,
    ) -> Result<Skins, RoomError> {
        let mut coarse = Vec::new();
        for (b, solid) in bodies.iter().enumerate() {
            let samples = edge_samples(solid, segments);
            for (face, made) in face_triangles(solid, &samples, segments).iter().enumerate() {
                let made = made.as_ref().map_err(|_| RoomError::Face(face))?;
                coarse.extend(made.iter().map(|t| (b as u32, face as u32, *t)));
            }
        }
        let mut length = length;
        let fits = |length: f64| {
            let mut sum = 0;
            (coarse.iter()).all(|(.., t)| {
                halves(*t, length, &mut |_| sum += 1);
                sum <= most
            })
        };
        // The slender triangles of a long pipe become many more than their area tells, so they
        // are counted.
        let longest = (coarse.iter())
            .flat_map(|(.., t)| [0, 1, 2].map(|k| t[k].distance(t[(k + 1) % 3])))
            .fold(0.0, kangal_field::larger);
        while length < longest && !fits(length) {
            length *= 1.25;
        }
        let mut out = Skins::default();
        for b in 0..bodies.len() as u32 {
            let from = [out.nodes.len(), out.triangles.len()];
            for (_, face, t) in coarse.iter().filter(|c| c.0 == b) {
                out.divide(*t, length, [b, *face]);
            }
            let to = [out.nodes.len(), out.triangles.len()];
            out.of_bodies.push([0, 1].map(|k| [from[k], to[k]]));
        }
        Ok(out)
    }

    /// Halves the longest side until none is longer than `length`.
    fn divide(&mut self, t: [DVec3; 3], length: f64, [body, face]: [u32; 2]) {
        halves(t, length, &mut |t| {
            let first = self.nodes.len() as u32;
            self.nodes.extend(t);
            self.triangles.push([first, first + 1, first + 2]);
            self.faces.push(face);
            self.body.push(body);
        });
    }

    /// The corners of the triangles of a face, mm.
    pub(super) fn corners(&self, body: usize, face: usize) -> impl Iterator<Item = DVec3> + '_ {
        let own = move |t: &usize| (self.body[*t], self.faces[*t]) == (body as u32, face as u32);
        let of = move |t: usize| self.triangles[t].map(|n| self.nodes[n as usize]);
        (0..self.triangles.len()).filter(own).flat_map(of)
    }

    /// The room inside, mm³.
    pub(super) fn volume(&self) -> f64 {
        let of = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|n| self.nodes[n as usize]);
            a.dot(b.cross(c)) / 6.0
        };
        self.triangles.iter().map(of).sum::<f64>().abs()
    }

    /// The area of a face, m².
    pub(super) fn area(&self, body: usize, face: usize) -> f64 {
        let own = |t: &usize| (self.body[*t], self.faces[*t]) == (body as u32, face as u32);
        let of = |t: usize| {
            let [a, b, c] = self.triangles[t].map(|n| self.nodes[n as usize]);
            0.5 * (b - a).cross(c - a).length()
        };
        let all = (0..self.triangles.len()).filter(own).map(of);
        all.sum::<f64>() * PER_MM * PER_MM
    }

    /// What of the bodies stands in the way of a stream along `way`, told on a grid of 256
    /// squares along the longer side. `mirror`: the bodies are the half before that side of
    /// them (0 to 5); the width is then that of the whole, the area that of the half.
    pub(super) fn seen_along(&self, way: DVec3, mirror: Option<u8>) -> Shadow {
        const SQUARES: f64 = 256.0;
        let Some(way) = way.try_normalize() else {
            return Shadow::default();
        };
        let (u, v) = way.any_orthonormal_pair();
        let flat = |p: DVec3| DVec2::new(p.dot(u), p.dot(v));
        let other = mirror.map(|side| {
            let axis = usize::from(side / 2).min(2);
            let all = self.nodes.iter().map(|p| p[axis]);
            let at = match side % 2 {
                0 => all.fold(f64::INFINITY, f64::min),
                _ => all.fold(f64::NEG_INFINITY, f64::max),
            };
            move |mut p: DVec3| {
                p[axis] = 2.0 * at - p[axis];
                p
            }
        });
        let corners = |t: &[u32; 3]| t.map(|n| self.nodes[n as usize]);
        let mirrored =
            (other.iter()).flat_map(|m| (self.triangles.iter()).map(move |t| corners(t).map(m)));
        let all: Vec<[DVec2; 3]> = (self.triangles.iter().map(corners))
            .chain(mirrored)
            .map(|t| t.map(flat))
            .collect();
        let mut low = DVec2::INFINITY;
        let mut high = DVec2::NEG_INFINITY;
        for p in all.iter().flatten() {
            (low, high) = (low.min(*p), high.max(*p));
        }
        let size = (high - low).max_element() / SQUARES;
        if !(size > 0.0 && size.is_finite()) {
            return Shadow::default();
        }
        let row = SQUARES as usize + 1;
        let mut covered = vec![false; row * row];
        for t in &all {
            let [a, b, c] = t.map(|p| (p - low) / size);
            let twice = (b - a).perp_dot(c - a);
            if twice == 0.0 {
                continue;
            }
            // Squares are taken by their middles.
            let from = (a.min(b).min(c) - 0.5).ceil().max(DVec2::ZERO);
            let to = (a.max(b).max(c) - 0.5).floor();
            for j in from.y as usize..=(to.y.max(0.0) as usize).min(row - 1) {
                for i in from.x as usize..=(to.x.max(0.0) as usize).min(row - 1) {
                    let p = DVec2::new(i as f64 + 0.5, j as f64 + 0.5);
                    let inside = [(a, b), (b, c), (c, a)]
                        .iter()
                        .all(|(s, e)| (*e - *s).perp_dot(p - *s) * twice.signum() >= 0.0);
                    covered[i + row * j] |= inside;
                }
            }
        }
        let square = size * PER_MM;
        let own = (0..covered.len()).filter(|n| covered[*n]);
        let places = own.map(|n| DVec2::new((n % row) as f64, (n / row) as f64) * square);
        let whole = Shadow::of(places, square);
        Shadow {
            area: whole.area * if mirror.is_some() { 0.5 } else { 1.0 },
            ..whole
        }
    }
}

/// Halves the longest side of a triangle until none is longer than `length`.
fn halves(t: [DVec3; 3], length: f64, put: &mut dyn FnMut([DVec3; 3])) {
    let mut open = vec![t];
    while let Some(t) = open.pop() {
        let side = |k: usize| t[k].distance_squared(t[(k + 1) % 3]);
        let k = (1..3).fold(0, |k, i| if side(i) > side(k) { i } else { k });
        if side(k) > length * length {
            let [a, b, c] = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]];
            let middle = 0.5 * (a + b);
            open.extend([[a, middle, c], [middle, b, c]]);
        } else {
            put(t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::compute::SEGMENTS;
    use kangal_geom::geom::Frame;
    use kangal_geom::primitive::make_cylinder;

    /// The skin of a long pipe is made of long, slender triangles: no more of them come out
    /// than a picture may have.
    #[test]
    fn a_long_pipe_keeps_to_the_number_of_triangles() {
        let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
        let pipe = make_cylinder(&frame, 5.0, 1000.0).unwrap();
        let skins = Skins::new(&[&pipe], SEGMENTS, 0.5, 60_000).unwrap();
        let n = skins.triangles.len();
        assert!(n > 10_000 && n <= 60_000, "{n}");
        assert_eq!(skins.nodes.len(), 3 * n);
    }
}
