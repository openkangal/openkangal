// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet sewn on by its border alone (docs/design/sew-surface.md, "By the
//! border").
//!
//! The border of the sheet is cut into the skin of the solid, whatever faces
//! it runs over. What it leaves are parts on its two sides, and with the sheet
//! each side closes a solid of its own. Which one is meant follows from the
//! border: the side made only of pieces of the faces it runs over is the patch
//! the sheet takes the place of. Where both or none are such patches (a plane
//! through a shaft), a sheet outside adds, and any other keeps the side asked
//! for. The sheet itself may lie on both sides of the skin: it then adds in one
//! place and removes in another.

use super::{volume, SewError, Sewn, ON_FACE};
use crate::boolean::split::{plane_cutter, split, Keep, SplitError};
use crate::boolean::{FaceOrigin, FaceRef, History, Operand};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::check::check_solid_deep;
use crate::gsd_ops::curve_cutter;
use crate::gsd_wire::corner::chains;
use crate::sew::{disassemble, join, JoinOptions};
use crate::surface_solid::close;
use crate::tol;
use crate::wireframe::Piece;
use glam::DVec3;

/// How near an edge of a part runs to the border it was cut along (mm).
const BESIDE: f64 = 10.0 * ON_FACE;

/// A part of the solid's skin: for every face the one of the solid it lies on,
/// and whether it is only a piece of it.
struct Part {
    sheet: Solid,
    from: Vec<(FaceId, bool)>,
}

/// `solid` with `sheet` in place of the part of its skin the border of the
/// sheet cuts out. `outside`: no point of the sheet lies in the solid.
pub(super) fn by_border(
    solid: &Solid,
    sheet: &Solid,
    keep: Keep,
    outside: bool,
) -> Result<Sewn, SewError> {
    let skin = solid.clone().into_sheet();
    let mut parts = vec![Part {
        from: (0..skin.faces.len()).map(|f| (f, false)).collect(),
        sheet: skin.clone(),
    }];
    for cutter in cutters(solid, &skin, sheet)? {
        let mut next = Vec::new();
        for part in parts {
            next.extend(halves(part, &cutter)?);
        }
        parts = next;
    }
    let side = sides(&parts, sheet).ok_or(SewError::NotParted)?;
    let of = |k: usize| -> Vec<&Part> {
        let there = parts.iter().zip(&side).filter(|(_, s)| **s == k);
        there.map(|(p, _)| p).collect()
    };
    let patch = [0, 1].map(|k| of(k).iter().all(|p| p.from.iter().all(|x| x.1)));
    let before = volume(solid);
    let made = match patch {
        [true, false] => closed(sheet, &of(1))?,
        [false, true] => closed(sheet, &of(0))?,
        _ => {
            let both = [closed(sheet, &of(0))?, closed(sheet, &of(1))?];
            let [a, b] = both;
            let first = if outside {
                volume(&a.solid) > volume(&b.solid)
            } else {
                // The sheet faces out of the material: with its own normal
                // when the back is kept.
                a.turned == (keep == Keep::Front)
            };
            if first {
                a
            } else {
                b
            }
        }
    };
    let after = volume(&made.solid);
    if (after - before).abs() <= 1e-9 * before.abs().max(1.0) || (outside && after < before) {
        return Err(SewError::Empty);
    }
    Ok(Sewn {
        solid: made.solid,
        history: History {
            faces: made.faces,
            edges: Vec::new(),
        },
        added: after > before,
    })
}

/// What cuts the skin along the border of `sheet`: the plane of a flat one,
/// else a ribbon along every run of the border.
fn cutters(solid: &Solid, skin: &Solid, sheet: &Solid) -> Result<Vec<Solid>, SewError> {
    let border = sheet.free_edges();
    if let Some(plane) = sheet.faces[0].plane() {
        let n = plane.normal().normalize();
        let on = |p: DVec3| (p - plane.origin).dot(n).abs() <= 10.0 * tol::LINEAR;
        let flat = sheet.faces.iter().all(|f| f.plane().is_some());
        if flat && super::boundary_points(sheet).into_iter().all(on) {
            let cutter = plane_cutter(plane.origin, n, solid).ok_or(SewError::NotParted)?;
            return Ok(vec![cutter]);
        }
    }
    let pieces: Vec<Piece> = (border.iter())
        .map(|&e| {
            (
                sheet.edges[e].curve.clone(),
                [sheet.edges[e].t0, sheet.edges[e].t1],
            )
        })
        .collect();
    (chains(&pieces).iter())
        .map(|run| curve_cutter(skin, run, false).map_err(SewError::Border))
        .collect()
}

