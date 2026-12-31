// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dress-up features: they change the body's solid directly, without a
//! sketch. Chamfer (docs/design/chamfer.md, features.md §7) and Edge Fillet
//! (docs/design/fillet.md, features.md §10).
//!
//! The objects of a dress-up are names in the body as it is before it (an
//! edge by the faces that meet there, a face for all its edges), so they
//! survive rebuilds that keep those faces. The result names every face:
//! input faces keep their names (the kernel never splits one), the face made
//! along an edge (`Role::Chamfer`, `Role::Fillet`) is numbered by the object
//! the edge came from, a corner is `Role::Corner` / `Role::FilletCorner`;
//! faces sharing a name are told apart by `piece`, in a geometric order.

pub mod between;
pub mod corner;
mod face_fillet;
mod options;
mod partly;
pub use face_fillet::{check_face_fillet, face_fillet};
pub use partly::{largest_radius, without_failed_chamfer, without_failed_fillet};

pub use options::check as check_fillet;
use options::Bounds;

use crate::body::{face_words, number_pieces, Body, Detail, Failure, Lost, Word};
use crate::build::Build;
use crate::doc::{
    Chamfer, ChamferHold, ChamferMode, ChamferObject, Document, EdgeFillet, FeatureId, Propagation,
};
use crate::naming::{FaceName, Meet, Role, SubName};
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::boolean::BooleanError;
use kangal_kernel::brep::{EdgeId, FaceId, Solid};
use kangal_kernel::chamfer::{self as kc, ChamferError, ChamferFace, ChamferSpec};
use kangal_kernel::fillet::{self as kf, FilletError, FilletFace};
use kangal_kernel::recent;
use kangal_kernel::transform::Transform;

/// The names of the faces around edge `e` of `body`, sorted (an edge's name).
fn edge_name(body: &Body, e: EdgeId) -> Vec<FaceName> {
    let mut names: Vec<FaceName> = body
        .solid
        .edge_faces(e)
        .into_iter()
        .map(|f| body.faces[f])
        .collect();
    names.sort();
    names
}

/// The edges of `body` the edge reference `name` stands for: the edge, or
/// all its pieces when a cut split it (`body::resolve_edge_pieces`), or an
/// i18n key.
fn resolve_edge(body: &Body, name: &Meet) -> Result<Vec<EdgeId>, &'static str> {
    body.resolve_edge_pieces(name)
}

/// The edges of face `f` that can be chamfered (every edge of its loops but
/// seams), each once, in loop order.
fn face_edges(solid: &Solid, f: FaceId) -> Vec<EdgeId> {
    let mut out = Vec::new();
    for ce in solid.faces[f].loops.iter().flatten() {
        if !solid.edges[ce.edge].seam && !out.contains(&ce.edge) {
            out.push(ce.edge);
        }
    }
    out
}

/// An object in words for messages: an edge by its faces, a face by name.
pub fn object_words(doc: &Document, object: &ChamferObject) -> Detail {
    match object {
        ChamferObject::Edge(faces) => Detail::join(faces.iter().map(|f| face_words(doc, f)), " / "),
        ChamferObject::Face(face) => face_words(doc, face),
        ChamferObject::Between(pair) => {
            let name = |id| doc.feature(id).map_or(String::new(), |f| f.name.clone());
            let words = |id| Detail(vec![Word::Feature { id, name: name(id) }]);
            Detail::join(pair.features().map(words), " / ")
        }
        ChamferObject::Except(faces) => {
            Detail::join(faces.iter().map(|f| face_words(doc, f)), " / ")
        }
        ChamferObject::All => Detail(vec![Word::Key("f_all_edges")]),
    }
}

/// The edges the objects stand for in `body`, each once, with the object
/// (index into `objects`) it came through. Objects that no longer resolve
/// are left out and named in `lost` (`body::Lost`).
pub fn resolve_objects(
    doc: &Document,
    body: &Body,
    objects: &[ChamferObject],
    lost: &mut Lost,
) -> Vec<(EdgeId, usize)> {
    let mut out: Vec<(EdgeId, usize)> = Vec::new();
    let excepted = partly::excepted(body, objects);
    for (k, object) in objects.iter().enumerate() {
        let edges = match object {
            // One that is gone leaves out nothing, and is told.
            ChamferObject::Except(name) => resolve_edge(body, name).map(|_| Vec::new()),
            ChamferObject::All => Ok(partly::all_edges(body)),
            ChamferObject::Edge(name) => resolve_edge(body, name),
            ChamferObject::Face(face) => {
                let edges = |f: usize| face_edges(&body.solid, f);
                let faces = body.resolve_faces(face);
                faces.map(|all| all.into_iter().flat_map(edges).collect())
            }
            ChamferObject::Between(pair) => match between::edges(body, pair) {
                none if none.is_empty() => Err("err_between_none"),
                edges => Ok(edges),
            },
        };
        let edges = match edges {
            Ok(edges) => edges,
            Err(key) => {
                lost.add(key, object_words(doc, object));
                continue;
            }
        };
        for e in edges {
            if !excepted.contains(&e) && !out.iter().any(|o| o.0 == e) {
                out.push((e, k));
            }
        }
    }
    out
}

