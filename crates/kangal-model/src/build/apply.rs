// SPDX-License-Identifier: AGPL-3.0-or-later
//! One feature applied to the solid of its body, and why it could not be.

use super::{sketch_near, tangent_plane, BodyState, Build, ThreadCopy};
use crate::body::{Body, Failure};
use crate::doc::{Document, Extrusion, FeatureId, FeatureKind, Revolution};
use crate::effect;
use crate::extrude::{self, Kind};
use crate::naming::{FaceName, SubName};
use crate::sketch::{Sketch, Support};
use crate::update::{missing_key, Key};
use crate::{hole, revolution};
use kangal_kernel::boolean::Operation;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use std::sync::Arc;

/// The tool (the extruded profile) of a pad or pocket, with face names.
/// `editing` is the feature being redefined, `None` for a new one: up-to
/// limits look at the body as it was before it.
pub fn extrusion_tool(
    doc: &Document,
    built: &Build,
    ext: &Extrusion,
    kind: Kind,
    editing: Option<FeatureId>,
) -> Result<Body, Failure> {
    let input = built.input(doc, editing);
    let feature = editing.unwrap_or(FeatureId(0));
    let geometry = |f: FeatureId| built.body(built.home(f));
    // On a texture, which is no body: Up to Last of a cut.
    if input.is_none() && kind == Kind::Pocket {
        let ext = crate::texture_reach::pocket(doc, built, ext, editing);
        return extrude::tool(doc, built, &ext, kind, feature, None, &geometry);
    }
    extrude::tool(doc, built, ext, kind, feature, input.as_deref(), &geometry)
}

/// The tool (the revolved profile) of a shaft (`adds`) or groove, with
/// face names. `editing` is the feature being redefined, `None` for a new
/// one: an edge used as the axis and Merge ends look at the body as it was
/// before it.
pub fn revolution_tool(
    doc: &Document,
    built: &Build,
    rev: &Revolution,
    editing: Option<FeatureId>,
    adds: bool,
) -> Result<Body, Failure> {
    let input = built.input(doc, editing);
    let feature = editing.unwrap_or(FeatureId(0));
    let geometry = |f: FeatureId| built.body(built.home(f));
    revolution::tool(doc, built, rev, feature, input.as_deref(), adds, &geometry)
}

/// The threads the pattern `pattern` of the body `body` carries to its
/// copies (thread_tap.md, "Patterns"): every thread of the body before it
/// whose face a copied feature made, moved with that feature's copies;
/// for a pattern of the whole solid, every thread of the body and every
/// copy of one so far. `result` is the body after the pattern, where the
/// copied faces are looked up.
pub(super) fn thread_copies(
    doc: &Document,
    built: &Build,
    pattern: FeatureId,
    body: FeatureId,
    placed: &[crate::pattern::Placement],
    result: &Body,
) -> Vec<ThreadCopy> {
    if placed.is_empty() {
        return Vec::new();
    }
    let before = |id: FeatureId| doc.body_of(id) == Some(body) && doc.precedes(id, pattern);
    let face_in_result = |name: FaceName| {
        result
            .faces
            .iter()
            .find(|f| {
                f.feature == name.feature
                    && f.role == name.role
                    && f.element == name.element
                    && f.instance == name.instance
            })
            .copied()
    };
    let mut out = Vec::new();
    for (thread, geometry) in &built.threads {
        if !before(*thread) {
            continue;
        }
        let Some(FeatureKind::ThreadTap(t)) = doc.feature(*thread).map(|f| &f.kind) else {
            continue;
        };
        let lateral = geometry.face;
        // The first face says what the thread goes with; a further one goes
        // with the feature that made it.
        let first = matches!(&t.lateral, Some(crate::doc::Reference::Sub(SubName::Face(f)))
            if Some(*f) == lateral);
        let support = match (first, lateral) {
            (false, Some(face)) => face.instance.is_none().then_some(face.feature),
            _ => crate::pattern::thread_support(t),
        };
        for p in placed {
            let carried = match p.source {
                None => true,
                Some(source) => support == Some(source),
            };
            if !carried {
                continue;
            }
            out.push(ThreadCopy {
                pattern,
                thread: *thread,
                number: p.number,
                face: lateral
                    .filter(|_| p.direct)
                    .and_then(|f| face_in_result(f.copied(pattern, p.number))),
                geometry: geometry.transformed(&p.transform),
            });
        }
    }
    // A pattern of the whole solid copies the copies made so far as well.
    for c in &built.thread_copies {
        if !before(c.pattern) {
            continue;
        }
        for p in placed.iter().filter(|p| p.source.is_none()) {
            out.push(ThreadCopy {
                pattern,
                thread: c.thread,
                number: p.number,
                face: c
                    .face
                    .and_then(|f| face_in_result(f.copied(pattern, p.number))),
                geometry: c.geometry.transformed(&p.transform),
            });
        }
    }
    out
}

