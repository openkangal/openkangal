// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steady field in the section while the rotor stands at one angle: the
//! potential along the axis on both meshes, joined by the ring in the gap
//! (docs/design/machines.md, "The equations").
//!
//! Units: mm, s, V, A; flux densities in V·s/mm² (one is 10⁶ T). Energies are
//! in J and torques in N·m for each mm of length.

mod element;
mod plan;
mod ring;
mod solve;
mod values;

pub use plan::{Filling, Law, Magnet, Plan, Region, PHASES};
pub(crate) use ring::{Circle, Link, Ring};
pub(crate) use solve::Solver;
pub use solve::State;
pub use values::{Against, Sheet};

use crate::plane::{Outline, P};
use crate::MachineError;
use element::{places, Place, POINTS};
use kangal_linsolve::{Analysis, Coo, Csr};
use kangal_volmesh::flat::{mesh, Domain, FlatMeshError, FlatMeshed, Gap};

pub(crate) struct Element {
    /// The unknowns and the sign each comes with.
    pub unknowns: [u32; 6],
    pub signs: [f64; 6],
    /// Its region, those of the outer side behind those of the inner one.
    pub region: Option<u32>,
    pub places: [Place; POINTS],
    /// Of a magnet, at the places.
    pub remanence: Option<[P; POINTS]>,
}

/// One side of the gap.
pub(crate) struct Half {
    pub mesh: FlatMeshed,
    /// The unknown of each node with its sign; `None`: it is 0.
    pub unknown: Vec<Option<(u32, f64)>>,
}

/// The section, meshed.
pub struct Field {
    pub plan: Plan,
    pub(crate) halves: [Half; 2],
    pub(crate) elements: Vec<Element>,
    /// Where the elements of the outer side begin.
    pub(crate) outer_from: usize,
    pub(crate) unknowns: usize,
    pub(crate) ring: Ring,
    /// The unknowns on both circles of the ring.
    pub(crate) on_ring: [Vec<u32>; 2],
    /// The matrix of the ring between the nodes of one circle.
    pub(crate) ring_own: Vec<f64>,
    /// All places of the matrix; its values are 0.
    pub(crate) pattern: Csr,
    /// Where in it the numbers of each element go, and those of the ring:
    /// inner with inner, outer with outer, inner with outer and back.
    pub(crate) element_places: Vec<[u32; 36]>,
    pub(crate) ring_places: [Vec<u32>; 4],
    pub(crate) analysis: Analysis,
    /// mm², of each region as it was drawn.
    pub(crate) areas: Vec<f64>,
}

/// Numbers the nodes that are free, from `first` on.
fn numbered(of: &FlatMeshed, opposite: bool, first: u32) -> (Vec<Option<(u32, f64)>>, u32) {
    let mesh = &of.mesh;
    let sign = if opposite { -1.0 } else { 1.0 };
    let mut held = vec![false; mesh.nodes.len()];
    of.rim.iter().for_each(|n| held[*n as usize] = true);
    if let (Some(n), true) = (of.tip, opposite) {
        held[n as usize] = true;
    }
    let mut follows = vec![None; mesh.nodes.len()];
    for [b, a] in &of.pairs {
        follows[*b as usize] = Some(*a);
    }
    let mut next = first;
    let mut out: Vec<Option<(u32, f64)>> = vec![None; mesh.nodes.len()];
    for n in 0..mesh.nodes.len() {
        if !held[n] && follows[n].is_none() {
            out[n] = Some((next, 1.0));
            next += 1;
        }
    }
    for n in 0..mesh.nodes.len() {
        if let (Some(a), false) = (follows[n], held[n]) {
            out[n] = out[a as usize].map(|(u, _)| (u, sign));
        }
    }
    (out, next)
}