/// The kernel request of `chamfer`. Length 1 lies on the face that uses
/// the first edge of each chain in its own direction; Reverse puts it on
/// the other face of every chain.
fn spec(chamfer: &Chamfer) -> ChamferSpec {
    let spec = match chamfer.mode {
        ChamferMode::LengthAngle => ChamferSpec::length_angle(chamfer.length1, chamfer.angle),
        ChamferMode::TwoLengths => ChamferSpec::lengths(chamfer.length1, chamfer.length2),
        ChamferMode::ChordAngle | ChamferMode::HeightAngle => {
            let (size, angle) = (chamfer.length1, chamfer.angle);
            let mode = match chamfer.mode {
                ChamferMode::HeightAngle => kc::ChamferMode::HeightAngle {
                    height: size,
                    angle,
                },
                _ => kc::ChamferMode::ChordAngle { chord: size, angle },
            };
            ChamferSpec {
                mode,
                ..ChamferSpec::symmetric(size)
            }
        }
    };
    let propagation = match chamfer.propagation {
        Propagation::Tangency => kc::Propagation::Tangency,
        Propagation::Minimal => kc::Propagation::Minimal,
    };
    let hold = chamfer.hold.map(|h| match h {
        ChamferHold::OtherLength => kc::Hold::OtherLength,
        ChamferHold::Angle => kc::Hold::Angle,
    });
    spec.with_propagation(propagation)
        .with_reversed(chamfer.reversed)
        .with_hold(hold)
}

/// The input faces `faces` in words.
fn faces_words(doc: &Document, body: &Body, faces: &[FaceId]) -> Detail {
    Detail::join(
        faces
            .iter()
            .filter_map(|&f| body.faces.get(f))
            .map(|n| face_words(doc, n)),
        "; ",
    )
}

/// Input edge `e` in words: the faces that meet there.
fn edge_words(doc: &Document, body: &Body, e: EdgeId) -> Detail {
    Detail::join(edge_name(body, e).iter().map(|f| face_words(doc, f)), " / ")
}

/// A boolean failure of a dress-up's tools: the selected edges in words
/// (up to three), then the boolean's reason without the kernel's numbers.
fn boolean_words(doc: &Document, body: &Body, edges: &[EdgeId], e: &BooleanError) -> Detail {
    let named = if edges.len() <= 3 {
        Detail::join(edges.iter().map(|&x| edge_words(doc, body, x)), "; ")
    } else {
        Detail::default()
    };
    named.because_key(crate::body::boolean_reason(e))
}

/// A kernel refusal as the message of a failed chamfer, naming the faces.
fn failure(doc: &Document, body: &Body, edges: &[EdgeId], e: &ChamferError) -> Failure {
    let edge = |e: EdgeId| edge_words(doc, body, e);
    let (key, detail) = match e {
        ChamferError::NoEdges => ("err_chamfer_no_objects", None),
        ChamferError::BadValue(what) => ("err_chamfer_value", Some(Detail::raw(*what))),
        ChamferError::Unsupported { edge: e, what, .. } => {
            ("err_chamfer_unsupported", Some(edge(*e).because(what)))
        }
        ChamferError::UnsupportedVertex { faces, what, .. } => (
            "err_chamfer_vertex",
            Some(faces_words(doc, body, faces).because(what)),
        ),
        ChamferError::ReferenceNotAdjacent { edge: e, .. } => {
            ("err_chamfer_reverse", Some(edge(*e)))
        }
        ChamferError::DoesNotFit { faces } => {
            ("err_chamfer_fit", Some(faces_words(doc, body, faces)))
        }
        ChamferError::Boolean(b) => (
            "err_chamfer_boolean",
            Some(boolean_words(doc, body, edges, b)),
        ),
        ChamferError::UnknownEdge(_) | ChamferError::InvalidInput(_) => ("err_bool_input", None),
        ChamferError::InvalidResult(_) => ("err_bool_result", None),
        // Variants the kernel may add later still give a message.
        #[allow(unreachable_patterns)]
        _ => ("err_bool_result", Some(Detail::raw(e.to_string()))),
    };
    Failure { key, detail }
}

/// Where a face of a dress-up result comes from, as far as naming goes.
enum Origin<'a> {
    /// An input face (it keeps its name).
    Input(FaceId),
    /// The face made along input edge `edge` (and the edges merged into
    /// it), named `role` by the object the edges were selected through.
    Edge {
        role: Role,
        edge: EdgeId,
        merged: &'a [EdgeId],
    },
    /// A corner (or step) face, named `role` element 0.
    Corner(Role),
}

