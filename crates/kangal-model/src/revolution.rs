// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool of a shaft or groove: the sketch's profile revolved about a line
//! of the same sketch (docs/design/revolve.md §5, features.md §6).
//!
//! The two angles of the dialog are one kernel revolution: the sketch
//! plane is turned back by the second angle about the axis (a rigid motion
//! that keeps the axis and the profile's plane coordinates), then the
//! profile is revolved by the sum. Reverse Direction turns both the other
//! way. Faces are named from the kernel's `FaceTag`s exactly like a prism's:
//! `Side` by sketch element, `StartCap` at the second angle, `EndCap` at the
//! first (a full turn has no caps).
//!
//! The axis is a line of the sketch, a reference line, an axis of an axis
//! system, or a straight edge or the axis of a cylindrical or
//! conical face of the body before the feature; anything but a sketch line
//! must lie in the sketch plane. With Thick Profile ( revolve.md
//! §7) the profile's curves are thickened first (`crate::thin_profile`):
//! the left offset sweeps `Side`, the right one `OtherSide`, an open end
//! `Side` of its element; Merge ends carries the open ends on to the
//! material (`kangal_kernel::revolve_merge`).

mod open_side;
mod stopped;

use crate::body::{self, Body, Detail, Failure, Word};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Revolution, ThinProfile};
use crate::extrude;
use crate::naming::{FaceName, Role};
use crate::operations::BodyOf;
use crate::profile_source::{self, Found};
use crate::sketch::{ElementId, ElementRole, Sketch, SketchEntity};
use glam::{DQuat, DVec2};
use kangal_kernel::boolean::Operation;
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::FaceTag;
use kangal_kernel::revolve::{revolve, RevolveError};
use kangal_kernel::revolve_merge::{merged_end, MergeError, MergedFace};
use kangal_kernel::tol;
use std::f64::consts::TAU;

/// The sketch's own axis ("Sketch Axis"): its Axis element, when it
/// is a line. A sketch has at most one.
pub fn sketch_axis(sketch: &Sketch) -> Option<ElementId> {
    sketch
        .elements
        .iter()
        .find(|e| e.role == ElementRole::Axis && matches!(e.curve, SketchEntity::Line { .. }))
        .map(|e| e.id)
}

