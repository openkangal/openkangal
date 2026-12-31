// SPDX-License-Identifier: AGPL-3.0-or-later
//! The two cut faces of a sector of a wheel, whose meshes need not match, as
//! equations between their nodes: equal averages over the common area, as a
//! tie has them. A node that follows the point under it instead leaves forces
//! at single points of the other face, and the stress there is wrong.
//! Design: `docs/design/loaded-states.md`, "Wheels".

use super::equations::{ConstraintSet, Equation};
use super::error::CouplingError;
use super::surface::Patch;
use super::tie::{add_equations, plan, FaceRef, Follower, Held, Tie, TieKind};
use super::vec3::V3;
use kangal_field::Mesh;

/// The turned face may be this part of a facet away from the other: chords of
/// curved faces do not lie on each other.
const APART: f64 = 0.25;

/// `Σ c u = 0` between the nodes of the face `high` and those of `low`, turned
/// by one sector to `turned` (the places of all nodes). Freedom `3 n + k` is
/// that of node `n`; after those of all nodes come the same again, for the
/// nodes moving with the turned sector. `held`: what supports hold, of both.
///
/// The finer face follows: a coarse one that follows holds the nodes of the
/// finer one between its own less well.
pub(crate) fn cut_equations(
    mesh: &Mesh,
    [low, high]: [&[String]; 2],
    turned: Vec<V3>,
    mut held: Held,
) -> Result<Vec<Equation>, CouplingError> {
    let count = mesh.nodes.len();
    let image = Mesh {
        nodes: turned,
        ..mesh.clone()
    };
    let faces = (
        Patch::of_sets(mesh, high, 0),
        Patch::of_sets(&image, low, count),
    );
    let (Some(high), Some(low)) = faces else {
        return Err(CouplingError::BadReference(
            "the element faces on the cuts of the sector".into(),
        ));
    };
    let (high, low) = (high.with_true_places(), low.with_true_places());
    let whole = || FaceRef::new(0, "");
    let mut tie = Tie::new("Cut faces", whole(), whole(), TieKind::Bonded);
    tie.follower = Follower::Auto;
    tie.max_gap = Some(APART * high.facet_size());
    let plan = plan(&tie, [&high, &low], [0, count])?;
    if plan.report.unsettled > 0 {
        return Err(CouplingError::BadReference(format!(
            "elements with badly bent edges at the cuts of the sector ({} places; a finer mesh \
             there helps)",
            plan.report.unsettled
        )));
    }
    let mut set = ConstraintSet::default();
    let group = set.group("Cut faces");
    let place = |n: usize| match n < count {
        true => mesh.nodes[n],
        false => image.nodes[n - count],
    };
    add_equations(&plan, tie.kind, &mut set, group, &mut held, &place);
    Ok(set.equations)
}