/// Input edges, each with the index of the object it was selected through.
type Resolved = Vec<(EdgeId, usize)>;

/// The body a dress-up applies to and its objects resolved there (each
/// edge with the object it came through), with the note naming the
/// objects that did not resolve and were left out. Fails without a body or
/// objects, or when no object resolves.
fn edges_of<'b>(
    doc: &Document,
    objects: &[ChamferObject],
    input: Option<&'b Body>,
    no_body: &'static str,
    no_objects: &'static str,
) -> Result<(&'b Body, Resolved, Option<Failure>), Failure> {
    let body = input.ok_or(no_body)?;
    if objects.is_empty() {
        return Err(no_objects.into());
    }
    let mut lost = Lost::default();
    let resolved = resolve_objects(doc, body, objects, &mut lost);
    if resolved.is_empty() {
        return Err(if lost.is_empty() {
            no_objects.into()
        } else {
            lost.failure()
        });
    }
    Ok((body, resolved, lost.note()))
}

/// The result of a dress-up as a named body: `origins` says, for every face
/// of `solid`, where it comes from; `resolved` are the input edges with the
/// object each was selected through. With `copy` (a pattern and an instance
/// number) the faces the dress-up makes are named as that copy's.
fn named(
    body: &Body,
    feature: FeatureId,
    resolved: &[(EdgeId, usize)],
    solid: Solid,
    origins: Vec<Origin>,
    copy: Option<(FeatureId, u32)>,
) -> Body {
    // The object an input edge was selected through (1-based), 0 when it
    // was added by propagation.
    let object = |e: EdgeId| {
        resolved
            .iter()
            .find(|r| r.0 == e)
            .map_or(0, |r| r.1 as u32 + 1)
    };
    let name = |role: Role, element: u32| {
        let own = FaceName::new(feature, role, ElementId(element), 0);
        match copy {
            Some((pattern, number)) => own.copied(pattern, number),
            None => own,
        }
    };
    // An input face keeps the names merged into it.
    let merged: Vec<(usize, FaceName)> = origins
        .iter()
        .enumerate()
        .flat_map(|(i, origin)| match origin {
            Origin::Input(face) => body
                .merged
                .iter()
                .filter(|(g, _)| g == face)
                .map(|(_, name)| (i, *name))
                .collect(),
            _ => Vec::new(),
        })
        .collect();
    let mut faces: Vec<FaceName> = origins
        .into_iter()
        .map(|origin| match origin {
            Origin::Input(face) => body.faces[face],
            Origin::Edge { role, edge, merged } => {
                // The smallest object when collinear pieces merged.
                let k = std::iter::once(&edge)
                    .chain(merged)
                    .map(|&e| object(e))
                    .filter(|&k| k > 0)
                    .min()
                    .unwrap_or(0);
                name(role, k)
            }
            Origin::Corner(role) => name(role, 0),
        })
        .collect();
    number_pieces(&solid, &mut faces);
    Body {
        solid,
        faces,
        merged,
        lone: Vec::new(),
    }
}

/// The chamfered body, with face names: `input` with the chamfer of
/// `feature` applied. A chamfer that cannot be made is a failure in words,
/// never a broken solid.
pub fn chamfer(
    doc: &Document,
    built: &Build,
    chamfer: &Chamfer,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    chamfer_made(doc, built, chamfer, feature, input, &mut None, false)
}

/// [`chamfer`] at an update: made on the objects that resolve and on as many
/// of their edges as go together; the note naming the others is left in `note`.
pub fn chamfer_noted(
    doc: &Document,
    built: &Build,
    chamfer: &Chamfer,
    feature: FeatureId,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    chamfer_made(doc, built, chamfer, feature, input, note, true)
}

fn chamfer_made(
    doc: &Document,
    built: &Build,
    chamfer: &Chamfer,
    feature: FeatureId,
    input: Option<&Body>,
    note: &mut Option<Failure>,
    leaves: bool,
) -> Result<Body, Failure> {
    let (body, resolved, lost) = edges_of(
        doc,
        &chamfer.objects,
        input,
        "err_chamfer_no_body",
        "err_chamfer_no_objects",
    )?;
    *note = lost;
    let limits = options::limits(doc, built, &chamfer.limits, feature, body)?;
    let (made, left) = chamfer_edges(
        doc,
        chamfer,
        limits,
        feature,
        body,
        &resolved,
        chamfer.reversed,
        None,
        leaves,
    )?;
    let words = |(e, why)| (edge_words(doc, body, e), why);
    *note = partly::note(left.into_iter().map(words).collect(), note.take());
    Ok(made)
}