/// The connected parts `cutter` leaves of `part`; one it does not meet stays
/// whole.
fn halves(part: Part, cutter: &Solid) -> Result<Vec<Part>, SewError> {
    let mut out = Vec::new();
    for keep in [Keep::Front, Keep::Back] {
        match split(&part.sheet, cutter, keep) {
            Ok(made) => {
                let from: Vec<(FaceId, bool)> = (made.history.faces.iter())
                    .map(|o| {
                        let (f, cut) = part.from[o.source.face];
                        (f, cut || o.split)
                    })
                    .collect();
                let cells = disassemble(&made.body, false).map_err(SewError::Join)?;
                out.extend(cells.into_iter().map(|cell| Part {
                    from: cell.faces.iter().map(|&f| from[f]).collect(),
                    sheet: cell.body,
                }));
            }
            Err(SplitError::NoIntersection) => return Ok(vec![part]),
            Err(SplitError::Empty) => {}
            Err(e) => return Err(SewError::Split(e)),
        }
    }
    Ok(out)
}

/// The middle of an edge.
fn middle(s: &Solid, e: EdgeId) -> DVec3 {
    let e = &s.edges[e];
    e.eval(0.5 * (e.t0 + e.t1))
}

/// Whether `p` lies on a free edge of `s`.
fn on_border(s: &Solid, free: &[EdgeId], p: DVec3) -> bool {
    free.iter().any(|&e| {
        let e = &s.edges[e];
        e.eval(e.curve.project_in(p, e.t0, e.t1)).distance(p) <= BESIDE
    })
}

/// The side of the border of `sheet` every part lies on, 0 or 1; `None` when
/// the border does not part the skin in two.
fn sides(parts: &[Part], sheet: &Solid) -> Option<Vec<usize>> {
    let border = sheet.free_edges();
    let free: Vec<Vec<EdgeId>> = parts.iter().map(|p| p.sheet.free_edges()).collect();
    // The parts beside each other: over a cut that is not the border (`false`)
    // they are on one side, over the border on the two.
    let mut beside: Vec<(usize, usize, bool)> = Vec::new();
    for i in 0..parts.len() {
        for &e in &free[i] {
            let p = middle(&parts[i].sheet, e);
            if on_border(sheet, &border, p) {
                continue;
            }
            for j in (0..parts.len()).filter(|&j| j != i) {
                if on_border(&parts[j].sheet, &free[j], p) {
                    beside.push((i, j, false));
                }
            }
        }
    }
    for &e in &border {
        let p = middle(sheet, e);
        let there: Vec<usize> = (0..parts.len())
            .filter(|&k| on_border(&parts[k].sheet, &free[k], p))
            .collect();
        let [i, j] = there[..] else {
            return None;
        };
        beside.push((i, j, true));
    }
    let mut side: Vec<Option<usize>> = vec![None; parts.len()];
    side[0] = Some(0);
    // One round reaches at least one part more.
    for _ in 0..parts.len() {
        for &(i, j, over) in &beside {
            let across = |s: usize| if over { 1 - s } else { s };
            match (side[i], side[j]) {
                (Some(a), Some(b)) if b != across(a) => return None,
                (Some(a), None) => side[j] = Some(across(a)),
                (None, Some(b)) => side[i] = Some(across(b)),
                _ => {}
            }
        }
    }
    side.into_iter().collect()
}

/// A solid closed by the sheet, its faces' origins, and whether the sheet had
/// to be turned over for it.
struct Shut {
    solid: Solid,
    faces: Vec<FaceOrigin>,
    turned: bool,
}

/// The solid `parts` and the sheet bound together.
fn closed(sheet: &Solid, parts: &[&Part]) -> Result<Shut, SewError> {
    let all: Vec<&Solid> = std::iter::once(sheet)
        .chain(parts.iter().map(|p| &p.sheet))
        .collect();
    let options = JoinOptions {
        distance: BESIDE,
        connexity: false,
        ..JoinOptions::default()
    };
    let joined = join(&all, &options).map_err(SewError::Join)?;
    if !joined.closed {
        return Err(SewError::Cap);
    }
    let solid = close(&joined.body).map_err(SewError::Close)?.solid;
    check_solid_deep(&solid).map_err(SewError::InvalidResult)?;
    let mut turned = false;
    let faces = (joined.faces.iter().enumerate())
        .map(|(i, &(k, f))| match k.checked_sub(1) {
            None => {
                turned = solid.faces[i].reversed != sheet.faces[f].reversed;
                origin(Operand::B, f, false, turned)
            }
            Some(k) => {
                let (face, cut) = parts[k].from[f];
                origin(Operand::A, face, cut, false)
            }
        })
        .collect();
    Ok(Shut {
        solid,
        faces,
        turned,
    })
}

fn origin(operand: Operand, face: FaceId, split: bool, flipped: bool) -> FaceOrigin {
    FaceOrigin {
        source: FaceRef { operand, face },
        merged: Vec::new(),
        split,
        flipped,
    }
}
