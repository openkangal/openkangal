// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the tests of this crate and of the crates above it share: repeatable
//! random numbers, simple parts, and checks every result has to pass. Not for
//! programs; nothing outside tests calls it.

mod shapes;

pub use shapes::{
    cut_cylinder, nurbs_block, sample_block, sphere_cut, spline_sphere, tube, tube_section_area,
    tube_solid, wavy, SAMPLE_BLOCK_VOLUME,
};

use crate::boolean::{same_surface, BooleanResult, Operand};
use crate::brep::Solid;
use crate::check::check_solid;
use crate::geom::{Frame, Mesh};
use crate::intersect::Coincidence;
use crate::primitive::{make_box, make_cylinder};
use crate::profile::Curve2;
use glam::{DVec2, DVec3};
use std::collections::HashMap;
use std::f64::consts::PI;

/// Deterministic pseudo-random numbers (a 64-bit LCG, as in `bvh.rs`).
pub struct Lcg(pub u64);

impl Lcg {
    /// Uniform in `[0, 1)`.
    pub fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }

    pub fn vec(&mut self, size: f64) -> DVec3 {
        DVec3::new(
            self.range(-size, size),
            self.range(-size, size),
            self.range(-size, size),
        )
    }

    pub fn unit(&mut self) -> DVec3 {
        loop {
            let v = self.vec(1.0);
            if v.length() > 0.1 {
                return v.normalize();
            }
        }
    }

    /// A random frame (x, y) orthonormal.
    pub fn axes(&mut self) -> (DVec3, DVec3) {
        let z = self.unit();
        let x = self.unit().reject_from_normalized(z).normalize();
        (x, z.cross(x))
    }
}

pub fn random_frame(rng: &mut Lcg) -> Frame {
    let (x, y) = rng.axes();
    Frame {
        origin: rng.vec(50.0),
        x,
        y,
        z: x.cross(y),
    }
}

/// Relative error bound of a mesh with `n` segments per turn:
/// `2 · (1 − cos(π/n))` per curved direction. (An inscribed regular
/// n-gon misses `(2/3)(π/n)² ≈ (4/3)(1 − cos(π/n))` of the circle's area.)
pub fn bound(curved: f64, n: usize) -> f64 {
    2.0 * curved * (1.0 - (PI / n as f64).cos()) + 1e-12
}

pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Curve2> {
    let p = [
        DVec2::new(x0, y0),
        DVec2::new(x1, y0),
        DVec2::new(x1, y1),
        DVec2::new(x0, y1),
    ];
    (0..4)
        .map(|i| Curve2::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

/// Every mesh edge (between bitwise-equal points) is used by exactly two
/// triangles in opposite directions.
pub fn assert_watertight(mesh: &Mesh) {
    let mut ids: HashMap<[u64; 3], usize> = HashMap::new();
    let mut id = |p: DVec3| {
        let k = [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
        let n = ids.len();
        *ids.entry(k).or_insert(n)
    };
    let mut directed: HashMap<(usize, usize), (i32, u32)> = HashMap::new();
    let mut points = Vec::new();
    for t in &mesh.tris {
        let v = t.p.map(&mut id);
        for (k, &i) in v.iter().enumerate() {
            if i == points.len() {
                points.push(t.p[k]);
            }
        }
        assert!(
            v[0] != v[1] && v[1] != v[2] && v[2] != v[0],
            "degenerate triangle"
        );
        for k in 0..3 {
            directed
                .entry((v[k], v[(k + 1) % 3]))
                .or_insert((0, t.face))
                .0 += 1;
        }
    }
    for (&(a, b), &(n, face)) in &directed {
        assert_eq!(n, 1, "edge {a}-{b} used {n} times in one direction");
        assert!(
            directed.get(&(b, a)).is_some_and(|x| x.0 == 1),
            "edge {:?}-{:?} of face {face} has no opposite",
            points[a],
            points[b]
        );
    }
}

pub fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

pub fn bx(o: [f64; 3], d: [f64; 3]) -> Solid {
    make_box(&at(o[0], o[1], o[2]), d[0], d[1], d[2]).unwrap()
}

pub fn cyl(o: [f64; 3], r: f64, h: f64) -> Solid {
    make_cylinder(&at(o[0], o[1], o[2]), r, h).unwrap()
}

/// Every structural property a result must have.
pub fn valid(r: &BooleanResult, a: &Solid, b: &Solid) -> Option<Solid> {
    match r {
        BooleanResult::Empty => None,
        BooleanResult::Solid { solid, history } => {
            assert_eq!(check_solid(solid), Ok(()));
            assert_eq!(history.faces.len(), solid.faces.len());
            assert_eq!(history.edges.len(), solid.edges.len());
            for (f, h) in history.faces.iter().enumerate() {
                let src = match h.source.operand {
                    Operand::A => &a.faces[h.source.face],
                    Operand::B => &b.faces[h.source.face],
                };
                let c = same_surface(&src.surface, &solid.faces[f].surface)
                    .expect("history face on another surface");
                let same = (c == Coincidence::Same) == (src.reversed == solid.faces[f].reversed);
                assert_eq!(same, !h.flipped, "flip flag of face {f}");
            }
            if let Err(d) = crate::check::check_solid_deep(solid) {
                panic!("deep check: {d:?}");
            }
            Some(solid.clone())
        }
    }
}