/// The edges a dress-up was made without, each with why (`None`: not tried).
type Left = Vec<(EdgeId, Option<Failure>)>;

/// `chamfer` on the resolved edges of `body`, `reversed` as given, its
/// faces named as those of `copy` when given; `leaves`: on as many as go.
#[allow(clippy::too_many_arguments)]
fn chamfer_edges(
    doc: &Document,
    chamfer: &Chamfer,
    limits: Vec<kf::FilletLimit>,
    feature: FeatureId,
    body: &Body,
    resolved: &[(EdgeId, usize)],
    reversed: bool,
    copy: Option<(FeatureId, u32)>,
    leaves: bool,
) -> Result<(Body, Left), Failure> {
    let edges: Vec<EdgeId> = resolved.iter().map(|r| r.0).collect();
    // Edges reversed on their own; one that no longer resolves is left
    // out (its chain keeps the feature's side).
    let flipped: Vec<EdgeId> = resolve_objects(
        doc,
        body,
        &chamfer.flipped,
        &mut crate::body::Lost::default(),
    )
    .into_iter()
    .map(|r| r.0)
    .collect();
    count_kernel_run();
    let spec = spec(chamfer)
        .with_reversed(reversed)
        .with_flipped(flipped)
        .with_limits(limits);
    let words = |e: &ChamferError| failure(doc, body, &edges, e);
    let mut make = |edges: &[EdgeId]| {
        recent::run("chamfer", &[&body.solid], &(edges, &spec), || {
            kc::chamfer(&body.solid, edges, &spec)
        })
    };
    let made = partly::run(body, resolved, chamfer.propagation, leaves, &mut make);
    let (done, left) = made.map_err(|e| words(&e))?;
    let left = (left.into_iter())
        .map(|(e, why)| (e, why.map(|why| words(&why))))
        .collect();
    let origins = done
        .faces
        .iter()
        .map(|origin| match origin {
            ChamferFace::Input { face, .. } => Origin::Input(*face),
            ChamferFace::Chamfer { edge, merged } => Origin::Edge {
                role: Role::Chamfer,
                edge: *edge,
                merged,
            },
            // A corner triangle, or the step where a chamfer stops: with
            // minimal propagation at a tangent edge, or at a limit.
            ChamferFace::Corner { .. } | ChamferFace::End { .. } | ChamferFace::Stop { .. } => {
                Origin::Corner(Role::Corner)
            }
        })
        .collect();
    let made = named(body, feature, resolved, done.solid, origins, copy);
    Ok((made, left))
}

/// Whether planar face `f` lies between two of the `edges` that are parallel
/// lines no more than `2·radius` apart: their fillets would meet across it and
/// remove it (a full round, a 4 mm rib at R2).
fn full_round(solid: &Solid, f: FaceId, edges: &[EdgeId], radius: f64) -> bool {
    use kangal_kernel::curve::Curve;
    use kangal_kernel::surface::Surface;
    if !matches!(solid.faces[f].surface, Surface::Plane(_)) {
        return false;
    }
    let lines: Vec<(DVec3, DVec3)> = face_edges(solid, f)
        .into_iter()
        .filter(|e| edges.contains(e))
        .filter_map(|e| match &solid.edges[e].curve {
            Curve::Line(l) => Some((l.origin, l.dir)),
            _ => None,
        })
        .collect();
    lines.iter().enumerate().any(|(i, a)| {
        lines[i + 1..].iter().any(|b| {
            a.1.cross(b.1).length() <= 1e-9
                && (b.0 - a.0).cross(a.1).length() <= 2.0 * radius + 1e-9
        })
    })
}

/// A kernel refusal as the message of a failed fillet, naming the faces.
fn fillet_failure(
    doc: &Document,
    body: &Body,
    edges: &[EdgeId],
    radius: f64,
    e: &FilletError,
) -> Failure {
    let (key, detail) = match e {
        FilletError::NoEdges => ("err_fillet_no_objects", None),
        FilletError::BadRadius => ("err_fillet_radius", None),
        FilletError::BadShape => ("err_fillet_shape", None),
        FilletError::Unsupported { edge, what, .. } => (
            "err_fillet_unsupported",
            Some(edge_words(doc, body, *edge).because(what)),
        ),
        FilletError::UnsupportedVertex { faces, what, .. } => (
            "err_fillet_vertex",
            Some(faces_words(doc, body, faces).because(what)),
        ),
        FilletError::BadSetback => ("err_fillet_setback", None),
        FilletError::Setback { edge, least, .. } => (
            "err_fillet_setback_short",
            Some(edge_words(doc, body, *edge).because(&format!(
                "at least {} mm",
                crate::command::number_text(*least, 3)
            ))),
        ),
        FilletError::DoesNotFit { faces } => {
            let mut words = faces_words(doc, body, faces);
            if faces
                .iter()
                .any(|&f| full_round(&body.solid, f, edges, radius))
            {
                words.0.push(Word::Sep(": "));
                words.0.push(Word::Key("w_fillet_full_round"));
            }
            ("err_fillet_fit", Some(words))
        }
        FilletError::Boolean(b) => (
            "err_fillet_boolean",
            Some(boolean_words(doc, body, edges, b)),
        ),
        FilletError::UnknownEdge(_) | FilletError::InvalidInput(_) => ("err_bool_input", None),
        FilletError::InvalidResult(_) => ("err_bool_result", None),
        // Variants the kernel may add later still give a message.
        #[allow(unreachable_patterns)]
        _ => ("err_bool_result", Some(Detail::raw(e.to_string()))),
    };
    Failure { key, detail }
}

