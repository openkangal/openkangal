// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small detail of a body by the names of its faces, and the body without it
//! (docs/design/small-detail.md): what the Small Detail command of a part and
//! that of an analysis both stand on.
//!
//! Details are taken away in **steps**. The faces of a step go together: no
//! two of its details touch each other. One that can only go when another is
//! gone (a round that runs into a smaller one) goes in a later step. A step is
//! what one Remove Face feature takes ([`crate::defeature`]).

use crate::body::Body;
use crate::defeature::without_faces;
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::sketch::ElementId;
use kangal_kernel::brep::FaceId;
use kangal_kernel::defeature::DefeatureError;
use kangal_kernel::detail as kd;
pub use kangal_kernel::detail::{Kind, StandIn};
use kangal_kernel::geom::Mesh;

/// A small detail of a body.
#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    pub kind: Kind,
    /// mm ([`kd::Detail::size`]).
    pub size: f64,
    pub faces: Vec<FaceName>,
}

/// What [`find`] saw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub details: Vec<Detail>,
    /// Edges as short as slivers are narrow that go with none of them.
    pub short_edges: usize,
}

/// The name of face `f` of `body`, to be kept: with what it is now.
fn name(body: &Body, f: FaceId) -> Option<FaceName> {
    match body.named().name_of(SubRef::Face(f)) {
        SubName::Face(name) => Some(name),
        _ => None,
    }
}

/// The details of `body` not larger than `below` (mm); `mesh`: its display
/// mesh.
pub fn find(body: &Body, mesh: &Mesh, below: f64) -> Found {
    let found = kd::find(&body.solid, mesh, below);
    let short_edges = kd::short_edges(&body.solid, below, &found);
    let details = found.into_iter().filter_map(|d| {
        let faces = d.faces.iter().map(|&f| name(body, f));
        Some(Detail {
            kind: d.kind,
            size: d.size,
            faces: faces.collect::<Option<_>>()?,
        })
    });
    Found {
        details: details.collect(),
        short_edges,
    }
}

/// A body without some of its details.
#[derive(Clone, Debug)]
pub struct Away {
    pub body: Body,
    /// The faces that went, step by step.
    pub steps: Vec<Vec<FaceName>>,
    /// The details that could not go, by their number, and why.
    pub stay: Vec<(usize, DefeatureError)>,
}

