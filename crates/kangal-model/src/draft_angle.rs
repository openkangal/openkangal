// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Draft Angle feature: faces of the body turned about their curve on
//! the neutral element so that they make the draft angle with the pulling
//! direction (docs/design/draft_angle.md).
//!
//! The faces it names are names in the body as it is before the draft.
//! Picked faces are propagated along tangent edges; with Selection by
//! neutral face the faces are found around the neutral face at every
//! update. The kernel keeps the topology, so every face keeps its name;
//! with a parting element a face cut by it becomes pieces of the same name
//! (`number_pieces`), and what is left of the cut (a step between the
//! drafted and the kept side) is named `Side` of the draft feature.

use crate::body::{face_words, number_pieces, Body, Detail, Failure, Lost};
use crate::build::Build;
use crate::doc::{Document, DraftAngle, FeatureId, Reference};
use crate::naming::{FaceName, Role, SubName};
use crate::sketch::ElementId;
use crate::transformation::{resolve as resolve_ref, Geometry};
use kangal_kernel::brep::{FaceId, Solid};
use kangal_kernel::draft::{self as kd, DraftError, DraftFace, DraftSpec, Drafted, Needed};
use kangal_kernel::geom::Plane;

/// The input face called `name`, or a failure naming it.
fn resolve(doc: &Document, body: &Body, name: &FaceName) -> Result<FaceId, Failure> {
    body.resolve_face(name).map_err(|key| Failure {
        key,
        detail: Some(face_words(doc, name)),
    })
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

/// A kernel refusal as the message of a failed draft, naming the faces.
pub fn failure(doc: &Document, body: &Body, e: &DraftError) -> Failure {
    let faces = |f: &[FaceId]| Some(faces_words(doc, body, f));
    let (key, detail) = match e {
        DraftError::NoFaces => ("err_draft_angle_no_faces", None),
        DraftError::BadValue(what) => {
            ("err_draft_angle_value", Some(Detail::raw(what.to_string())))
        }
        DraftError::UnsupportedSurface { face, what } => (
            "err_draft_angle_surface",
            Some(faces_words(doc, body, &[*face]).because(what)),
        ),
        DraftError::ParallelToNeutral { face } => ("err_draft_angle_parallel", faces(&[*face])),
        DraftError::Unreachable { face } => ("err_draft_angle_unreachable", faces(&[*face])),
        DraftError::TangentFaces { faces: f } => ("err_draft_angle_tangent", faces(f)),
        DraftError::Unsupported { faces: f, what } => (
            "err_draft_angle_unsupported",
            Some(faces_words(doc, body, f).because(what)),
        ),
        DraftError::DoesNotFit { faces: f } => ("err_draft_angle_fit", faces(f)),
        DraftError::Boolean(_) => ("err_draft_angle_parting_cut", None),
        DraftError::UnknownFace(_) | DraftError::InvalidInput(_) => ("err_bool_input", None),
        DraftError::InvalidResult(_) => ("err_bool_result", None),
        // Variants the kernel may add later still give a message.
        #[allow(unreachable_patterns)]
        _ => ("err_bool_result", Some(Detail::raw(e.to_string()))),
    };
    Failure { key, detail }
}

/// The geometry of a reference at the draft's place in the update.
fn geometry(
    doc: &Document,
    built: &Build,
    body: &Body,
    feature: Option<FeatureId>,
    r: &Reference,
) -> Result<Geometry, Failure> {
    resolve_ref(doc, built, Some(body), feature, r).map_err(Failure::from)
}

/// A plane, or the failure `key`.
fn plane_of(g: Geometry, key: &'static str) -> Result<Plane, Failure> {
    match g {
        Geometry::Plane(p) => Ok(p),
        _ => Err(key.into()),
    }
}

/// The faces to draft, as faces of `body`: the picked faces, or the faces
/// around the neutral face, propagated along tangent edges. Propagation never
/// enters a plane parallel to the neutral element: such a plane has nothing to
/// turn about, and the round joining it to a drafted face follows the draft.
pub fn faces_to_draft(
    doc: &Document,
    built: &Build,
    body: &Body,
    feature: Option<FeatureId>,
    data: &DraftAngle,
) -> Result<Vec<FaceId>, Failure> {
    faces_to_draft_noted(doc, built, body, feature, data, &mut Lost::default())
}

/// [`faces_to_draft`], leaving out the picked faces that no longer resolve
/// and naming them in `lost` (`body::Lost`); fails when every one is lost.
fn faces_to_draft_noted(
    doc: &Document,
    built: &Build,
    body: &Body,
    feature: Option<FeatureId>,
    data: &DraftAngle,
    lost: &mut Lost,
) -> Result<Vec<FaceId>, Failure> {
    let solid = &body.solid;
    let normal = frame_of(doc, built, body, feature, data)
        .ok()
        .map(|(neutral, ..)| neutral.normal());
    let closure = |seeds: &[FaceId], stop: &[FaceId]| match normal {
        Some(m) => kd::tangent_closure_to_draft(solid, seeds, stop, m),
        None => kd::tangent_closure(solid, seeds, stop),
    };
    if data.by_neutral {
        let Some(Reference::Sub(SubName::Face(name))) = &data.neutral else {
            return Err("err_draft_angle_by_neutral".into());
        };
        resolve(doc, body, name)?;
        let neutral = body.resolve_faces(name)?;
        let neutrals = if data.propagation {
            kd::tangent_closure(solid, &neutral, &[])
        } else {
            neutral
        };
        let around = kd::faces_around(solid, &neutrals);
        return Ok(closure(&around, &neutrals));
    }
    if data.all_walls {
        let found = walls(doc, built, body, feature, data)?;
        let mut all = found.along;
        all.extend(found.against);
        let stop = match &data.neutral {
            Some(Reference::Sub(SubName::Face(n))) => body.resolve_faces(n).unwrap_or_default(),
            _ => Vec::new(),
        };
        return Ok(closure(&all, &stop));
    }
    let mut picked = Vec::with_capacity(data.faces.len());
    for name in &data.faces {
        match body.resolve_faces(name) {
            Ok(faces) => picked.extend(faces),
            Err(key) => lost.add(key, face_words(doc, name)),
        }
    }
    if picked.is_empty() && !lost.is_empty() {
        return Err(std::mem::take(lost).failure());
    }
    // The walls beside the rounds are found when they turn.
    if data.from_round {
        return Ok(picked);
    }
    // The neutral face itself is never propagated into.
    let stop: Vec<FaceId> = match &data.neutral {
        Some(Reference::Sub(SubName::Face(n))) => body.resolve_faces(n).unwrap_or_default(),
        _ => Vec::new(),
    };
    Ok(closure(&picked, &stop))
}

/// The neutral plane, the pulling direction and the parting plane the data
/// stand for at the draft's place.
pub fn frame_of(
    doc: &Document,
    built: &Build,
    body: &Body,
    feature: Option<FeatureId>,
    data: &DraftAngle,
) -> Result<(Plane, glam::DVec3, Option<Plane>), Failure> {
    let own = match &data.pulling {
        None => None,
        Some(r) => Some(
            geometry(doc, built, body, feature, r)?
                .direction()
                .ok_or("err_draft_angle_pulling_kind")?,
        ),
    };
    let neutral = if data.from_round {
        across(own.ok_or("err_draft_angle_no_pulling")?)
    } else {
        let r = data.neutral.as_ref().ok_or("err_draft_angle_no_neutral")?;
        plane_of(
            geometry(doc, built, body, feature, r)?,
            "err_draft_angle_neutral_kind",
        )?
    };
    let pull = own.unwrap_or_else(|| default_pull(body, data, &neutral));
    let pull = if data.reverse { -pull } else { pull };
    let parting = if data.parting_is_neutral {
        Some(neutral)
    } else {
        match &data.parting {
            Some(r) => Some(plane_of(
                geometry(doc, built, body, feature, r)?,
                "err_draft_angle_parting_kind",
            )?),
            None => None,
        }
    };
    Ok((neutral, pull, parting))
}

/// The walls of `body` that lean less than the draft asks for, by the way they
/// leave the mould.
pub fn walls(
    doc: &Document,
    built: &Build,
    body: &Body,
    feature: Option<FeatureId>,
    data: &DraftAngle,
) -> Result<Needed, Failure> {
    let (_, pull, _) = frame_of(doc, built, body, feature, data)?;
    let found = kd::needed(&body.solid, pull, data.angle.abs());
    found.ok_or_else(|| "err_bool_input".into())
}

/// The note of the walls no turning helps, by name.
fn left_note(doc: &Document, body: &Body, found: &Needed) -> Option<Failure> {
    let key = match (found.hidden.is_empty(), found.partly.is_empty()) {
        (true, true) => return None,
        (true, false) => "w_draft_angle_partly",
        (false, _) => "w_draft_angle_hidden",
    };
    let faces: Vec<FaceId> = found.hidden.iter().chain(&found.partly).copied().collect();
    Some(Failure {
        key,
        detail: Some(faces_words(doc, body, &faces)),
    })
}

/// The plane through the origin square to `pull`: a draft from a round has no
/// neutral element.
fn across(pull: glam::DVec3) -> Plane {
    let n = pull.normalize();
    let x = n.any_orthogonal_vector().normalize();
    Plane {
        origin: glam::DVec3::ZERO,
        x,
        y: n.cross(x),
    }
}

/// The pulling direction when none is picked: the normal of a plane; with a
/// face of the part as neutral element, the face's normal turned toward the
/// faces to draft, so the part narrows away from the neutral face as a casting
/// does from its parting face (a bottom face pulls up, a top face down, the top
/// of a flange up into the hub on it). Selection by neutral face: into the
/// material. Faces on both sides of the neutral face, or none found, or a
/// parting element: its outward normal. Reverse direction turns the result
/// over.
fn default_pull(body: &Body, data: &DraftAngle, neutral: &Plane) -> glam::DVec3 {
    let n = neutral.normal();
    // With a parting element the side the pull points to is the side
    // drafted: the normal, as the user picks it.
    let parting = data.parting_is_neutral || data.parting.is_some();
    if parting || !matches!(&data.neutral, Some(Reference::Sub(SubName::Face(_)))) {
        return n;
    }
    if data.by_neutral || data.all_walls {
        return -n;
    }
    let solid = &body.solid;
    let mut side = 0.0;
    for f in data
        .faces
        .iter()
        .flat_map(|name| body.resolve_faces(name).unwrap_or_default())
    {
        // The middle of every edge of the face, measured from the neutral
        // face: a face on its side of it counts by how far it reaches.
        for ce in solid.faces[f].loops.iter().flatten() {
            let e = &solid.edges[ce.edge];
            side += (e.eval(0.5 * (e.t0 + e.t1)) - neutral.origin).dot(n);
        }
    }
    if side < -kangal_kernel::tol::LINEAR {
        -n
    } else {
        n
    }
}

/// The drafted body, with face names: `input` with the draft of `feature`
/// applied (`None`: a draft being made, after every feature). A draft that
/// cannot be made is a failure in words, never a broken solid.
pub fn draft_angle(
    doc: &Document,
    built: &Build,
    data: &DraftAngle,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    draft_angle_noted(doc, built, data, feature, input, &mut None)
}

/// `turned`, whose faces are those of the solid before `one`, made on what
/// `one` left; the faces it answers are those of before `one`.
fn both(
    run: impl Fn(&Solid, &DraftSpec) -> Result<Drafted, DraftError>,
    turned: &DraftSpec,
    one: Drafted,
) -> Result<Drafted, DraftError> {
    let before = |i: usize| match &one.faces[i] {
        DraftFace::Input { face, .. } => Some(*face),
        DraftFace::Parting => None,
    };
    let chosen = |i: &usize| before(*i).is_some_and(|f| turned.faces.contains(&f));
    let spec = DraftSpec {
        faces: (0..one.faces.len()).filter(chosen).collect(),
        ..turned.clone()
    };
    let mut two = run(&one.solid, &spec)?;
    for f in &mut two.faces {
        if let DraftFace::Input { face, .. } = f {
            *f = one.faces[*face].clone();
        }
    }
    Ok(two)
}

/// [`draft_angle`], made on the picked faces that resolve; the note naming
/// those that did not is left in `note` (`body::Lost`).
pub fn draft_angle_noted(
    doc: &Document,
    built: &Build,
    data: &DraftAngle,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let body = input.ok_or("err_draft_angle_no_body")?;
    let mut lost = Lost::default();
    let faces = faces_to_draft_noted(doc, built, body, feature, data, &mut lost)?;
    *note = lost.note();
    let (neutral, pull, parting) = frame_of(doc, built, body, feature, data)?;
    // Walls that leave against the pull lean the other way; a parting element
    // shares them out itself.
    let mut against = Vec::new();
    let mut faces = faces;
    if data.all_walls {
        let found = walls(doc, built, body, feature, data)?;
        *note = left_note(doc, body, &found);
        if faces.is_empty() {
            return Err("err_draft_angle_none_needed".into());
        }
        if parting.is_none() && !found.against.is_empty() {
            against = kd::tangent_closure_to_draft(&body.solid, &found.against, &[], pull);
            against.retain(|f| !found.along.contains(f));
            faces.retain(|f| !against.contains(f));
        }
    }
    if faces.is_empty() && against.is_empty() {
        return Err("err_draft_angle_no_faces".into());
    }
    let mut spec = DraftSpec::new(faces, data.angle, neutral).with_pull(pull);
    spec.reflect = data.from_round;
    for p in &data.points {
        let at = crate::dress_up::place(doc, body, &p.vertex, p.at)?;
        spec = spec.with_point(at, p.angle);
    }
    if let Some(p) = parting {
        spec = spec
            .with_parting(p)
            .with_both_sides(data.parting_is_neutral && data.both_sides)
            .with_other_angle(data.other_angle.filter(|_| data.both_sides));
    }
    for (limit, reversed) in [
        (&data.limit, data.limit_reversed),
        (&data.second_limit, data.second_limit_reversed),
    ] {
        let Some(r) = limit else { continue };
        let p = plane_of(
            geometry(doc, built, body, feature, r)?,
            "err_draft_angle_limit_kind",
        )?;
        spec = spec.with_limit(if reversed {
            Plane {
                origin: p.origin,
                x: p.y,
                y: p.x,
            }
        } else {
            p
        });
    }
    let cut = parting.is_some() || !spec.limits.is_empty();
    crate::dress_up::count_kernel_run();
    let run = |solid: &Solid, spec: &DraftSpec| {
        kangal_kernel::recent::run("draft", &[solid], spec, || kd::draft(solid, spec))
    };
    let turned = DraftSpec {
        faces: against,
        pull: -pull,
        ..spec.clone()
    };
    let done = match (spec.faces.is_empty(), turned.faces.is_empty()) {
        (false, true) => run(&body.solid, &spec),
        (true, _) => run(&body.solid, &turned),
        (false, false) => run(&body.solid, &spec).and_then(|one| both(run, &turned, one)),
    }
    .map_err(|e| failure(doc, body, &e))?;
    let step = FaceName {
        feature: feature.unwrap_or(FeatureId(0)),
        role: Role::Side,
        element: ElementId(0),
        piece: 0,
        instance: None,
        seen: None,
    };
    let mut names: Vec<FaceName> = done
        .faces
        .iter()
        .map(|f| match f {
            DraftFace::Input { face, .. } => body.faces[*face],
            DraftFace::Parting => step,
        })
        .collect();
    let mut merged = Vec::new();
    for (i, f) in done.faces.iter().enumerate() {
        if let DraftFace::Input { face, .. } = f {
            merged.extend(
                body.merged
                    .iter()
                    .filter(|(g, _)| g == face)
                    .map(|(_, name)| (i, *name)),
            );
        }
    }
    if cut {
        number_pieces(&done.solid, &mut names);
    }
    Ok(Body {
        solid: done.solid,
        faces: names,
        merged,
        lone: Vec::new(),
    })
}
