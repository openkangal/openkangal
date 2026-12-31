// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an antenna sends out far away. On a surface around it the fields act
//! as currents, `J = n × H` and `M = E × n`, whose waves far away are plain
//! sums (S. A. Schelkunoff, Bell Syst. Tech. J. 15 (1936) 92; C. A. Balanis,
//! Antenna Theory, 3rd ed., chapter 12). Flat ends of the room that mirror
//! the field are taken in by mirror images of these currents. Design:
//! `docs/design/waves.md`, "Antennas".

mod array;
mod centre;
mod near;
mod pattern;
mod split;

pub use array::{array_factor, array_pattern, drives, ArrayPattern, Lattice, Row, RowBeam, Taper};
pub use centre::PhaseCentre;
pub use pattern::{cut, pattern, Beam, Pattern};
pub use split::{alike, Split};

use crate::matrices::flat_of;
use crate::surfaces::{rising, Side};
use crate::vector::{add_c, cross, dot, power, C3, J, NOTHING, ONE};
use crate::waves::Waves;
use crate::{WaveError, Z0};
use faer::c64;
use kangal_field::tet::TRIANGLE;
use kangal_field::vec3::{self, V3};
use kangal_field::TET_FACES;
use std::collections::HashMap;

/// A flat end of the room the field goes on behind as a mirror image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mirror {
    /// 0 to 2: it stands across X, Y or Z.
    pub axis: usize,
    /// mm.
    pub at: f64,
    /// Which side of it the room is on: 1 or -1.
    pub side: f64,
    /// A wall of metal; else one the electric field runs along.
    pub metal: bool,
}

/// A piece of the surface with its two currents.
#[derive(Clone, Copy, Debug)]
struct Source {
    at: V3,
    /// Times the area: A and V.
    electric: C3,
    magnetic: C3,
}

/// What an antenna sends out at one frequency.
#[derive(Clone, Debug)]
pub struct FarField {
    pub wave_number: f64,
    sources: Vec<Source>,
    mirrors: Vec<Mirror>,
    /// The middle of the room, mm.
    pub centre: V3,
    /// W, through the surface.
    pub power: f64,
}

impl Waves<'_> {
    /// What the solution `x` at `k` sends out. The room must be open, and
    /// round in all directions apart from `mirrors`.
    pub fn far_field(&self, x: &[c64], k: f64, mirrors: &[Mirror]) -> Result<FarField, WaveError> {
        let Some(open) = self.model.open.filter(|o| o.free == [true; 3]) else {
            let what = "a room that does not go on in all directions";
            return Err(WaveError::BadValue(what.into()));
        };
        let mesh = self.model.mesh;
        let within = |t: usize| {
            let own = mesh.corners(self.surfaces.of_mesh[t] as usize);
            let r = |p: &V3| vec3::norm(vec3::sub(*p, open.centre));
            own.iter().all(|p| r(p) <= open.inner * (1.0 + 1e-9))
        };
        let inner: Vec<bool> = (0..self.surfaces.tets.len()).map(within).collect();
        let mut beyond: HashMap<[u32; 3], Side> = HashMap::new();
        for (tet, v) in self.surfaces.tets.iter().enumerate() {
            if !inner[tet] {
                for (face, f) in TET_FACES.iter().enumerate() {
                    beyond.insert(rising(f.map(|i| v[i])), Side { tet, face });
                }
            }
        }
        let mut out = FarField {
            wave_number: k,
            sources: Vec::new(),
            mirrors: mirrors.to_vec(),
            centre: open.centre,
            power: 0.0,
        };
        for (tet, v) in self.surfaces.tets.iter().enumerate() {
            if !inner[tet] {
                continue;
            }
            for (face, f) in TET_FACES.iter().enumerate() {
                let nodes = f.map(|i| v[i]);
                let Some(other) = beyond.get(&rising(nodes)) else {
                    continue;
                };
                let Some(flat) = flat_of(self.model, nodes) else {
                    continue;
                };
                let sides = [Side { tet, face }, *other];
                let looked = sides.map(|s| self.inside(x, k, s.tet));
                let corners = nodes.map(|v| mesh.nodes[v as usize]);
                for (at, w) in &TRIANGLE {
                    let (mut e, mut h) = ([NOTHING; 3], [NOTHING; 3]);
                    for (s, inside) in sides.iter().zip(&looked) {
                        let own = self.fields_at(inside, &self.on_side(*s, nodes, *at));
                        add_c(&mut e, ONE * 0.5, own.0);
                        add_c(&mut h, ONE * 0.5, own.1);
                    }
                    let n = flat.normal;
                    let area = w * flat.area;
                    let mut place = [0.0; 3];
                    for (l, p) in at.iter().zip(corners) {
                        vec3::add(&mut place, *l, p);
                    }
                    out.power += area * power(e, h, n);
                    out.sources.push(Source {
                        at: vec3::sub(place, open.centre),
                        electric: cross(n, h).map(|v| v * area),
                        magnetic: cross(n, e).map(|v| v * -area),
                    });
                }
            }
        }
        if out.sources.is_empty() {
            let what = "a room without elements between the bodies and its layer";
            return Err(WaveError::BadMesh(what.into()));
        }
        for m in mirrors {
            let at = m.at - open.centre[m.axis];
            let images: Vec<Source> = out.sources.iter().map(|s| s.mirrored(m, at)).collect();
            out.sources.extend(images);
        }
        Ok(out)
    }
}

