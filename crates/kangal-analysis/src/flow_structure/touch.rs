// SPDX-License-Identifier: AGPL-3.0-or-later
//! Between the walls of a flow and the meshes of the bodies: each place on a wall belongs to
//! nodes of the skin, with the weights of the element there. Displacements come to the place
//! and forces go to the nodes by the same weights: sum, moment and work are kept.

use crate::flow::moved::MovedRoom;
use crate::flow::PER_MM;
use crate::{AnalysisError, Meshed};
use glam::DVec3;
use kangal_field::ElementSearch;
use kangal_flow::{Flow, Mesh, Place};
use std::collections::HashMap;

/// Rounds in which the place a point of a bent wall was drawn at is found: each is better by
/// the slope of the displacement.
const ROUNDS: usize = 6;

type Weights = Vec<(u32, f64)>;

pub(super) struct Touch<'m> {
    bodies: Vec<Body<'m>>,
    /// The nodes on the skins, by their numbers among all nodes, and the way back.
    pub skin: Vec<u32>,
    of_node: Vec<u32>,
    nodes: Vec<DVec3>,
}

struct Body<'m> {
    search: ElementSearch<'m>,
    /// Its first node among those of all bodies.
    first: u32,
}

/// The pieces of the walls of one mesh of the flow, by the digits of their middles.
pub(super) struct Pieces {
    of: HashMap<[u64; 3], Weights>,
}

fn name(p: DVec3) -> [u64; 3] {
    p.to_array().map(f64::to_bits)
}

