// SPDX-License-Identifier: AGPL-3.0-or-later
//! A contact on the meshes: for each node of the following face the average
//! distance of the two faces around it, as a sum over nodes. Design:
//! `docs/design/mesh-connections.md`, "Contact".

use super::law::Springs;
use super::{Contact, ContactLaw, Fluid, Own, Source, Start, Wear};
use crate::coupling::error::CouplingError;
use crate::coupling::interface::{Interface, Side};
use crate::coupling::surface::Patch;
use crate::coupling::tie::{meet, reach, Meeting};
use crate::coupling::vec3::{add_scaled, cross, dot, norm, AXES, V3};
use crate::coupling::weights::{sums, MultiplierBasis};
use crate::face_shape::FACE_NODES;
use std::collections::{BTreeMap, BTreeSet};

/// The stiffness of the springs between the faces against that of the
/// elements beside them. What it leaves of an overlap is taken out by the
/// multipliers; it only sets how fast.
const STIFF: f64 = 2000.0;
/// The springs along the faces against those across them.
const ALONG: f64 = 0.4;

/// One node of the following face.
#[derive(Clone, Debug)]
pub(crate) struct ContactNode {
    pub node: usize,
    /// The area it stands for.
    pub area: f64,
    /// The average gap at the start; negative: an overlap.
    pub gap: f64,
    /// How the average displacement of the following face less that of the
    /// other one, along the normal out of the following body and along two
    /// directions across it, is made of those of the nodes.
    pub weights: Vec<(usize, [V3; 3])>,
}

#[derive(Clone, Debug)]
pub(crate) struct ContactPlan {
    pub name: String,
    pub law: ContactLaw,
    /// See [`Contact::most`].
    pub most: Option<f64>,
    pub nodes: Vec<ContactNode>,
    pub springs: Springs,
    pub interface: Interface,
    /// Does the first face follow?
    pub first_follows: bool,
    /// Of a body that touches itself.
    pub own: Option<Own>,
    pub wear: Option<Wear>,
    /// With the nodes of its sources numbered over all bodies.
    pub fluid: Option<PlacedFluid>,
    /// The nodes of the element faces of the following face, corners first, where a
    /// fluid can enter: the way it goes.
    pub facets: Vec<Vec<usize>>,
}

/// A [`Fluid`] on the numbers of the whole.
#[derive(Clone, Debug)]
pub(crate) struct PlacedFluid {
    pub factor: f64,
    /// Pressure, load set and nodes.
    pub sources: Vec<(f64, usize, BTreeSet<usize>)>,
}

impl PlacedFluid {
    fn of(fluid: &Fluid, contact: &Contact, offsets: [usize; 2]) -> PlacedFluid {
        let place = |s: &Source| {
            let sides = [&contact.first, &contact.second].into_iter().zip(offsets);
            let own = sides.filter(|(f, _)| f.body == s.body);
            let nodes = own.flat_map(|(_, first)| s.nodes.iter().map(move |n| first + *n as usize));
            (s.pressure, s.set, nodes.collect())
        };
        PlacedFluid {
            factor: fluid.factor,
            sources: fluid.sources.iter().map(place).collect(),
        }
    }
}

impl ContactPlan {
    /// The most friction at a node pressed with `pressure`, MPa. For a rough
    /// face there is no bound while it is pressed.
    pub fn bound(&self, pressure: f64) -> f64 {
        let asked = match self.law {
            ContactLaw::Smooth => return 0.0,
            // Where the glue let go.
            ContactLaw::Glued(glue) => return glue.friction * pressure,
            ContactLaw::Rough if pressure > 0.0 => f64::INFINITY,
            ContactLaw::Rough => 0.0,
            ContactLaw::Friction(f) => f * pressure,
        };
        self.most.map_or(asked, |most| asked.min(most))
    }
}

