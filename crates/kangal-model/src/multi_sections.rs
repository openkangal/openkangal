// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Multi-sections Solid and Removed Multi-sections Solid features
//! (docs/design/multi_sections.md): a solid through two or more
//! closed planar sections, in order, added to the body or removed from it.
//! Both share all of this module; only the boolean differs (`build/`).
//!
//! A section is a sketch (its one closed profile), a closed planar curve
//! feature (joined, from a table, a boundary; [`curve_section`]) or a planar
//! face of the body (its outer boundary). `kangal_kernel::loft::loft` lines the sections
//! up (orientation, closing points), skins them with the chosen coupling
//! and closes the skin with planar caps.
//!
//! Names: the side faces are `Side` with the number of their segment
//! (1, 2, ... from the closing point; a segment runs between two rows
//! through corners of the sections), the caps `StartCap` and `EndCap`
//! (element 0). Faces a boolean splits are numbered as pieces.

use crate::body::{self, Body, Detail, Failure, Word};
use crate::build::{Build, SKETCH_TOL};
use crate::doc::{Document, FeatureId, MultiSections, Reference};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::operations::BodyOf;
use crate::sketch::ElementId;
use glam::{DVec2, DVec3};
use kangal_kernel::bspline::{Bspline, BsplineCurve};
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;
use kangal_kernel::loft::{self, Closing, LoftError, LoftSection, LoftSpec, LoftTag};
use kangal_kernel::profile::{self, Curve2, Loop, LoopKind, Seg};
use kangal_kernel::surface::Surface;
use std::f64::consts::TAU;

mod curve_section;
mod guided;

use curve_section::curve_section;

/// What a multi-sections solid was made of, for the dialog.
pub struct Made {
    /// The solid with its face names.
    pub body: Body,
    /// Per section: the number of its curves (vertices) and the curve
    /// whose start is the closing point used (`None`: a point inside a
    /// curve, on a smooth section).
    pub vertices: Vec<(usize, Option<usize>)>,
}

/// The solid of a multi-sections solid with the name of every face: what
/// is added to or removed from `input` (the body before the feature;
/// `editing` is the feature being redefined, `None` for a new one).
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &MultiSections,
    editing: Option<FeatureId>,
    input: Option<&Body>,
    geometry: BodyOf,
) -> Result<Body, Failure> {
    make_with(doc, built, data, editing, input, geometry).map(|m| m.body)
}