/// The faces of `names` that `body` has.
fn ids(body: &Body, names: &[FaceName]) -> Vec<FaceId> {
    let mut out: Vec<FaceId> = Vec::new();
    let faces = names.iter().filter_map(|n| body.resolve_faces(n).ok());
    for f in faces.flatten() {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// Which faces of `body` share a vertex with one of `faces`, these too.
fn touching(body: &Body, faces: &[FaceId], met: &mut [bool]) {
    let solid = &body.solid;
    let ends = |f: FaceId| {
        let edges = solid.faces[f].loops.iter().flatten();
        edges.flat_map(|c| [solid.edges[c.edge].start, solid.edges[c.edge].end])
    };
    let mut at = vec![false; solid.vertices.len()];
    faces
        .iter()
        .flat_map(|f| ends(*f))
        .for_each(|v| at[v] = true);
    for (f, met) in met.iter_mut().enumerate() {
        *met |= faces.contains(&f) || ends(f).any(|v| at[v]);
    }
}

/// `body` without `details`, each the names of its faces. What cannot go
/// stays and is told. `goes_on` is asked before each and stops it when false:
/// what was not tried then is in neither list.
///
/// Names count within a step only: with a piece of a face gone, the pieces left
/// are numbered anew. So the faces are followed by what they became.
pub fn take_away(
    body: &Body,
    details: &[Vec<FaceName>],
    goes_on: &mut dyn FnMut() -> bool,
) -> Away {
    let mut out = Away {
        body: body.clone(),
        steps: Vec::new(),
        stay: Vec::new(),
    };
    // Those still to go, with their faces in the body the step starts from.
    let all = details.iter().map(|d| ids(body, d)).enumerate();
    let mut left: Vec<(usize, Vec<FaceId>)> = all.collect();
    let mut why: Vec<Option<DefeatureError>> = vec![None; details.len()];
    let mut stopped = false;
    while !left.is_empty() && !stopped {
        let start = out.body.clone();
        // What each face of `start` is now.
        let mut now: Vec<Vec<FaceId>> = (0..start.faces.len()).map(|f| vec![f]).collect();
        let mut met = vec![false; start.faces.len()];
        let mut going: Vec<FaceId> = Vec::new();
        let mut next = Vec::new();
        for (i, own) in std::mem::take(&mut left) {
            if own.is_empty() {
                // It went with another.
                continue;
            }
            stopped |= !goes_on();
            if stopped || own.iter().any(|f| met[*f]) {
                next.push((i, own));
                continue;
            }
            let faces: Vec<FaceId> = own.iter().flat_map(|f| now[*f].clone()).collect();
            if faces.is_empty() {
                continue;
            }
            match without_faces(&out.body, &faces) {
                Ok((b, became)) => {
                    out.body = b;
                    follow(&mut now, &became);
                    touching(&start, &own, &mut met);
                    going.extend(own);
                }
                Err(e) => {
                    why[i] = Some(e);
                    next.push((i, own));
                }
            }
        }
        if !going.is_empty() {
            // The step as it is made again later: all at once.
            if let Ok((b, became)) = without_faces(&start, &going) {
                (out.body, now) = (b, became);
            }
            let names = going.iter().filter_map(|f| name(&start, *f));
            out.steps.push(names.collect());
        }
        let is_last = going.is_empty();
        left = next
            .into_iter()
            .map(|(i, own)| (i, own.iter().flat_map(|f| now[*f].clone()).collect()))
            .collect();
        if is_last {
            break;
        }
    }
    let told = left.into_iter().filter(|(_, own)| !own.is_empty());
    out.stay = told
        .filter_map(|(i, _)| Some((i, why[i].take()?)))
        .collect();
    out
}

/// `now` after a further change that made `became` of the faces it names.
fn follow(now: &mut [Vec<FaceId>], became: &[Vec<FaceId>]) {
    for f in now.iter_mut() {
        *f = f.iter().flat_map(|g| became[*g].clone()).collect();
    }
}

/// `body` without the faces of `steps`, as [`take_away`] gave them. Faces it no
/// longer has are passed over; the first step that cannot be made ends it with
/// what the steps before it left, and why.
///
/// The faces left have the names they have in `body`, also the pieces of a face
/// some of which are gone: what stands on them stays where it was.
pub fn again(body: &Body, steps: &[Vec<FaceName>]) -> (Body, Option<DefeatureError>) {
    let (out, _, why) = made_again(body, steps);
    (out, why)
}

/// The faces of `body` that go with `steps`, by the names they have in it.
pub fn gone(body: &Body, steps: &[Vec<FaceName>]) -> Vec<FaceName> {
    let (_, gone, _) = made_again(body, steps);
    gone.into_iter().filter_map(|f| name(body, f)).collect()
}

/// `body` without `steps`, which of its faces were taken away, and why it
/// ended early.
fn made_again(body: &Body, steps: &[Vec<FaceName>]) -> (Body, Vec<FaceId>, Option<DefeatureError>) {
    let mut gone = Vec::new();
    let mut out = body.clone();
    let mut now: Vec<Vec<FaceId>> = (0..body.faces.len()).map(|f| vec![f]).collect();
    let mut why = None;
    for step in steps {
        let faces = ids(&out, step);
        if faces.is_empty() {
            continue;
        }
        match without_faces(&out, &faces) {
            Ok((b, became)) => {
                out = b;
                let goes = |f: &FaceId| now[*f].iter().any(|g| faces.contains(g));
                gone.extend((0..now.len()).filter(goes));
                follow(&mut now, &became);
            }
            Err(e) => {
                why = Some(e);
                break;
            }
        }
    }
    named_as_before(body, &now, &mut out);
    (out, gone, why)
}

/// Gives the faces of `out` the names they had in `body`; `now` says which of
/// them each face of `body` is. A face that came in between gets the number of
/// a piece none had.
fn named_as_before(body: &Body, now: &[Vec<FaceId>], out: &mut Body) {
    let mut is_named = vec![false; out.faces.len()];
    for (f, became) in now.iter().enumerate() {
        if let Some(&first) = became.first().filter(|g| !is_named[**g]) {
            out.faces[first] = body.faces[f];
            is_named[first] = true;
        }
    }
    for f in (0..out.faces.len()).filter(|f| !is_named[*f]) {
        let whole = out.faces[f].whole();
        let pieces = body.faces.iter().chain(&out.faces);
        let own = pieces.filter(|n| n.whole() == whole).map(|n| n.piece);
        out.faces[f].piece = own.max().unwrap_or(0) + 1;
    }
}

/// The plain body in place of `body`, its faces numbered; `feature`: what they
/// are named after.
pub fn stand_in(body: &Body, mesh: &Mesh, kind: StandIn, feature: FeatureId) -> Option<Body> {
    let solid = kd::stand_in(&body.solid, mesh, kind)?;
    let numbers = 1..=solid.faces.len() as u32;
    Some(Body {
        faces: numbers
            .map(|k| FaceName::new(feature, Role::Imported, ElementId(k), 0))
            .collect(),
        merged: Vec::new(),
        lone: Vec::new(),
        solid,
    })
}

#[cfg(test)]
#[path = "detail_tests.rs"]
mod tests;
