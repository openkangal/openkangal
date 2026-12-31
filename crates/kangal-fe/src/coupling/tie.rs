// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two faces tied to each other: bonded, or sliding without gap. Turns the
//! node rows of `weights.rs` into equations between displacements and
//! keeps them apart from supports on the same nodes.
//! Design: `docs/design/mesh-connections.md`.

use super::equations::ConstraintSet;
use super::error::CouplingError;
use super::interface::{Interface, NodeNormals};
use super::model::Model;
use super::surface::Patch;
use super::turned::{at_their_places, directions as turned, Term};
use super::vec3::{dot, norm, AXES, V3};
use super::weights::{common_area, mortar, points, Common, TieMethod, TieWeights};
use crate::slide::orthogonal;
use std::collections::{BTreeMap, BTreeSet};

/// A named side set of a body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceRef {
    pub body: usize,
    pub set: String,
}

impl FaceRef {
    pub fn new(body: usize, set: impl Into<String>) -> Self {
        FaceRef {
            body,
            set: set.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TieKind {
    /// The faces move together.
    Bonded,
    /// They move together along the normal only and slide freely.
    Sliding,
}

/// Which face follows the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Follower {
    /// The one that lies completely on the other, else the finer one.
    #[default]
    Auto,
    First,
    Second,
}

/// A connection of two faces that lie on each other.
#[derive(Clone, Debug)]
pub struct Tie {
    pub name: String,
    pub first: FaceRef,
    pub second: FaceRef,
    pub kind: TieKind,
    pub method: TieMethod,
    pub follower: Follower,
    /// Parts of the faces further apart are not tied. `None`: a tenth of
    /// the element size on the face.
    pub max_gap: Option<f64>,
    /// The normals of the two faces at their nodes where they are known
    /// better than the elements show them.
    pub normals: [NodeNormals; 2],
}

impl Tie {
    pub fn new(name: impl Into<String>, first: FaceRef, second: FaceRef, kind: TieKind) -> Self {
        Tie {
            name: name.into(),
            first,
            second,
            kind,
            method: TieMethod::default(),
            follower: Follower::default(),
            max_gap: None,
            normals: Default::default(),
        }
    }
}

/// How well the two faces of a tie met.
#[derive(Clone, Debug, PartialEq)]
pub struct TieReport {
    pub name: String,
    /// The common area; zero for the point method.
    pub area: f64,
    /// Common area over the area of each face.
    pub first_share: f64,
    pub second_share: f64,
    /// Largest gap (or overlap) that was tied over.
    pub gap: f64,
    /// How far nodes were moved to close it (all ties together).
    pub moved: f64,
    /// Points on elements with badly bent edges whose place in the element was
    /// not found, where true places are asked for: the tie is less exact there.
    pub unsettled: usize,
}

/// Directions along which nodes are held by something else already, unit
/// vectors at right angles, by node number.
pub(crate) type Held = BTreeMap<usize, Vec<V3>>;

/// A tie worked out on the meshes.
pub(crate) struct TiePlan {
    pub weights: TieWeights,
    /// At the nodes of both faces, out of the following body.
    normals: BTreeMap<usize, V3>,
    /// The side of the interface that follows.
    following: usize,
    pub report: TieReport,
    pub interface: Interface,
}

/// The distance up to which two faces belong together when none is asked for:
/// a tenth of the element size.
pub(crate) fn reach(
    name: &str,
    asked: Option<f64>,
    first: &Patch,
    second: &Patch,
) -> Result<f64, CouplingError> {
    let size = first.facet_size().min(second.facet_size());
    let gap = asked.unwrap_or(0.1 * size);
    if gap >= 0.0 && gap.is_finite() {
        Ok(gap)
    } else {
        Err(CouplingError::BadReference(format!(
            "the largest gap of {name}"
        )))
    }
}

impl Model {
    /// The area two faces have in common up to the distance `max_gap` (as in
    /// [`Tie::max_gap`]), as a part of the smaller one.
    pub fn common_share(
        &self,
        first: &FaceRef,
        second: &FaceRef,
        max_gap: Option<f64>,
    ) -> Result<f64, CouplingError> {
        let (a, b) = (self.patch(first, 0)?, self.patch(second, 0)?);
        let common = common_area(&a, &b, reach("the joint", max_gap, &a, &b)?);
        Ok(common.area / a.area.min(b.area))
    }
}

/// Two faces seen from the one that follows.
pub(crate) struct Meeting<'a> {
    pub follower: &'a Patch,
    pub leader: &'a Patch,
    pub common: Common,
    pub first_follows: bool,
    /// Common area over the area of the first and of the second face.
    pub shares: [f64; 2],
}

/// Lays the two faces over each other and chooses the one that follows.
pub(crate) fn meet<'a>(
    first: &'a Patch,
    second: &'a Patch,
    gap: f64,
    follower: Follower,
) -> Meeting<'a> {
    let common = common_area(first, second, gap);
    let shares = [common.area / first.area, common.area / second.area];
    let first_follows = match follower {
        Follower::First => true,
        Follower::Second => false,
        Follower::Auto => {
            let whole = shares.map(|s| s > 0.999);
            if whole[0] == whole[1] {
                first.face_size() <= second.face_size()
            } else {
                whole[0]
            }
        }
    };
    if first_follows {
        return Meeting {
            follower: first,
            leader: second,
            common,
            first_follows,
            shares,
        };
    }
    Meeting {
        follower: second,
        leader: first,
        common: common_area(second, first, gap),
        first_follows,
        shares,
    }
}