/// The solid of a pad that does not exist yet (previews).
pub fn pad_solid(doc: &Document, built: &Build, pad: &Extrusion) -> Result<Solid, &'static str> {
    extrusion_tool(doc, built, pad, Kind::Pad, None)
        .map(|b| b.solid)
        .map_err(|f| f.key)
}

/// The body's solid after applying a sketch-based feature, a dress-up, a
/// transformation (Translation, Rotation, Symmetry) or a pattern to
/// `input`. The tool of a sketch-based feature is left in `tool_out` once it
/// is made (even when the body then refuses it); what a pattern left out, in
/// `note_out`; where its copies went, in `placed_out`.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
    input: Option<&Body>,
    negative: bool,
    geometry: crate::operations::BodyOf,
    tool_out: &mut Option<Arc<Body>>,
    note_out: &mut Option<Failure>,
    placed_out: &mut Vec<crate::pattern::Placement>,
) -> Result<Body, Failure> {
    // A step of a sheet, a pattern of its cutouts too, replays the body's sheet
    // (sheetmetal-core.md).
    if crate::sheet_metal::is_step(doc, kind) {
        return crate::sheet_metal::apply(doc, built, feature, note_out);
    }
    // A dress-up feature changes the body's solid itself.
    match kind {
        FeatureKind::Chamfer(c) => {
            return crate::dress_up::chamfer_noted(doc, built, c, feature, input, note_out)
        }
        FeatureKind::EdgeFillet(f) => {
            return crate::dress_up::fillet_noted(doc, built, f, feature, input, note_out)
        }
        FeatureKind::Shell(s) => {
            return crate::shell::shell_noted(doc, s, feature, input, note_out)
        }
        FeatureKind::Thickness(t) => {
            return crate::thickness::thickness_noted(doc, t, feature, input, note_out)
        }
        FeatureKind::DraftAngle(x) => {
            return crate::draft_angle::draft_angle_noted(
                doc,
                built,
                x,
                Some(feature),
                input,
                note_out,
            )
        }
        // The solid does not change (`build_in` gives a thread its own step).
        FeatureKind::ThreadTap(_) => {
            return input
                .cloned()
                .ok_or(Failure::from("err_thread_tap_no_body"))
        }
        FeatureKind::Split(x) => {
            return crate::cutting::split_noted(
                doc,
                built,
                x,
                Some(feature),
                input,
                geometry,
                note_out,
            )
        }
        FeatureKind::RemoveFace(x) => {
            return crate::defeature::remove_face_noted(doc, x, feature, input, note_out)
        }
        FeatureKind::ReplaceFace(x) => {
            return crate::defeature::replace_face_noted(
                doc,
                built,
                x,
                Some(feature),
                input,
                geometry,
                note_out,
            )
        }
        FeatureKind::MoveFace(x) => {
            return crate::move_face::move_face_noted(doc, built, x, Some(feature), input, note_out)
        }
        FeatureKind::RemoveLump(x) => {
            return crate::defeature::remove_lump_noted(doc, x, input, note_out)
        }
        FeatureKind::SewSurface(x) => {
            return crate::sew_surface::sew(doc, built, x, Some(feature), input, geometry)
        }
        FeatureKind::TritangentFillet(x) => {
            return crate::dress_up::tritangent_fillet(doc, x, feature, input)
        }
        FeatureKind::FaceFillet(x) => return crate::dress_up::face_fillet(doc, x, feature, input),
        // new-tool: apply
        kind if kind.is_pattern() => {
            let (body, note, placed) = crate::pattern::apply(doc, built, kind, feature, input)?;
            *note_out = note;
            *placed_out = placed;
            return Ok(body);
        }
        _ => {}
    }
    // Whether the tool adds material, and the messages of a removing
    // feature without material / leaving none.
    let (tool, adds, no_body, empty) = match kind {
        FeatureKind::Pad(ext) => (
            extrude::tool(doc, built, ext, Kind::Pad, feature, input, geometry)?,
            true,
            "",
            "",
        ),
        FeatureKind::Pocket(ext) => (
            extrude::tool(doc, built, ext, Kind::Pocket, feature, input, geometry)?,
            false,
            "err_pocket_no_body",
            "err_pocket_empty",
        ),
        FeatureKind::Shaft(rev) => (
            revolution::tool(doc, built, rev, feature, input, true, geometry)?,
            true,
            "",
            "",
        ),
        FeatureKind::Groove(rev) => (
            revolution::tool(doc, built, rev, feature, input, false, geometry)?,
            false,
            "err_groove_no_body",
            "err_groove_empty",
        ),
        FeatureKind::Stiffener(x) => (
            crate::stiffener::tool(doc, built, x, feature, input)?,
            true,
            "err_stiffener_no_body",
            "",
        ),
        FeatureKind::Rib(x) => (
            crate::rib::tool(doc, built, x, true, Some(feature), input, geometry)?,
            true,
            "",
            "",
        ),
        FeatureKind::Slot(x) => (
            crate::rib::tool(doc, built, x, false, Some(feature), input, geometry)?,
            false,
            "err_slot_no_body",
            "err_slot_empty",
        ),
        FeatureKind::SolidCombine(x) => (
            crate::solid_combine::tool(doc, built, x, Some(feature), input, geometry)?,
            true,
            "",
            "",
        ),
        FeatureKind::MultiSections(x) => (
            crate::multi_sections::tool(doc, built, x, Some(feature), input, geometry)?,
            true,
            "",
            "",
        ),
        FeatureKind::RemovedMultiSections(x) => (
            crate::multi_sections::tool(doc, built, x, Some(feature), input, geometry)?,
            false,
            "err_ms_no_body",
            "err_ms_empty",
        ),
        FeatureKind::ThickSurface(x) => (
            crate::cutting::thick_tool(doc, built, x, Some(feature), geometry)?,
            true,
            "",
            "",
        ),
        // Plies without a solid leave the body as it is.
        FeatureKind::Layup(x) if !x.solid => {
            let laid = crate::layup::resolve(doc, built, x, feature, geometry)?;
            *note_out = laid.remark();
            let empty = || Body::new(kangal_kernel::brep::Solid::default(), Vec::new());
            return Ok(input.cloned().unwrap_or_else(empty));
        }
        FeatureKind::Layup(x) => {
            let laid = crate::layup::resolve(doc, built, x, feature, geometry)?;
            *note_out = laid.remark();
            (crate::layup::tool(&laid, feature)?, true, "", "")
        }
        FeatureKind::CloseSurface(x) => (
            crate::cutting::close_tool(doc, built, x, Some(feature), geometry)?,
            true,
            "",
            "",
        ),
        FeatureKind::SolidConversion(x) => (
            crate::texture_solid::tool(doc, built, x, feature, note_out)?,
            true,
            "",
            "",
        ),
        FeatureKind::DatumSolid(x) => (crate::import::stored::tool(x, feature)?, true, "", ""),
        FeatureKind::Piece(x) => (crate::pieces::tool(doc, built, x, feature)?, true, "", ""),
        FeatureKind::MouldHalves(x) => (
            crate::mould_halves::tool(doc, built, x, feature, geometry)?,
            true,
            "",
            "",
        ),
        FeatureKind::BladedWheel(x) => (
            crate::bladed_wheel::tool(doc, built, x, Some(feature), input)?,
            true,
            "",
            "",
        ),
        FeatureKind::Volute(x) => (
            crate::volute::tool(doc, built, x, Some(feature), input)?,
            true,
            "",
            "",
        ),
        FeatureKind::MouldHoles(x) => {
            let made = crate::mould_holes::made(doc, built, x, Some(feature), input, geometry)?;
            *note_out = made.note(doc);
            let (no_body, empty) = ("err_hole_no_body", "err_hole_empty");
            (made.body, x.adds(), no_body, empty)
        }
        FeatureKind::Lens(x) => (
            crate::lens::tool(doc, built, x, Some(feature), input)?,
            true,
            "",
            "",
        ),
        FeatureKind::CableBundle(x) => (
            crate::cable_bundle::tool(doc, built, x, Some(feature), input, note_out)?,
            true,
            "",
            "",
        ),
        FeatureKind::PipeRun(x) => (
            crate::pipe_run::tool(doc, built, x, Some(feature), input, note_out)?,
            true,
            "",
            "",
        ),
        FeatureKind::Hose(x) => (
            crate::hose::tool(doc, built, x, Some(feature), input, note_out)?,
            true,
            "",
            "",
        ),
        FeatureKind::StandardPart(x) => (
            crate::standard_part::tool(doc, built, x, Some(feature), input)?,
            true,
            "",
            "",
        ),
        FeatureKind::Frame(x) => (
            crate::frame::tool(doc, built, x, Some(feature), input, geometry, note_out)?,
            true,
            "",
            "",
        ),
        FeatureKind::Hole(h) => (
            hole::tool(doc, built, h, feature, input)?,
            false,
            "err_hole_no_body",
            "err_hole_empty",
        ),
        kind if kind.is_transformation() => {
            return crate::transformation::apply(doc, built, kind, feature, input)
        }
        _ => return Err("err_bool_input".into()),
    };
    let tool = Arc::new(tool);
    *tool_out = Some(tool.clone());
    // A tube whose hollow stays open goes in as a full bar and is opened then.
    if let (FeatureKind::Rib(x), Some(body), false) = (kind, input, negative) {
        if let Some(out) = crate::rib::joined(doc, built, x, Some(feature), body, geometry)? {
            return Ok(out);
        }
    }
    // The rounds of a rib lie on the part as well: they are made on both.
    if let FeatureKind::Stiffener(x) = kind {
        if x.mould.is_round() {
            if negative {
                return Err("err_stiffener_round_negative".into());
            }
            return crate::stiffener::stiffener(doc, built, x, feature, input);
        }
    }
    // A body whose first material is a removal holds removed material
    // (`body_sign`): a removal unites with it, an addition cuts it.
    if negative {
        return match (adds, input) {
            (false, None) => Ok((*tool).clone()),
            (true, None) => Err("err_negative_no_body".into()),
            (false, Some(body)) => effect::noted(doc, Operation::Unite, body, &tool, note_out)?
                .ok_or_else(|| "err_bool_result".into()),
            (true, Some(body)) => effect::noted(doc, Operation::Subtract, body, &tool, note_out)?
                .ok_or_else(|| "err_bool_result".into()),
        };
    }
    match (adds, input) {
        (true, None) => Ok((*tool).clone()),
        (false, None) => Err(no_body.into()),
        (true, Some(body)) => effect::noted(doc, Operation::Unite, body, &tool, note_out)?
            .ok_or_else(|| "err_bool_result".into()),
        (false, Some(body)) => effect::noted(doc, Operation::Subtract, body, &tool, note_out)?
            .ok_or_else(|| empty.into()),
    }
}