/// Meets the faces; `young` are the moduli of their bodies.
pub(crate) fn plan(
    contact: &Contact,
    [first, second]: [&Patch; 2],
    offsets: [usize; 2],
    young: [f64; 2],
) -> Result<ContactPlan, CouplingError> {
    let name = &contact.name;
    if let ContactLaw::Friction(f) = contact.law {
        if !(f >= 0.0 && f.is_finite()) {
            return Err(CouplingError::BadReference(format!(
                "the friction of {name}"
            )));
        }
    }
    if contact.most.is_some_and(|m| !(m > 0.0 && m.is_finite())) {
        return Err(CouplingError::BadReference(format!(
            "the most friction of {name}"
        )));
    }
    if matches!(contact.law, ContactLaw::Glued(glue) if !glue.is_usable()) {
        return Err(CouplingError::BadReference(format!("the glue of {name}")));
    }
    if !(contact.wear.is_none_or(|w| w.is_usable())
        && contact.fluid.as_ref().is_none_or(Fluid::is_usable))
    {
        return Err(CouplingError::BadReference(format!(
            "the wear or the fluid of {name}"
        )));
    }
    let met = meet(
        first,
        second,
        reach(name, contact.max_gap, first, second)?,
        contact.follower,
    );
    if met.common.overfull(met.follower) {
        return Err(CouplingError::Ambiguous(name.clone()));
    }
    let (interface, sharp) = Interface::of(&met, &contact.normals, offsets);
    // The skin of a body goes round its edges.
    if sharp && !contact.itself {
        return Err(CouplingError::SharpFace(name.clone()));
    }
    let at = usize::from(!met.first_follows);
    let nodes = nodes(&met, &interface.sides[at], &gaps(contact, at, offsets[at]));
    if nodes.is_empty() {
        return Err(CouplingError::NotTouching(name.clone()));
    }
    let sound = |n: &ContactNode| {
        let mut weights = n.weights.iter().flat_map(|w| w.1.iter().flatten());
        n.area.is_finite() && weights.all(|w| w.is_finite())
    };
    let across = STIFF * young[0].min(young[1]) / met.follower.facet_size();
    // `min` would leave out a modulus that is no number.
    let stiff = young.iter().all(|e| *e > 0.0) && across.is_finite();
    if !(stiff && nodes.iter().all(sound)) {
        return Err(CouplingError::BadReference(format!("the faces of {name}")));
    }
    if nodes.iter().any(|n| !n.gap.is_finite()) {
        return Err(CouplingError::BadReference(format!(
            "the start gap of {name}"
        )));
    }
    Ok(ContactPlan {
        name: name.clone(),
        law: contact.law,
        most: contact.most,
        nodes,
        springs: Springs {
            across,
            along: ALONG * across,
        },
        interface,
        first_follows: met.first_follows,
        own: None,
        wear: contact.wear,
        fluid: (contact.fluid.as_ref()).map(|f| PlacedFluid::of(f, contact, offsets)),
        facets: match contact.fluid {
            Some(_) => (met.follower.faces.iter())
                .map(|f| f.nodes().to_vec())
                .collect(),
            None => Vec::new(),
        },
    })
}

/// The averages around each node of the following face, whose nodes are those
/// of `side`. The directions turn with the face from point to point: on a
/// round face an even widening must be the same for a node with a large part
/// of the face around it as for one with a small part, or the pressure would
/// jump from node to node.
fn nodes(met: &Meeting, side: &Side, gaps: &Gaps) -> Vec<ContactNode> {
    let normal = |nodes: &[usize], shape: &[f64; FACE_NODES]| {
        let sum = (nodes.iter().zip(shape)).fold([0.0; 3], |sum, (n, s)| {
            add_scaled(sum, *s, side.nodes[n].normal)
        });
        sum.map(|x| x / norm(sum))
    };
    let factors = |node: usize, nodes: &[usize], shape: &[f64; FACE_NODES]| {
        let n = normal(nodes, shape);
        let [a, b] = across(side.nodes[&node].normal).map(|t| add_scaled(t, -dot(t, n), n));
        [1.0, n[0], n[1], n[2], a[0], a[1], a[2], b[0], b[1], b[2]]
    };
    let basis = MultiplierBasis::Positive;
    let sums = sums(met.follower, met.leader, &met.common, basis, factors);
    let node = |(node, row): (usize, BTreeMap<usize, [f64; 10]>)| {
        let area = sums.areas[&node];
        let own = row.iter().filter(|r| side.nodes.contains_key(r.0));
        ContactNode {
            node,
            area,
            gap: own.map(|(n, w)| w[0] / area * gaps.of(*n)).sum(),
            weights: (row.iter())
                .map(|(n, w)| (*n, [1, 4, 7].map(|i| [0, 1, 2].map(|k| w[i + k] / area))))
                .collect(),
        }
    };
    // A node with nothing of the common area carries nothing.
    let has_area = |r: &(usize, BTreeMap<usize, [f64; 10]>)| sums.areas[&r.0] != 0.0;
    (sums.rows.into_iter().filter(has_area)).map(node).collect()
}

impl PlacedFluid {
    /// Of a source under the factors of the load sets.
    pub fn pressure(&self, source: u32, loads: &[f64]) -> f64 {
        let own = self.sources.get(source as usize);
        own.map_or(0.0, |s| s.0 * loads.get(s.1).copied().unwrap_or(0.0))
    }
}

enum Gaps<'a> {
    Even(f64),
    Each(&'a BTreeMap<u32, f64>, usize),
}

fn gaps(contact: &Contact, side: usize, offset: usize) -> Gaps<'_> {
    match &contact.start {
        Start::Closed => Gaps::Even(0.0),
        Start::Set(gap) => Gaps::Even(*gap),
        Start::Nodes(both) => Gaps::Each(&both[side], offset),
    }
}

impl Gaps<'_> {
    fn of(&self, node: usize) -> f64 {
        match self {
            Gaps::Even(gap) => *gap,
            Gaps::Each(all, offset) => {
                let own = u32::try_from(node - offset).ok();
                own.and_then(|n| all.get(&n)).copied().unwrap_or(0.0)
            }
        }
    }
}

/// Two directions across `normal`.
fn across(normal: V3) -> [V3; 2] {
    let least = (0..3).fold(0, |b, k| {
        if normal[k].abs() < normal[b].abs() {
            k
        } else {
            b
        }
    });
    let side = cross(normal, AXES[least]);
    let side = side.map(|x| x / norm(side));
    [side, cross(normal, side)]
}
