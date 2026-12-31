// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool of a hole: a meridian profile revolved a full turn about the
//! hole's axis, then subtracted from the body (docs/design/features.md §8).
//!
//! The axis goes through the point of the positioning sketch, normal to the
//! sketch plane, into the material (against the plane normal, which on a
//! face points out of the material; along it when reversed). The meridian is
//! drawn in `(r, t)`: distance from the axis and depth from the sketch plane.
//! Up-to extensions reuse Pocket's limits on the hole's circle
//! ([`extrude::side_end`]): a limit parallel to the sketch gives the depth, an
//! inclined one cuts a longer tool with a half-space, a curved one (a bore
//! the hole runs into) trims the longer tool on the surface
//! ([`extrude::trim`]). With a bottom of its own (`Hole::own_bottom`) an
//! up-to hole is made like a blind one, as deep as its axis finds the limit.
//!
//! Faces are named by the surface they are, with fixed element numbers
//! ([`WALL`], [`HEAD_WALL`], [`HEAD_FLOOR`], [`HEAD_CONE`] as `Side`; the
//! bottom is `EndCap` 1, the disc on the sketch plane `StartCap` 1), so later
//! features can refer to them whatever the type's values are.

mod bottom;
mod more;

pub use more::{has_play, play, FAR_FLOOR, FAR_WALL, FLAT, FLAT_WALL};

