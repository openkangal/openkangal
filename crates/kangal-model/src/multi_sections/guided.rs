// SPDX-License-Identifier: AGPL-3.0-or-later
//! A multi-sections solid with guides or a spine
//! (docs/design/part-options.md §5): the skin of a Multi-sections Surface
//! through the same sections, closed by its two end faces. Not relimited on
//! an end section, the solid runs on along the guides and the spine.

use super::Made;
use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, MultiSections, Reference};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::operations::BodyOf;
use glam::DVec3;
use kangal_kernel::bspline::BsplineCurve;
use kangal_kernel::gsd_surface as ks;
use kangal_kernel::surface::Surface;
use kangal_kernel::surface_solid;
use std::sync::Arc;

/// Does `data` ask for more than the loft through the sections alone?
pub(super) fn is_guided(data: &MultiSections) -> bool {
    !data.guides.is_empty() || data.spine.is_some()
}

/// How far smoothing may take the guides and the spine from where they are (0:
/// not at all), and the sharpest corner it takes out.
fn smoothing(data: &MultiSections) -> (f64, Option<f64>) {
    /// mm, for the angular correction alone.
    const BY_ANGLE: f64 = 0.01;
    let within = match (data.smooth_deviation, data.smooth_angular) {
        (true, _) => data.deviation,
        (false, true) => BY_ANGLE,
        _ => 0.0,
    };
    (
        within,
        data.smooth_angular.then_some(data.angular_correction),
    )
}

/// The surface of the face a section's tangency names, on the body before
/// the feature.
fn support(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: FeatureId,
    r: &Option<Reference>,
) -> Result<Option<Surface>, Failure> {
    let Some(r) = r else { return Ok(None) };
    let Reference::Sub(name @ SubName::Face(_)) = r else {
        return Err("err_ms_tangent_kind".into());
    };
    match crate::build::locate(doc, built, input, Some(feature), name)? {
        (b, SubRef::Face(f)) => Ok(Some(b.solid.faces[f].surface.clone())),
        _ => Err("err_ms_tangent_kind".into()),
    }
}

/// The closing points used: the ones given, else the first curve's start on
/// the first section and the curve start nearest the previous one on the
/// others.
fn closings(curves: &[Vec<BsplineCurve>], data: &MultiSections) -> Vec<(usize, Option<usize>)> {
    let mut prev: Option<DVec3> = None;
    curves
        .iter()
        .zip(&data.sections)
        .map(|(c, s)| {
            let at = s.closing.map(|i| i as usize).or_else(|| match prev {
                None => Some(0),
                Some(p) => (0..c.len()).min_by(|&a, &b| {
                    let d = |i: usize| c[i].start().distance(p);
                    d(a).total_cmp(&d(b))
                }),
            });
            prev = at.and_then(|i| c.get(i)).map(|c| c.start());
            (c.len(), at)
        })
        .collect()
}

/// The solid through `sections` (the closed curves of each) and the guides.
pub(super) fn make(
    doc: &Document,
    built: &Build,
    data: &MultiSections,
    sections: Vec<Vec<BsplineCurve>>,
    feature: FeatureId,
    input: Option<&Body>,
    geometry: BodyOf,
) -> Result<Made, Failure> {
    // An edge of the body is one of the body before the feature.
    let own = input.map(|b| Arc::new(b.clone()));
    let home = match doc.feature(feature) {
        Some(_) => doc.body_of(feature),
        None => doc.in_work_body(),
    };
    let lookup = |f: FeatureId| match &own {
        Some(b) if home.is_some() && doc.body_of(f) == home => Some(b.clone()),
        _ => geometry(f),
    };
    let curve =
        |r: &Reference| crate::gsd_surface::curves(doc, built, &lookup, &[r], "err_ms_guide_kind");
    let (within, sharpest) = smoothing(data);
    let curve = |r: &Reference| {
        ks::smoothed_to(&curve(r)?, within, sharpest).map_err(crate::gsd_surface::failure)
    };
    let vertices = closings(&sections, data);
    let ends = (
        sections[0][0].start(),
        sections[sections.len() - 1][0].start(),
    );
    let inputs: Vec<ks::SectionInput> = sections
        .into_iter()
        .zip(&data.sections)
        .map(|(curves, s)| ks::SectionInput {
            chain: ks::Chain {
                curves,
                closed: true,
            },
            closing: s.closing.map(|i| i as usize),
            reversed: s.reversed,
        })
        .collect();
    let tangent = |k: usize| data.sections[k].tangent.clone();
    let opts = ks::MultiOptions {
        guides: data.guides.iter().map(curve).collect::<Result<_, _>>()?,
        start_support: support(doc, built, input, feature, &tangent(0))?,
        end_support: support(
            doc,
            built,
            input,
            feature,
            &tangent(data.sections.len() - 1),
        )?,
        spine: data.spine.as_ref().map(curve).transpose()?,
        couplings: Vec::new(),
        // A smoothed guide leaves its place on a section by so much.
        guide_slack: within,
        past_start: !data.relimit_start,
        past_end: !data.relimit_end,
        ..Default::default()
    };
    let coupling = data.coupling.kernel();
    let sheet =
        ks::multi_sections_with(&inputs, coupling, &opts).map_err(crate::gsd_surface::failure)?;
    crate::dress_up::count_kernel_run();
    let sides = sheet.faces.len();
    let made = surface_solid::close(&sheet).map_err(|_| Failure::from("err_ms_not_closing"))?;
    let mut faces: Vec<FaceName> = (0..made.solid.faces.len())
        .map(|f| {
            let (role, element) = if f < sides {
                (Role::Side, f as u32 + 1)
            } else {
                let c = body::face_center(&made.solid, f);
                if c.distance(ends.0) <= c.distance(ends.1) {
                    (Role::StartCap, 1)
                } else {
                    (Role::EndCap, 1)
                }
            };
            FaceName::new(feature, role, crate::sketch::ElementId(element), 0)
        })
        .collect();
    body::number_pieces(&made.solid, &mut faces);
    Ok(Made {
        body: Body::new(made.solid, faces),
        vertices,
    })
}