/// [`tool`] with what the dialog shows.
pub fn make(
    doc: &Document,
    built: &Build,
    data: &MultiSections,
    editing: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Made, Failure> {
    let geometry = |f: FeatureId| built.body(built.home(f));
    make_with(doc, built, data, editing, input, &geometry)
}

fn make_with(
    doc: &Document,
    built: &Build,
    data: &MultiSections,
    editing: Option<FeatureId>,
    input: Option<&Body>,
    geometry: BodyOf,
) -> Result<Made, Failure> {
    let feature = editing.unwrap_or(FeatureId(0));
    if let Some(me) = editing {
        if data
            .references()
            .any(|f| f != me && doc.is_downstream(f, me))
        {
            return Err("err_ref_later".into());
        }
    }
    if data.sections.len() < 2 {
        return Err("err_ms_few_sections".into());
    }
    let mut sections = Vec::with_capacity(data.sections.len());
    for (k, s) in data.sections.iter().enumerate() {
        let (curves, normal) = match &s.profile {
            Reference::Plane(id) if curve_section::is_curve(doc, geometry, *id) => {
                curve_section(doc, built, geometry, &s.profile)
            }
            r => section_curves(doc, built, input, feature, r).map_err(Failure::from),
        }
        // What went wrong in making the curve is told as it is.
        .map_err(|e| match e.detail {
            None => in_section(doc, e.key, data, k),
            Some(_) => e,
        })?;
        let closing = match s.closing {
            Some(i) if (i as usize) < curves.len() => Closing::Vertex(i as usize),
            Some(_) => return Err(in_section(doc, "err_ms_closing", data, k)),
            None => Closing::Auto,
        };
        sections.push((
            LoftSection::new(curves)
                .with_closing(closing)
                .with_reversed(s.reversed),
            normal,
        ));
    }
    if guided::is_guided(data) {
        let curves = sections.into_iter().map(|s| s.0.curves).collect();
        return guided::make(doc, built, data, curves, feature, input, geometry);
    }
    let last = data.sections.len() - 1;
    let tangent = |k: usize| -> Result<Option<DVec3>, Failure> {
        match &data.sections[k].tangent {
            None => Ok(None),
            Some(r) => tangent_direction(doc, built, input, feature, r, sections[k].1)
                .map(Some)
                .map_err(|key| in_section(doc, key, data, k)),
        }
    };
    let coupling = data.coupling.kernel();
    let spec = LoftSpec::new(coupling).with_ends(tangent(0)?, tangent(last)?);
    let lofts: Vec<LoftSection> = sections.iter().map(|s| s.0.clone()).collect();
    let made =
        kangal_kernel::recent::run("loft", &[], &(&lofts, &spec), || loft::loft(&lofts, &spec))
            .map_err(|e| failure(doc, data, &e))?;
    crate::dress_up::count_kernel_run();
    let mut faces: Vec<FaceName> = made
        .tags
        .iter()
        .map(|t| {
            let (role, element) = match t {
                LoftTag::Side { segment } => (Role::Side, *segment as u32 + 1),
                // Element 1, as every feature's caps (0 before).
                LoftTag::StartCap => (Role::StartCap, 1),
                LoftTag::EndCap => (Role::EndCap, 1),
            };
            FaceName {
                feature,
                role,
                element: ElementId(element),
                piece: 0,
                instance: None,
                seen: None,
            }
        })
        .collect();
    body::number_pieces(&made.solid, &mut faces);
    let vertices = lofts
        .iter()
        .zip(&made.closing)
        .map(|(s, p)| {
            let at = s.curves.iter().position(|c| c.start().distance(*p) <= 1e-7);
            (s.curves.len(), at)
        })
        .collect();
    Ok(Made {
        body: Body::new(made.solid, faces),
        vertices,
    })
}

/// The words naming section `k`: `section 2: Sketch.3`.
fn section_words(doc: &Document, data: &MultiSections, k: usize) -> Vec<Word> {
    let mut words = vec![Word::Key("ms_section"), Word::Raw(format!(" {}", k + 1))];
    match &data.sections[k].profile {
        Reference::Plane(id) => {
            words.push(Word::Sep(": "));
            words.push(Word::Feature {
                id: *id,
                name: doc
                    .feature(*id)
                    .map_or_else(String::new, |f| f.name.clone()),
            });
        }
        Reference::Sub(SubName::Face(name)) => {
            words.push(Word::Sep(": "));
            words.extend(body::face_words(doc, name).0);
        }
        _ => {}
    }
    words
}

fn in_section(doc: &Document, key: &'static str, data: &MultiSections, k: usize) -> Failure {
    if key == "err_upstream" {
        return key.into();
    }
    Failure {
        key,
        detail: Some(Detail(section_words(doc, data, k))),
    }
}

/// The message of a multi-sections solid that cannot be made.
fn failure(doc: &Document, data: &MultiSections, e: &LoftError) -> Failure {
    let at = |key, k| in_section(doc, key, data, k);
    match e {
        LoftError::TooFewSections => "err_ms_few_sections".into(),
        LoftError::NotClosed { section } => at("err_ms_not_closed", *section),
        LoftError::NotPlanar { section } => at("err_ms_not_planar", *section),
        LoftError::SamePlace { section } => at("err_ms_same_place", *section),
        LoftError::OutOfOrder { section } => at("err_ms_out_of_order", *section),
        LoftError::Orientation { section } => at("err_ms_orientation", *section),
        LoftError::ClosingPoint { section } => at("err_ms_closing", *section),
        LoftError::Coupling {
            section,
            found,
            expected,
        } => {
            // The skin counts the coupling points after the closing point;
            // the message gives the vertices.
            let mut words = section_words(doc, data, 0);
            words.push(Word::Raw(format!(" ({})", expected + 1)));
            words.push(Word::Sep("; "));
            words.extend(section_words(doc, data, *section));
            words.push(Word::Raw(format!(" ({})", found + 1)));
            Failure {
                key: "err_ms_coupling",
                detail: Some(Detail(words)),
            }
        }
        LoftError::Tangent { start } => at(
            "err_ms_tangent",
            if *start { 0 } else { data.sections.len() - 1 },
        ),
        LoftError::Twisted => "err_ms_twisted".into(),
        LoftError::Skin(e) => Failure {
            key: "err_ms_failed",
            detail: Some(Detail(vec![Word::Raw(e.to_string())])),
        },
        LoftError::InvalidResult(_) => "err_ms_failed".into(),
    }
}

/// The closed chain of a section, in space, and the normal of its plane.
fn section_curves(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: FeatureId,
    r: &Reference,
) -> Result<(Vec<BsplineCurve>, DVec3), &'static str> {
    match r {
        Reference::Plane(id) if doc.sketch(*id).is_some() => sketch_section(doc, built, *id),
        Reference::Sub(name @ SubName::Face(_)) => {
            let (b, SubRef::Face(f)) =
                crate::build::locate(doc, built, input, Some(feature), name)?
            else {
                return Err("err_ms_section_kind");
            };
            face_section(&b.solid, f)
        }
        _ => Err("err_ms_section_kind"),
    }
}