use crate::body::{self, Body, Failure};
use crate::build::{Build, SKETCH_TOL};
use crate::doc::{Document, FeatureId, Hole, HoleBottom, HoleType, LimitType};
use crate::extrude::{self, End, Kind, Profile};
use crate::naming::{FaceName, Role};
use crate::sketch::{ElementId, ElementRole, Sketch, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::Operation;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::FaceTag;
use kangal_kernel::profile::{self, Loop, Region};
use kangal_kernel::revolve::revolve;
use kangal_kernel::tol;
use kangal_kernel::transform::Transform;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// The wall of the hole (cylinder, or cone when tapered).
pub const WALL: ElementId = ElementId(1);
/// The wider cylinder of a counterbore or counterdrill.
pub const HEAD_WALL: ElementId = ElementId(2);
/// The flat shoulder at the bottom of a counterbore.
pub const HEAD_FLOOR: ElementId = ElementId(3);
/// The cone of a countersink or counterdrill.
pub const HEAD_CONE: ElementId = ElementId(4);
/// The bottom (`EndCap`) and the disc on the sketch plane (`StartCap`).
pub const CAP: ElementId = ElementId(1);

/// The point element of a positioning sketch: its first point.
pub fn point_of(sketch: &Sketch) -> Option<(ElementId, DVec2)> {
    sketch.elements.iter().find_map(|e| match e.curve {
        SketchEntity::Point { p } => Some((e.id, p)),
        _ => None,
    })
}

/// The centres of a sketch that holds circles and nothing else to build on:
/// drawn as the holes they stand for.
fn circles_of(sketch: &Sketch) -> Vec<(ElementId, DVec2)> {
    let standard = |e: &&crate::sketch::Element| e.role == ElementRole::Standard;
    let centre = |e: &crate::sketch::Element| match e.curve {
        SketchEntity::Circle { center, .. } => Some((e.id, center)),
        _ => None,
    };
    let all: Option<Vec<_>> = sketch
        .elements
        .iter()
        .filter(standard)
        .map(centre)
        .collect();
    all.unwrap_or_default()
}

/// Where a hole of `sketch` is: its first point, or without one the centre
/// of the first circle of a sketch of circles.
pub fn place_of(sketch: &Sketch) -> Option<(ElementId, DVec2)> {
    point_of(sketch).or_else(|| circles_of(sketch).first().copied())
}

/// The places a hole of `sketch` is made at: the first ([`place_of`]), or
/// with `all` every point but the construction ones, or every circle. The
/// first is always the hole's own place, whatever its role.
pub fn points_of(sketch: &Sketch, all: bool) -> Vec<(ElementId, DVec2)> {
    let Some(first) = place_of(sketch) else {
        return Vec::new();
    };
    if point_of(sketch).is_none() {
        let mut out = circles_of(sketch);
        // Circles about one centre are one hole.
        let mut seen: Vec<DVec2> = Vec::new();
        out.retain(|(_, p)| {
            let new = !seen.iter().any(|q| q.distance(*p) <= tol::LINEAR);
            seen.push(*p);
            new
        });
        out.truncate(if all { out.len() } else { 1 });
        return out;
    }
    let mut out = vec![first];
    if all {
        out.extend(sketch.elements.iter().filter_map(|e| match e.curve {
            SketchEntity::Point { p }
                if e.id != first.0
                    && e.role == ElementRole::Standard
                    && p.distance(first.1) > tol::LINEAR =>
            {
                Some((e.id, p))
            }
            _ => None,
        }));
    }
    out
}

/// Where the hole is: the plane of its positioning sketch and the centre
/// on it (sketch coordinates).
pub fn placement(doc: &Document, built: &Build, hole: &Hole) -> Result<(Plane, DVec2), Failure> {
    let sketch = doc.sketch(hole.sketch).ok_or("err_hole_no_point")?;
    let (_, p) = place_of(sketch).ok_or("err_hole_no_point")?;
    let plane = crate::build::profile_plane(doc, built, hole.sketch).map_err(|_| "err_upstream")?;
    Ok((plane, p))
}

/// The direction of the hole's axis from the sketch plane `plane`.
pub fn direction(plane: &Plane, hole: &Hole) -> DVec3 {
    plane.normal() * sign(hole)
}

/// The plane a hole along `along` (Direction) is built on, and the
/// centre on it: normal to the direction through the positioning point, so the
/// hole runs along `along` (against the new normal; Reverse flips it) as a full
/// cylinder whose top disc is normal to its axis, its depth and up-to limits
/// measured along the axis (measured, reference case
/// `k3_hole_direction`). The sketch's x, made normal to the direction, stays
/// the meridian's x, so the faces are named as before.
fn oblique(plane: &Plane, center: DVec2, along: DVec3) -> Result<(Plane, DVec2), Failure> {
    let d = along.normalize_or_zero();
    if d == DVec3::ZERO {
        return Err("err_ref_not_direction".into());
    }
    let n = -d;
    let x = plane.x - d * plane.x.dot(d);
    let x = if x.length() > 1e-6 {
        x.normalize()
    } else {
        n.any_orthonormal_vector()
    };
    let origin = plane.point(center, 0.0);
    Ok((
        Plane {
            origin,
            x,
            y: n.cross(x),
        },
        DVec2::ZERO,
    ))
}

/// The side of the sketch plane the hole goes to.
fn sign(hole: &Hole) -> f64 {
    if hole.reversed {
        1.0
    } else {
        -1.0
    }
}

/// How far before the positioning point the hole's top is: the head depth
/// of a counterbore anchored in the middle, else 0.
fn anchor_lift(hole: &Hole) -> f64 {
    // Ground cleared flat: the head goes into the flat.
    let floor = hole.anchor_middle && hole.more.flat.is_none();
    if floor && hole.kind == HoleType::Counterbored {
        hole.head_depth
    } else {
        0.0
    }
}

/// A hole on a curved face starts on the plane tangent to it, which only
/// touches the face: the top of the meridian is raised along the axis by
/// its top radius, so the tool crosses the face instead of touching it
/// along a line (on a convex face nothing more is cut; on a concave one the
/// material between the face and the plane goes too, as a drill does).
/// Depths still count from the plane. A first side that is not straight
/// along the axis (a taper, a countersink) gets a short straight piece
/// above it, named as a head's cylinder.
fn raise_top(corners: &mut Vec<(DVec2, Role, ElementId)>) {
    if corners.len() < 3 {
        return;
    }
    let top = corners[1].0.x;
    corners[0].0.y = -top;
    if (corners[2].0.x - top).abs() <= tol::LINEAR {
        corners[1].0.y = -top;
    } else {
        corners.insert(1, (DVec2::new(top, -top), Role::Side, HEAD_WALL));
    }
}

fn positive(v: f64) -> bool {
    v.is_finite() && v > tol::LINEAR
}

/// An angle strictly between 0 and `max`.
fn angle_in(a: f64, max: f64) -> bool {
    a.is_finite() && a > 1e-6 && a < max - 1e-6
}

/// The corners of the meridian from the top centre, counter-clockwise in
/// `(r, t)`, with the name of the face the segment from each corner to the
/// next sweeps (the last segment runs back up the axis and sweeps none).
/// `square`: the hole ends with its own bottom at `depth`, not on a limit.
fn meridian(
    hole: &Hole,
    depth: f64,
    square: bool,
) -> Result<Vec<(DVec2, Role, ElementId)>, &'static str> {
    let r = hole.diameter / 2.0;
    if !positive(r) {
        return Err("err_hole_diameter");
    }
    if !positive(depth) {
        return Err("err_length");
    }
    let p = DVec2::new;
    let mut out = Vec::new();
    // The wall starts at depth `wall_top`, at radius `r`.
    let mut wall_top = 0.0;
    let mut bottom_r = r;
    let head = hole.head_diameter / 2.0;
    if hole.kind.has_head_diameter() && !(head.is_finite() && head > r + tol::LINEAR) {
        return Err("err_hole_head_diameter");
    }
    let cone = || {
        if angle_in(hole.head_angle, PI) {
            Ok((head - r) / (hole.head_angle / 2.0).tan())
        } else {
            Err("err_hole_head_angle")
        }
    };
    match hole.kind {
        HoleType::Simple => out.push((p(0.0, 0.0), Role::StartCap, CAP)),
        HoleType::Tapered => {
            if !(hole.taper.is_finite() && (0.0..FRAC_PI_2 - 1e-6).contains(&hole.taper)) {
                return Err("err_hole_taper");
            }
            bottom_r = r - depth * hole.taper.tan();
            if bottom_r <= tol::LINEAR {
                return Err("err_hole_taper");
            }
            out.push((p(0.0, 0.0), Role::StartCap, CAP));
        }
        HoleType::Counterbored => {
            let h = hole.head_depth;
            if !positive(h) || h >= depth - tol::LINEAR {
                return Err("err_hole_head_depth");
            }
            out.push((p(0.0, 0.0), Role::StartCap, CAP));
            out.push((p(head, 0.0), Role::Side, HEAD_WALL));
            out.push((p(head, h), Role::Side, HEAD_FLOOR));
            wall_top = h;
        }
        HoleType::Countersunk => {
            let h = cone()?;
            if h >= depth - tol::LINEAR {
                return Err("err_hole_head_too_deep");
            }
            out.push((p(0.0, 0.0), Role::StartCap, CAP));
            out.push((p(head, 0.0), Role::Side, HEAD_CONE));
            wall_top = h;
        }
        HoleType::Counterdrilled => {
            let h = hole.head_depth;
            if !positive(h) {
                return Err("err_hole_head_depth");
            }
            let c = cone()?;
            if h + c >= depth - tol::LINEAR {
                return Err("err_hole_head_too_deep");
            }
            out.push((p(0.0, 0.0), Role::StartCap, CAP));
            out.push((p(head, 0.0), Role::Side, HEAD_WALL));
            out.push((p(head, h), Role::Side, HEAD_CONE));
            wall_top = h + c;
        }
    }
    out.push((p(r, wall_top), Role::Side, WALL));
    let tip = match hole.bottom {
        HoleBottom::V if square => {
            if !angle_in(hole.bottom_angle, PI) {
                return Err("err_hole_bottom_angle");
            }
            bottom_r / (hole.bottom_angle / 2.0).tan()
        }
        _ => 0.0,
    };
    out.push((p(bottom_r, depth), Role::EndCap, CAP));
    // Back up the axis: no face.
    out.push((p(0.0, depth + tip), Role::Side, WALL));
    Ok(out)
}

