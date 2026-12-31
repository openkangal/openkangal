// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the power of a field goes: into materials and into the skin of
//! metal. It is what warms the bodies.

use crate::field::Inside;
use crate::matrices::{flat_of, rule};
use crate::surfaces::Side;
use crate::vector::{along, square};
use crate::waves::Waves;
use crate::{LIGHT, Z0};
use faer::c64;
use kangal_field::tet::{on_face, TRIANGLE};
use kangal_field::vec3::V3;
use kangal_field::TET_FACES;

/// The loss at a face of metal or in a thin sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallLoss {
    /// Anticlockwise seen from the metal.
    pub nodes: [u32; 3],
    /// The region of the metal body behind it, if there is one.
    pub behind: Option<u32>,
    /// W/mm².
    pub density: f64,
}

/// Mean powers over a period, W.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Losses {
    /// In the material of each region of the mesh.
    pub regions: Vec<f64>,
    /// In all metal and all thin sheets.
    pub walls: f64,
    /// Of each element of the mesh, W/mm³; 0 in metal, where all is lost in
    /// the skin.
    pub density: Vec<f64>,
    pub at_walls: Vec<WallLoss>,
    /// The energy of the field, J.
    pub energy: f64,
}

impl Losses {
    pub fn total(&self) -> f64 {
        self.walls + self.regions.iter().sum::<f64>()
    }
}

impl Waves<'_> {
    /// The place on the other side's own coordinates: `at` are those of the
    /// nodes `nodes` of a face.
    pub(crate) fn on_side(&self, side: Side, nodes: [u32; 3], at: V3) -> [f64; 4] {
        let own = TET_FACES[side.face].map(|i| self.surfaces.tets[side.tet][i]);
        let place = |v: u32| nodes.iter().position(|n| *n == v).map_or(0.0, |i| at[i]);
        on_face(side.face, own.map(place))
    }

    /// Is the middle of an element in the layer waves die out in? What is
    /// lost there has left.
    fn is_gone(&self, inside: &Inside) -> bool {
        let p = inside.corners;
        let middle = [0, 1, 2].map(|k| 0.25 * (p[0][k] + p[1][k] + p[2][k] + p[3][k]));
        self.model.open.is_some_and(|o| o.at(middle).is_some())
    }

    /// The losses of the solution `x` at the wave number `k`.
    pub fn losses(&self, x: &[c64], k: f64) -> Losses {
        let mesh = self.model.mesh;
        let mut out = Losses {
            regions: vec![0.0; self.model.fills.len()],
            density: vec![0.0; mesh.tets.len()],
            ..Losses::default()
        };
        let points = rule(self.system.space.order != kangal_field::edge::EdgeOrder::First);
        for (t, own) in self.surfaces.of_mesh.iter().enumerate() {
            let own = *own as usize;
            let region = mesh.region[own];
            let Some(medium) = self.model.medium(region) else {
                continue;
            };
            let inside = self.inside(x, k, t);
            if self.is_gone(&inside) {
                continue;
            }
            let mut mean = [0.0; 3];
            for (l, w) in points {
                let e = self.fields_at(&inside, l).0;
                for (m, e) in mean.iter_mut().zip(e) {
                    *m += w * e.norm_sqr();
                }
            }
            let own_permittivity = medium.permittivities_at(k);
            let sum = |part: fn(&c64) -> f64| -> f64 {
                let each = own_permittivity.iter().zip(mean);
                each.map(|(p, m)| part(p) * m).sum()
            };
            // ½ ω ε0 = ½ k / Z0.
            let lost = -0.5 * k / Z0 * sum(|p| p.im);
            out.density[own] = lost;
            out.regions[region as usize] += lost * inside.volume;
            // The magnetic half is as large in a resonance.
            out.energy += 0.5 / (LIGHT * Z0) * sum(|p| p.re) * inside.volume;
        }
        for s in &self.surfaces.skins {
            let Some(flat) = flat_of(self.model, s.nodes) else {
                continue;
            };
            let resistance = s.metal.map_or(0.0, |m| m.surface_resistance(k));
            if resistance == 0.0 && s.sheet.is_none() {
                continue;
            }
            let mut density = 0.0;
            if let Some(sheet) = s.sheet {
                // The field along it is the same on both sides.
                let conducts = sheet.admittance(k).re;
                let inside = self.inside(x, k, s.sides[0].tet);
                for (at, w) in &TRIANGLE {
                    let l = self.on_side(s.sides[0], s.nodes, *at);
                    let e = along(flat.normal, self.fields_at(&inside, &l).0);
                    density += w * 0.5 * conducts * square(e);
                }
            }
            for side in s.sides.iter().filter(|_| s.metal.is_some()) {
                let inside = self.inside(x, k, side.tet);
                for (at, w) in &TRIANGLE {
                    let l = self.on_side(*side, s.nodes, *at);
                    let h = along(flat.normal, self.fields_at(&inside, &l).1);
                    density += w * 0.5 * resistance * square(h);
                }
            }
            out.walls += density * flat.area;
            let [a, b, c] = s.nodes;
            out.at_walls.push(WallLoss {
                nodes: [a, c, b],
                behind: s.behind,
                density,
            });
        }
        out
    }
}
