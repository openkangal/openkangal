// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small detail of a solid (docs/design/small-detail.md): holes, rounds,
//! chamfers, letters, bosses and slivers below a size, each as the faces that
//! have to go for it to go ([`crate::defeature::remove_faces`]). The solid is
//! read, never changed.
//!
//! Holes, bosses, pockets and letters are **islands** in the graph of faces
//! (Joshi and Chang 1988): what is reached from an inner loop of a face
//! without passing another inner loop ([`island`]). Rounds and chamfers are
//! narrow faces between two others, told by how they meet them ([`strip`]).

mod bore;
mod equal;
mod island;
mod look;
mod measure;
mod radii;
mod raised;
mod stand_in;
mod strip;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_features;
#[cfg(test)]
mod tests_radii;

pub use bore::{read_bore, Bore, BoreShape};
pub use equal::{area_of, is_same};
pub use radii::{by_radius, fillets, Fillet};
pub use raised::{read_prism, Prism};
pub use stand_in::{stand_in, StandIn};
pub use strip::{read_cut, Cut};

use crate::brep::{BodyKind, FaceId, Solid};
use crate::geom::Mesh;
use look::Look;

/// What a small detail is. In the order they are listed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// Round, through or blind, with its steps, bottoms and modelled thread.
    Hole,
    /// A pocket, an opening or a sunk letter.
    Sunk,
    /// A boss, a rib on a face or a raised letter.
    Raised,
    Round,
    Chamfer,
    /// A face much narrower than the size asked for.
    Sliver,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Hole,
        Kind::Sunk,
        Kind::Raised,
        Kind::Round,
        Kind::Chamfer,
        Kind::Sliver,
    ];
}

/// One small detail.
#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    pub kind: Kind,
    /// Its faces, in order.
    pub faces: Vec<FaceId>,
    /// mm. A hole: its largest diameter. A round: its radius. A chamfer and a
    /// sliver: the width. Else the second longest side of the smallest box
    /// around it that stands on its face.
    pub size: f64,
}

/// Why faces are no feature of a kind that can be drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Odd {
    /// Faces of another form are among them.
    Shape,
    /// Steps in another order than any kind of hole, pocket or boss has.
    Steps,
    /// Another opening passes through it.
    Crossed,
    /// The axis leans by so many radians to the face it starts on.
    Leans(f64),
    /// Its walls are cones: they lean.
    Drafted,
    /// The outline lies on a curved face.
    RoundFace,
}

/// A sliver is at most this share of the size asked for wide.
pub const SLIVER: f64 = 0.05;

/// Larger than any detail, mm.
const ANY: f64 = 1e12;

/// The details of `solid` not larger than `below`, by kind and then by size.
/// `mesh`: its display mesh. A face is in one of them at most.
pub fn find(solid: &Solid, mesh: &Mesh, below: f64) -> Vec<Detail> {
    if solid.kind() != Some(BodyKind::Solid) || !below.is_finite() || below <= 0.0 {
        return Vec::new();
    }
    let look = Look::new(solid, mesh);
    let mut taken = vec![false; solid.faces.len()];
    let mut out = island::find(&look, below);
    mark(&mut taken, &out);
    for more in [strip::rounds, strip::chamfers, strip::slivers] {
        let found = more(&look, below, &taken);
        mark(&mut taken, &found);
        out.extend(found);
    }
    out.sort_by(|a, b| {
        let by_size = a.size.total_cmp(&b.size);
        a.kind
            .cmp(&b.kind)
            .then(by_size)
            .then(a.faces.cmp(&b.faces))
    });
    out
}

/// The details of any size, for features to be made of them: holes, pockets and
/// bosses by size, then rounds up to `round` and chamfers as wide; no slivers.
/// `not`: pockets and bosses that are to be looked into instead, by their faces
/// in order: what stands in them is told on its own.
pub fn find_features(solid: &Solid, mesh: &Mesh, round: f64, not: &[Vec<FaceId>]) -> Vec<Detail> {
    if solid.kind() != Some(BodyKind::Solid) {
        return Vec::new();
    }
    let look = Look::new(solid, mesh);
    let mut taken = vec![false; solid.faces.len()];
    let mut out = island::find_but(&look, ANY, not);
    out.sort_by(|a, b| {
        let is_other = |d: &Detail| d.kind != Kind::Hole;
        let by_size = a.size.total_cmp(&b.size);
        (is_other(a).cmp(&is_other(b)))
            .then(by_size)
            .then(a.faces.cmp(&b.faces))
    });
    mark(&mut taken, &out);
    for more in [strip::rounds, strip::chamfers] {
        let mut found = more(&look, round, &taken);
        mark(&mut taken, &found);
        found.sort_by(|a, b| a.size.total_cmp(&b.size).then(a.faces.cmp(&b.faces)));
        out.extend(found);
    }
    out
}

fn mark(taken: &mut [bool], found: &[Detail]) {
    for f in found.iter().flat_map(|d| &d.faces) {
        taken[*f] = true;
    }
}

/// How many edges of `solid` are shorter than a sliver is wide and border on no
/// face of `details`: they force small elements too, but go with no face.
pub fn short_edges(solid: &Solid, below: f64, details: &[Detail]) -> usize {
    let mut gone = vec![false; solid.faces.len()];
    mark(&mut gone, details);
    let mut stays = vec![true; solid.edges.len()];
    for (f, face) in solid.faces.iter().enumerate() {
        for c in face.loops.iter().flatten().filter(|_| gone[f]) {
            stays[c.edge] = false;
        }
    }
    (0..solid.edges.len())
        .filter(|&e| stays[e] && !solid.edges[e].seam)
        .filter(|&e| look::length(solid, e) < SLIVER * below)
        .count()
}
