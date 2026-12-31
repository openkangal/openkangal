// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh of a room in which a body moves along a line: the body goes
//! whole, all others stand, and the elements between them are stretched.

use crate::magnetic::potential::potentials;
use crate::{ElectroError, ElectroMesh, SolveOptions, ROUND};
use kangal_field::vec3::{add, dot, norm, sub, V3};
use kangal_field::TET_EDGES;

/// An element keeps this part of the shape it had.
const SHAPE: f64 = 0.1;

pub struct Stretch {
    regions: Vec<u32>,
    direction: V3,
    /// Which part of the way each node goes.
    share: Vec<f64>,
    range: [f64; 2],
}

/// 1 for an even element, 0 for a flat one, up to a factor.
fn shape(p: [V3; 4]) -> f64 {
    let [a, b, c] = [1, 2, 3].map(|k| sub(p[k], p[0]));
    let volume = dot(a, kangal_field::vec3::cross(b, c));
    let square = |(i, j): &(usize, usize)| {
        let e = sub(p[*i], p[*j]);
        dot(e, e)
    };
    let all: f64 = TET_EDGES.iter().map(square).sum();
    volume / all.powf(1.5)
}

impl Stretch {
    /// `direction` has the length 1.
    pub fn new(
        mesh: &ElectroMesh,
        regions: &[u32],
        direction: V3,
        options: &SolveOptions,
    ) -> Result<Stretch, ElectroError> {
        if !((norm(direction) - 1.0).abs() < 1e-9) || regions.is_empty() || regions.contains(&0) {
            return Err(ElectroError::BadValue("the way of a body".into()));
        }
        let is_own = |t: usize| regions.contains(&mesh.region[t]);
        let own = mesh.nodes_of(is_own);
        let mut still = mesh.nodes_of(|t| mesh.region[t] != 0 && !is_own(t));
        for f in &mesh.outer {
            let slides = f.side != ROUND && direction[usize::from(f.side) / 2].abs() < 1e-9;
            if !slides {
                f.nodes.iter().for_each(|v| still[*v as usize] = true);
            }
        }
        if own.iter().zip(&still).any(|(a, b)| *a && *b) {
            return Err(ElectroError::NoWay(
                "the body that moves touches another body, or a side of the room it moves against: \
                 leave a gap, or let all that touches it move with it"
                    .into(),
            ));
        }
        // Small elements are stiffer.
        let air = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 0);
        let air = air.map(|t| (t as u32, mesh.size(t).powi(-2), [0.0; 3]));
        let fixed = |_: usize, v: u32| match (own[v as usize], still[v as usize]) {
            (true, _) => Some(1.0),
            (_, true) => Some(0.0),
            _ => None,
        };
        let share = potentials(mesh, &[air.collect()], &fixed, options)?;
        let share = share.into_iter().next().unwrap_or_default();
        // Nodes without air around them: inside of bodies.
        let share = share
            .into_iter()
            .enumerate()
            .map(|(v, s)| if own[v] { 1.0 } else { s })
            .collect();
        let mut out = Stretch {
            regions: regions.to_vec(),
            direction,
            share,
            range: [0.0; 2],
        };
        out.range = [-1.0, 1.0].map(|way| way * out.reach(mesh, way));
        Ok(out)
    }

    /// How far the body can go one way, mm.
    fn reach(&self, mesh: &ElectroMesh, way: f64) -> f64 {
        let is_good = |s: f64| {
            (0..mesh.tets.len())
                .filter(|t| mesh.region[*t] == 0)
                .all(|t| {
                    let first = mesh.corners(t);
                    let nodes = mesh.tets[t];
                    let now = [0, 1, 2, 3].map(|k| {
                        let mut p = first[k];
                        let far = way * s * self.share[nodes[k] as usize];
                        add(&mut p, far, self.direction);
                        p
                    });
                    shape(now) >= SHAPE * shape(first)
                })
        };
        let sizes = (0..mesh.tets.len()).map(|t| mesh.size(t));
        let mut good = 0.0;
        let mut step = 0.01 * sizes.fold(f64::MAX, f64::min);
        let mut bad = None;
        for _ in 0..200 {
            let next = match bad {
                None => good + step,
                Some(bad) => 0.5 * (good + bad),
            };
            if is_good(next) {
                good = next;
                step *= 2.0;
            } else {
                bad = Some(next);
            }
            if bad.is_some_and(|b| b - good <= 1e-3 * b) {
                break;
            }
        }
        good
    }

    /// The ways between which the elements keep a shape, mm.
    pub fn range(&self) -> [f64; 2] {
        self.range
    }

    pub fn direction(&self) -> V3 {
        self.direction
    }

    pub(super) fn is_own(&self, region: u32) -> bool {
        self.regions.contains(&region)
    }

    /// `mesh`, the one it was made of, with the body so far along its way.
    pub fn at(&self, mesh: &ElectroMesh, way: f64) -> ElectroMesh {
        let mut out = mesh.clone();
        for (p, share) in out.nodes.iter_mut().zip(&self.share) {
            add(p, way * share, self.direction);
        }
        out
    }
}
