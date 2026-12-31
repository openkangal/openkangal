// SPDX-License-Identifier: AGPL-3.0-or-later
//! How wrong is a solution, where, and what to do about it: an error
//! estimate by recovery, the element sizes that reach a wanted error, and a
//! driver that refines until a target is met.
//!
//! Nothing here knows what is being solved. A *flux* is the quantity whose
//! jumps between elements show the error: stress for solids, heat flux for
//! conduction. Its *dual* gives the energy density it carries (stress times
//! strain, heat flux squared over conductivity).
//!
//! | File | Holds |
//! |---|---|
//! | `shape.rs` | shape functions, sample points, quadrature |
//! | `flux.rs` | the raw flux at the sample points of the elements |
//! | `fit.rs`, `recover.rs` | the recovered flux: polynomial fits over patches |
//! | `estimate.rs` | error per element and overall |
//! | `averaged.rs` | the same for bricks, wedges and pyramids |
//! | `sizes.rs` | wanted element sizes for a target error |
//! | `trend.rs` | does a watched value settle, and at what |
//! | `converge.rs` | solve, estimate, remesh, stop |
//! | `skin_edges.rs`, `sharp.rs` | why a value may grow without limit at a place |
//! | `peak.rs` | is one peak real: a value followed at its place |
//!
//! Design: `docs/design/error-estimate.md`.

mod averaged;
mod converge;
mod estimate;
mod fit;
mod flux;
mod peak;
mod recover;
mod shape;
mod sharp;
mod sizes;
mod skin_edges;
mod trend;

#[cfg(test)]
mod converge_tests;
#[cfg(test)]
mod estimate_tests;
#[cfg(test)]
mod peak_tests;
#[cfg(test)]
mod sharp_tests;
#[cfg(test)]
mod sizes_tests;

pub use averaged::estimate_averaged;
pub use converge::{converge, Finished, Limits, Outcome, Reading, Step, Stop};
pub use estimate::{estimate, ErrorEstimate};
pub use flux::{gradient_flux, stress_energy, stress_flux, Flux, Sample};
pub use peak::{judge_peak, Peak};
pub use recover::{average_flux, recover_flux, Recovered};
pub use sharp::{causes_at, inner_corners, segment_distance, Cause, InnerCorner, SHARP_TURN};
pub use sizes::{plan_parts, plan_sizes, PartToSize, SizeLimits, SizePlan, SizeSource};
pub use skin_edges::{skin_edges, SkinEdge, SkinFace};
pub use trend::{behaviour, extrapolate, Behaviour, Extrapolation, Watched};

use kangal_field::{ElementBlock, ElementType, Mesh};

/// Most components a flux can have (a symmetric tensor).
pub const MAX_COMPONENTS: usize = 6;

/// Why no estimate can be given.
#[derive(Clone, Debug, PartialEq)]
pub enum EstimateError {
    /// Only one block of Tet4 or Tet10 elements is handled.
    Unsupported,
    /// The element is inverted or flat.
    BadElement(usize),
    /// The named input does not fit the mesh.
    WrongSize(&'static str),
    /// A value of the element is not a number.
    NotFinite(usize),
    /// The named setting has no usable value.
    BadSetting(&'static str),
    /// The caller asked to stop.
    Stopped,
}

impl std::fmt::Display for EstimateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EstimateError::Unsupported => {
                write!(f, "the error estimate needs one block of tetrahedra")
            }
            EstimateError::BadElement(e) => write!(f, "element {e} is inverted or flat"),
            EstimateError::WrongSize(what) => write!(f, "{what} do not fit the mesh"),
            EstimateError::NotFinite(e) => write!(f, "element {e} has a value that is no number"),
            EstimateError::BadSetting(what) => write!(f, "{what} is out of range"),
            EstimateError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for EstimateError {}

/// The one block of tetrahedra, with its references checked.
fn tet_block(mesh: &Mesh) -> Result<&ElementBlock, EstimateError> {
    match mesh.blocks.as_slice() {
        [b] if matches!(b.ty, ElementType::Tet4 | ElementType::Tet10) && !b.is_empty() => {
            if b.conn.iter().any(|&n| n as usize >= mesh.nodes.len()) {
                return Err(EstimateError::WrongSize("the nodes of the elements"));
            }
            Ok(b)
        }
        _ => Err(EstimateError::Unsupported),
    }
}

/// The region of an element; no regions given means one region.
fn region_of(regions: &[u32], e: usize) -> u32 {
    regions.get(e).copied().unwrap_or(0)
}

fn check_regions(regions: &[u32], elements: usize) -> Result<(), EstimateError> {
    if regions.is_empty() || regions.len() == elements {
        Ok(())
    } else {
        Err(EstimateError::WrongSize("the regions"))
    }
}

/// Mean edge length of the straight tetrahedron on the corners of `conn`:
/// what a mesher calls the element size.
fn element_size(nodes: &[[f64; 3]], conn: &[u32]) -> f64 {
    let sum: f64 = kangal_field::TET_EDGES
        .iter()
        .map(|&(a, b)| distance(nodes[conn[a] as usize], nodes[conn[b] as usize]))
        .sum();
    sum / 6.0
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}