/// The filleted body, with face names: `input` with the edge fillet of
/// `feature` applied. Propagation is along tangent edges (the kernel's only
/// mode). A fillet that cannot be made is a failure in words, never a
/// broken solid.
pub fn fillet(
    doc: &Document,
    built: &Build,
    fillet: &EdgeFillet,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    fillet_made(doc, built, fillet, feature, input, &mut None, false)
}

/// [`fillet`] at an update: made on the objects that resolve and on as many of
/// their edges as go together; the note naming the others is left in `note`.
pub fn fillet_noted(
    doc: &Document,
    built: &Build,
    fillet: &EdgeFillet,
    feature: FeatureId,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    fillet_made(doc, built, fillet, feature, input, note, true)
}

fn fillet_made(
    doc: &Document,
    built: &Build,
    fillet: &EdgeFillet,
    feature: FeatureId,
    input: Option<&Body>,
    note: &mut Option<Failure>,
    leaves: bool,
) -> Result<Body, Failure> {
    let (body, resolved, lost) = edges_of(
        doc,
        &fillet.objects,
        input,
        "err_fillet_no_body",
        "err_fillet_no_objects",
    )?;
    *note = lost;
    let bounds = options::bounds(doc, built, fillet, feature, body)?;
    let (made, left) = fillet_edges(doc, fillet, &bounds, feature, body, &resolved, None, leaves)?;
    let words = |(e, why)| (edge_words(doc, body, e), why);
    *note = partly::note(left.into_iter().map(words).collect(), note.take());
    Ok(made)
}

/// `fillet` on the resolved edges of `body`, its faces named as those of
/// `copy` when given; `leaves`: on as many as go.
#[allow(clippy::too_many_arguments)]
fn fillet_edges(
    doc: &Document,
    fillet: &EdgeFillet,
    bounds: &Bounds,
    feature: FeatureId,
    body: &Body,
    resolved: &[(EdgeId, usize)],
    copy: Option<(FeatureId, u32)>,
    leaves: bool,
) -> Result<(Body, Left), Failure> {
    options::check(fillet)?;
    let edges: Vec<EdgeId> = resolved.iter().map(|r| r.0).collect();
    count_kernel_run();
    let options = kf::FilletOptions {
        minimal: fillet.propagation == crate::doc::Propagation::Minimal,
        ridge: fillet.options.ridge,
    };
    let words = |e: &FilletError| {
        let mut failure = fillet_failure(doc, body, &edges, fillet.radius, e);
        if matches!(e, FilletError::DoesNotFit { .. }) {
            let words = failure.detail.take().unwrap_or_default();
            failure.detail = Some(partly::room_words(body, fillet, &edges, words));
        }
        failure
    };
    let mut make = |edges: &[EdgeId]| {
        let mut spec = options::spec(fillet, options.clone(), bounds);
        options::size_hollow(&mut spec, fillet, body, edges);
        recent::run("fillet", &[&body.solid], &(edges, &spec), || {
            kf::fillet_spec(&body.solid, edges, &spec)
        })
    };
    let made = partly::run(body, resolved, fillet.propagation, leaves, &mut make);
    let (done, left) = made.map_err(|e| words(&e))?;
    let left = (left.into_iter())
        .map(|(e, why)| (e, why.map(|why| words(&why))))
        .collect();
    let origins = done
        .faces
        .iter()
        .map(|origin| match origin {
            FilletFace::Input { face, .. } => Origin::Input(*face),
            FilletFace::Fillet { edge, merged } => Origin::Edge {
                role: Role::Fillet,
                edge: *edge,
                merged,
            },
            FilletFace::Corner { .. } | FilletFace::End { .. } | FilletFace::Stop { .. } => {
                Origin::Corner(Role::FilletCorner)
            }
        })
        .collect();
    let made = named(body, feature, resolved, done.solid, origins, copy);
    Ok((made, left))
}

