// SPDX-License-Identifier: AGPL-3.0-or-later
//! Union Trim (docs/design/union-trim.md): two bodies united without the
//! pieces of either that stand out of the other and are to go.
//!
//! Each body is cut by the other one; the separate pieces left are what the
//! user chooses among by their faces. A body loses its pieces by a boolean
//! of its own, so every face keeps the name it had and a face made by the
//! cut has the name of the other body's face it lies on.

mod touching;

use crate::body::{self, face_words, Body, Detail, Failure, Lost};
use crate::doc::{Document, UnionTrim};
use crate::naming::FaceName;
use kangal_kernel::boolean::{boolean, BooleanResult, FaceOrigin, Operand, Operation};
use kangal_kernel::brep::{FaceId, Solid};
use kangal_kernel::defeature::remove_lumps;

/// What Union Trim makes, and what it leaves out (for the dialog to show).
pub struct Trimmed {
    pub body: Body,
    pub gone: Vec<Solid>,
}

/// What is left of a body once its pieces are gone.
enum Rest {
    Whole,
    /// Without some of the pieces that stand out of the other body.
    Cut(Box<Body>),
    /// Nothing stands out any more: it lies within the other body.
    Inside,
}

/// The faces picked of one body.
#[derive(Default)]
struct Picked {
    remove: Vec<FaceId>,
    keep: Vec<FaceId>,
}

/// The faces `names` of the two bodies, those of `a` and those of `b`; what
/// neither has goes to `lost`.
fn sorted(
    doc: &Document,
    a: &Body,
    b: &Body,
    names: &[FaceName],
    lost: &mut Lost,
) -> [Vec<FaceId>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    for name in names {
        match (a.resolve_faces(name), b.resolve_faces(name)) {
            (Ok(faces), _) => out[0].extend(faces),
            (_, Ok(faces)) => out[1].extend(faces),
            (Err(key), _) => lost.add(key, face_words(doc, name)),
        }
    }
    out
}

/// For every lump of `solid`, the faces of operand A its faces come from.
fn sources_by_lump(solid: &Solid, origins: &[FaceOrigin]) -> Vec<Vec<FaceId>> {
    let sources = |face: FaceId| {
        let origin = &origins[face];
        std::iter::once(&origin.source)
            .chain(&origin.merged)
            .filter(|r| r.operand == Operand::A)
            .map(|r| r.face)
    };
    let shells = |lump: usize| solid.lumps[lump].shells.iter();
    (0..solid.lumps.len())
        .map(|lump| {
            shells(lump)
                .flat_map(|&s| solid.shells[s].faces.iter())
                .flat_map(|&f| sources(f))
                .collect()
        })
        .collect()
}

/// `body` without the pieces outside `other` that `picked` takes away; the
/// solids of those pieces are added to `gone`.
fn rest(
    doc: &Document,
    body: &Body,
    other: &Body,
    picked: &Picked,
    gone: &mut Vec<Solid>,
) -> Result<Rest, Failure> {
    if picked.remove.is_empty() && picked.keep.is_empty() {
        return Ok(Rest::Whole);
    }
    let words = |face: FaceId| Some(face_words(doc, &body.faces[face]));
    let inside = |face: FaceId| Failure {
        key: "err_union_trim_inside",
        detail: words(face),
    };
    let cut = boolean(Operation::Subtract, &body.solid, &other.solid)
        .map_err(|e| body::failure(doc, &e, body, other))?;
    let any = picked.remove.iter().chain(&picked.keep).copied();
    let BooleanResult::Solid { solid, history } = cut else {
        return Err(any.map(inside).next().unwrap_or("err_bool_result".into()));
    };
    let lumps = sources_by_lump(&solid, &history.faces);
    let bounds = |lump: &Vec<FaceId>, faces: &[FaceId]| faces.iter().any(|f| lump.contains(f));
    if let Some(face) = any.clone().find(|f| !lumps.iter().any(|l| l.contains(f))) {
        return Err(inside(face));
    }
    if let Some(lump) = lumps
        .iter()
        .find(|l| bounds(l, &picked.remove) && bounds(l, &picked.keep))
    {
        let faces = picked.keep.iter().filter(|f| lump.contains(f));
        return Err(Failure {
            key: "err_union_trim_both",
            detail: Some(Detail::join(faces.filter_map(|&f| words(f)), "; ")),
        });
    }
    let goes = |lump: &Vec<FaceId>| {
        bounds(lump, &picked.remove) || !picked.keep.is_empty() && !bounds(lump, &picked.keep)
    };
    let going: Vec<FaceId> = (0..lumps.len())
        .filter(|&l| goes(&lumps[l]))
        .filter_map(|l| solid.shells[*solid.lumps[l].shells.first()?].faces.first())
        .copied()
        .collect();
    if going.is_empty() {
        return Ok(Rest::Whole);
    }
    let all = going.len() == lumps.len();
    let pieces = body::from_history(solid, &history, body, other);
    let pieces = remove_lumps(&pieces.solid, &[], &going)
        .map(|made| crate::defeature::lumps_body(&pieces, made))
        .map_err(|e| Failure {
            key: "err_bool_result",
            detail: Some(Detail::raw(e.to_string())),
        })?;
    gone.push(pieces.solid.clone());
    if all {
        return Ok(Rest::Inside);
    }
    let left = body::combine(doc, Operation::Subtract, body, &pieces)?;
    Ok(left.map_or(Rest::Inside, |b| Rest::Cut(Box::new(b))))
}

