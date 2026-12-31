// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body of corners and flat faces without dents.

use crate::error::ParticleError;
use crate::walls::measured;
use glam::{DMat3, DVec3};

/// More corners than this are refused: every pair of edges is looked at.
const MOST: usize = 64;

/// About its middle, along its main axes.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub(super) points: Vec<DVec3>,
    /// Turned outwards, seen from there against the clock.
    pub(super) faces: Vec<Vec<u32>>,
    pub(super) normals: Vec<DVec3>,
    pub(super) edges: Vec<[u32; 2]>,
    /// The ways edges go, each once.
    pub(super) ways: Vec<DVec3>,
}

impl Solid {
    /// The faces of a box.
    pub fn block(size: DVec3) -> (Vec<DVec3>, Vec<Vec<u32>>) {
        let corner = |i: usize| {
            let side = |k: usize| if i >> k & 1 == 1 { 0.5 } else { -0.5 };
            DVec3::new(side(0), side(1), side(2)) * size
        };
        let faces = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let faces = faces.map(|f: [u32; 4]| f.to_vec());
        ((0..8).map(corner).collect(), faces.to_vec())
    }

    /// Of flat faces; also what is needed to move it: its volume, m³, middle
    /// and inertia for a density of 1, as it was given.
    pub(in crate::grains) fn of(
        points: Vec<DVec3>,
        faces: Vec<Vec<u32>>,
    ) -> Result<(Solid, f64, DVec3, DMat3), ParticleError> {
        let known = |f: &Vec<u32>| f.len() > 2 && f.iter().all(|n| (*n as usize) < points.len());
        if points.len() > MOST || !points.iter().all(|p| p.is_finite()) || !faces.iter().all(known)
        {
            return ParticleError::input(format!(
                "a grain with flat faces has at most {MOST} corners, and every face three or more"
            ));
        }
        let at = |n: u32| points[n as usize];
        let fan = faces
            .iter()
            .flat_map(|f| (1..f.len() - 1).map(move |k| [f[0], f[k], f[k + 1]].map(at)));
        let (volume, middle, inertia) = measured(fan);
        let whole = points
            .iter()
            .map(|p| p.distance(middle))
            .fold(0.0, kangal_field::larger);
        let mut normals = Vec::with_capacity(faces.len());
        let mut edges: Vec<[u32; 2]> = Vec::new();
        for f in &faces {
            // The area of the whole polygon, whatever corners lie on a line.
            let turn = |k: usize| at(f[k]).cross(at(f[(k + 1) % f.len()]));
            let normal = (0..f.len()).map(turn).sum::<DVec3>().normalize_or_zero();
            let level = at(f[0]).dot(normal);
            let below = points.iter().all(|p| p.dot(normal) < level + 1e-6 * whole);
            let flat = f
                .iter()
                .all(|n| (at(*n).dot(normal) - level).abs() < 1e-6 * whole);
            if normal == DVec3::ZERO || !below || !flat {
                return ParticleError::input(
                    "a grain with flat faces has no dents, and its faces are flat and look out",
                );
            }
            normals.push(normal);
            for k in 0..f.len() {
                let (a, b) = (f[k], f[(k + 1) % f.len()]);
                edges.push([a.min(b), a.max(b)]);
            }
        }
        edges.sort_unstable();
        // Each belongs to two faces of a closed body.
        let closed = edges.len() % 2 == 0 && edges.chunks(2).all(|e| e[0] == e[1]);
        if !closed || volume <= 0.0 {
            return ParticleError::input("the faces of a grain do not close");
        }
        edges.dedup();
        let mut ways: Vec<DVec3> = Vec::new();
        for [a, b] in &edges {
            let way = (at(*b) - at(*a)).normalize();
            if !ways.iter().any(|w| w.dot(way).abs() > 1.0 - 1e-9) {
                ways.push(way);
            }
        }
        let out = Solid {
            points,
            faces,
            normals,
            edges,
            ways,
        };
        Ok((out, volume, middle, inertia))
    }

    /// The same about `middle` and along `axes`, the columns.
    #[must_use]
    pub(in crate::grains) fn along(mut self, middle: DVec3, axes: DMat3) -> Solid {
        let back = axes.transpose();
        self.points
            .iter_mut()
            .for_each(|p| *p = back * (*p - middle));
        self.normals.iter_mut().for_each(|n| *n = back * *n);
        self.ways.iter_mut().for_each(|w| *w = back * *w);
        self
    }

    /// How far the corners reach and how near the nearest face is, m.
    pub(in crate::grains) fn spans(&self) -> [f64; 2] {
        let far = self.points.iter().map(|p| p.length());
        let near = self.faces.iter().zip(&self.normals);
        let near = near.map(|(f, n)| self.points[f[0] as usize].dot(*n));
        [
            far.fold(0.0, kangal_field::larger),
            near.fold(f64::INFINITY, f64::min),
        ]
    }

    /// Its corners and triangles, for a picture.
    pub fn skin(&self) -> (Vec<DVec3>, Vec<[u32; 3]>) {
        let fan = |f: &Vec<u32>| -> Vec<[u32; 3]> {
            (1..f.len() - 1).map(|k| [f[0], f[k], f[k + 1]]).collect()
        };
        (
            self.points.clone(),
            self.faces.iter().flat_map(fan).collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_a_body_and_a_dent_is_none() {
        let (points, faces) = Solid::block(DVec3::new(1.0, 2.0, 3.0));
        let (own, volume, middle, inertia) = Solid::of(points.clone(), faces.clone()).unwrap();
        assert!((volume - 6.0).abs() < 1e-12 && middle.length() < 1e-12);
        assert!((inertia.x_axis.x - 6.0 * 13.0 / 12.0).abs() < 1e-12);
        assert_eq!((own.edges.len(), own.ways.len()), (12, 3));
        let [far, near] = own.spans();
        assert!((far - 0.5 * 14f64.sqrt()).abs() < 1e-12 && (near - 0.5).abs() < 1e-12);
        let mut dented = points.clone();
        dented[7] *= 0.2;
        assert!(Solid::of(dented, faces.clone()).is_err());
        assert!(Solid::of(points, faces[..5].to_vec()).is_err());
    }
}
