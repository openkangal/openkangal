// SPDX-License-Identifier: AGPL-3.0-or-later
//! Near and Untrim: one piece of a result, and a face without its borders
//! (docs/design/surface-options.md §8, §9).

use super::*;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::surface::Surface;
use kangal_kernel::uv::{edge_samples, loop_uv};
use serde::{Deserialize, Serialize};

/// The connected piece of `element` nearest `near`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Near {
    /// A surface or curve result of several pieces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<Reference>,
    /// A point, a curve, a plane or a surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near: Option<Reference>,
    /// The piece furthest away instead.
    #[serde(default)]
    pub furthest: bool,
}

/// Points spread over a body: its vertices, its edges and the meshes of its
/// faces.
fn spread(solid: &Solid) -> Vec<DVec3> {
    let mut out = solid.vertices.clone();
    for e in &solid.edges {
        out.extend((0..=32).map(|k| e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 32.0)));
    }
    if !solid.faces.is_empty() {
        let mesh = kangal_kernel::tess::tessellate(solid);
        out.extend(mesh.tris.iter().flat_map(|t| t.p));
    }
    out
}

/// The piece with the point least `away`, or with `furthest` the piece whose
/// nearest point is the most away.
pub(crate) fn nearest_cell(
    cells: &[kangal_kernel::sew::Cell],
    away: impl Fn(DVec3) -> f64,
    furthest: bool,
) -> Option<usize> {
    let far: Vec<f64> = cells
        .iter()
        .map(|c| {
            spread(&c.body)
                .into_iter()
                .map(&away)
                .fold(f64::INFINITY, f64::min)
        })
        .collect();
    (0..cells.len()).min_by(|&i, &j| {
        if furthest {
            far[j].total_cmp(&far[i])
        } else {
            far[i].total_cmp(&far[j])
        }
    })
}

pub fn near(
    doc: &Document,
    built: &Build,
    def: &Near,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let element = def.element.as_ref().ok_or("err_gsd_missing")?;
    let to = def.near.as_ref().ok_or("err_gsd_missing")?;
    let mut geo = Geo::default();
    wf::gather(doc, built, body_of, to, &mut geo)?;
    // A surface is met by the points of its own mesh.
    let mut points = geo.points.clone();
    if let Some((b, _)) = geo.faces.first() {
        let picked: Vec<usize> = geo.faces.iter().map(|f| f.1).collect();
        let sheet = kangal_kernel::body::extract_faces(&b.solid, &picked)
            .map_err(|e| with("err_gsd_failed", e.to_string()))?
            .sheet;
        points.extend(spread(&sheet));
    }
    let away = |p: DVec3| -> f64 {
        let points = points.iter().map(|q| q.distance(p));
        let curves = geo
            .curves
            .iter()
            .map(|(c, [a, b])| c.eval(c.project_in(p, *a, *b)).distance(p));
        let planes = geo
            .planes
            .iter()
            .map(|q| (p - q.origin).dot(q.normal()).abs());
        points
            .chain(curves)
            .chain(planes)
            .fold(f64::INFINITY, f64::min)
    };
    let (_, cells) = crate::operations::pieces(doc, built, element, false, body_of)?;
    let pick = nearest_cell(&cells, away, def.furthest).ok_or("err_gsd_missing")?;
    let kept = crate::operations::Disassemble {
        element: element.clone(),
        cells: false,
        index: pick as u32,
    };
    crate::operations::disassemble(doc, built, &kept, feature, body_of)
}

/// A face without its borders.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Untrim {
    /// A face, or a surface: each of its faces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<Reference>,
    /// Further faces and surfaces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<Reference>,
    /// Only the holes are closed; the outer border stays.
    #[serde(default)]
    pub holes_only: bool,
}

pub fn untrim(
    doc: &Document,
    built: &Build,
    def: &Untrim,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let first = def.element.as_ref().ok_or("err_gsd_missing")?;
    let mut geo = Geo::default();
    for r in std::iter::once(first).chain(&def.more) {
        wf::gather(doc, built, body_of, r, &mut geo)?;
    }
    if geo.faces.is_empty() {
        return Err("err_untrim_one".into());
    }
    let faces = geo.faces.iter().map(|(b, f)| (&b.solid, *f));
    let made = untrimmed(faces, def.holes_only)?;
    Ok(crate::gsd_surface::named(feature, made))
}