/// The axis of a revolution given outside its sketch, as two points on it;
/// `None` when it is a line of the sketch.
pub(crate) fn outside_axis(
    doc: &Document,
    built: &Build,
    rev: &Revolution,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Option<(glam::DVec3, glam::DVec3)>, Failure> {
    Ok(match (rev.axis_line, rev.axis_frame, &rev.axis_ref) {
        (Some(line), _, _) => match crate::reference::feature_geometry(doc, built, line)? {
            crate::reference::Resolved::Line { start, end } => Some((start, end)),
            _ => return Err("err_axis_not_line".into()),
        },
        (None, Some(frame), _) => match crate::reference::frame_geometry(doc, built, frame)? {
            crate::reference::PartGeometry::Axis(o, d) => Some((o, o + d)),
            _ => return Err("err_axis_not_line".into()),
        },
        (None, None, Some(r)) => {
            match crate::transformation::resolve(doc, built, input, Some(feature), r)?.axis() {
                Some((o, d)) => Some((o, o + d)),
                None => return Err("err_revolve_axis_ref".into()),
            }
        }
        (None, None, None) => None,
    })
}

/// The axis of a revolution in the sketch's coordinates: a point and the
/// direction from the line's start to its end. A reference line as the axis
/// (`axis_line`, features.md §16), an axis of an axis system, a straight
/// edge or a face's axis (`axis_ref`, looked up in `input`, the body before
/// `feature`, or in another body) must lie in the sketch plane.
pub fn axis(
    doc: &Document,
    built: &Build,
    rev: &Revolution,
    plane: &Plane,
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<(DVec2, DVec2), Failure> {
    let line = outside_axis(doc, built, rev, feature, input)?;
    if let Some((start, end)) = line {
        let n = plane.normal();
        let off = |p: glam::DVec3| n.dot(p - plane.origin).abs();
        if off(start) > tol::LINEAR || off(end) > tol::LINEAR {
            return Err("err_axis_not_in_plane".into());
        }
        let (a, b) = (plane.project(start), plane.project(end));
        return Ok((a, b - a));
    }
    let sketch = doc.sketch(rev.sketch).ok_or("err_no_profile")?;
    let element = sketch.element(rev.axis).ok_or("err_axis_missing")?;
    match element.curve {
        SketchEntity::Line { a, b } if (b - a).length() > tol::LINEAR => Ok((a, b - a)),
        _ => Err("err_axis_not_line".into()),
    }
}

/// `plane` turned by `angle` (right-handed) about the line through its point
/// `origin` along its direction `dir` (both in the plane's coordinates).
fn turned(plane: &Plane, origin: DVec2, dir: DVec2, angle: f64) -> Plane {
    let pivot = plane.point(origin, 0.0);
    let z = (plane.x * dir.x + plane.y * dir.y).normalize();
    let q = DQuat::from_axis_angle(z, angle);
    Plane {
        origin: pivot + q * (plane.origin - pivot),
        x: q * plane.x,
        y: q * plane.y,
    }
}

/// A kernel refusal in the user's words; the detail names the sketch
/// element involved.
pub fn failure(e: RevolveError, elements: &[ElementId]) -> Failure {
    let element = |curve: usize| {
        elements
            .get(curve)
            .map(|id| Detail(vec![Word::Element(id.0)]))
    };
    match e {
        RevolveError::Empty => "err_open_profile".into(),
        RevolveError::BadAngle => "err_revolve_angle".into(),
        RevolveError::BadAxis => "err_axis_not_line".into(),
        RevolveError::CrossesAxis { curve } => Failure {
            key: "err_revolve_crosses_axis",
            detail: element(curve),
        },
        RevolveError::SpindleTorus { curve } => Failure {
            key: "err_revolve_spindle",
            detail: element(curve),
        },
        // Variants the kernel may add later still give a message.
        #[allow(unreachable_patterns)]
        _ => "err_bool_result".into(),
    }
}

/// The tool of the shaft (`adds`) or groove `rev` of `feature`, with the
/// name of every face. `input` is the body before the feature: an edge or
/// face used as the axis is looked up in it, and Merge ends runs on to it.
pub fn tool(
    doc: &Document,
    built: &Build,
    rev: &Revolution,
    feature: FeatureId,
    input: Option<&Body>,
    adds: bool,
    geometry: BodyOf,
) -> Result<Body, Failure> {
    let found = profile_source::find(doc, built, rev.sketch, &rev.profile, input, geometry)?;
    if !rev.profile_in_sketch() && !rev.axis_outside_sketch() {
        return Err("err_no_axis".into());
    }
    if rev.is_stopped() {
        return stopped_tool(doc, built, &found, rev, feature, input, adds);
    }
    if let Some(thin) = rev.thin {
        return thin_tool(doc, built, &found, rev, &thin, feature, input, adds);
    }
    let (profile, origin, dir) = revolved_profile(doc, built, &found, rev, feature, input, adds)?;
    let (plane, angle) = start_plane(rev, &profile.plane, origin, dir)?;
    let (solid, tags) = revolve(&plane, &profile.regions, origin, dir, angle)
        .map_err(|e| failure(e, &profile.elements))?;
    let mut faces: Vec<FaceName> = tags
        .iter()
        .map(|tag| {
            let (role, element) = match tag {
                FaceTag::Side { curve } => (Role::Side, profile.elements[*curve]),
                FaceTag::StartCap { outer } => (Role::StartCap, profile.cap_of_tag(outer)),
                FaceTag::EndCap { outer } => (Role::EndCap, profile.cap_of_tag(outer)),
            };
            face_name(feature, role, element)
        })
        .collect();
    crate::body::number_pieces(&solid, &mut faces);
    Ok(Body::new(solid, faces))
}

/// The tool of a revolution with a side that turns up to something.
fn stopped_tool(
    doc: &Document,
    built: &Build,
    found: &Found,
    rev: &Revolution,
    feature: FeatureId,
    input: Option<&Body>,
    adds: bool,
) -> Result<Body, Failure> {
    let (profile, origin, dir) = match rev.thin {
        Some(thin) if thin.merge_ends => return Err("err_turn_merge".into()),
        Some(thin) => {
            let (origin, dir) = axis(doc, built, rev, &found.plane, feature, input)?;
            let thick = wall(found, rev, &thin)?;
            let (roles, elements) = thick.names.into_iter().unzip();
            let mut profile = extrude::Profile::closed(found.plane, thick.regions, elements);
            profile.roles = roles;
            (profile, origin, dir)
        }
        None => revolved_profile(doc, built, found, rev, feature, input, adds)?,
    };
    stopped::tool(&stopped::Input {
        doc,
        built,
        rev,
        feature,
        body: input,
        adds,
        profile: &profile,
        origin,
        dir,
    })
}

/// The profile of a shaft or groove and its axis: the sketch's closed
/// profile, or an open chain whose two ends lie on the axis, closed along
/// the axis (it revolves; checked by the reference cases
/// `k3_shaft_open_*` and `k3_groove_open_ends_on_axis`). The closing segment
/// is named after the axis element. Any other chain, and a groove's other
/// side, is closed by the material ([`open_side`]).
fn revolved_profile(
    doc: &Document,
    built: &Build,
    found: &Found,
    rev: &Revolution,
    feature: FeatureId,
    input: Option<&Body>,
    adds: bool,
) -> Result<(extrude::Profile, DVec2, DVec2), Failure> {
    let open = match extrude::closed_profile(found) {
        Ok(profile) => {
            let (origin, dir) = axis(doc, built, rev, &profile.plane, feature, input)?;
            return Ok((profile, origin, dir));
        }
        Err(f) if f.key == "err_open_profile" => f,
        Err(f) => return Err(f),
    };
    let plane = found.plane;
    let (origin, dir) = axis(doc, built, rev, &plane, feature, input)?;
    // A line of the sketch used as the axis is no part of the chain.
    let mut elements = found.sketch.profile_elements();
    elements.retain(|e| rev.axis_outside_sketch() || e.id != rev.axis);
    let mut curves: Vec<SketchEntity> = elements.iter().map(|e| e.curve.clone()).collect();
    let mut ids: Vec<ElementId> = elements.iter().map(|e| e.id).collect();
    let [a, b] = open_ends(&curves, crate::build::SKETCH_TOL)[..] else {
        return Err(open);
    };
    let unit = dir.normalize();
    let on_axis = |p: DVec2| (p - origin).perp_dot(unit).abs() <= crate::build::SKETCH_TOL;
    let outside = !adds && rev.reverse_side;
    if outside || !(on_axis(a) && on_axis(b)) {
        let profile = if adds {
            open_side::on_material(plane, &elements, input)?
        } else {
            let axis = open_side::Axis {
                origin,
                unit,
                element: rev.axis,
            };
            open_side::side_of_chain(plane, &elements, &axis, input, rev.reverse_side)?
        };
        return Ok((profile, origin, dir));
    }
    curves.push(SketchEntity::Line { a: b, b: a });
    ids.push(rev.axis);
    let regions = kangal_kernel::profile::regions(&kangal_kernel::profile::find_loops(
        &curves,
        crate::build::SKETCH_TOL,
    ));
    if regions.is_empty() {
        return Err(open);
    }
    let profile = extrude::Profile::closed(plane, regions, ids);
    Ok((profile, origin, dir))
}

/// The free ends of the open curves: the end points no other curve meets.
fn open_ends(curves: &[SketchEntity], tol: f64) -> Vec<DVec2> {
    let ends: Vec<DVec2> = curves
        .iter()
        .filter_map(|c| match c {
            SketchEntity::Line { a, b } => Some([*a, *b]),
            SketchEntity::Arc { start, end, .. } => Some([*start, *end]),
            SketchEntity::Spline {
                points,
                closed: false,
                ..
            } if points.len() >= 2 => Some([points[0], points[points.len() - 1]]),
            _ => None,
        })
        .flatten()
        .collect();
    ends.iter()
        .filter(|p| ends.iter().filter(|q| p.distance(**q) <= tol).count() == 1)
        .copied()
        .collect()
}

fn face_name(feature: FeatureId, role: Role, element: ElementId) -> FaceName {
    FaceName {
        feature,
        role,
        element,
        piece: 0,
        instance: None,
        seen: None,
    }
}

/// The plane the kernel revolution starts from (the sketch plane turned
/// back by the second angle) and the signed angle it turns by.
pub(crate) fn start_plane(
    rev: &Revolution,
    sketch_plane: &Plane,
    origin: DVec2,
    dir: DVec2,
) -> Result<(Plane, f64), Failure> {
    let (first, second) = (rev.first, rev.second);
    let total = first + second;
    if !first.is_finite() || !second.is_finite() || total <= 0.0 || total > TAU + 1e-9 {
        return Err("err_revolve_angle".into());
    }
    let s = if rev.reversed { -1.0 } else { 1.0 };
    Ok((turned(sketch_plane, origin, dir, -s * second), s * total))
}

/// The smallest element of the curves `outer`: names a cap.
fn cap(names: &[(Role, ElementId)], outer: &[usize]) -> ElementId {
    outer
        .iter()
        .map(|&i| names[i].1)
        .min()
        .unwrap_or(ElementId(0))
}

/// The curves of a Thin Shaft or Thin Groove, thickened.
fn wall(
    found: &Found,
    rev: &Revolution,
    thin: &ThinProfile,
) -> Result<crate::thin_profile::Thick, Failure> {
    // The profile's curves; a line of the sketch used as the axis is not
    // thickened.
    let mut curves = Vec::new();
    let mut ids = Vec::new();
    for e in found.sketch.profile_elements() {
        let is_axis = !rev.axis_outside_sketch() && e.id == rev.axis;
        if !is_axis && !matches!(e.curve, SketchEntity::Point { .. }) {
            curves.push(e.curve.clone());
            ids.push(e.id);
        }
    }
    if curves.is_empty() {
        return Err("err_revolve_no_curves".into());
    }
    let (left, right) = thin.sides();
    crate::thin_profile::thicken(&curves, &ids, left, right)
}

/// The tool of a Thin Shaft or Thin Groove: the profile's curves thickened,
/// then revolved; with Merge ends the open ends carried on to `input`.
#[allow(clippy::too_many_arguments)]
fn thin_tool(
    doc: &Document,
    built: &Build,
    found: &Found,
    rev: &Revolution,
    thin: &ThinProfile,
    feature: FeatureId,
    input: Option<&Body>,
    adds: bool,
) -> Result<Body, Failure> {
    let sketch_plane = found.plane;
    let thick = wall(found, rev, thin)?;
    let (origin, dir) = axis(doc, built, rev, &sketch_plane, feature, input)?;
    let (plane, angle) = start_plane(rev, &sketch_plane, origin, dir)?;
    let elements: Vec<ElementId> = thick.names.iter().map(|n| n.1).collect();
    let (solid, tags) =
        revolve(&plane, &thick.regions, origin, dir, angle).map_err(|e| failure(e, &elements))?;
    let mut names: Vec<FaceName> = tags
        .iter()
        .map(|tag| {
            let (role, element) = match tag {
                FaceTag::Side { curve } => thick.names[*curve],
                FaceTag::StartCap { outer } => (Role::StartCap, cap(&thick.names, outer)),
                FaceTag::EndCap { outer } => (Role::EndCap, cap(&thick.names, outer)),
            };
            face_name(feature, role, element)
        })
        .collect();
    // The open ends share their element's name with its side: pieces.
    body::number_pieces(&solid, &mut names);
    let mut out = Body::new(solid, names);
    let Some(body) = input.filter(|_| thin.merge_ends) else {
        return Ok(out);
    };
    for end in &thick.ends {
        let merged = merged_end(
            &plane,
            end.left,
            end.right,
            end.out,
            origin,
            dir,
            angle,
            &body.solid,
            adds,
        )
        .map_err(merge_failure)?;
        let Some(m) = merged else { continue };
        let mut names: Vec<FaceName> = m
            .faces
            .iter()
            .map(|f| match f {
                MergedFace::Extension(tag) => {
                    let role = match tag {
                        FaceTag::Side { curve: 3 } => Role::Side,
                        FaceTag::Side { curve: 1 } => Role::OtherSide,
                        FaceTag::Side { .. } => Role::Side,
                        FaceTag::StartCap { .. } => Role::StartCap,
                        FaceTag::EndCap { .. } => Role::EndCap,
                    };
                    face_name(feature, role, end.element)
                }
                MergedFace::Body(i) => body.faces[*i],
            })
            .collect();
        body::number_pieces(&m.solid, &mut names);
        let ext = Body::new(m.solid, names);
        out = body::combine(doc, Operation::Unite, &out, &ext)?.ok_or("err_bool_result")?;
    }
    Ok(out)
}

/// A merged end that cannot be made, in the user's words.
fn merge_failure(e: MergeError) -> Failure {
    match e {
        MergeError::NoMaterialAhead => "err_rib_merge_no_material".into(),
        MergeError::Revolve(RevolveError::CrossesAxis { .. }) => "err_revolve_crosses_axis".into(),
        _ => "err_bool_result".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use std::f64::consts::FRAC_PI_2;

    #[test]
    fn a_turned_plane_keeps_the_axis_and_turns_right_handed() {
        let plane = Plane::XY;
        // The axis is the sketch's y axis (world y); a quarter turn takes x to -z.
        let t = turned(&plane, DVec2::ZERO, DVec2::Y, FRAC_PI_2);
        assert!(t
            .point(DVec2::new(0.0, 5.0), 0.0)
            .abs_diff_eq(DVec3::new(0.0, 5.0, 0.0), 1e-12));
        assert!(t.x.abs_diff_eq(DVec3::new(0.0, 0.0, -1.0), 1e-12));
        // An axis off the origin: its points stay where they are.
        let t = turned(&plane, DVec2::new(3.0, 0.0), DVec2::Y, 1.0);
        for h in [-2.0, 0.0, 7.0] {
            let p = DVec2::new(3.0, h);
            assert!(t.point(p, 0.0).abs_diff_eq(plane.point(p, 0.0), 1e-12));
        }
    }
}
