// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joined faces looked at before anything is solved: how much of them meets,
//! gaps, overlaps, and nodes that two connections or supports hold. Design:
//! `docs/design/mesh-connections.md`, "Before the run".

use super::equations::Note;
use super::error::CouplingError;
use super::surface::Patch;
use super::tie::TieReport;
use super::vec3::V3;
use super::Model;
use crate::face_shape::face_node_place;

/// How two joined faces lie on each other.
#[derive(Clone, Debug, PartialEq)]
pub struct PairLook {
    pub name: String,
    /// The bodies of the first and the second face.
    pub bodies: [usize; 2],
    /// The area they have in common, mm², and its part of either face.
    pub area: f64,
    pub shares: [f64; 2],
    /// The mean side of the element faces of either.
    pub sizes: [f64; 2],
    /// Of the nodes of the face that follows.
    pub nodes: Vec<NodeLook>,
    /// The flat pieces of that face: places of the corners and numbers of
    /// `nodes`, where a corner has common area.
    pub pieces: Vec<([V3; 3], [Option<usize>; 3])>,
}

/// A node of the following face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeLook {
    /// The area it stands for.
    pub area: f64,
    /// The gap a study begins with; below zero they press.
    pub gap: f64,
    /// That of the meshes as they lie.
    pub drawn: f64,
}

impl PairLook {
    /// The least, the mean (by area) and the largest of a gap.
    pub fn range(&self, gap: impl Fn(&NodeLook) -> f64) -> [f64; 3] {
        let area: f64 = self.nodes.iter().map(|n| n.area).sum();
        let sum: f64 = self.nodes.iter().map(|n| n.area * gap(n)).sum();
        let all = || self.nodes.iter().map(&gap);
        [
            all().fold(f64::INFINITY, f64::min),
            sum / area.max(f64::MIN_POSITIVE),
            all().fold(f64::NEG_INFINITY, f64::max),
        ]
    }
}

/// What is known of a model before it is solved.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelLook {
    /// Of every contact, in their order.
    pub contacts: Vec<PairLook>,
    pub ties: Vec<TieReport>,
    /// Equations that two connections or supports ask of the same nodes.
    pub notes: Vec<Note>,
}

impl Model {
    /// Meets the faces of all contacts and resolves the equations of the
    /// supports and connections; solves nothing.
    pub fn look(&self, stopped: &dyn Fn() -> bool) -> Result<ModelLook, CouplingError> {
        let system = self.assemble_with(stopped)?;
        let young: Vec<f64> = (self.bodies.iter()).map(|b| b.problem.material.e).collect();
        let plans = self.plan_contacts(&system, &young)?;
        let place = |n: usize| -> V3 {
            let first = &system.layout.first_node;
            let body = first.partition_point(|&f| f <= n) - 1;
            system.meshes[body].nodes[n - first[body]]
        };
        let mut contacts = Vec::with_capacity(plans.len());
        for (contact, plan) in self.contacts.iter().zip(plans) {
            let faces = [&contact.first, &contact.second];
            let (patches, _) = self.facing(faces, &system.layout, &system.meshes)?;
            let nodes: Vec<NodeLook> = (plan.nodes.iter())
                .map(|n| NodeLook {
                    area: n.area,
                    gap: n.gap,
                    drawn: -(n.weights.iter())
                        .map(|(i, w)| {
                            let at = place(*i);
                            (0..3).map(|k| w[0][k] * at[k]).sum::<f64>()
                        })
                        .sum::<f64>(),
                })
                .collect();
            let area: f64 = nodes.iter().map(|n| n.area).sum();
            let numbers = plan.nodes.iter().enumerate().map(|(i, n)| (n.node, i));
            let numbers = numbers.collect();
            let follower = &patches[usize::from(!plan.first_follows)];
            contacts.push(PairLook {
                name: contact.name.clone(),
                bodies: faces.map(|f| f.body),
                area,
                shares: [0, 1].map(|i| area / patches[i].area),
                sizes: [0, 1].map(|i| patches[i].face_size()),
                nodes,
                pieces: follower.pieces(&numbers),
            });
        }
        Ok(ModelLook {
            contacts,
            ties: system.ties,
            notes: system.transform.notes,
        })
    }
}

impl Patch {
    /// Every element face by the triangles between its corners, with what
    /// `numbers` says of their nodes.
    fn pieces(
        &self,
        numbers: &std::collections::BTreeMap<usize, usize>,
    ) -> Vec<([V3; 3], [Option<usize>; 3])> {
        let mut places: std::collections::BTreeMap<usize, V3> = Default::default();
        for facet in &self.facets {
            let nodes = self.faces[facet.face].nodes();
            for (at, local) in facet.corners.iter().zip(facet.local) {
                let corner = (0..nodes.len()).find(|i| face_node_place(nodes.len(), *i) == local);
                if let Some(i) = corner {
                    places.insert(nodes[i], *at);
                }
            }
        }
        let place = |n: usize| places.get(&n).copied().unwrap_or_default();
        let of = |(t, _): ([usize; 3], usize)| (t.map(place), t.map(|n| numbers.get(&n).copied()));
        self.triangles().into_iter().map(of).collect()
    }
}