/// The tool of the hole `hole` of `feature`, applied to `body` (the body's
/// solid before the feature), with the name of every face. With
/// `all_points`, the holes at the other points are named as copies of the
/// feature numbered by their point's element.
pub fn tool(
    doc: &Document,
    built: &Build,
    hole: &Hole,
    feature: FeatureId,
    body: Option<&Body>,
) -> Result<Body, Failure> {
    placed_tool(doc, built, hole, feature, body, None)
}

/// The tool of a hole moved by the rigid motion `motion`, its limit
/// resolved there against `body` (a pattern's Keep specifications).
pub fn tool_moved(
    doc: &Document,
    built: &Build,
    hole: &Hole,
    feature: FeatureId,
    body: Option<&Body>,
    motion: &Transform,
) -> Result<Body, Failure> {
    placed_tool(doc, built, hole, feature, body, Some(motion))
}

fn placed_tool(
    doc: &Document,
    built: &Build,
    hole: &Hole,
    feature: FeatureId,
    body: Option<&Body>,
    motion: Option<&Transform>,
) -> Result<Body, Failure> {
    let (mut plane, _) = placement(doc, built, hole)?;
    let sketch = doc.sketch(hole.sketch).ok_or("err_hole_no_point")?;
    let mut along = along(doc, built, hole, feature, body)?;
    if let Some(t) = motion {
        plane = plane.transformed(t);
        along = along.map(|d| t.direction(d));
    }
    let curved = matches!(sketch.support, crate::sketch::Support::TangentAt { .. });
    let points = points_of(sketch, hole.all_points);
    tool_points(
        doc, built, hole, &plane, &points, along, curved, feature, body,
    )
}

