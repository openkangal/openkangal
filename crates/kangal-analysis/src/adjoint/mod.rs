// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a result of a case of one solid changes wherever its surface moves
//! (docs/design/adjoint.md): the cases as they are computed here, and the
//! terms of `kangal_fe::adjoint` and `kangal_heat::adjoint`. What is not followed
//! is refused in words.

mod acting;
mod heat;
mod joined;
mod reshape;
mod statics;
mod told;
mod tone;

pub use crate::structure::alone;
pub use heat::{follow_heat, HeatedBy, Warmth};
pub use joined::follow_joined;
pub use reshape::{reshape, Aim, Ended, Moved, Reshape, Round};
pub use statics::follow;
pub use told::Followed;
pub use tone::follow_frequency;

use crate::compute::condition_error;
use crate::supports::face_of_set;
use crate::AnalysisError;
use glam::DVec3;
use kangal_fe::adjoint::{on_skin, FaceSides};
use kangal_field::{Mesh, Sensitivity};

fn refuse(why: &str) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

fn side_sets(mesh: &Mesh) -> FaceSides {
    let own = |(name, sides): (&String, &Vec<_>)| Some((face_of_set(name)? as u32, sides.clone()));
    mesh.side_sets.iter().filter_map(own).collect()
}

/// What the nodes say, on the faces of the solid; those in `held` do not
/// move, and the nodes in `still`, which stand for a place, do not go along
/// them. The rest of the answer is for the caller to fill in.
fn on_faces(
    mesh: &Mesh,
    by_place: Vec<[f64; 3]>,
    held: Vec<u32>,
    still: &[u32],
    stopped: fn() -> bool,
) -> Result<Sensitivity, AnalysisError> {
    let on = on_skin(mesh, by_place, &side_sets(mesh), &held, still, &stopped);
    let on = on.map_err(condition_error)?;
    Ok(Sensitivity {
        pieces: on.0,
        raw: on.1,
        held: held.into_iter().map(|f| (0, f)).collect(),
        ..Sensitivity::default()
    })
}

fn add_all(sum: &mut [[f64; 3]], more: &[[f64; 3]]) {
    for (sum, more) in sum.iter_mut().zip(more) {
        (0..3).for_each(|k| sum[k] += more[k]);
    }
}

/// The node nearest to `asked`; without a place the one with the most of
/// `size`.
fn node_at(
    mesh: &Mesh,
    asked: Option<DVec3>,
    size: impl Fn(usize) -> f64,
) -> Result<usize, AnalysisError> {
    let far = |n: &usize| match asked {
        Some(p) => (DVec3::from(mesh.nodes[*n]) - p).length(),
        None => -size(*n),
    };
    let all = 0..mesh.nodes.len();
    // In the order of `total_cmp` what is no number would be the least.
    if all.clone().any(|n| !far(&n).is_finite()) {
        return Err(refuse("the result is not a number everywhere"));
    }
    let nearest = all.min_by(|a, b| far(a).total_cmp(&far(b)));
    nearest.ok_or_else(|| refuse("the mesh is empty"))
}

/// How far a mean may be from the largest value before its change is no more
/// than an estimate.
const CLOSE: f64 = 0.2;

/// What it means that a mean, `part` of the largest value, was followed.
fn of_the_mean(what: &str, part: f64) -> String {
    let meaning = match (part - 1.0).abs() <= CLOSE {
        true => {
            "so take the way to go as right and the amount as close; a change that is small for \
             so high a value may be off by more"
        }
        false => {
            "so take the way to go as right, but the amount as an estimate only, and compute \
             again after a small step"
        }
    };
    format!(
        "The {what} jumps from place to place, so a mean over the volume that weighs the highest \
         values most was followed. It is {:.0} % of the {what}, {meaning}.",
        100.0 * part
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_found_in_a_mesh_with_numbers_only() {
        let mesh = |count: usize| Mesh {
            nodes: (0..count).map(|k| [k as f64, 0.0, 0.0]).collect(),
            ..Mesh::default()
        };
        let sizes = [1.0, 4.0, 2.0];
        let most = node_at(&mesh(3), None, |n| sizes[n]);
        assert_eq!(most.ok(), Some(1));
        let near = node_at(&mesh(3), Some(DVec3::X * 1.8), |n| sizes[n]);
        assert_eq!(near.ok(), Some(2));
        assert!(node_at(&mesh(0), None, |n| sizes[n]).is_err());
        for odd in [f64::NAN, -f64::NAN, f64::INFINITY] {
            let sizes = [1.0, odd, 2.0];
            assert!(node_at(&mesh(3), None, |n| sizes[n]).is_err());
        }
    }
}
