// SPDX-License-Identifier: AGPL-3.0-or-later
//! The motion that lays a mesh on the body it is a scan of
//! (docs/design/mesh-fit.md, *Best fit*).

use super::deviation::Reference;
use super::MeshInput;
use glam::DVec3;
use kangal_kernel::transform::Transform;
use kangal_mesh::best_fit::{best_fit, of_pairs, spread_over, Place, Pose};
pub use kangal_mesh::best_fit::{Fitted, Free, Options};
use kangal_voxel::threads;

/// Places of the scan that are laid on the body.
const PLACES: usize = 10_000;
/// Places of the body that tell its middle and main directions.
const OF_TARGET: usize = 4000;
const SHARE: usize = 256;

/// Where the search begins.
#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    /// All ways round are tried.
    Any,
    /// The mesh lies nearly right.
    AsItLies,
    /// Places of the mesh, and where they belong.
    Pairs(Vec<[DVec3; 2]>),
}

/// The motions of `mesh` onto `target`, the best first ([`best_fit`]). `only`:
/// the faces of a body to fit to; empty: all.
pub fn fit(
    mesh: &MeshInput,
    target: &Reference,
    only: &[usize],
    start: &Start,
    options: &Options,
) -> Result<Vec<Fitted>, &'static str> {
    let start = match start {
        Start::Any => None,
        Start::AsItLies => Some(Pose::default()),
        Start::Pairs(pairs) => {
            let (from, to): (Vec<DVec3>, Vec<DVec3>) = pairs.iter().map(|p| (p[0], p[1])).unzip();
            Some(of_pairs(&from, &to).ok_or("err_align_pairs")?)
        }
    };
    let (points, triangles) = mesh.parts();
    let places = spread_over(&points, triangles, PLACES);
    let own = target.triangles(only);
    let corners: Vec<DVec3> = own.iter().flatten().copied().collect();
    let numbers: Vec<[u32; 3]> = (0..own.len() as u32)
        .map(|k| [3 * k, 3 * k + 1, 3 * k + 2])
        .collect();
    let spread = spread_over(&corners, &numbers, OF_TARGET);
    let of_target: Vec<DVec3> = spread.iter().map(|p| p.at).collect();
    let near = |points: &[DVec3]| -> Vec<Option<Place>> {
        let share = |k: usize| {
            let end = points.len().min((k + 1) * SHARE);
            let own = points[k * SHARE..end].iter();
            own.map(|p| target.place(*p, only)).collect::<Vec<_>>()
        };
        threads::map(points.len().div_ceil(SHARE), share).concat()
    };
    let found = best_fit(&places, &of_target, &near, options, start);
    match found.is_empty() {
        true => Err("err_align_no_fit"),
        false => Ok(found),
    }
}

/// The motion of a fit.
pub fn motion(f: &Fitted) -> Option<Transform> {
    Transform::from_parts(f.pose.turn, f.pose.shift)
}
