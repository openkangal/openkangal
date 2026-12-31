// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Rib and Slot features (
//! docs/design/rib_slot.md): the profile of a sketch swept along a center
//! curve, added to the body (Rib) or removed from it (Slot). Both share all
//! of this module; only the boolean differs.
//!
//! The profile is the sketch's closed regions or, with Thick Profile, its
//! curves thickened (`Thickness1` to the left of travel, `Thickness2` to the
//! right, half each with Neutral Fiber). The center curve is a sketch (all
//! its curves, joined end to end), the chain of a sketch element, or the
//! tangent chain of an edge of the body. `kangal_kernel::rib::sweep` makes the
//! solid; Merge ends carries the open ends on along their tangents up to the
//! material (`kangal_kernel::rib::merged_end`).
//!
//! Names: every face swept by a profile element is `Side` of the element
//! (with Thick Profile the face of the second thickness side is
//! `OtherSide`, the faces swept by the open ends `Side` of the end
//! elements); the caps at the start and at the end of the center curve are
//! `StartCap` and `EndCap`, carrying the smallest element id of their
//! region's outer boundary. Faces a boolean or a merged end splits are
//! numbered as pieces.

use crate::body::{self, Body, Detail, Failure};
use crate::build::{Build, SKETCH_TOL};
use crate::doc::{Document, FeatureId, PathCorner, ProfileControl, Reference, Rib};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::operations::BodyOf;
use crate::sketch::ElementId;
use glam::{DVec2, DVec3};
use kangal_kernel::boolean::Operation;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::{self, arc_sweep, Curve2, Region};
use kangal_kernel::rib::{
    self as kernel, CenterCurve, Control, Corner, EndFace, Grow, PathSeg, SweepError, SweepSpec,
    SweepTag, Swept,
};
use kangal_kernel::surface::Surface;
use kangal_kernel::tol;
use std::f64::consts::TAU;
use std::sync::Arc;

mod open;
pub mod section;
pub mod template;

pub use open::joined;

/// The body with the rib (`adds`) or slot of `feature` applied to `input`.
pub fn apply(
    doc: &Document,
    built: &Build,
    data: &Rib,
    adds: bool,
    editing: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Body, Failure> {
    let body_of = |f: FeatureId| built.body(built.home(f));
    let tool = tool(doc, built, data, adds, editing, input, &body_of)?;
    match (adds, input) {
        (true, None) => Ok(tool),
        (false, None) => Err("err_slot_no_body".into()),
        (true, Some(b)) => {
            body::combine(doc, Operation::Unite, b, &tool)?.ok_or_else(|| "err_bool_result".into())
        }
        (false, Some(b)) => body::combine(doc, Operation::Subtract, b, &tool)?
            .ok_or_else(|| "err_slot_empty".into()),
    }
}

/// The swept profile of a rib (`adds`) or slot, with the name of every
/// face: what is added to or removed from `input` (the body before the
/// feature; `editing` is the feature being redefined, `None` for a new one).
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &Rib,
    adds: bool,
    editing: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let part = Part::Whole;
    let made = made(
        doc, built, data, adds, editing, input, body_of, part, [0.0; 2],
    )?;
    Ok(made.ok_or("err_rib_empty")?.body)
}

/// What of the profile is swept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Whole,
    /// Its outer outlines, filled.
    Filled,
    /// What its holes leave open.
    Hollow,
}

/// A profile swept along its path.
struct Made {
    body: Body,
    swept: Swept,
    plane: Plane,
    /// The regions in the size they have at the start and at the end.
    regions: [Vec<Region>; 2],
    closed: bool,
}

