// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the field of a wave is far from `curl H = j ω ε E`
//! (docs/design/waves.md, "A mesh that refines itself"). The layer waves die
//! out in and the ports are left out.

use crate::model::Metal;
use crate::surfaces::{rising, Skin};
use crate::vector::{along, C3, J, ONE};
use crate::waves::Waves;
use crate::Z0;
use faer::c64;
use kangal_field::edge::FlatTriangle;
use kangal_field::mistakes::{mistakes, Edge, Flowing, Local, Pair, Solved, Turning};
use kangal_field::vec3::V3;
use std::collections::{HashMap, HashSet};

struct Seen<'a> {
    waves: &'a Waves<'a>,
    x: &'a [c64],
    k: f64,
    skins: HashMap<[u32; 3], &'a Skin>,
    ports: HashSet<[u32; 3]>,
}

fn pair(v: C3) -> Pair {
    [v.map(|v| v.re), v.map(|v| v.im)]
}

impl Seen<'_> {
    /// The wave impedance at a face that takes waves in, or that of the skin
    /// of a metal; `None`: no field runs along it.
    fn impedance(&self, skin: &Skin) -> Option<c64> {
        match skin.metal {
            // A resonance is one of a space whose metal loses nothing.
            Some(_) if self.waves.ports.is_empty() => None,
            Some(Metal::Perfect) => None,
            Some(metal) => Some(metal.surface_impedance(self.k)),
            None => {
                let own = self.waves.surfaces.of_mesh[skin.sides[0].tet] as usize;
                let model = self.waves.model;
                let medium = model.medium(model.mesh.region[own])?;
                Some(ONE * (Z0 * (medium.permeability / medium.permittivity).sqrt()))
            }
        }
    }
}

impl Solved for Seen<'_> {
    fn elements(&self) -> usize {
        self.waves.surfaces.tets.len()
    }

    fn nodes(&self, t: usize) -> [u32; 4] {
        self.waves.surfaces.tets[t]
    }

    fn place(&self, node: u32) -> V3 {
        self.waves.model.mesh.nodes[node as usize]
    }

    fn local(&self, t: usize) -> Option<Local> {
        let model = self.waves.model;
        let own = self.waves.surfaces.of_mesh[t] as usize;
        if let Some(open) = &model.open {
            if model
                .mesh
                .corners(own)
                .iter()
                .any(|p| open.at(*p).is_some())
            {
                return None;
            }
        }
        let medium = model.medium(model.mesh.region[own])?;
        let fields = self.waves.corner_fields(self.x, self.k, t);
        let permittivity = medium.permittivities_at(self.k);
        let carries = permittivity.map(|p| J * p * (self.k / Z0));
        let most = permittivity.iter().map(|p| p.norm());
        Some(Local {
            turning: Some(Turning {
                field: fields.h.map(pair),
                stiffness: 1.0 / medium.permeability,
            }),
            flowing: Some(Flowing {
                flow: fields.e.map(|e| pair([0, 1, 2].map(|a| e[a] * carries[a]))),
                strength: self.k * self.k * most.fold(0.0, kangal_field::larger),
                source: [0.0; 2],
            }),
            given: Pair::default(),
        })
    }

    fn edge(&self, t: usize, face: [u32; 3], beside: Option<usize>) -> Edge {
        let key = rising(face);
        if beside.is_some() || self.ports.contains(&key) {
            return Edge::Held;
        }
        let Some(skin) = self.skins.get(&key) else {
            // A mirror the electric field runs along.
            return Edge::Free;
        };
        let flat = FlatTriangle::of(face.map(|v| self.place(v)));
        let Some((impedance, flat)) = self.impedance(skin).zip(flat) else {
            return Edge::Held;
        };
        let nodes = self.nodes(t);
        let e = self.waves.corner_fields(self.x, self.k, t).e;
        Edge::Turned(face.map(|v| {
            let i = nodes.iter().position(|n| *n == v).unwrap_or(0);
            // `n × H = -E / Z` for the part of `E` along the face.
            pair(along(flat.normal, e[i]).map(|e| -e / impedance))
        }))
    }

    fn agrees(&self, face: [u32; 3]) -> bool {
        !self.skins.contains_key(&face) && !self.ports.contains(&face)
    }
}

impl Waves<'_> {
    /// How far the solution `x` at `k` is from its equation, squared, for
    /// each element of the mesh; 0 where there are no waves. It says where the
    /// field is wrong, not how much, and only once the elements follow the
    /// waves.
    pub fn mistakes(&self, x: &[c64], k: f64) -> Vec<f64> {
        let ports = self.surfaces.ports.iter().flatten();
        let own = mistakes(&Seen {
            waves: self,
            x,
            k,
            skins: (self.surfaces.skins.iter())
                .map(|s| (rising(s.nodes), s))
                .collect(),
            ports: ports.map(|s| rising(s.nodes)).collect(),
        });
        let mut out = vec![0.0; self.model.mesh.tets.len()];
        for (t, e) in self.surfaces.of_mesh.iter().zip(own) {
            out[*t as usize] = e;
        }
        out
    }
}