impl TiePlan {
    /// The direction of each term in the row of `node` when the faces slide;
    /// `None`: the normal at the node for all.
    fn turned(&self, node: usize, place: &dyn Fn(usize) -> V3) -> Option<Vec<V3>> {
        let row = &self.weights.rows[&node];
        let own = row.iter().position(|t| t.0 == node)?;
        let term = |&(i, factor): &(usize, f64)| {
            let normal = *self.normals.get(&i)?;
            Some(Term {
                factor,
                place: place(i),
                normal,
                follows: self.interface.sides[self.following].nodes.contains_key(&i),
            })
        };
        let terms: Option<Vec<Term>> = row.iter().map(term).collect();
        turned(&terms?, own)
    }
}

/// Meets the two faces. The result does not depend on supports.
pub(crate) fn plan(
    tie: &Tie,
    [first, second]: [&Patch; 2],
    offsets: [usize; 2],
) -> Result<TiePlan, CouplingError> {
    let gap = reach(&tie.name, tie.max_gap, first, second)?;
    let met = meet(first, second, gap, tie.follower);
    let weights = match tie.method {
        TieMethod::Points => points(met.follower, met.leader, gap),
        TieMethod::Mortar if met.common.overfull(met.follower) => {
            return Err(CouplingError::Ambiguous(tie.name.clone()));
        }
        TieMethod::Mortar => mortar(met.follower, met.leader, &met.common),
    };
    if weights.rows.is_empty() {
        return Err(CouplingError::NotTouching(tie.name.clone()));
    }
    let (interface, sharp) = Interface::of(&met, &tie.normals, offsets);
    if sharp && tie.kind == TieKind::Sliding {
        return Err(CouplingError::SharpFace(tie.name.clone()));
    }
    let report = TieReport {
        name: tie.name.clone(),
        area: weights.common,
        first_share: met.shares[0],
        second_share: met.shares[1],
        gap: weights.gap,
        moved: 0.0,
        unsettled: met.common.unsettled,
    };
    let following = usize::from(!met.first_follows);
    let (side, other) = (&interface.sides[following], &interface.sides[1 - following]);
    let mut normals: BTreeMap<usize, V3> =
        (other.nodes.iter().map(|(n, s)| (*n, s.normal.map(|x| -x)))).collect();
    normals.extend(side.nodes.iter().map(|(n, s)| (*n, s.normal)));
    let normals = at_their_places(&weights.rows, &normals);
    Ok(TiePlan {
        weights,
        normals,
        following,
        report,
        interface,
    })
}

/// Positions that satisfy the rows of all ties: a small gap, or two
/// different polygons of one curved face, would otherwise strain a body
/// that only turns. Returns the largest movement per tie.
pub(crate) fn close_gaps(plans: &mut [TiePlan], nodes: &mut [V3]) -> Result<(), CouplingError> {
    let open = plans.iter().any(|p| {
        p.weights.rows.values().any(|row| {
            let mut off = [0.0; 3];
            let mut size = 0.0f64;
            for &(i, c) in row {
                for k in 0..3 {
                    off[k] += c * nodes[i][k];
                    size = size.max((c * nodes[i][k]).abs());
                }
            }
            norm(off) > 1e-12 * size
        })
    });
    if !open {
        return Ok(());
    }
    let mut set = ConstraintSet::default();
    for p in plans.iter() {
        let group = set.group(p.report.name.clone());
        for (&node, row) in &p.weights.rows {
            set.relate(group, row.clone(), 0.0, vec![node]);
        }
    }
    let transform = set.resolve(nodes.len(), &|i| format!("node {i}"))?;
    let before = nodes.to_vec();
    for k in 0..3 {
        let q: Vec<f64> = transform.free.iter().map(|&i| before[i][k]).collect();
        for (p, x) in nodes.iter_mut().zip(transform.expand(&q)) {
            p[k] = x;
        }
    }
    for p in plans {
        p.report.moved = p
            .weights
            .rows
            .keys()
            .map(|&n| norm(super::vec3::sub(nodes[n], before[n])))
            .fold(0.0, f64::max);
    }
    Ok(())
}