/// The tool of `feature` alone, made anew from `doc`, which may have other
/// sizes than the part `built` was made of (a pattern's copy with sizes of its
/// own). What the body makes of it does not matter.
pub(crate) fn tool_alone(
    doc: &Document,
    built: &Build,
    feature: FeatureId,
) -> Result<Arc<Body>, Failure> {
    let kind = &doc.feature(feature).ok_or("err_ref_missing")?.kind;
    let input = built.input(doc, Some(feature));
    let geometry = |f: FeatureId| built.body(built.home(f));
    let mut tool = None;
    let made = apply(
        doc,
        built,
        kind,
        feature,
        input.as_deref(),
        false,
        &geometry,
        &mut tool,
        &mut None,
        &mut Vec::new(),
    );
    match (tool, made) {
        (Some(tool), _) => Ok(tool),
        (None, Err(why)) => Err(why),
        (None, Ok(_)) => Err("err_pattern_object_failed".into()),
    }
}

/// The slot of `body` in the update's body states (added when it is new,
/// with the key of a body that is not in the order).
pub(super) fn slot_of(
    bodies: &mut Vec<BodyState>,
    states: &mut Vec<Key>,
    body: FeatureId,
) -> usize {
    match bodies.iter().position(|b| b.0 == body) {
        Some(slot) => slot,
        None => {
            bodies.push((body, None));
            states.push(missing_key(body));
            bodies.len() - 1
        }
    }
}

