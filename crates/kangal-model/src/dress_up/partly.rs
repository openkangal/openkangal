// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rounds and chamfers that go as far as they can (docs/design/fillet.md, "As
//! many as go"): edges that are left out, because a person said so or because
//! they cannot be made with the others, and the largest radius that fits.

use super::{chamfer_edges, edges_of, fillet_edges, options, Resolved};
use crate::body::{Body, Detail, Failure, Word};
use crate::build::Build;
use crate::doc::{
    Chamfer, ChamferObject, Document, EdgeFillet, FeatureId, FilletSize, Propagation,
};
use crate::naming::{Role, SubName, SubRef};
use kangal_kernel::brep::EdgeId;
use kangal_kernel::fillet as kf;
use kangal_kernel::leave_out::{as_many, blamed, sharp_edges, units, Fault};

/// The edges the objects say to leave out, with those that go on tangentially.
pub(super) fn excepted(body: &Body, objects: &[ChamferObject]) -> Vec<EdgeId> {
    let named = objects.iter().filter_map(|o| match o {
        ChamferObject::Except(name) => body.resolve_edge_pieces(name).ok(),
        _ => None,
    });
    let edges: Vec<EdgeId> = named.flatten().collect();
    units(&body.solid, &edges, false).concat()
}

/// Every edge of the body with a crease, but those of faces an earlier round
/// or chamfer left.
pub(super) fn all_edges(body: &Body) -> Vec<EdgeId> {
    let dressed = |f: usize| {
        let role = body.faces.get(f).map(|name| name.role);
        role.is_some_and(|role| {
            matches!(
                role,
                Role::Fillet | Role::FilletCorner | Role::Chamfer | Role::Corner
            )
        })
    };
    let mut edges = sharp_edges(&body.solid);
    edges.retain(|&e| !body.solid.edge_faces(e).into_iter().any(dressed));
    edges
}

/// What is made of the edges asked for, and the first edge of every chain that
/// is not, with why (`None`: it was not tried any more).
pub(super) type Partly<T, E> = (T, Vec<(EdgeId, Option<E>)>);

/// Runs `make` on the edges `resolved`: on all of them, or, when that is
/// refused and `leaves` says so, on as many chains as go together.
pub(super) fn run<T, E: Clone>(
    body: &Body,
    resolved: &[(EdgeId, usize)],
    propagation: Propagation,
    leaves: bool,
    make: &mut dyn FnMut(&[EdgeId]) -> Result<T, E>,
) -> Result<Partly<T, E>, E>
where
    Fault: for<'e> From<&'e E>,
{
    let edges: Vec<EdgeId> = resolved.iter().map(|r| r.0).collect();
    if !leaves {
        return Ok((make(&edges)?, Vec::new()));
    }
    let minimal = propagation == Propagation::Minimal;
    let chains = units(&body.solid, &edges, minimal);
    let mut of_units = |set: &[usize]| {
        let taken = |e: &EdgeId| set.iter().any(|&u| chains[u].contains(e));
        make(&edges.iter().copied().filter(taken).collect::<Vec<_>>())
    };
    let blame = |e: &E, set: &[usize]| blamed(&body.solid, &chains, &Fault::from(e), set);
    let is_final = |e: &E| Fault::from(e) == Fault::All;
    let done = as_many(chains.len(), &mut of_units, &blame, &is_final)?;
    let left = done.left.into_iter().map(|(u, why)| (chains[u][0], why));
    Ok((done.made, left.collect()))
}

/// The note of a feature made without some of its edges: `left`, each in words
/// with why, and what `lost` says of the references that found nothing.
pub(super) fn note(left: Vec<(Detail, Option<Failure>)>, lost: Option<Failure>) -> Option<Failure> {
    if left.is_empty() {
        return lost;
    }
    let one = left.len() == 1;
    let words = left.into_iter().map(|(edge, why)| match why {
        Some(why) if one => edge.because_key(why.key),
        Some(_) => edge,
        None => edge.because_key("w_not_tried"),
    });
    let left = Detail::join(words, "; ");
    Some(match lost {
        None => Failure {
            key: "warn_dress_left_out",
            detail: Some(left),
        },
        Some(lost) => Failure {
            key: lost.key,
            detail: Some(Detail::join(lost.detail.into_iter().chain([left]), "; ")),
        },
    })
}