impl<'m> Touch<'m> {
    pub fn new(meshed: &[&'m Meshed]) -> Result<Touch<'m>, AnalysisError> {
        const FAULTY: AnalysisError = AnalysisError::BadInput("the mesh of a body");
        let mut out = Touch {
            bodies: Vec::new(),
            skin: Vec::new(),
            of_node: Vec::new(),
            nodes: Vec::new(),
        };
        for m in meshed {
            let first = out.nodes.len() as u32;
            out.bodies.push(Body {
                search: ElementSearch::new(&m.mesh).map_err(|_| FAULTY)?,
                first,
            });
            out.nodes.extend(m.places());
            for t in crate::skin::skin(&m.mesh) {
                out.skin.extend(t.map(|n| n + first));
            }
        }
        out.skin.sort_unstable();
        out.skin.dedup();
        out.of_node = vec![u32::MAX; out.nodes.len()];
        for (i, n) in out.skin.iter().enumerate() {
            out.of_node[*n as usize] = i as u32;
        }
        Ok(out)
    }

    /// Of all bodies.
    pub fn count(&self) -> usize {
        self.nodes.len()
    }

    /// Three numbers for each node of the skins out of those of all nodes.
    pub fn on_skin(&self, all: &[f64]) -> Vec<f64> {
        let of = |n: &u32| {
            let at = 3 * *n as usize;
            [all[at], all[at + 1], all[at + 2]]
        };
        self.skin.iter().flat_map(of).collect()
    }

    /// The nodes of the skin nearest to a place as drawn, mm.
    fn weights(&self, body: usize, drawn: DVec3) -> Weights {
        let Some(own) = self.bodies.get(body) else {
            return Vec::new();
        };
        let Some(place) = own.search.nearest_on_skin(drawn.to_array()) else {
            return Vec::new();
        };
        let all = own.search.weights(&place);
        // Nodes beside the skin weigh nothing there but for rounding.
        let mut out: Weights = all
            .map(|(n, w)| (self.of_node[(n + own.first) as usize], w))
            .filter(|(n, w)| *n != u32::MAX && w.abs() > 1e-9)
            .collect();
        let sum: f64 = out.iter().map(|w| w.1).sum();
        out.iter_mut().for_each(|w| w.1 /= sum);
        out
    }

    /// `of`: three numbers for each node of the skins.
    fn read(weights: &Weights, of: &[f64]) -> DVec3 {
        let one = |(n, w): &(u32, f64)| DVec3::from_slice(&of[3 * *n as usize..]) * *w;
        weights.iter().map(one).sum()
    }

    /// The displacement at a place as drawn, mm.
    pub fn at(&self, body: usize, drawn: DVec3, u: &[f64]) -> DVec3 {
        Touch::read(&self.weights(body, drawn), u)
    }

    /// Ties the pieces of the walls of `room` to the nodes, whose skin is displaced by `u`.
    pub fn pieces(&self, room: &MovedRoom, u: &[f64]) -> Pieces {
        let mesh: &Mesh = &room.mesh;
        let mut of = HashMap::with_capacity(mesh.bounds.len());
        for b in &mesh.bounds {
            let Some(body) = room.whose(b.place) else {
                continue;
            };
            let centre = mesh.bound_centre(b);
            let now = centre / PER_MM;
            let mut weights = self.weights(body, now - self.at(body, now, u));
            for _ in 1..ROUNDS {
                let drawn = now - Touch::read(&weights, u);
                weights = self.weights(body, drawn);
            }
            of.insert(name(centre), weights);
        }
        Pieces { of }
    }

    /// The push of a flow on the nodes of all bodies, three each, N.
    pub fn push(&self, pieces: &Pieces, flow: &Flow) -> Result<Vec<f64>, AnalysisError> {
        const LOST: AnalysisError = AnalysisError::BadInput("a wall that belongs to no body");
        let mut out = vec![0.0; 3 * self.nodes.len()];
        for w in &flow.walls {
            if !matches!(w.place, Place::Wall(_)) {
                continue;
            }
            // Out of the fluid is into the wall: the pressure pushes along the area.
            let force = w.area * w.pressure + w.shear * w.area.length();
            let own = pieces.of.get(&name(w.centre)).filter(|o| !o.is_empty());
            for (n, part) in own.ok_or(LOST)? {
                let at = 3 * self.skin[*n as usize] as usize;
                let own = out[at..at + 3].iter_mut();
                own.zip((force * *part).to_array())
                    .for_each(|(o, f)| *o += f);
            }
        }
        Ok(out)
    }

    /// Pressure and pull along the wall at the nodes of all bodies, Pa; none where no fluid
    /// is.
    pub fn on_nodes(&self, pieces: &Pieces, flow: &Flow) -> (Vec<f64>, Vec<DVec3>) {
        let mut sums = vec![(0.0, 0.0, DVec3::ZERO); self.nodes.len()];
        for w in &flow.walls {
            for (n, part) in pieces.of.get(&name(w.centre)).into_iter().flatten() {
                // A mean, so that no weight may be negative.
                let much = part.abs() * w.area.length();
                let own = &mut sums[self.skin[*n as usize] as usize];
                own.0 += much;
                own.1 += much * w.pressure;
                own.2 += w.shear * much;
            }
        }
        let mean = |(much, p, s): (f64, f64, DVec3)| match much > 0.0 {
            true => (p / much, s / much),
            false => (0.0, DVec3::ZERO),
        };
        sums.into_iter().map(mean).unzip()
    }

    /// The nodes of all bodies as drawn, mm.
    pub fn places(&self) -> &[DVec3] {
        &self.nodes
    }
}

impl Pieces {
    /// What the nodes of the skins have (three numbers each) at a piece of a wall.
    pub fn read(&self, centre: DVec3, of: &[f64]) -> DVec3 {
        let own = self.of.get(&name(centre));
        own.map_or(DVec3::ZERO, |w| Touch::read(w, of))
    }
}

/// The largest angle by which the skins turn, rad, and by how much they are stretched in the
/// mean where they turn, as if their edges were held.
pub(super) fn turned(places: &[DVec3], triangles: &[[u32; 3]], u: &[DVec3]) -> [f64; 2] {
    let (mut most, mut sum, mut area) = (0.0f64, 0.0, 0.0);
    for t in triangles {
        let square = |of: &dyn Fn(usize) -> DVec3| {
            let [a, b, c] = t.map(|n| of(n as usize));
            0.5 * (b - a).cross(c - a)
        };
        let before = square(&|n| places[n]);
        let after = square(&|n| places[n] + u[n]);
        let size = before.length();
        if size > 0.0 && after.length() > 0.0 {
            let angle = before.angle_between(after);
            most = kangal_field::larger(most, angle);
            sum += 0.5 * angle * angle * size;
            area += size;
        }
    }
    [most, if area > 0.0 { sum / area } else { 0.0 }]
}