/// The plane of a sketch's support during the update: faces are looked up
/// in their body as it is at this point of the update order.
pub(super) fn update_support(
    doc: &Document,
    built: &Build,
    bodies: &[BodyState],
    sketch: &Sketch,
) -> Result<Plane, &'static str> {
    match &sketch.support {
        Support::Plane(id) => crate::reference::plane_feature(doc, built, *id),
        Support::Frame { system, part } => crate::reference::frame_plane(
            doc,
            built,
            crate::reference::FrameRef::of(*system, *part),
        ),
        Support::Face(name) => {
            if !built.members.iter().any(|m| m.0 == name.feature) {
                return Err("err_upstream");
            }
            // The body that holds the face now: the one it was made in, or
            // the body that body was operated into.
            let body = built.home(name.feature);
            let body = bodies
                .iter()
                .find(|b| b.0 == body)
                .and_then(|b| b.1.as_deref())
                .ok_or("err_upstream")?;
            let near = sketch_near(doc, built, sketch);
            let face = body.resolve_face_near(name, Some(&near))?;
            body.solid.faces[face]
                .plane()
                .ok_or("err_support_not_planar")
        }
        Support::TangentAt { face: name, at } => {
            if !built.members.iter().any(|m| m.0 == name.feature) {
                return Err("err_upstream");
            }
            let body = built.home(name.feature);
            let body = bodies
                .iter()
                .find(|b| b.0 == body)
                .and_then(|b| b.1.as_deref())
                .ok_or("err_upstream")?;
            let face = body.resolve_face(name)?;
            tangent_plane(&body.solid, face, *at)
        }
    }
}