/// `objects` without the chains of `left`; `None` when there are none.
fn without(
    body: &Body,
    objects: &[ChamferObject],
    left: impl Iterator<Item = EdgeId>,
) -> Option<Vec<ChamferObject>> {
    // Behind the others: the faces already made are named by their places.
    let mut out = objects.to_vec();
    for e in left {
        if let SubName::Edge(name) = body.named().name_of(SubRef::Edge(e)) {
            out.push(ChamferObject::Except(name));
        }
    }
    (out.len() > objects.len()).then_some(out)
}

/// `fillet` with those of its edges left out that cannot be made with the
/// others; `None` when all can, or none.
pub fn without_failed_fillet(
    doc: &Document,
    built: &Build,
    fillet: &EdgeFillet,
    feature: FeatureId,
    input: Option<&Body>,
) -> Option<EdgeFillet> {
    let (body, resolved): (&Body, Resolved) = resolved(doc, &fillet.objects, input)?;
    let bounds = options::bounds(doc, built, fillet, feature, body).ok()?;
    let (_, left) =
        fillet_edges(doc, fillet, &bounds, feature, body, &resolved, None, true).ok()?;
    let objects = without(body, &fillet.objects, left.iter().map(|l| l.0))?;
    Some(EdgeFillet {
        objects,
        ..fillet.clone()
    })
}

/// [`without_failed_fillet`] for a chamfer.
pub fn without_failed_chamfer(
    doc: &Document,
    built: &Build,
    chamfer: &Chamfer,
    feature: FeatureId,
    input: Option<&Body>,
) -> Option<Chamfer> {
    let (body, resolved): (&Body, Resolved) = resolved(doc, &chamfer.objects, input)?;
    let limits = options::limits(doc, built, &chamfer.limits, feature, body).ok()?;
    let reversed = chamfer.reversed;
    let made = chamfer_edges(
        doc, chamfer, limits, feature, body, &resolved, reversed, None, true,
    );
    let objects = without(body, &chamfer.objects, made.ok()?.1.iter().map(|l| l.0))?;
    Some(Chamfer {
        objects,
        ..chamfer.clone()
    })
}

fn resolved<'b>(
    doc: &Document,
    objects: &[ChamferObject],
    input: Option<&'b Body>,
) -> Option<(&'b Body, Resolved)> {
    let (body, resolved, _) = edges_of(doc, objects, input, "", "").ok()?;
    Some((body, resolved))
}

/// Does the radius of `fillet` say how large all of it is, but for edges with a
/// radius of their own?
fn is_plain(fillet: &EdgeFillet) -> bool {
    fillet.options.size == FilletSize::Radius && fillet.variable.is_none()
}

/// The largest radius up to the present one with which `fillet` is made, to two
/// digits; `None`: none, or it is of another size.
pub fn largest_radius(
    doc: &Document,
    built: &Build,
    fillet: &EdgeFillet,
    feature: FeatureId,
    input: Option<&Body>,
) -> Option<f64> {
    let (body, resolved) = resolved(doc, &fillet.objects, input.filter(|_| is_plain(fillet)))?;
    let edges: Vec<EdgeId> = resolved.iter().map(|r| r.0).collect();
    let room = kf::room(&body.solid, &edges).map_or(fillet.radius, |room| room.radius);
    let mut fits = |radius: f64| {
        let tried = EdgeFillet {
            radius,
            ..fillet.clone()
        };
        !kangal_kernel::interrupt::stopped()
            && super::fillet(doc, built, &tried, feature, Some(body)).is_ok()
    };
    kf::largest_that_fits(room.min(fillet.radius), &mut fits)
}

/// What the refusal of `fillet` on `edges` adds: how much room there is, when
/// that is less than was asked for.
pub(super) fn room_words(
    body: &Body,
    fillet: &EdgeFillet,
    edges: &[EdgeId],
    mut words: Detail,
) -> Detail {
    if !is_plain(fillet) || !fillet.options.own.is_empty() || fillet.options.hollow > 0.0 {
        return words;
    }
    let room = kf::room(&body.solid, edges).filter(|room| room.radius < fillet.radius);
    if let Some(room) = room {
        let most = crate::command::number_text(kf::two_digits(room.radius), 3);
        words.0.push(Word::Sep("; "));
        words.0.push(Word::Raw(format!(
            "the faces leave room for {most} mm at most"
        )));
    }
    words
}