/// The tool of holes at `points` of `plane`: the first is the feature's
/// own, the others copies numbered by their element. `along`: the direction
/// of a hole that is not square to the plane.
#[allow(clippy::too_many_arguments)]
fn tool_points(
    doc: &Document,
    built: &Build,
    hole: &Hole,
    plane: &Plane,
    points: &[(ElementId, DVec2)],
    along: Option<DVec3>,
    curved: bool,
    feature: FeatureId,
    body: Option<&Body>,
) -> Result<Body, Failure> {
    if curved && points.len() > 1 {
        // The plane touches the face at one point only.
        return Err("err_hole_points_curved".into());
    }
    let mut out: Option<Body> = None;
    for (i, &(element, at)) in points.iter().enumerate() {
        let mut one = one_tool(doc, built, hole, plane, at, along, curved, feature, body)?;
        if i > 0 {
            for name in &mut one.faces {
                *name = name.copied(feature, element.0);
            }
            body::number_pieces(&one.solid, &mut one.faces);
        }
        out = Some(match out {
            None => one,
            Some(before) => {
                body::combine(doc, Operation::Unite, &before, &one)?.ok_or("err_bool_result")?
            }
        });
    }
    out.ok_or_else(|| "err_hole_no_point".into())
}

/// The middle of the top of a hole placed at `center` on `plane` (as for
/// [`tool_at`]), where its depth counts from, and the unit direction it goes
/// down in (grip.rs).
pub fn grip_axis(
    doc: &Document,
    built: &Build,
    hole: &Hole,
    plane: &Plane,
    center: DVec2,
    editing: Option<FeatureId>,
) -> Option<(DVec3, DVec3)> {
    let input = built.input(doc, editing);
    let feature = editing.unwrap_or(FeatureId(0));
    let (plane, center) = match along(doc, built, hole, feature, input.as_deref()).ok()? {
        None => (*plane, center),
        Some(d) => oblique(plane, center, d).ok()?,
    };
    let dir = direction(&plane, hole).try_normalize()?;
    Some((plane.point(center, 0.0) - dir * anchor_lift(hole), dir))
}