impl Source {
    fn mirrored(&self, m: &Mirror, at: f64) -> Source {
        let mut out = *self;
        out.at[m.axis] = 2.0 * at - self.at[m.axis];
        // Behind metal currents along the wall turn round and those across it
        // do not; magnetic ones, and those behind the other wall, the other
        // way about.
        let (along, across) = match m.metal {
            true => (-1.0, 1.0),
            false => (1.0, -1.0),
        };
        for i in 0..3 {
            let (e, h) = match i == m.axis {
                true => (across, -across),
                false => (along, -along),
            };
            out.electric[i] = self.electric[i] * e;
            out.magnetic[i] = self.magnetic[i] * h;
        }
        out
    }
}

/// Unit vectors at the polar angle `theta` from Z and the angle `phi` about
/// it from X: along the ray, along `theta` and along `phi`.
pub fn directions(theta: f64, phi: f64) -> [V3; 3] {
    let ((st, ct), (sp, cp)) = (theta.sin_cos(), phi.sin_cos());
    [
        [st * cp, st * sp, ct],
        [ct * cp, ct * sp, -st],
        [-sp, cp, 0.0],
    ]
}

impl FarField {
    /// Where a mirror stands, seen from the middle of the room.
    fn offset(&self, m: &Mirror) -> f64 {
        m.at - self.centre[m.axis]
    }

    /// Is this direction in the room, and not behind a mirror?
    pub fn is_open(&self, ray: V3) -> bool {
        let before = |m: &Mirror| ray[m.axis] * m.side >= -1e-9;
        self.mirrors.iter().all(before)
    }

    /// The electric field times the distance, V, without the phase of the
    /// distance; nothing behind a mirror.
    pub fn at(&self, ray: V3) -> C3 {
        if !self.is_open(ray) {
            return [NOTHING; 3];
        }
        let k = self.wave_number;
        let (mut n, mut l) = ([NOTHING; 3], [NOTHING; 3]);
        for s in &self.sources {
            let (sin, cos) = (k * vec3::dot(ray, s.at)).sin_cos();
            let turn = c64::new(cos, sin);
            add_c(&mut n, turn, s.electric);
            add_c(&mut l, turn, s.magnetic);
        }
        let out = dot(ray, n);
        let mut e = [NOTHING; 3];
        // n without its part along the ray, and l × ray.
        for i in 0..3 {
            e[i] = (n[i] - out * ray[i]) * Z0;
        }
        add_c(&mut e, -ONE, cross(ray, l));
        let by = -J * (k / (4.0 * std::f64::consts::PI));
        e.map(|e| e * by)
    }

    /// The power sent into a direction, W per steradian.
    pub fn intensity(&self, ray: V3) -> f64 {
        crate::vector::square(self.at(ray)) / (2.0 * Z0)
    }
}

#[cfg(test)]
#[path = "../far_tests.rs"]
mod tests;