/// Each of `faces` without its borders, or without its holes only, side by
/// side in one sheet.
pub(crate) fn untrimmed<'a>(
    faces: impl Iterator<Item = (&'a Solid, usize)>,
    holes_only: bool,
) -> Result<Solid, Failure> {
    let mut made = Vec::new();
    let mut holes = false;
    for (solid, f) in faces {
        let sheet = kangal_kernel::body::extract_faces(solid, &[f])
            .map_err(|e| with("err_gsd_failed", e.to_string()))?
            .sheet;
        let cut = sheet.faces[0].loops.len() > 1;
        holes |= cut;
        made.push(match (holes_only, cut) {
            (true, true) => without_holes(&sheet)?,
            // Among several a face without holes stays as it is.
            (true, false) => sheet,
            (false, _) => whole_patch(&sheet)?,
        });
    }
    if holes_only && !holes {
        return Err("err_untrim_no_holes".into());
    }
    let parts: Vec<&Solid> = made.iter().collect();
    Ok(Solid::side_by_side(&parts))
}

/// The box of a loop in the parameters of its face.
fn uv_box(sheet: &Solid, lp: usize) -> Result<(DVec2, DVec2), Failure> {
    let face = &sheet.faces[0];
    let samples = edge_samples(sheet, 48);
    let uv =
        loop_uv(face, &face.loops[lp], &samples).map_err(|_| Failure::from("err_untrim_closed"))?;
    Ok(uv
        .iter()
        .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), q| {
            (lo.min(q.uv), hi.max(q.uv))
        }))
}

/// The one-face sheet with its outer loop alone.
fn without_holes(sheet: &Solid) -> Result<Solid, Failure> {
    let loops = sheet.faces[0].loops.len();
    if loops < 2 {
        return Err("err_untrim_no_holes".into());
    }
    let mut outer = (0, f64::NEG_INFINITY);
    for k in 0..loops {
        let (lo, hi) = uv_box(sheet, k)?;
        let size = (hi - lo).x * (hi - lo).y;
        if size > outer.1 {
            outer = (k, size);
        }
    }
    let mut kept = sheet.clone();
    let lp = kept.faces[0].loops.swap_remove(outer.0);
    kept.faces[0].loops = vec![lp];
    // Extracted again, the edges and vertices of the holes are left behind.
    let out = kangal_kernel::body::extract_faces(&kept, &[0])
        .map_err(|e| with("err_gsd_failed", e.to_string()))?
        .sheet;
    kangal_kernel::check::check_body(&out)
        .map_err(|d| with("err_gsd_failed", kangal_kernel::check::said(&d)))?;
    Ok(out)
}

/// The whole surface of a one-face sheet: all of a free-form surface, of
/// another the part between the least and the most of its parameters.
fn whole_patch(sheet: &Solid) -> Result<Solid, Failure> {
    let face = &sheet.faces[0];
    let dom = face.surface.domain();
    let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for k in 0..face.loops.len() {
        let (a, b) = uv_box(sheet, k)?;
        lo = lo.min(a);
        hi = hi.max(b);
    }
    let free = matches!(face.surface, Surface::Bspline(_));
    let one = |all: [f64; 2], period: Option<f64>, r: [f64; 2]| match period {
        Some(p) if free || r[1] - r[0] >= p * (1.0 - 1e-9) => [r[0], r[0] + p],
        Some(_) => r,
        None if free => all,
        None => [r[0].max(all[0]), r[1].min(all[1])],
    };
    let u = one(dom.u, dom.u_period, [lo.x, hi.x]);
    let v = one(dom.v, dom.v_period, [lo.y, hi.y]);
    let mut out = kangal_kernel::body::surface_patch(&face.surface, u, v)
        .map_err(|_| Failure::from("err_untrim_closed"))?;
    // The side the face showed.
    if face.reversed {
        out.invert_faces();
    }
    Ok(out)
}