/// The sweep of `part` of the profile, its path longer by `on` at both ends;
/// `None`: there is no such part.
#[allow(clippy::too_many_arguments)]
fn made(
    doc: &Document,
    built: &Build,
    data: &Rib,
    adds: bool,
    editing: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
    part: Part,
    on: [f64; 2],
) -> Result<Option<Made>, Failure> {
    let feature = editing.unwrap_or(FeatureId(0));
    if let Some(me) = editing {
        if data
            .references()
            .any(|f| f != me && doc.is_downstream(f, me))
        {
            return Err("err_ref_later".into());
        }
    }
    if data.control != ProfileControl::KeepAngle && data.reference.is_none() {
        return Err("err_rib_no_reference".into());
    }
    let mut path = base_path(doc, built, data, editing, input, body_of)?;
    let mut profile = match &data.more.section {
        Some(section) => {
            let (at, way) = path.segs[0].start();
            let (regions, ids) = section::outline(section)?;
            Profile {
                plane: section::plane(at, way, data.more.turn.unwrap_or(0.0)),
                regions,
                names: ids.into_iter().map(|e| (Role::Side, e)).collect(),
                feature,
            }
        }
        None => profile(doc, built, data, feature, input, body_of)?,
    };
    // Travel from the end nearer to the profile: the start cap is there.
    if !path.closed && data.more.section.is_none() {
        let middle = profile.middle();
        let start = path.segs[0].start().0;
        let end = path.segs.last().expect("segments").end().0;
        if end.distance(middle) < start.distance(middle) - tol::LINEAR {
            path = reversed(&path);
        }
    }
    match part {
        Part::Whole => {}
        Part::Filled => profile.regions.iter_mut().for_each(|r| r.holes.clear()),
        Part::Hollow => {
            let holes = profile.regions.iter().flat_map(|r| &r.holes);
            profile.regions = holes
                .map(|h| Region {
                    outer: h.reversed(),
                    holes: Vec::new(),
                })
                .collect();
            if profile.regions.is_empty() {
                return Ok(None);
            }
        }
    }
    let longer = [0, 1].map(|k| data.more.longer[k] + on[k]);
    path = kernel::lengthened(&path, longer).map_err(failure)?;
    if let Some(corner) = data.more.corner {
        path = kernel::with_corners(&path, kernel_corner(corner)).map_err(failure)?;
    }
    let control = match data.control {
        ProfileControl::KeepAngle => Control::KeepAngle,
        ProfileControl::PullingDirection => {
            let r = data.reference.as_ref().ok_or("err_rib_no_reference")?;
            let g = crate::transformation::resolve(doc, built, input, editing, r)?;
            Control::Pulling(g.direction().ok_or("err_rib_reference_direction")?)
        }
        ProfileControl::ReferenceSurface => {
            let r = data.reference.as_ref().ok_or("err_rib_no_reference")?;
            Control::Surface(reference_surface(doc, built, input, editing, r)?)
        }
    };
    let grow = match (&data.more.guide, data.more.end_size) {
        (Some(guide), _) => {
            let guide = curve_of(doc, built, input, editing, guide, body_of, true)?;
            Grow::Guide(Arc::new(guide))
        }
        (None, Some(share)) if share != 1.0 => Grow::End(share),
        _ => Grow::No,
    };
    if path.closed && grow != Grow::No {
        return Err("err_rib_closed_size".into());
    }
    let spec = SweepSpec::new(control)
        .with_move_to_path(data.move_profile && data.more.section.is_none())
        .with_mitre(matches!(
            data.more.corner,
            Some(PathCorner::Mitre | PathCorner::Segments { .. })
        ))
        .with_grow(grow)
        .with_twist(data.twist);
    let made_from = (&profile.plane, &profile.regions, &path, &spec);
    let swept = kangal_kernel::recent::run("sweep", &[], &made_from, || {
        kernel::sweep(&profile.plane, &profile.regions, &path, &spec)
    })
    .map_err(failure)?;
    crate::dress_up::count_kernel_run();
    let mut faces: Vec<FaceName> = swept.tags.iter().map(|t| profile.name(t)).collect();
    body::number_pieces(&swept.solid, &mut faces);
    let mut out = Body::new(swept.solid.clone(), faces);
    let sized = |k: usize| {
        let share = swept.sizes[k];
        if share == 1.0 {
            profile.regions.clone()
        } else {
            kernel::scaled(&profile.regions, swept.about, share)
        }
    };
    let regions = [sized(0), sized(1)];
    // Merge ends: the open ends carried on to the material.
    if data.merge_ends && !path.closed && part != Part::Hollow {
        if let Some(b) = input {
            let ends = [
                (swept.start, -swept.ends[0].1),
                (swept.end, swept.ends[1].1),
            ];
            for ((place, dir), regions) in ends.into_iter().zip(&regions) {
                let merged =
                    kernel::merged_end(&profile.plane, regions, &place, dir, &b.solid, adds)
                        .map_err(failure)?;
                let Some(m) = merged else { continue };
                let mut names: Vec<FaceName> = m
                    .faces
                    .iter()
                    .map(|f| match f {
                        EndFace::Extension(t) => profile.name(t),
                        EndFace::Body(i) => b.faces[*i],
                    })
                    .collect();
                body::number_pieces(&m.solid, &mut names);
                let ext = Body::new(m.solid, names);
                out = body::combine(doc, Operation::Unite, &out, &ext)?.ok_or("err_bool_result")?;
            }
        }
    }
    Ok(Some(Made {
        body: out,
        swept,
        plane: profile.plane,
        regions,
        closed: path.closed,
    }))
}

