// SPDX-License-Identifier: AGPL-3.0-or-later
//! The copies of a user pattern on places of its own: a filled face or a
//! table (docs/design/pattern-copies.md).

use super::{fill, geometry, keep, object, table, user_anchor, CopyAt, Object, What};
use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{
    Document, FeatureId, FeatureKind, FillPlaces, Places, Reference, TablePlaces, UserPattern,
    MAX_INSTANCES,
};
use crate::naming::{SubName, SubRef};
use crate::params::fields;
use crate::params::{ParamKind, ParamRef};
use crate::transformation::Geometry;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::transform::Transform;

fn in_plane(plane: &Plane, p: DVec3) -> DVec2 {
    let d = p - plane.origin;
    DVec2::new(d.dot(plane.x), d.dot(plane.y))
}

/// The copies on the places `own` of the pattern `p`.
pub(super) fn copies(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    p: &UserPattern,
    own: &Places,
    centre: Option<DVec3>,
) -> Result<Vec<CopyAt>, &'static str> {
    let all = match own {
        Places::Fill(f) => filled(doc, built, input, feature, p, f, centre)?,
        Places::Table(t) => listed(doc, built, input, feature, p, t, centre)?,
    };
    if all.len() + 1 > MAX_INSTANCES as usize {
        return Err("err_pattern_too_many");
    }
    Ok(keep(all, &p.skipped))
}

/// The outline of the face `reference` names, without the holes and feet the
/// copied features themselves made in it.
fn outline(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    reference: &Reference,
    objects: &[FeatureId],
) -> Result<(Plane, fill::Outline), &'static str> {
    let Geometry::Plane(plane) = geometry(doc, built, input, feature, reference)? else {
        return Err("err_pattern_fill_face");
    };
    let Reference::Sub(name @ SubName::Face(_)) = reference else {
        return Err("err_pattern_fill_face");
    };
    let (body, sub) = crate::build::locate(doc, built, input, feature, name)?;
    let SubRef::Face(face) = sub else {
        return Err("err_pattern_fill_face");
    };
    let solid = &body.solid;
    let of_objects = |edges: &Vec<usize>| {
        let beside = edges.iter().flat_map(|&e| solid.edge_faces(e));
        let mut others = beside.filter(|&f| f != face).peekable();
        others.peek().is_some()
            && others.all(|f| {
                body.faces
                    .get(f)
                    .is_some_and(|n| objects.contains(&n.feature))
            })
    };
    let loops: Vec<Vec<usize>> = solid.faces[face]
        .loops
        .iter()
        .enumerate()
        .map(|(k, l)| (k, l.iter().map(|ce| ce.edge).collect::<Vec<usize>>()))
        .filter(|(k, edges)| *k == 0 || !of_objects(edges))
        .map(|(_, edges)| edges)
        .collect();
    Ok((plane, fill::Outline::new(solid, &loops, plane)))
}

/// How far the object goes out from `anchor`, seen square to the plane.
fn reach(input: Option<&Body>, object: &Object, plane: &Plane, anchor: DVec3) -> f64 {
    let solids: Vec<&Solid> = match object {
        Object::Solid => input.iter().map(|b| &b.solid).collect(),
        Object::Features(pieces) => pieces
            .iter()
            .filter_map(|p| match &p.what {
                What::Tool { tool, .. } => Some(&tool.solid),
                What::DressUp(_) => None,
            })
            .collect(),
    };
    let from = in_plane(plane, anchor);
    let far = |p: DVec3| in_plane(plane, p).distance(from);
    let points = solids.iter().flat_map(|s| {
        let along = s.edges.iter().flat_map(|e| {
            (0..=64).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 64.0))
        });
        s.vertices.iter().copied().chain(along)
    });
    points.map(far).fold(0.0, f64::max)
}

fn filled(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    p: &UserPattern,
    f: &FillPlaces,
    centre: Option<DVec3>,
) -> Result<Vec<CopyAt>, &'static str> {
    let face = f.face.as_ref().ok_or("err_pattern_no_face")?;
    let (plane, outline) = outline(doc, built, input, feature, face, &p.objects)?;
    let anchor = user_anchor(doc, built, input, feature, p, &plane, centre)?;
    let object = object(doc, built, feature, &p.objects).map_err(|e| e.key)?;
    let reach = reach(input, &object, &plane, anchor);
    let places = fill::places(f, &outline, reach, in_plane(&plane, anchor))?;
    // On the grid of the object, place 0 is its own; laid evenly, the object
    // stands wherever it is and place 0 is a copy.
    let first = if f.centred { 2 } else { 1 };
    Ok(places
        .into_iter()
        .filter(|(n, _)| f.centred || *n > 0)
        .map(|(n, at)| CopyAt {
            number: n + first,
            transform: Transform::translation(plane.point(at, 0.0) - anchor),
        })
        .collect())
}

fn listed(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    p: &UserPattern,
    t: &TablePlaces,
    centre: Option<DVec3>,
) -> Result<Vec<CopyAt>, &'static str> {
    let plane = match &t.plane {
        None => Plane::XY,
        Some(r) => match geometry(doc, built, input, feature, r)? {
            Geometry::Plane(plane) => plane,
            _ => return Err("err_pattern_table_plane"),
        },
    };
    let anchor = user_anchor(doc, built, input, feature, p, &plane, centre)?;
    let read = table::read(doc, &t.text)?;
    let mut out = Vec::with_capacity(read.rows.len());
    for row in read.rows {
        let at = plane.point(row.at, 0.0);
        let mut transform = Transform::translation(at - anchor);
        if row.angle != 0.0 {
            let turn = Transform::rotation(at, plane.normal(), row.angle);
            transform = transform.then(&turn.ok_or("err_pattern_table_plane")?);
        }
        out.push(CopyAt {
            number: row.number as u32 + 1,
            transform,
        });
    }
    Ok(out)
}

/// What the table of a pattern's places could not give: rows that cannot be
/// read, and rows at one place.
pub fn table_note(doc: &Document, kind: &FeatureKind) -> Option<Failure> {
    let FeatureKind::UserPattern(p) = kind else {
        return None;
    };
    let Some(Places::Table(t)) = &p.places else {
        return None;
    };
    let read = table::read(doc, &t.text).ok()?;
    let (key, rows) = if !read.refused.is_empty() {
        ("warn_pattern_rows", read.refused)
    } else if !read.doubles.is_empty() {
        ("warn_pattern_doubles", read.doubles)
    } else {
        return None;
    };
    let rows = rows.into_iter().map(Detail::raw);
    Some(Failure {
        key,
        detail: Some(Detail::join(rows, "; ")),
    })
}

/// The sizes of `objects` that may change from copy to copy: the numbers of
/// the features and the dimensions of their sketches.
pub fn sizes(doc: &Document, objects: &[FeatureId]) -> Vec<(ParamRef, ParamKind, f64)> {
    let mut out = Vec::new();
    let mut add = |id: FeatureId| {
        let Some(f) = doc.feature(id) else {
            return;
        };
        for p in fields::params(&f.kind) {
            let target = ParamRef::feature(id, p.path);
            if !out
                .iter()
                .any(|o: &(ParamRef, ParamKind, f64)| o.0 == target)
            {
                out.push((target, p.kind, p.value));
            }
        }
    };
    for &id in objects {
        let Some(f) = doc.feature(id) else {
            continue;
        };
        if super::tool_sign(&f.kind).is_none() {
            continue;
        }
        add(id);
        if let Some(sketch) = f.kind.profile_sketch() {
            add(sketch);
        }
    }
    out
}