/// The messages of a feature that found no material (or no operated body)
/// to work on: when that is because earlier features failed, it says so.
const NO_MATERIAL: &[&str] = &[
    "err_pocket_no_body",
    "err_groove_no_body",
    "err_hole_no_body",
    "err_chamfer_no_body",
    "err_fillet_no_body",
    "err_pattern_no_body",
    "err_transform_no_body",
    "err_remove_no_body",
    "err_intersect_no_body",
    "err_limit_no_body",
    "err_thread_tap_no_body",
    "err_negative_no_body",
];

/// Is `key` the failure of a feature that lost its material or its input
/// rather than a reference: nothing to work on ([`NO_MATERIAL`], an empty
/// operated body) or an earlier feature that failed (`err_upstream`)?
/// Deactivate lists only the other failures as breaks
/// ([`Document::deactivation_breaks`]).
pub(crate) fn lost_material(key: &str) -> bool {
    NO_MATERIAL.contains(&key) || matches!(key, "err_bool_body_empty" | "err_upstream")
}

/// The failure of `feature` in words that point at the cause (features.md
/// §14, "An input failed"): a feature that found no material, an operated
/// body without material, a lost reference or a failed input, while an
/// earlier feature of its body (of the operated body; one of its inputs)
/// failed, reports `err_upstream` naming those features instead of
/// sending the user to pad something first. Any other failure is its own.
pub(super) fn input_failure(
    doc: &Document,
    out: &Build,
    feature: FeatureId,
    body: FeatureId,
    operated: Option<FeatureId>,
    e: Failure,
) -> Failure {
    let failed_before = |body: FeatureId| -> Vec<FeatureId> {
        doc.members(body)
            .into_iter()
            .take_while(|&m| m != feature)
            .filter(|&m| out.failed(m) && doc.feature(m).is_some_and(|f| f.kind.is_solid_feature()))
            .collect()
    };
    let mut culprits = if NO_MATERIAL.contains(&e.key) {
        failed_before(body)
    } else if e.key == "err_bool_body_empty" {
        operated.map(failed_before).unwrap_or_default()
    } else if matches!(
        e.key,
        "err_ref_missing" | "err_ref_ambiguous" | "err_upstream"
    ) {
        let mut deps = doc
            .feature(feature)
            .map(|f| f.kind.depends_on())
            .unwrap_or_default();
        deps.dedup();
        deps.into_iter().filter(|&d| out.failed(d)).collect()
    } else {
        Vec::new()
    };
    // Name the features that failed for their own reason when there are
    // any (not those that only report a failed input themselves).
    if culprits
        .iter()
        .any(|&c| out.error(c) != Some("err_upstream"))
    {
        culprits.retain(|&c| out.error(c) != Some("err_upstream"));
    }
    if culprits.is_empty() {
        return e;
    }
    use crate::body::{Detail, Word};
    let names = culprits.into_iter().filter_map(|id| {
        let name = doc.feature(id)?.name.clone();
        Some(Detail(vec![Word::Feature { id, name }]))
    });
    Failure {
        key: "err_upstream",
        detail: Some(Detail::join(names, "; ")),
    }
}