impl Field {
    pub fn new(plan: Plan) -> Result<Field, MachineError> {
        let circles = plan.circles();
        let along = plan.elements_along();
        let side = |k: usize| {
            let regions = [&plan.inner, &plan.outer][k];
            let outlines: Vec<&Outline> = regions.iter().map(|r| &r.outline).collect();
            let domain = Domain {
                outlines: &outlines,
                marks: &[],
                wanted: &[],
                per_circle: None,
                gap: Some(Gap {
                    within: k == 0,
                    ring: circles[k],
                    ring_elements: along,
                    start: plan.start[k],
                    span: plan.span(),
                    is_sector: plan.sectors > 1,
                    outside: plan.outside,
                }),
                size: plan.size,
                off: plan.off,
            };
            mesh(&domain).map_err(|e| match e {
                // Numbered through both sides.
                FlatMeshError::Overlap(pair) if k == 1 => {
                    MachineError::Overlap(pair.map(|i| i + plan.inner.len()))
                }
                e => e.into(),
            })
        };
        let meshes = [side(0)?, side(1)?];
        let mut next = 0;
        let halves = meshes.map(|mesh| {
            let (unknown, count) = numbered(&mesh, plan.opposite, next);
            next = count;
            Half { mesh, unknown }
        });
        let unknowns = next as usize;

        let regions: Vec<&Region> = plan.inner.iter().chain(&plan.outer).collect();
        let areas = regions.iter().map(|r| r.outline.area().0).collect();
        let mut elements = Vec::new();
        let mut outer_from = 0;
        for (k, half) in halves.iter().enumerate() {
            if k == 1 {
                outer_from = elements.len();
            }
            let before = if k == 0 { 0 } else { plan.inner.len() as u32 };
            for (t, tri) in half.mesh.mesh.triangles.iter().enumerate() {
                let places = places(&tri.map(|n| half.mesh.mesh.nodes[n as usize]));
                if places.iter().any(|p| !(p.weight > 0.0)) {
                    return Err(MachineError::Mesh("a triangle is turned over".into()));
                }
                let region = half.mesh.outline(t).map(|r| r + before);
                let magnet = region.and_then(|r| regions[r as usize].filling.magnet);
                let own = tri.map(|n| half.unknown[n as usize].unwrap_or((u32::MAX, 0.0)));
                elements.push(Element {
                    unknowns: own.map(|u| u.0),
                    signs: own.map(|u| u.1),
                    region,
                    remanence: magnet.map(|m| places.each_ref().map(|p| m.at(p.at))),
                    places,
                });
            }
        }

        let ring = Ring::new(circles, plan.span(), plan.opposite, along);
        let on_ring = [0, 1].map(|k: usize| {
            let half: &Half = &halves[k];
            let own = half.mesh.ring.iter();
            own.map(|n| half.unknown[*n as usize].map_or(u32::MAX, |u| u.0))
                .collect::<Vec<u32>>()
        });
        if on_ring
            .iter()
            .any(|r| r.len() != ring.nodes() || r.contains(&u32::MAX))
        {
            return Err(MachineError::Mesh(
                "the circle in the gap is not closed".into(),
            ));
        }
        let mut coo = Coo::new(unknowns, unknowns);
        for e in &elements {
            for a in e.unknowns.iter().filter(|a| **a != u32::MAX) {
                for b in e.unknowns.iter().filter(|b| **b != u32::MAX) {
                    coo.push(*a as usize, *b as usize, 0.0);
                }
            }
        }
        for a in on_ring.iter().flatten() {
            for b in on_ring.iter().flatten() {
                coo.push(*a as usize, *b as usize, 0.0);
            }
        }
        let pattern = coo.to_csr();
        let place = |a: u32, b: u32| -> u32 {
            if a == u32::MAX || b == u32::MAX {
                return u32::MAX;
            }
            let row = pattern.indptr[a as usize]..pattern.indptr[a as usize + 1];
            let k = pattern.indices[row.clone()].binary_search(&b);
            (row.start + k.expect("a place of the pattern")) as u32
        };
        let element_places = elements
            .iter()
            .map(|e| std::array::from_fn(|k| place(e.unknowns[k / 6], e.unknowns[k % 6])))
            .collect();
        let between = |a: usize, b: usize| -> Vec<u32> {
            let columns = |r: &u32| {
                let r = *r;
                let place = &place;
                on_ring[b].iter().map(move |c| place(r, *c))
            };
            on_ring[a].iter().flat_map(columns).collect()
        };
        let ring_places = [between(0, 0), between(1, 1), between(0, 1), between(1, 0)];
        let analysis = Analysis::of(&pattern)?;
        Ok(Field {
            ring_own: ring.own(),
            plan,
            halves,
            elements,
            outer_from,
            unknowns,
            ring,
            on_ring,
            pattern,
            element_places,
            ring_places,
            analysis,
            areas,
        })
    }

    pub fn triangles(&self) -> usize {
        self.elements.len()
    }

    /// By number, those of the outer side behind those of the inner one.
    pub fn region(&self, r: u32) -> &Region {
        let r = r as usize;
        let inner = self.plan.inner.len();
        if r < inner {
            &self.plan.inner[r]
        } else {
            &self.plan.outer[r - inner]
        }
    }

    /// Where the circles of the ring begin with the rotor turned by `angle`.
    pub(crate) fn circles(&self, angle: f64) -> [Circle; 2] {
        let turns = [self.plan.inner_turns, !self.plan.inner_turns];
        [0, 1].map(|k| Circle {
            start: self.plan.start[k] + if turns[k] { angle } else { 0.0 },
        })
    }

    pub(crate) fn turns(&self, element: usize) -> bool {
        (element < self.outer_from) == self.plan.inner_turns
    }
}