/// `edges` of `body` rounded by `radius` as part of another feature; `object`
/// tells its rounds apart in their names.
pub(crate) fn round_edges(
    doc: &Document,
    body: &Body,
    edges: &[EdgeId],
    radius: f64,
    feature: FeatureId,
    object: usize,
) -> Result<Body, Failure> {
    let fillet = EdgeFillet {
        radius,
        ..EdgeFillet::new(Vec::new())
    };
    let resolved: Vec<(EdgeId, usize)> = edges.iter().map(|e| (*e, object)).collect();
    let bounds = Bounds::default();
    fillet_edges(doc, &fillet, &bounds, feature, body, &resolved, None, false).map(|m| m.0)
}

/// The outward normal of face `f` of `solid` at the middle of edge `e`.
pub(crate) fn normal_at(solid: &Solid, e: EdgeId, f: FaceId) -> DVec3 {
    let face = &solid.faces[f];
    face.normal(face.surface.project(edge_probe(solid, e).0))
}

/// Do the two faces of edge `e` meet in an inner corner?
pub(crate) fn is_hollow(solid: &Solid, e: EdgeId) -> bool {
    let (_, along) = edge_probe(solid, e);
    let Ok([f, g]) = <[FaceId; 2]>::try_from(solid.edge_faces(e)) else {
        return false;
    };
    // The material of a face is on the left of its loop.
    let mut uses = solid.faces[f].loops.iter().flatten();
    let Some(ce) = uses.find(|c| c.edge == e) else {
        return false;
    };
    let along = if ce.reversed { -along } else { along };
    let into = normal_at(solid, e, f).cross(along);
    into.dot(normal_at(solid, e, g)) > 1e-3
}

/// The kernel's radii of a variable fillet: its vertices resolved on
/// `body`. A vertex that is gone is named (`err_fillet_point_lost`).
/// Where a vertex of `body` is, or, with `at`, the picked spot projected
/// onto the edge, on whichever of its pieces lies nearest.
pub fn place(
    doc: &Document,
    body: &Body,
    vertex: &crate::naming::Meet,
    at: Option<glam::DVec3>,
) -> Result<glam::DVec3, Failure> {
    let found = match at {
        None => match body.resolve(&SubName::Vertex(vertex.clone())) {
            Ok(crate::naming::SubRef::Vertex(i)) => Some(body.solid.vertices[i]),
            _ => None,
        },
        Some(at) => options::on_edge(body, vertex, at),
    };
    found.ok_or_else(|| Failure {
        key: "err_fillet_point_lost",
        detail: Some(options::meet_words(doc, vertex)),
    })
}

fn variable_radii(
    doc: &Document,
    body: &Body,
    radius: f64,
    v: &crate::doc::VariableRadii,
) -> Result<kf::VariableRadius, Failure> {
    let mut points = Vec::new();
    for p in &v.points {
        if !(p.radius.is_finite() && p.radius > 0.0) {
            return Err("err_fillet_radius".into());
        }
        points.push((place(doc, body, &p.vertex, p.at)?, p.radius));
    }
    Ok(kf::VariableRadius {
        radius,
        points,
        law: law_kind(v.variation),
    })
}

/// The kernel's law of a radius that varies as `variation` says.
fn law_kind(variation: crate::doc::Variation) -> kf::LawKind {
    match variation {
        crate::doc::Variation::Cubic => kf::LawKind::Cubic,
        crate::doc::Variation::Linear => kf::LawKind::Linear,
    }
}

// ---- Tritangent Fillet ---------------------------------------------------------------