/// The direction a hole with one of its own runs along.
fn along(
    doc: &Document,
    built: &Build,
    hole: &Hole,
    feature: FeatureId,
    body: Option<&Body>,
) -> Result<Option<DVec3>, Failure> {
    let Some(r) = &hole.direction else {
        return Ok(None);
    };
    // The hole itself when it is in the part (an update); a hole being made
    // in its dialog comes after everything.
    let me = matches!(
        doc.feature(feature).map(|f| &f.kind),
        Some(crate::doc::FeatureKind::Hole(_))
    )
    .then_some(feature);
    let along = crate::transformation::resolve(doc, built, body, me, r)?
        .direction()
        .ok_or("err_ref_not_direction")?;
    Ok(Some(along))
}

/// The tool of a hole placed at `center` on `plane` (sketch coordinates),
/// and at `others` with the numbers they have or will get, whatever its
/// sketch says: the dialog previews a hole before its sketch exists. `None`:
/// the other points of the sketch stay. `on_curved`: `plane` is tangent to a curved face, so the tool's top
/// is raised off it ([`raise_top`]).
#[allow(clippy::too_many_arguments)]
pub fn tool_at(
    doc: &Document,
    built: &Build,
    hole: &Hole,
    plane: &Plane,
    center: DVec2,
    others: Option<&[(ElementId, DVec2)]>,
    on_curved: bool,
    feature: FeatureId,
    body: Option<&Body>,
) -> Result<Body, Failure> {
    let along = along(doc, built, hole, feature, body)?;
    // The other points of the sketch stay where they are on the plane.
    let mut points = match doc.sketch(hole.sketch) {
        Some(sketch) => points_of(sketch, hole.all_points),
        None => Vec::new(),
    };
    match points.first_mut() {
        Some(first) => first.1 = center,
        None => points.push((CAP, center)),
    }
    if let Some(others) = others {
        points.truncate(1);
        points.extend(others);
    }
    tool_points(
        doc, built, hole, plane, &points, along, on_curved, feature, body,
    )
}

/// The solid of a hole of a given depth on `plane`, without a part around
/// it (the hole block of the graphs): what [`one_tool`] turns for a blind
/// hole.
pub fn blind_solid(
    hole: &Hole,
    plane: &Plane,
    center: DVec2,
    depth: f64,
) -> Result<Solid, &'static str> {
    let hole = bottom::tapered(hole, depth)?;
    let corners = meridian(&hole, depth, true)?;
    let (solid, _) = turned(&hole, plane, center, &corners).ok_or("err_bool_result")?;
    Ok(solid)
}

/// The meridian `corners` turned about the hole's axis.
fn turned(
    hole: &Hole,
    plane: &Plane,
    center: DVec2,
    corners: &[(DVec2, Role, ElementId)],
) -> Option<(Solid, Vec<FaceTag>)> {
    let dir = direction(plane, hole);
    // The meridian plane: x radial (along the sketch's x), y along the axis.
    let frame = Plane {
        origin: plane.point(center, 0.0) - dir * anchor_lift(hole),
        x: plane.x,
        y: dir,
    };
    let points: Vec<DVec2> = corners.iter().map(|c| c.0).collect();
    let region = Region {
        outer: Loop::polygon(points, (0..corners.len()).collect()),
        holes: Vec::new(),
    };
    revolve(&frame, &[region], DVec2::ZERO, DVec2::Y, TAU).ok()
}

/// What the limits of an extrusion say, of a hole.
fn in_words_of_a_hole(key: &str) -> Option<&'static str> {
    Some(match key {
        "err_limit_unreachable" => "err_hole_misses",
        "err_limit_missing" => "err_hole_limit_missing",
        "err_limit_parallel" => "err_hole_limit_parallel",
        "err_limit_no_body" => "err_hole_no_body",
        _ => return None,
    })
}