/// The path as it is given: the center curve, or without one the points.
fn base_path(
    doc: &Document,
    built: &Build,
    data: &Rib,
    editing: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<CenterCurve, Failure> {
    let over = data.more.corner.is_some();
    match &data.center {
        Some(center) => curve_of(doc, built, input, editing, center, body_of, over),
        None if data.more.points.is_empty() => Err("err_rib_no_center".into()),
        None => {
            let points: Vec<DVec3> = data.more.points.iter().map(|p| DVec3::from(*p)).collect();
            let made = kernel::through(&points, data.more.closed);
            Ok(made.map_err(|_| "err_tube_points")?.0)
        }
    }
}

/// The way the kernel takes a corner.
fn kernel_corner(corner: PathCorner) -> Corner {
    match corner {
        PathCorner::Mitre => Corner::Mitre,
        PathCorner::Round { radius } => Corner::Round(radius),
        PathCorner::Segments { radius, cuts } => Corner::Segments { radius, cuts },
    }
}

/// What a sweep is, in numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    /// Of the path with its corners made and its ends longer (mm).
    pub length: f64,
    /// Of the material across it (mm²).
    pub area: f64,
    /// The angles of the corners left to cut (radians).
    pub corners: Vec<f64>,
    /// Points typed twice or on a straight line, which are left out.
    pub left_out: usize,
}

