// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet that starts somewhere and ends where it first meets a limiting
//! surface (docs/design/gsd-offset-extrapolate-blend.md §2): made too long,
//! it is cut there, and of what lies on the near side only the piece that
//! holds the start stays, not one behind a second wall of the limit.

use crate::boolean::split::{side_of, split, SplitError};
use crate::brep::{FaceId, Solid};
use crate::tol;
use glam::DVec3;

/// `sheet` up to the sheet `limit`, seen from its points `start`, and the
/// face of `sheet` every face is a part of. A limit that leaves one of the
/// points `far` of the other end hanging on ends beside the sheet
/// ([`SplitError::NotThrough`]).
pub fn cut_off(
    sheet: &Solid,
    limit: &Solid,
    start: &[DVec3],
    far: &[DVec3],
) -> Result<(Solid, Vec<FaceId>), SplitError> {
    let near = start
        .iter()
        .find_map(|&p| side_of(limit, p))
        .ok_or(SplitError::Undecided)?;
    let made = split(sheet, limit, near)?;
    let from = |f: usize| made.history.faces[f].source.face;
    let mut kept: Vec<FaceId> = (made.body.shells.iter())
        .filter(|shell| holds(&made.body, &shell.faces, start))
        .flat_map(|shell| &shell.faces)
        .copied()
        .collect();
    if holds(&made.body, &kept, far) {
        return Err(SplitError::NotThrough);
    }
    if kept.is_empty() {
        return Err(SplitError::Empty);
    }
    if kept.len() == made.body.faces.len() {
        let sources = (0..kept.len()).map(from).collect();
        return Ok((made.body, sources));
    }
    kept.sort_unstable();
    let part = crate::body::extract_faces(&made.body, &kept).map_err(|_| SplitError::Undecided)?;
    let sources = part.faces.iter().map(|&f| from(f)).collect();
    Ok((part.sheet, sources))
}

/// Does an edge of these faces run through one of the points?
fn holds(sheet: &Solid, faces: &[FaceId], points: &[DVec3]) -> bool {
    let edges = faces
        .iter()
        .flat_map(|&f| sheet.faces[f].loops.iter().flatten());
    edges.into_iter().any(|ce| {
        let e = &sheet.edges[ce.edge];
        points.iter().any(|&p| {
            let t = e.curve.project_in(p, e.t0, e.t1);
            e.eval(t).distance(p) <= 10.0 * tol::LINEAR
        })
    })
}
