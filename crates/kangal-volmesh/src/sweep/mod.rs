// SPDX-License-Identifier: AGPL-3.0-or-later
//! Swept meshes: bricks and wedges in layers from one face of a part to the
//! one across from it.
//!
//! | File | Holds |
//! |---|---|
//! | `way.rs` | which face can be the start, and why another cannot |
//! | `section.rs` | the start cut into squares and triangles |
//! | `ringed.rs` | rings of squares round its holes |
//! | `links.rs` | the grids of the faces between start and end |
//! | `carry.rs` | the nodes inside, carried from both ends |
//! | `build.rs` | elements, middle nodes, sets |
//!
//! Design: `docs/design/swept-mesh.md`.

mod across;
mod build;
mod carry;
mod links;
mod ringed;
mod section;
mod way;

use crate::divisions::{fractions, of_edge};
use crate::{Bias, MeshError, MeshOptions, VolumeMesh};
use kangal_geom::brep::{FaceId, Solid};
use way::Way;

/// How a body is filled with elements.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Method {
    #[default]
    Tetrahedra,
    /// Layers from face to face; a part that cannot be swept is refused.
    Swept(Sweep),
    /// Layers where they fit, else tetrahedra with the reason in the notes.
    SweptIfPossible(Sweep),
}

/// What is given of the layers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sweep {
    /// The face they start from; `None`: the largest one that will do.
    pub from: Option<FaceId>,
    /// How many; `None`: by the element size.
    pub layers: Option<usize>,
    /// Which layers are thin, seen from the start.
    pub bias: Bias,
}

impl Method {
    pub fn sweep(&self) -> Option<&Sweep> {
        match self {
            Method::Tetrahedra => None,
            Method::Swept(s) | Method::SweptIfPossible(s) => Some(s),
        }
    }
}

/// Most layers of a sweep.
pub const MOST_LAYERS: usize = 1000;

/// How many times as thick as the next a layer may be, and from where on it is said.
const MOST_GROWTH: f64 = 3.0;
const QUICK_GROWTH: f64 = 1.5;

/// The most times a layer is as thick as one beside it.
fn growth(steps: &[f64]) -> f64 {
    let thick: Vec<f64> = steps.windows(2).map(|w| w[1] - w[0]).collect();
    let each = thick.windows(2).map(|w| (w[0] / w[1]).max(w[1] / w[0]));
    each.fold(1.0, kangal_field::larger)
}

/// Why a part is not swept.
pub(crate) enum Unswept {
    /// It cannot be, in words.
    Because(String),
    Failed(MeshError),
}

impl From<MeshError> for Unswept {
    fn from(e: MeshError) -> Unswept {
        match e {
            // A section that cannot be meshed says nothing of tetrahedra.
            MeshError::Stopped | MeshError::TooManyNodes(_) => Unswept::Failed(e),
            e => Unswept::Because(e.to_string()),
        }
    }
}

fn because<T>(why: impl Into<String>) -> Result<T, Unswept> {
    Err(Unswept::Because(why.into()))
}

/// The swept mesh of `solid`.
pub(crate) fn mesh(
    solid: &Solid,
    opts: &MeshOptions,
    sweep: &Sweep,
) -> Result<VolumeMesh, Unswept> {
    let way = checked_way(solid, opts, sweep)?;
    let layers = layers(solid, opts, sweep, &way);
    let steps = fractions(layers, sweep.bias);
    let growth = growth(&steps);
    if growth > MOST_GROWTH {
        return because(format!(
            "one layer would be {growth:.1} times as thick as the next: take more layers or a \
             smaller ratio"
        ));
    }
    let section = section::mesh(solid, opts, &way)?;
    let count = section.points.len().saturating_mul(layers + 1);
    if count > opts.max_nodes {
        return Err(Unswept::Failed(MeshError::TooManyNodes(opts.max_nodes)));
    }
    let few = across::said(solid, &way, layers, &section);
    let grids = links::grids(solid, &way, &section, &steps)?;
    let nodes = carry::nodes(solid, opts, &way, &section, &grids, &steps)?;
    let mut out = build::build(solid, opts, &way, &section, &grids, nodes)?;
    out.stats.notes.extend(section.notes);
    if growth > QUICK_GROWTH {
        out.stats.notes.push(format!(
            "one layer is {growth:.1} times as thick as the next: more layers would be better"
        ));
    }
    out.stats.notes.extend(few);
    Ok(out)
}

fn checked_way(solid: &Solid, opts: &MeshOptions, sweep: &Sweep) -> Result<Way, Unswept> {
    if sweep.layers.is_some_and(|n| n == 0 || n > MOST_LAYERS) {
        return because(format!("the number of layers must be 1 to {MOST_LAYERS}"));
    }
    if !opts.layers.is_empty() {
        return because("thin layers along faces are made with tetrahedra only");
    }
    if opts.turned.is_some() {
        return because("the two cuts of a sector are meshed alike with tetrahedra only");
    }
    if opts.joined.is_set() || opts.leave_out.is_some() {
        return because("joined faces and left out details need tetrahedra");
    }
    for rings in &opts.rings {
        rings.check(solid)?;
    }
    way::find(solid, sweep.from).or_else(because)
}

/// The number of layers given, or that of the elements asked for on an edge between
/// the ends, or as many as the element size asks for along the longest of these.
fn layers(solid: &Solid, opts: &MeshOptions, sweep: &Sweep, way: &Way) -> usize {
    let on_edge = || {
        let own = way.ups().filter_map(|e| of_edge(&opts.divisions, e));
        own.map(|d| d.count.clamp(1, MOST_LAYERS)).max()
    };
    sweep.layers.or_else(on_edge).unwrap_or_else(|| {
        let longest = kangal_field::largest(way.ups().map(|e| links::length(solid, e)));
        ((longest / opts.size).round() as usize).clamp(1, MOST_LAYERS)
    })
}

/// About how many elements a sweep makes; `None` where it is not possible.
pub(crate) fn estimate(solid: &Solid, opts: &MeshOptions, sweep: &Sweep) -> Option<usize> {
    let way = checked_way(solid, opts, sweep).ok()?;
    let squares = way::area(solid, way.from) / (opts.size * opts.size);
    Some((squares.max(1.0) * layers(solid, opts, sweep, &way) as f64) as usize)
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