/// The body with the Tritangent Fillet of `feature` applied: the face to
/// remove replaced by a round tangent to it and to the two faces to fillet
/// (docs/design/fillet-tritangent.md). The faces to fillet keep their
/// names; the round is `Role::Fillet` element 1 of the feature. A case the
/// kernel cannot make is a failure naming the faces, never a broken solid.
pub fn tritangent_fillet(
    doc: &Document,
    data: &crate::doc::TritangentFillet,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_tritangent_fillet_no_body")?;
    if data.faces.len() != 2 {
        return Err("err_tritangent_fillet_faces".into());
    }
    let Some(removed) = data.removed.first() else {
        return Err("err_tritangent_fillet_removed".into());
    };
    let face = |name: &FaceName| {
        body.resolve_face(name).map_err(|_| Failure {
            key: "err_tritangent_fillet_lost",
            detail: Some(face_words(doc, name)),
        })
    };
    let keep = [face(&data.faces[0])?, face(&data.faces[1])?];
    let removed = face(removed)?;
    count_kernel_run();
    let done = recent::run("tritangent", &[&body.solid], &(keep, removed), || {
        kf::fillet_tritangent(&body.solid, keep, removed)
    })
    .map_err(|e| {
        let (key, detail) = match &e {
            FilletError::Unsupported { faces, what, .. } => (
                "err_tritangent_fillet_unsupported",
                Some(faces_words(doc, body, faces).because(what)),
            ),
            FilletError::DoesNotFit { faces } => (
                "err_tritangent_fillet_fit",
                Some(faces_words(doc, body, faces)),
            ),
            FilletError::Boolean(b) => (
                "err_tritangent_fillet_unsupported",
                Some(
                    faces_words(doc, body, &[keep[0], keep[1], removed])
                        .because_key(crate::body::boolean_reason(b)),
                ),
            ),
            FilletError::InvalidInput(_) | FilletError::UnknownEdge(_) => ("err_bool_input", None),
            _ => ("err_bool_result", None),
        };
        Failure { key, detail }
    })?;
    let first = done.edges.first().copied().unwrap_or(0);
    let origins = done
        .faces
        .iter()
        .map(|origin| match origin {
            FilletFace::Input { face, .. } => Origin::Input(*face),
            FilletFace::Fillet { edge, merged } => Origin::Edge {
                role: Role::Fillet,
                edge: *edge,
                merged,
            },
            FilletFace::Corner { .. } | FilletFace::End { .. } | FilletFace::Stop { .. } => {
                Origin::Corner(Role::FilletCorner)
            }
        })
        .collect();
    Ok(named(
        body,
        feature,
        &[(first, 0)],
        done.solid,
        origins,
        None,
    ))
}

// ---- Copies made by a pattern ------------------------------------------------------

/// What a pattern needs to re-apply a dress-up at a copy (features.md §13,
/// "Dress-ups and patterns as objects"): the dress-up, and where each of its
/// selected edges lay in the body it was applied to. A copy finds its edges
/// again by geometry, the probe points moved by the copy's motion, since the
/// faces around a mirrored edge need not be copies of the original's (a root
/// edge on the base solid).
#[derive(Clone, Debug)]
pub struct Recipe {
    pub feature: FeatureId,
    kind: RecipeKind,
    probes: Vec<Probe>,
}

#[derive(Clone, Debug)]
enum RecipeKind {
    /// With its limits in the body it was applied to.
    Chamfer(Chamfer, Vec<kf::FilletLimit>),
    /// With what its kept edges and limits were in the body it was applied
    /// to.
    Fillet(EdgeFillet, Box<options::Copied>),
}

/// One selected edge: a point inside it, its direction there, the outward
/// normals there of the face that uses it forward and of the other face,
/// and the object it was selected through.
#[derive(Clone, Copy, Debug)]
struct Probe {
    point: DVec3,
    tangent: DVec3,
    forward: DVec3,
    other: DVec3,
    object: usize,
}

/// The outward normal at `p` of the faces using edge `e`: `[forward,
/// reversed]` (the second is the first when only one face uses it).
fn edge_normals(solid: &Solid, e: EdgeId, p: DVec3) -> (DVec3, DVec3) {
    let mut forward = None;
    let mut other = None;
    for face in &solid.faces {
        for ce in face.loops.iter().flatten().filter(|ce| ce.edge == e) {
            let n = face.normal(face.surface.project(p));
            if ce.reversed {
                other.get_or_insert(n);
            } else {
                forward.get_or_insert(n);
            }
        }
    }
    let forward = forward.or(other).unwrap_or(DVec3::ZERO);
    (forward, other.unwrap_or(forward))
}

/// The point halfway along edge `e` and the unit direction there.
fn edge_probe(solid: &Solid, e: EdgeId) -> (DVec3, DVec3) {
    let edge = &solid.edges[e];
    let t = 0.5 * (edge.t0 + edge.t1);
    (edge.eval(t), edge.curve.d1(t).normalize_or_zero())
}