/// The [`Facts`] of a tube or bar given by numbers.
pub fn facts(
    doc: &Document,
    built: &Build,
    data: &Rib,
    editing: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<Facts, Failure> {
    let section = data.more.section.as_ref().ok_or("err_tube_size")?;
    let mut path = base_path(doc, built, data, editing, input, body_of)?;
    path = kernel::lengthened(&path, data.more.longer).map_err(failure)?;
    if let Some(corner) = data.more.corner {
        path = kernel::with_corners(&path, kernel_corner(corner)).map_err(failure)?;
    }
    let points: Vec<DVec3> = data.more.points.iter().map(|p| DVec3::from(*p)).collect();
    let left_out = match data.center {
        Some(_) => 0,
        None => kernel::through(&points, data.more.closed).map_or(0, |p| p.1),
    };
    Ok(Facts {
        length: path.length(),
        area: section::area(&section::outline(section)?.0),
        corners: path.corners(),
        left_out,
    })
}

/// The message of a sweep that cannot be made.
fn failure(e: SweepError) -> Failure {
    let at = |key, n: usize| Failure {
        key,
        detail: Some(Detail::raw((n + 1).to_string())),
    };
    match e {
        SweepError::ShortLeg { segment } => return at("err_rib_short_leg", segment),
        SweepError::TooSharp { joint } => return at("err_rib_sharp_corner", joint),
        SweepError::Corner { joint } => return at("err_rib_corner", joint),
        SweepError::GuideMissed => "err_rib_guide",
        SweepError::Empty => "err_rib_empty",
        SweepError::NotJoined { .. } => "err_rib_center_broken",
        SweepError::NotTangent { .. } => "err_rib_center_tangent",
        SweepError::Parallel => "err_rib_parallel",
        SweepError::ProfileOffPath => "err_rib_off_path",
        SweepError::SelfIntersects { .. } => "err_rib_self",
        SweepError::Twisted => "err_rib_twisted",
        SweepError::BadInput(_) | SweepError::Unsupported(_) | SweepError::InvalidResult(_) => {
            "err_rib_failed"
        }
    }
    .into()
}

/// The profile handed to the kernel, with the name behind every curve.
struct Profile {
    plane: Plane,
    regions: Vec<Region>,
    /// Per kernel curve: the role and element of the face it sweeps.
    names: Vec<(Role, ElementId)>,
    feature: FeatureId,
}

impl Profile {
    fn face(&self, role: Role, element: ElementId) -> FaceName {
        FaceName {
            feature: self.feature,
            role,
            element,
            piece: 0,
            instance: None,
            seen: None,
        }
    }

    /// The smallest element of the curves `outer`: names a cap.
    fn cap(&self, outer: &[usize]) -> ElementId {
        outer
            .iter()
            .map(|&i| self.names[i].1)
            .min()
            .unwrap_or(ElementId(0))
    }

    fn name(&self, tag: &SweepTag) -> FaceName {
        match tag {
            SweepTag::Side { curve, .. } => {
                let (role, element) = self.names[*curve];
                self.face(role, element)
            }
            SweepTag::StartCap { outer } => self.face(Role::StartCap, self.cap(outer)),
            SweepTag::EndCap { outer } => self.face(Role::EndCap, self.cap(outer)),
        }
    }

    /// The middle of the profile's outlines, in space.
    fn middle(&self) -> DVec3 {
        let pts: Vec<DVec2> = self
            .regions
            .iter()
            .flat_map(|r| r.outer.outline())
            .collect();
        let c = pts.iter().fold(DVec2::ZERO, |a, p| a + *p) / pts.len().max(1) as f64;
        self.plane.point(c, 0.0)
    }
}

/// The profile (a sketch, some outlines of one, a face or a curve): its
/// closed regions, or its curves thickened.
fn profile(
    doc: &Document,
    built: &Build,
    data: &Rib,
    feature: FeatureId,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<Profile, Failure> {
    let found =
        crate::profile_source::find(doc, built, data.sketch, &data.profile, input, body_of)?;
    let (plane, sketch) = (found.plane, &*found.sketch);
    let mut curves = Vec::new();
    let mut ids = Vec::new();
    for e in sketch.profile_elements() {
        if !matches!(e.curve, Curve2::Point { .. }) {
            curves.push(e.curve.clone());
            ids.push(e.id);
        }
    }
    if curves.is_empty() {
        return Err("err_rib_empty".into());
    }
    if !data.thick {
        if let Some(failure) = crate::sketch_analysis::crossing(sketch) {
            return Err(failure);
        }
        let regions = profile::regions(&profile::find_loops(&curves, SKETCH_TOL));
        let used: usize = regions
            .iter()
            .flat_map(|r| std::iter::once(&r.outer).chain(&r.holes))
            .map(|l| l.src.len())
            .sum();
        if regions.is_empty() || used < curves.len() {
            return Err("err_rib_open_profile".into());
        }
        return Ok(Profile {
            plane,
            regions,
            names: ids.iter().map(|&e| (Role::Side, e)).collect(),
            feature,
        });
    }
    let (first, second) = data.sides();
    let thick = crate::thin_profile::thicken(&curves, &ids, first, second)?;
    let (regions, names) = (thick.regions, thick.names);
    Ok(Profile {
        plane,
        regions,
        names,
        feature,
    })
}

/// The center curve a reference stands for.
pub(crate) fn center_curve(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    editing: Option<FeatureId>,
    center: &Reference,
    body_of: BodyOf,
) -> Result<CenterCurve, Failure> {
    curve_of(doc, built, input, editing, center, body_of, false)
}

/// [`center_curve`]; with `over` a wire goes on over its corners.
fn curve_of(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    editing: Option<FeatureId>,
    center: &Reference,
    body_of: BodyOf,
    over: bool,
) -> Result<CenterCurve, Failure> {
    let along = |solid: &Solid, e: usize| {
        let path = match over {
            true => kernel::wire_path(solid, e),
            false => kernel::edge_path(solid, e),
        };
        path.map_err(failure)
    };
    // The wire a curve of Surface Design made (a polyline, a line, a
    // projection, a join of curves), built when not yet.
    let wire = |id: FeatureId| -> Result<Arc<Body>, Failure> {
        let body = crate::operations::input(doc, built, &Reference::Plane(id), body_of)
            .map_err(|_| Failure::from("err_rib_center_kind"))?;
        if body.solid.kind() != Some(BodyKind::Wire) {
            return Err("err_rib_center_kind".into());
        }
        Ok(body)
    };
    let geometry = |id: FeatureId| {
        doc.sketch(id).is_none()
            && doc
                .feature(id)
                .is_some_and(|f| f.kind.is_geometry_feature())
    };
    match center {
        Reference::Plane(id) if doc.sketch(*id).is_some() => sketch_curve(doc, built, *id, None),
        // A reference line: the straight path from its start to its end.
        Reference::Plane(id) if reference_line(doc, built, *id).is_some() => {
            let (a, b) = reference_line(doc, built, *id).ok_or("err_rib_center_kind")?;
            Ok(CenterCurve {
                segs: vec![PathSeg::Line { a, b }],
                closed: false,
            })
        }
        // The whole wire.
        Reference::Plane(id) => along(&wire(*id)?.solid, 0),
        Reference::Element { sketch, element } => sketch_curve(doc, built, *sketch, Some(*element)),
        // A curve of such a wire picked in the view: the wire through it.
        Reference::Sub(name @ SubName::Edge(names))
            if names.len() == 1 && geometry(names[0].feature) =>
        {
            let body = wire(names[0].feature)?;
            let e = match body.resolve(name) {
                Ok(SubRef::Edge(e)) => e,
                _ => 0,
            };
            along(&body.solid, e)
        }
        Reference::Sub(name @ SubName::Edge(_)) => {
            let (b, SubRef::Edge(e)) = crate::build::locate(doc, built, input, editing, name)?
            else {
                return Err("err_rib_center_kind".into());
            };
            kernel::edge_path(&b.solid, e).map_err(failure)
        }
        _ => Err("err_rib_center_kind".into()),
    }
}

/// The ends of reference line `id` (a Line of Part Design or Generative
/// Shape Design) as the update resolved it; `None` for any other feature
/// or a line of zero length.
pub fn reference_line(doc: &Document, built: &Build, id: FeatureId) -> Option<(DVec3, DVec3)> {
    if !matches!(doc.feature(id)?.kind, crate::doc::FeatureKind::RefLine(_)) {
        return None;
    }
    match built.resolved(id)? {
        crate::reference::Resolved::Line { start, end } if start.distance(end) > tol::LINEAR => {
            Some((start, end))
        }
        _ => None,
    }
}

/// Whether feature `id` is a curve of Surface Design: a geometry
/// feature (not a sketch) whose result is a wire.
pub fn is_wire(doc: &Document, built: &Build, id: FeatureId) -> bool {
    doc.sketch(id).is_none()
        && doc
            .feature(id)
            .is_some_and(|f| f.kind.is_geometry_feature())
        && built
            .body(built.home(id))
            .is_some_and(|b| b.solid.kind() == Some(BodyKind::Wire))
}

/// The ends of a sketch curve (`None` for a closed one).
fn curve_ends(c: &Curve2) -> Option<(DVec2, DVec2)> {
    match c {
        Curve2::Line { a, b } => Some((*a, *b)),
        Curve2::Arc { start, end, .. } => Some((*start, *end)),
        Curve2::Spline {
            points,
            closed: false,
            ..
        } => Some((*points.first()?, *points.last()?)),
        _ => None,
    }
}

/// The center curve of a sketch: the chain through `element`, or every
/// curve of the sketch joined end to end.
fn sketch_curve(
    doc: &Document,
    built: &Build,
    sketch: FeatureId,
    element: Option<ElementId>,
) -> Result<CenterCurve, Failure> {
    let sk = doc.sketch(sketch).ok_or("err_ref_missing")?;
    let plane = crate::build::profile_plane(doc, built, sketch).map_err(|_| "err_upstream")?;
    let elements: Vec<_> = sk
        .profile_elements()
        .into_iter()
        .filter(|e| !matches!(e.curve, Curve2::Point { .. }))
        .collect();
    let curves: Vec<Curve2> = elements.iter().map(|e| e.curve.clone()).collect();
    if curves.is_empty() {
        return Err("err_rib_center_kind".into());
    }
    let start = match element {
        Some(id) => elements
            .iter()
            .position(|e| e.id == id)
            .ok_or("err_rib_center_kind")?,
        None => 0,
    };
    // Join end to end, both ways from the start, while exactly one curve
    // goes on.
    let mut order: Vec<(usize, bool)> = vec![(start, false)];
    let mut closed = curve_ends(&curves[start]).is_none();
    let near = 10.0 * SKETCH_TOL;
    if !closed {
        let ends_of = |(i, rev): (usize, bool)| {
            let (a, b) = curve_ends(&curves[i]).expect("open");
            if rev {
                (b, a)
            } else {
                (a, b)
            }
        };
        let step = |order: &[(usize, bool)], p: DVec2| -> Option<(usize, bool)> {
            let mut found = None;
            for (j, c) in curves.iter().enumerate() {
                if order.iter().any(|o| o.0 == j) {
                    continue;
                }
                let Some((a, b)) = curve_ends(c) else {
                    continue;
                };
                for (rev, at) in [(false, a), (true, b)] {
                    if at.distance(p) <= near {
                        if found.is_some() {
                            return None;
                        }
                        found = Some((j, rev));
                    }
                }
            }
            found
        };
        loop {
            let tail = ends_of(*order.last().expect("a curve")).1;
            if order.len() > 1 && tail.distance(ends_of(order[0]).0) <= near {
                closed = true;
                break;
            }
            match step(&order, tail) {
                Some(n) => order.push(n),
                None => break,
            }
        }
        if !closed {
            loop {
                let head = ends_of(order[0]).0;
                match step(&order, head) {
                    Some((j, rev)) => order.insert(0, (j, !rev)),
                    None => break,
                }
            }
        }
    }
    // A whole sketch must be one curve.
    if element.is_none() && order.len() != curves.len() {
        return Err("err_rib_center_chain".into());
    }
    let n = plane.normal();
    let lift = |p: DVec2| plane.point(p, 0.0);
    let mut segs = Vec::with_capacity(order.len());
    for &(i, rev) in &order {
        segs.push(match &curves[i] {
            Curve2::Line { a, b } => {
                let (a, b) = if rev { (*b, *a) } else { (*a, *b) };
                PathSeg::Line {
                    a: lift(a),
                    b: lift(b),
                }
            }
            Curve2::Arc { center, start, end } => {
                let angle = arc_sweep(*center, *start, *end);
                if rev {
                    PathSeg::Arc {
                        center: lift(*center),
                        axis: -n,
                        start: lift(*end),
                        angle,
                    }
                } else {
                    PathSeg::Arc {
                        center: lift(*center),
                        axis: n,
                        start: lift(*start),
                        angle,
                    }
                }
            }
            Curve2::Circle { center, radius } => PathSeg::Arc {
                center: lift(*center),
                axis: n,
                start: lift(*center + DVec2::new(*radius, 0.0)),
                angle: TAU,
            },
            c @ (Curve2::Spline { .. } | Curve2::Ellipse { .. }) => {
                let curve = c.exact_curve().ok_or("err_rib_center_kind")?.lift(lift);
                PathSeg::Curve(Arc::new(if rev { curve.reversed() } else { curve }))
            }
            Curve2::Point { .. } => return Err("err_rib_center_kind".into()),
        });
    }
    Ok(CenterCurve { segs, closed })
}

/// The center curve travelled the other way.
fn reversed(path: &CenterCurve) -> CenterCurve {
    let segs = path
        .segs
        .iter()
        .rev()
        .map(|s| match s {
            PathSeg::Line { a, b } => PathSeg::Line { a: *b, b: *a },
            PathSeg::Arc {
                center,
                axis,
                angle,
                ..
            } => PathSeg::Arc {
                center: *center,
                axis: -*axis,
                start: s.end().0,
                angle: *angle,
            },
            PathSeg::Curve(c) => PathSeg::Curve(Arc::new(c.reversed())),
        })
        .collect();
    CenterCurve {
        segs,
        closed: path.closed,
    }
}

/// The surface of a Reference surface: a face of the body, or a plane.
fn reference_surface(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    editing: Option<FeatureId>,
    r: &Reference,
) -> Result<Surface, Failure> {
    if let Reference::Sub(name @ SubName::Face(_)) = r {
        let (b, SubRef::Face(f)) = crate::build::locate(doc, built, input, editing, name)? else {
            return Err("err_rib_reference_surface".into());
        };
        return Ok(b.solid.faces[f].surface.clone());
    }
    match crate::transformation::resolve(doc, built, input, editing, r)? {
        crate::transformation::Geometry::Plane(p) => Ok(Surface::Plane(p)),
        _ => Err("err_rib_reference_surface".into()),
    }
}