/// The one closed profile of a sketch.
fn sketch_section(
    doc: &Document,
    built: &Build,
    id: FeatureId,
) -> Result<(Vec<BsplineCurve>, DVec3), &'static str> {
    let sketch = doc.sketch(id).ok_or("err_ms_section_kind")?;
    let plane = crate::build::profile_plane(doc, built, id).map_err(|_| "err_upstream")?;
    if crate::sketch_analysis::crossing(sketch).is_some() {
        return Err("err_profile_crosses");
    }
    let curves: Vec<Curve2> = sketch
        .profile_elements()
        .into_iter()
        .filter(|e| !matches!(e.curve, Curve2::Point { .. }))
        .map(|e| e.curve.clone())
        .collect();
    if curves.is_empty() {
        return Err("err_ms_not_closed");
    }
    let regions = profile::regions(&profile::find_loops(&curves, SKETCH_TOL));
    let used: usize = regions
        .iter()
        .flat_map(|r| std::iter::once(&r.outer).chain(&r.holes))
        .map(|l| l.src.len())
        .sum();
    if regions.is_empty() || used < curves.len() {
        return Err("err_ms_not_closed");
    }
    if regions.len() > 1 || !regions[0].holes.is_empty() {
        return Err("err_ms_one_profile");
    }
    Ok((
        loop_curves(&plane, &regions[0].outer)?,
        plane.x.cross(plane.y),
    ))
}

/// The curves of a profile loop in space, in its order.
pub(crate) fn loop_curves(plane: &Plane, lp: &Loop) -> Result<Vec<BsplineCurve>, &'static str> {
    let lift = |p: DVec2| plane.point(p, 0.0);
    let bad = |_| "err_ms_failed";
    if let LoopKind::Circle { center, radius } = lp.kind {
        return Ok(vec![Bspline::circle_arc(
            lift(center),
            plane.x,
            plane.y,
            radius,
            0.0,
            TAU,
        )
        .map_err(bad)?]);
    }
    let n = lp.points.len();
    let mut out = Vec::with_capacity(n);
    for (i, seg) in lp.segs.iter().enumerate() {
        let (a, b) = (lp.points[i], lp.points[(i + 1) % n]);
        out.push(match seg {
            Seg::Line => Bspline::line_segment(lift(a), lift(b), 0.0, 1.0).map_err(bad)?,
            Seg::Arc {
                center,
                radius,
                ccw,
            } => {
                let (from, to) = if *ccw { (a, b) } else { (b, a) };
                let angle = |p: DVec2| (p - *center).to_angle();
                let t0 = angle(from);
                let mut t1 = angle(to);
                while t1 <= t0 {
                    t1 += TAU;
                }
                let arc = Bspline::circle_arc(lift(*center), plane.x, plane.y, *radius, t0, t1)
                    .map_err(bad)?;
                if *ccw {
                    arc
                } else {
                    arc.reversed()
                }
            }
            Seg::Spline { curve, reversed } => {
                let c = curve.lift(lift);
                if *reversed {
                    c.reversed()
                } else {
                    c
                }
            }
        });
    }
    Ok(out)
}

/// The outer boundary of a planar face, as travelled.
fn face_section(
    solid: &kangal_kernel::brep::Solid,
    f: usize,
) -> Result<(Vec<BsplineCurve>, DVec3), &'static str> {
    let face = &solid.faces[f];
    let Surface::Plane(plane) = &face.surface else {
        return Err("err_ms_not_planar");
    };
    if face.loops.len() != 1 {
        return Err("err_ms_one_profile");
    }
    let mut out = Vec::new();
    for co in &face.loops[0] {
        let e = &solid.edges[co.edge];
        let c = match &e.curve {
            Curve::Spline(s) => {
                let fr = s.frame;
                s.curve
                    .lift(|p| fr.origin + fr.x * p.x + fr.y * p.y)
                    .segment(e.t0, e.t1)
                    .map_err(|_| "err_ms_section_kind")?
            }
            c => {
                BsplineCurve::from_curve(c, e.t0, e.t1)
                    .map_err(|_| "err_ms_section_kind")?
                    .0
            }
        };
        out.push(if co.reversed { c.reversed() } else { c });
    }
    Ok((out, plane.x.cross(plane.y)))
}

/// The direction the solid keeps at a section tangent to face `r`: in the
/// face, as square to the section's plane as the face allows (a plane), or
/// along the face's rulings (a cylinder's axis, an extrusion's direction).
fn tangent_direction(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: FeatureId,
    r: &Reference,
    normal: DVec3,
) -> Result<DVec3, &'static str> {
    let Reference::Sub(name @ SubName::Face(_)) = r else {
        return Err("err_ms_tangent_kind");
    };
    let (b, SubRef::Face(f)) = crate::build::locate(doc, built, input, Some(feature), name)? else {
        return Err("err_ms_tangent_kind");
    };
    let n = normal.normalize_or_zero();
    let d = match &b.solid.faces[f].surface {
        Surface::Plane(p) => {
            let m = p.x.cross(p.y).normalize_or_zero();
            n - m * n.dot(m)
        }
        Surface::Cylinder(c) => c.frame.z,
        Surface::Extrusion(e) => e.frame.z,
        _ => return Err("err_ms_tangent_kind"),
    };
    if d.length() <= 1e-6 || d.normalize().dot(n).abs() < 1e-3 {
        return Err("err_ms_tangent");
    }
    Ok(d.normalize())
}