/// The recipe of the dress-up `feature` (`kind`), applied to `input` (the
/// body at its place in the update).
pub fn recipe(
    doc: &Document,
    built: &Build,
    kind: &crate::doc::FeatureKind,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Recipe, Failure> {
    use crate::doc::FeatureKind;
    let (kind, objects, no_body, no_objects) = match kind {
        FeatureKind::Chamfer(c) => (
            RecipeKind::Chamfer(
                c.clone(),
                match input {
                    Some(body) => options::limits(doc, built, &c.limits, feature, body)?,
                    None => Vec::new(),
                },
            ),
            &c.objects,
            "err_chamfer_no_body",
            "err_chamfer_no_objects",
        ),
        FeatureKind::EdgeFillet(f) => (
            RecipeKind::Fillet(
                f.clone(),
                Box::new(options::Copied::new(doc, built, f, feature, input)?),
            ),
            &f.objects,
            "err_fillet_no_body",
            "err_fillet_no_objects",
        ),
        _ => return Err("err_pattern_object_kind".into()),
    };
    let (body, resolved, _) = edges_of(doc, objects, input, no_body, no_objects)?;
    let probes = resolved
        .iter()
        .map(|&(e, object)| {
            let (point, tangent) = edge_probe(&body.solid, e);
            let (forward, other) = edge_normals(&body.solid, e, point);
            Probe {
                point,
                tangent,
                forward,
                other,
                object,
            }
        })
        .collect();
    Ok(Recipe {
        feature,
        kind,
        probes,
    })
}

impl Recipe {
    /// Where the selected edges lie (their probe points), moved by `t`.
    pub fn points(&self, t: &Transform) -> Vec<DVec3> {
        self.probes.iter().map(|p| t.point(p.point)).collect()
    }
}

/// The edge of `solid` through `p` running along `dir`: the only edge that
/// passes within a hair of the point, or among several the only one that
/// runs along `dir` there.
fn edge_at(solid: &Solid, p: DVec3, dir: DVec3) -> Option<EdgeId> {
    let tol = 1e-6 * (1.0 + p.length());
    let near: Vec<(EdgeId, f64)> = solid
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.seam)
        .filter_map(|(i, e)| {
            let t = e.curve.project_in(p, e.t0, e.t1);
            (e.eval(t).distance(p) < tol).then_some((i, t))
        })
        .collect();
    match near[..] {
        [] => None,
        [(e, _)] => Some(e),
        _ => {
            let along: Vec<EdgeId> = near
                .iter()
                .filter(|&&(e, t)| {
                    let d = solid.edges[e].curve.d1(t).normalize_or_zero();
                    d.cross(dir).length() < 1e-6
                })
                .map(|&(e, _)| e)
                .collect();
            match along[..] {
                [e] => Some(e),
                _ => None,
            }
        }
    }
}

/// The dress-up of `recipe` re-applied to `body` at copy `number` of
/// `pattern`, whose motion from the dress-up's own place is `t`: its edges
/// are those of `body` through the moved probe points; its faces are named
/// as that copy's. A chamfer keeps length 1 on the image of the face that
/// carries it in the original. A failure says why without naming the
/// dress-up or the copy (the pattern adds them).
pub fn reapply(
    doc: &Document,
    recipe: &Recipe,
    t: &Transform,
    body: &Body,
    pattern: FeatureId,
    number: u32,
) -> Result<Body, Failure> {
    let mut resolved: Vec<(EdgeId, usize)> = Vec::new();
    // Per edge: whether the face that uses it forward is not the image of
    // the original's (length 1 then goes on the other face).
    let mut flips: Vec<bool> = Vec::new();
    let mut perpendicular = true;
    for probe in &recipe.probes {
        let point = t.point(probe.point);
        let e = edge_at(&body.solid, point, t.direction(probe.tangent))
            .ok_or("err_pattern_dress_up_edge")?;
        if resolved.iter().any(|r| r.0 == e) {
            continue;
        }
        resolved.push((e, probe.object));
        let (forward, _) = edge_normals(&body.solid, e, point);
        flips.push(forward.dot(t.vector(probe.other)) > forward.dot(t.vector(probe.forward)));
        perpendicular &= probe.forward.dot(probe.other).abs() < 1e-9;
    }
    let copy = Some((pattern, number));
    match &recipe.kind {
        RecipeKind::Fillet(f, own) => {
            let bounds = own.moved(t, body)?;
            let feature = recipe.feature;
            fillet_edges(doc, f, &bounds, feature, body, &resolved, copy, false).map(|m| m.0)
        }
        RecipeKind::Chamfer(c, limits) => {
            // Equal lengths on perpendicular faces do not care which face
            // is which.
            let symmetric = match c.mode {
                ChamferMode::TwoLengths => c.length1 == c.length2,
                _ => (c.angle - std::f64::consts::FRAC_PI_4).abs() < 1e-12 && perpendicular,
            };
            let flip = flips.first().copied().unwrap_or(false);
            if !symmetric && flips.iter().any(|&f| f != flip) {
                return Err("err_pattern_chamfer_sides".into());
            }
            chamfer_edges(
                doc,
                c,
                options::moved_limits(limits, t),
                recipe.feature,
                body,
                &resolved,
                c.reversed ^ flip,
                copy,
                false,
            )
            .map(|m| m.0)
        }
    }
}

thread_local! {
    /// How many times this thread ran the kernel chamfer or fillet (tests of
    /// the dialogs' recomputation count them).
    #[doc(hidden)]
    pub static KERNEL_RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn count_kernel_run() {
    KERNEL_RUNS.with(|n| n.set(n.get() + 1));
}

/// The objects as selectable names (for the selection while the dialog
/// is open).
pub fn sub_names(objects: &[ChamferObject]) -> Vec<SubName> {
    objects.iter().filter_map(ChamferObject::sub_name).collect()
}