/// The tool of one hole at `center` on `plane`, along `along` if it has a
/// direction of its own.
#[allow(clippy::too_many_arguments)]
pub(crate) fn one_tool(
    doc: &Document,
    built: &Build,
    hole: &Hole,
    plane: &Plane,
    center: DVec2,
    along: Option<DVec3>,
    on_curved: bool,
    feature: FeatureId,
    body: Option<&Body>,
) -> Result<Body, Failure> {
    let (mut plane, center) = match along {
        None => (*plane, center),
        Some(d) => oblique(plane, center, d)?,
    };
    let as_cut = more::as_cut(doc, hole)?;
    let hole = &*as_cut;
    // The flat takes the place of the sketch plane: everything counts from it.
    let flat = match hole.more.flat {
        Some(wide) => {
            let input = body.ok_or("err_hole_no_body")?;
            let dir = direction(&plane, hole).normalize();
            let [low, high] = more::ground(input, plane.point(center, 0.0), dir, wide / 2.0)?;
            plane.origin += dir * low;
            Some((wide / 2.0, low - high + 0.1 * wide + 1.0))
        }
        None => None,
    };
    let r = hole.diameter / 2.0;
    if !positive(r) {
        return Err("err_hole_diameter".into());
    }
    // Pocket's limits on the hole's circle.
    let circle = SketchEntity::Circle { center, radius: r };
    let circle = Profile::closed(
        plane,
        profile::regions(&profile::find_loops(&[circle], SKETCH_TOL)),
        vec![WALL],
    );
    let square = !hole.trimmed();
    let end = extrude::side_end(
        doc,
        built,
        &circle,
        Kind::Pocket,
        &hole.limit,
        sign(hole),
        feature,
        body,
    )
    .or_else(|e| {
        if let Some(key) = in_words_of_a_hole(e.key) {
            return Err(key.into());
        }
        if e.key != "err_limit_several" {
            return Err(e);
        }
        // Several faces, none of which stops the whole circle: a bottom of
        // its own needs only the one on the axis.
        let origin = plane.point(center, 0.0);
        let dir = direction(&plane, hole).normalize();
        let depth = body
            .filter(|_| square)
            .and_then(|b| bottom::leaves(b, origin, dir, hole.limit.kind == LimitType::UpToLast));
        match depth {
            Some(t) => Ok(End::At(t + hole.limit.offset)),
            None => Err(Failure {
                key: "err_hole_limit_several",
                detail: e.detail,
            }),
        }
    })?;
    let blind = hole.limit.kind == LimitType::Dimension;
    let on_axis = || {
        bottom::axis_depth(
            &end,
            plane.point(center, 0.0),
            direction(&plane, hole).normalize(),
        )
    };
    let depth = if square { on_axis()? } else { end.reach() };
    // Where the axis leaves the material, for a recess there.
    let far = match &hole.more.far {
        Some(_) if !blind => Some((on_axis()? - hole.limit.offset, matches!(end, End::At(_)))),
        Some(_) => return Err("err_hole_far_blind".into()),
        None => None,
    };
    let narrowed = match bottom::by_diameter(hole) {
        Some(_) => Some(bottom::tapered(hole, on_axis()?)?),
        None => None,
    };
    let hole = narrowed.as_deref().unwrap_or(hole);
    let (cut, curved) = match end {
        _ if square => (None, None),
        End::At(_) => (None, None),
        End::Plane { plane, .. } => (Some(plane), None),
        End::Surface { limit, face } => (None, Some((limit, face))),
        // Trimmed by several faces: not made. A bottom of its own needs
        // only the axis.
        End::Faces { .. } => return Err("err_hole_limit_several".into()),
    };
    // Anchor Middle (measured: k3_hole_counterbored_middle): the meridian
    // starts a head depth before the point, out of the face; a blind depth
    // still counts from the top, an up-to one reaches as far.
    let lift = anchor_lift(hole);
    let depth = if blind { depth } else { depth + lift };
    let mut corners = meridian(hole, depth, square)?;
    match flat {
        Some((radius, above)) => more::clear_ground(&mut corners, radius, above)?,
        None if on_curved => raise_top(&mut corners),
        None => {}
    }
    let (solid, tags) =
        turned(hole, &plane, center, &corners).ok_or_else(|| Failure::from("err_bool_result"))?;
    let faces = tags
        .iter()
        .map(|tag| {
            let (role, element) = match tag {
                FaceTag::Side { curve } => (corners[*curve].1, corners[*curve].2),
                // A full turn has no caps; named like the top if one appears.
                FaceTag::StartCap { .. } | FaceTag::EndCap { .. } => (Role::StartCap, CAP),
            };
            FaceName {
                feature,
                role,
                element,
                piece: 0,
                instance: None,
                seen: None,
            }
        })
        .collect();
    let tool = Body::new(solid, faces);
    let bottom = FaceName {
        feature,
        role: Role::EndCap,
        element: CAP,
        piece: 0,
        instance: None,
        seen: None,
    };
    let finished = |tool: Body| match (&hole.more.far, far) {
        (Some(head), Some(at)) => {
            let dir = direction(&plane, hole);
            let frame = Plane {
                origin: plane.point(center, 0.0),
                x: plane.x,
                y: dir,
            };
            more::with_far_head(doc, hole, head, tool, frame, at, feature)
        }
        _ => Ok(tool),
    };
    // Up to a curved face: the long tool trimmed where it meets the surface.
    if let Some((limit, face)) = curved {
        return extrude::trim(doc, &limit, face.as_ref(), &tool, bottom).and_then(finished);
    }
    let Some(q) = cut else {
        return finished(tool);
    };
    // Up to an inclined plane: keep the part of the long tool before it.
    let (lo, hi) = body::room(&tool.solid).ok_or("err_bool_result")?;
    let box_corners: Vec<DVec3> = (0..8)
        .map(|k| {
            DVec3::new(
                if k & 1 == 0 { lo.x } else { hi.x },
                if k & 2 == 0 { lo.y } else { hi.y },
                if k & 4 == 0 { lo.z } else { hi.z },
            )
        })
        .collect();
    let solid = kangal_kernel::up_to::half_space(&q, &box_corners);
    let faces = vec![bottom; solid.faces.len()];
    let limit = Body::new(solid, faces);
    body::combine(doc, Operation::Intersect, &tool, &limit)?
        .ok_or_else(|| "err_limit_behind".into())
        .and_then(finished)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hole(kind: HoleType) -> Hole {
        Hole {
            kind,
            ..Hole::new(FeatureId(0))
        }
    }

    #[test]
    fn meridians_are_counter_clockwise_and_end_on_the_axis() {
        for kind in HoleType::ALL {
            for bottom in [HoleBottom::Flat, HoleBottom::V] {
                let h = Hole {
                    bottom,
                    head_depth: 2.0,
                    ..hole(kind)
                };
                let m = meridian(&h, 10.0, true).unwrap();
                let pts: Vec<DVec2> = m.iter().map(|c| c.0).collect();
                assert!(profile::area(&pts) > 0.0, "{kind:?}");
                assert_eq!(pts[0], DVec2::ZERO);
                assert_eq!(pts.last().unwrap().x, 0.0);
            }
        }
    }

    #[test]
    fn impossible_values_are_refused_in_words() {
        let m = |h: Hole| meridian(&h, 10.0, true).err();
        assert_eq!(
            m(Hole {
                diameter: 0.0,
                ..hole(HoleType::Simple)
            }),
            Some("err_hole_diameter")
        );
        assert_eq!(
            m(Hole {
                head_diameter: 8.0,
                ..hole(HoleType::Counterbored)
            }),
            Some("err_hole_head_diameter")
        );
        assert_eq!(
            m(Hole {
                head_depth: 12.0,
                ..hole(HoleType::Counterbored)
            }),
            Some("err_hole_head_depth")
        );
        assert_eq!(
            m(Hole {
                taper: 1.0,
                ..hole(HoleType::Tapered)
            }),
            Some("err_hole_taper")
        );
        assert_eq!(
            m(Hole {
                head_angle: 0.1,
                ..hole(HoleType::Countersunk)
            }),
            Some("err_hole_head_too_deep")
        );
        assert_eq!(
            m(Hole {
                head_angle: PI,
                ..hole(HoleType::Countersunk)
            }),
            Some("err_hole_head_angle")
        );
        assert_eq!(
            m(Hole {
                bottom: HoleBottom::V,
                bottom_angle: 0.0,
                ..hole(HoleType::Simple)
            }),
            Some("err_hole_bottom_angle")
        );
    }
}
