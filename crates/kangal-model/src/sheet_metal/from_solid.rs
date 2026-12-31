// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet from Solid in the core (docs/design/sheetmetal-from-solid.md): the body
//! before the feature read as the sheet that later features go on with.

use super::{bend_k, kernel_failure, named, sheet_of, BendBy, Names, Origin, Sheet, SmFromSolid};
use crate::body::{face_words, Body, Detail, Failure, Word};
use crate::build::Build;
use crate::doc::{Document, FeatureId, SheetMetalParameters};
use glam::DVec3;
use kangal_kernel::brep::{EdgeId, Solid};
use kangal_kernel::sheet::{self as ks, ReadError, ReadSpec, SolidLinks};
use kangal_kernel::solid_distance::{Feature, SolidDistance};
use kangal_kernel::surface::Surface;
use std::cell::RefCell;

/// How far apart the numbers of the walls are: a wall may have many edges.
const PER_WALL: u32 = 1000;
/// From here on in them stand those of its bend.
const BEND: u32 = 900;

/// Why the body is no sheet, with the faces that are in the way.
fn refusal(doc: &Document, body: &Body, e: ReadError) -> Failure {
    let raw = |key, text: String| Failure {
        key,
        detail: Some(Detail(vec![Word::Raw(text)])),
    };
    let named = |key, faces: &[usize], why: Option<&str>| {
        let faces = faces.iter().filter_map(|f| body.faces.get(*f));
        let mut detail = Detail::join(faces.map(|n| face_words(doc, n)), "; ");
        if let Some(why) = why {
            detail.0.push(Word::Sep(": "));
            detail.0.push(Word::Raw(why.to_owned()));
        }
        Failure {
            key,
            detail: Some(detail),
        }
    };
    match e {
        ReadError::NoSheet => "err_sm_solid_none".into(),
        ReadError::Thickness(t) => raw("err_sm_solid_thickness", format!("{t:.4} mm")),
        ReadError::Two([a, b]) => raw("err_sm_solid_two", format!("{a:.4} mm, {b:.4} mm")),
        ReadError::Faces(faces, why) => named("err_sm_solid_faces", &faces, Some(why)),
        ReadError::Ring(faces) => named("err_sm_solid_ring", &faces, None),
        ReadError::Sheet(e) => kernel_failure(e),
    }
}

/// The picked edges of the body.
fn opened(body: &Body, x: &SmFromSolid) -> Result<Vec<EdgeId>, Failure> {
    let mut out = Vec::new();
    for meet in &x.open {
        out.extend(body.resolve_edge_pieces(meet).map_err(Failure::from)?);
    }
    Ok(out)
}

/// What the solid before the feature would become: for the dialog.
pub fn solid_links(
    doc: &Document,
    built: &Build,
    editing: Option<FeatureId>,
    x: &SmFromSolid,
) -> Result<SolidLinks, Failure> {
    let body = built.input(doc, editing).ok_or("err_sm_solid_none")?;
    let base = match &x.base {
        Some(name) => Some(body.resolve_face(name).map_err(Failure::from)?),
        None => None,
    };
    let open = opened(&body, x)?;
    ks::solid_links(&body.solid, base, &open).map_err(|e| refusal(doc, &body, e))
}

/// Notes the names of the faces of `made` that lie on faces of the solid
/// `before`: later features go on finding them.
fn keep(names: &mut Names, before: &Body, made: &Body, thickness: f64) {
    let Ok(near) = SolidDistance::new(&before.solid) else {
        return;
    };
    // The other skin may lie as far off as the thickness may differ.
    let reach = 2e-3 * thickness + kangal_kernel::tol::LINEAR;
    let normal = |s: &Solid, f: usize, p: DVec3| {
        let face = &s.faces[f];
        face.normal(face.surface.project(p))
    };
    for (k, name) in made.faces.iter().enumerate() {
        let name = name.whole();
        let Some(p) = ks::inside(&made.solid, k).filter(|_| !names.kept.contains_key(&name)) else {
            continue;
        };
        let n = normal(&made.solid, k, p);
        let round = |s: &Solid, f: usize| matches!(s.faces[f].surface, Surface::Cylinder(_));
        let same: Vec<bool> = (0..before.faces.len())
            .map(|f| {
                round(&before.solid, f) == round(&made.solid, k)
                    && normal(&before.solid, f, p).dot(n) > 1.0 - 1e-6
            })
            .collect();
        let found = near.nearest_on_faces_within(p, &same, reach);
        let Some(Feature::Face(f)) = found.map(|n| n.feature) else {
            continue;
        };
        let old = before.faces[f].whole();
        names.kept.insert(name, old);
        for (g, other) in &before.merged {
            if *g == f && !names.also.contains(&(old, *other)) {
                names.also.push((old, *other));
            }
        }
    }
}

/// The sheet the solid before feature `id` is.
pub(super) fn from_solid(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    id: FeatureId,
    x: &SmFromSolid,
) -> Result<Sheet, Failure> {
    let body = built.input(doc, Some(id)).ok_or("err_sm_solid_none")?;
    if body.solid.faces.is_empty() {
        return Err("err_sm_solid_none".into());
    }
    let radius = x.radius(params);
    if radius < params.min_bend_radius - kangal_kernel::tol::LINEAR {
        return Err("err_sm_radius_below_min".into());
    }
    let gap = x.gap(params);
    if !(gap.is_finite() && gap > 1e-6) {
        return Err("err_sm_solid_gap".into());
    }
    let base = match &x.base {
        Some(name) => Some(body.resolve_face(name).map_err(Failure::from)?),
        None => None,
    };
    // Why a bend has no K factor, and what is to be said of the one it has.
    let said: RefCell<(Option<Failure>, Option<Failure>)> = RefCell::default();
    let k = |radius: f64, angle: f64| match bend_k(params, None, radius, angle) {
        Ok(k) => {
            let mut said = said.borrow_mut();
            said.1 = said.1.take().or(k.note());
            Some(k.kernel())
        }
        Err(e) => {
            said.borrow_mut().0 = Some(e);
            None
        }
    };
    let spec = ReadSpec {
        base,
        open: opened(&body, x)?,
        radius,
        gap,
        k: &k,
    };
    let read = ks::read_solid(&body.solid, &spec, &params.sheet());
    let (refused, note) = said.take();
    let (plate, faces) = match (read, refused) {
        (Ok(made), _) => made,
        (Err(_), Some(why)) => return Err(why),
        (Err(e), None) => return Err(refusal(doc, &body, e)),
    };
    let number = |k: usize| PER_WALL * k as u32;
    let mut names = Names {
        walls: (0..faces.len())
            .map(|k| Origin::OnEdge {
                feature: id,
                base: number(k),
            })
            .collect(),
        bends: (1..faces.len())
            .map(|k| BendBy::new(id, number(k) + BEND))
            .collect(),
        ..Names::default()
    };
    let first = named(&plate.part, &names, id, plate.solid.clone());
    keep(&mut names, &body, &first, params.thickness);
    let mut sheet = sheet_of(plate.part, names, id, plate.solid);
    sheet.note = note;
    Ok(sheet)
}