/// The two bodies united without the pieces `data` takes away: `target` is
/// the body the feature is in, `operated` the other. Faces that are gone
/// from both are named in `note`.
pub fn trim(
    doc: &Document,
    data: &UnionTrim,
    target: Option<&Body>,
    operated: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Trimmed, Failure> {
    let target = target.ok_or("err_union_trim_no_body")?;
    let operated = operated.ok_or("err_bool_body_empty")?;
    let mut lost = Lost::default();
    let [mut of_target, mut of_operated] = [Picked::default(), Picked::default()];
    [of_target.remove, of_operated.remove] = sorted(doc, target, operated, &data.remove, &mut lost);
    [of_target.keep, of_operated.keep] = sorted(doc, target, operated, &data.keep, &mut lost);
    let faces = [&of_target, &of_operated].map(|p| p.remove.len() + p.keep.len());
    if faces == [0, 0] && !lost.is_empty() {
        return Err(lost.failure());
    }
    *note = lost.note();
    crate::dress_up::count_kernel_run();
    let mut gone = Vec::new();
    let a = rest(doc, target, operated, &of_target, &mut gone)?;
    let b = rest(doc, operated, target, &of_operated, &mut gone)?;
    let combine = |op, a: &Body, b: &Body| {
        body::combine(doc, op, a, b)?.ok_or_else(|| Failure::from("err_union_trim_empty"))
    };
    if data.without_middle {
        let body = around_middle(doc, target, operated, &a, &b, &mut gone)?;
        return Ok(Trimmed { body, gone });
    }
    let body = match (&a, &b) {
        (Rest::Inside, Rest::Inside) => combine(Operation::Intersect, target, operated)?,
        (Rest::Inside, Rest::Whole) => operated.clone(),
        (Rest::Inside, Rest::Cut(b)) => (**b).clone(),
        (Rest::Whole, Rest::Inside) => target.clone(),
        (Rest::Cut(a), Rest::Inside) => (**a).clone(),
        (Rest::Whole, Rest::Whole) => combine(Operation::Unite, target, operated)?,
        (Rest::Whole, Rest::Cut(b)) => combine(Operation::Unite, target, b)?,
        (Rest::Cut(a), Rest::Whole) => combine(Operation::Unite, a, operated)?,
        (Rest::Cut(a), Rest::Cut(b)) => combine(Operation::Unite, a, b)?,
    };
    Ok(Trimmed { body, gone })
}

/// What is left of the two bodies outside each other: the pieces that stay,
/// without what both share. Pieces that only touch along an edge or at a point
/// make no solid and are refused.
fn around_middle(
    doc: &Document,
    target: &Body,
    operated: &Body,
    a: &Rest,
    b: &Rest,
    gone: &mut Vec<Solid>,
) -> Result<Body, Failure> {
    let middle = body::combine(doc, Operation::Intersect, target, operated)?;
    gone.extend(middle.map(|m| m.solid));
    let outside = |rest: &Rest, whole: &Body, other: &Body| {
        let own: &Body = match rest {
            Rest::Inside => return Ok(None),
            Rest::Whole => whole,
            Rest::Cut(b) => b,
        };
        body::combine(doc, Operation::Subtract, own, other)
    };
    let one = outside(a, target, operated)?;
    let two = outside(b, operated, target)?;
    let left = match (one, two) {
        (Some(one), Some(two)) => {
            let both = body::combine(doc, Operation::Unite, &one, &two);
            both.map_err(|why| Failure {
                key: "err_union_trim_touching",
                detail: why.detail,
            })?
            .ok_or("err_union_trim_empty")?
        }
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => return Err("err_union_trim_empty".into()),
    };
    // The union does not refuse them: it leaves solids that touch. What touched
    // in the two bodies before is not of this trim.
    let before = touching::count(&target.solid) + touching::count(&operated.solid);
    if touching::count(&left.solid) > before {
        return Err("err_union_trim_touching".into());
    }
    Ok(left)
}