/// One equation: the row of `node` along `along`, and parts of the rows
/// of neighbours: `(node, along, share)`.
struct Mix {
    node: usize,
    along: V3,
    parts: Vec<(usize, V3, f64)>,
}

/// Adds the equations of a tie to `set` (freedom `3 node + k`) and marks
/// the nodes of the following face as held.
///
/// Where a support holds a node already, an own row would only bind the
/// other face to that node and stiffen the rim. The row is added to those
/// of the free neighbours instead; the sum of all rows stays. `place` tells
/// where the nodes lie, with gaps closed.
pub(crate) fn add_equations(
    plan: &TiePlan,
    kind: TieKind,
    set: &mut ConstraintSet,
    group: u32,
    held: &mut Held,
    place: &dyn Fn(usize) -> V3,
) {
    let rows = &plan.weights.rows;
    let none: Vec<V3> = Vec::new();
    let holds = |node: usize, along: V3| -> f64 {
        let list = held.get(&node).unwrap_or(&none);
        list.iter().map(|h| dot(*h, along).powi(2)).sum()
    };
    // The directions a node ties along.
    let directions = |node: usize| -> Vec<V3> {
        if kind == TieKind::Sliding {
            return vec![plan.normals[&node]];
        }
        let mut list = held.get(&node).cloned().unwrap_or_default();
        if list.is_empty() {
            return AXES.to_vec();
        }
        for a in AXES {
            if list.len() < 3 {
                list.extend(orthogonal(a, &list));
            }
        }
        list
    };
    let mut own: BTreeMap<usize, Vec<Mix>> = BTreeMap::new();
    let mut moved: Vec<(usize, usize, V3, f64)> = Vec::new();
    for &node in rows.keys() {
        for along in directions(node) {
            let mut into: Vec<usize> = Vec::new();
            if holds(node, along) > 0.99 {
                let near = plan.weights.neighbours.get(&node);
                into.extend(near.into_iter().flatten().copied().filter(|n| {
                    let theirs = match kind {
                        TieKind::Bonded => along,
                        TieKind::Sliding => plan.normals[n],
                    };
                    rows.contains_key(n) && holds(*n, theirs) < 1e-6
                }));
            }
            let share = 1.0 / into.len().max(1) as f64;
            for &n in &into {
                moved.push((n, node, along, share));
            }
            if into.is_empty() {
                own.entry(node).or_default().push(Mix {
                    node,
                    along,
                    parts: Vec::new(),
                });
            }
        }
    }
    for (to, from, along, share) in moved {
        for mix in own.get_mut(&to).into_iter().flatten() {
            let part = match kind {
                TieKind::Bonded => share * dot(mix.along, along),
                TieKind::Sliding => share,
            };
            if part != 0.0 {
                mix.parts.push((from, along, part));
            }
        }
    }
    for mix in own.values().flatten() {
        let mut terms: BTreeMap<usize, f64> = BTreeMap::new();
        let mut add = |node: usize, along: V3, share: f64| {
            let turned = match kind {
                TieKind::Bonded => None,
                TieKind::Sliding => plan.turned(node, place),
            };
            for (at, &(i, c)) in rows[&node].iter().enumerate() {
                let along = turned.as_ref().map_or(along, |t| t[at]);
                for k in 0..3 {
                    if along[k] != 0.0 {
                        *terms.entry(3 * i + k).or_insert(0.0) += share * c * along[k];
                    }
                }
            }
        };
        add(mix.node, mix.along, 1.0);
        for &(node, along, share) in &mix.parts {
            add(node, along, share);
        }
        let prefer = (0..3).map(|k| 3 * mix.node + k).collect();
        set.relate(group, terms.into_iter().collect(), 0.0, prefer);
    }
    let tied: BTreeSet<usize> = rows.keys().copied().collect();
    for node in tied {
        let list = held.entry(node).or_default();
        match kind {
            TieKind::Bonded => *list = AXES.to_vec(),
            TieKind::Sliding => {
                let more = orthogonal(plan.normals[&node], list);
                list.extend(more);
            }
        }
    }
}
