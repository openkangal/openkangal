// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which edges are swept instead of cut by tools
//! (docs/design/fillet-general.md §8).
//!
//! Lines and circles are filleted with exact tools and booleans, except
//! where the tool has no surface: the ball rolling round a corner of radius
//! `R` sweeps a torus of major radius `R − r`, and from `r = R/2` on that
//! torus meets itself (a rim at radius 3 over corners of radius 5). Only the
//! outer part of it is wanted, and the sweep makes just that part, along
//! the whole tangent chain.

use super::general::{chain_of, chain_through, foot, sweep_chain, uses, Chain, GeneralError, Kind};
use super::root::RootLoop;
use super::{element, open, section, FilletError, FilletFace, Path};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::tol;

/// Whether the ball of radius `r` rolling along the circular edge `e` would
/// sweep a torus that meets itself (its centre off the edge's axis, but not
/// farther from it than `r`).
fn turns_over(solid: &Solid, e: EdgeId, r: f64) -> bool {
    let Ok(el) = element(solid, e) else {
        return false;
    };
    let Path::Arc { circle, .. } = el.path else {
        return false;
    };
    let (p, t) = el.mid();
    let centre = section(solid, &el, p, t, r, super::DEPTHS[0]).c;
    let out = (p - circle.center).normalize();
    // On the edge's side of the axis: past it the ball no longer fits.
    let away = (centre - circle.center).dot(out);
    away > tol::LINEAR && away <= r + tol::LINEAR
}

/// The chain to sweep through the line or circle `e`, when a fillet of
/// radius `r` along it needs one: some arc of it turns over, or a face
/// beside it is one no tool can follow (a spline wall). `None`: tools, also
/// where the chain goes on along edges not in `picked`.
pub(super) fn swept_instead(solid: &Solid, e: EdgeId, r: f64, picked: &[EdgeId]) -> Option<Chain> {
    let chain = through(solid, e).ok()?;
    let whole = chain.edges.iter().all(|g| picked.contains(g));
    let needed = element(solid, e).is_err() || chain.edges.iter().any(|&g| turns_over(solid, g, r));
    (whole && needed).then_some(chain)
}

/// Whether the loop `lp` is one the root sweep can fillet: material is added
/// all along it. Another loop (the top edges of a pad, the edges round an
/// earlier fillet) is not worth picking whole.
pub(crate) fn adds_material(solid: &Solid, lp: &RootLoop) -> bool {
    lp.edges().iter().all(|&e| {
        let edge = &solid.edges[e];
        let t = 0.5 * (edge.t0 + edge.t1);
        let (p, d) = (edge.eval(t), edge.curve.d1(t));
        let [(a, backwards), (b, _)] = uses(solid, e)[..] else {
            return false;
        };
        let (na, nb) = (foot(&solid.faces[a], p).1, foot(&solid.faces[b], p).1);
        let turn = na.cross(d).dot(nb) * if backwards { -1.0 } else { 1.0 };
        // Where the faces are tangent (beside an earlier fillet) nothing is
        // added; the sign there is chance.
        turn > 1e-6 * d.length()
    })
}

/// The tangent chain through `e`: closed, or open with a face closing each
/// end.
pub(crate) fn through(solid: &Solid, e: EdgeId) -> Result<Chain, &'static str> {
    chain_of(solid, e).or_else(|_| {
        let chain = chain_through(solid, e, true)?;
        open::closes(solid, &chain)?;
        Ok(chain)
    })
}

/// Whether an edge of `picked` outside the open `chain` ends where it does.
pub(crate) fn is_met(solid: &Solid, chain: &Chain, picked: &[EdgeId]) -> bool {
    let ends = [0, chain.edges.len()].map(|n| chain.vertex(solid, n));
    !chain.closed
        && picked.iter().any(|&e| {
            let edge = &solid.edges[e];
            !chain.edges.contains(&e) && (ends.contains(&edge.start) || ends.contains(&edge.end))
        })
}

/// Why a swept edge and others that meet it are not made together.
pub(crate) const MET: &str = "other selected edges meet this free-form edge at its ends: round the edges standing there first, so that the selected ones run on smoothly, or select this edge alone";

/// The refusal of the free-form edge `e` for [`MET`]; when the edges it meets
/// are its own loop over tangent faces, that is the reason to name.
pub(super) fn met_at_its_ends(solid: &Solid, e: EdgeId) -> FilletError {
    FilletError::Unsupported {
        edge: e,
        faces: solid.edge_faces(e),
        what: if super::general::smooth_junction(solid, e) {
            super::general::SMOOTH_JUNCTION
        } else {
            MET
        },
    }
}

/// The fillet or chamfer `kind` of `chain`; the new solid and its new face.
pub(crate) fn sweep(
    solid: &Solid,
    chain: &Chain,
    kind: Kind,
) -> Result<(Solid, FaceId), GeneralError> {
    if chain.closed {
        sweep_chain(solid, chain, kind).map(|(s, f, _)| (s, f))
    } else {
        open::sweep_open(solid, chain, kind, None)
    }
}

/// Why a sweep along the edges starting with `edge`, between the input faces
/// `faces`, was refused, in the terms of the input: `made` says what the
/// faces of the solid it ran on are.
pub(super) fn refused(
    e: GeneralError,
    edge: EdgeId,
    faces: Vec<FaceId>,
    made: &[FilletFace],
) -> FilletError {
    let input = |f: FaceId| match made.get(f) {
        Some(FilletFace::Input { face, .. }) => *face,
        _ => f,
    };
    match e {
        GeneralError::Unsupported(what) => FilletError::Unsupported { edge, faces, what },
        GeneralError::DoesNotFit(f) => FilletError::DoesNotFit {
            faces: f.into_iter().map(input).collect(),
        },
        GeneralError::Invalid(d) => FilletError::InvalidResult(d),
    }
}
