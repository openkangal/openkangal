// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thinnest places of a solid, all of them or the thinnest wall alone
//! ([`crate::thickness`]).

use crate::thickness::{keep_thinnest, Hit, Plan, Probe, Space, Thickness, ThicknessReport};
use crate::MeshError;
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::geom::Mesh;
use std::collections::BTreeMap;

/// Segments per full turn of the triangles the report shoots rays at.
const REPORT_SEGMENTS: usize = 96;

/// Pairs of faces followed down for the thinnest wall alone.
const THINNEST: usize = 12;

/// Measure `solid`. `spacing` is the largest distance between the points
/// measured (default: a fiftieth of the size of the solid); every face is
/// measured whatever its size, and more densely where the thickness changes.
pub fn thickness_report(solid: &Solid, spacing: Option<f64>) -> Result<ThicknessReport, MeshError> {
    let tess = triangles(solid, spacing)?;
    let probe = Probe::new(solid, &tess);
    let hits: Vec<Hit> = thin_pairs(&probe, spacing, &[Space::Wall, Space::Gap])
        .into_values()
        .collect();
    let exact = |i: usize| probe.descend(&probe.exactly(&hits[i])).thickness();
    let mut pairs = kangal_geom::parallel::map(hits.len(), exact);
    pairs.sort_by(|a, b| a.value.total_cmp(&b.value));
    let first = |space| pairs.iter().find(|p| p.space == space).copied();
    Ok(ThicknessReport {
        smallest_wall: first(Space::Wall),
        smallest_gap: first(Space::Gap),
        sharp_edges: probe.sharp_edges,
        pairs,
    })
}

/// The thinnest wall alone, as [`thickness_report`] finds it, without
/// following every pair of faces to its thinnest place: a wheel with blades
/// has thousands.
pub fn smallest_wall(solid: &Solid) -> Result<Option<Thickness>, MeshError> {
    let tess = triangles(solid, None)?;
    let probe = Probe::new(solid, &tess);
    // Gaps are not looked at: they would take as long again.
    let all = thin_pairs(&probe, None, &[Space::Wall]);
    let mut walls: Vec<Hit> = all.into_values().collect();
    walls.sort_by(|a, b| a.t.total_cmp(&b.t));
    walls.truncate(THINNEST);
    let exact = |i: usize| probe.descend(&probe.exactly(&walls[i])).thickness();
    let found = kangal_geom::parallel::map(walls.len(), exact);
    Ok(found.into_iter().min_by(|a, b| a.value.total_cmp(&b.value)))
}

/// The triangles rays are shot at, of a solid that can be measured.
fn triangles(solid: &Solid, spacing: Option<f64>) -> Result<Mesh, MeshError> {
    if solid.kind() != Some(kangal_geom::brep::BodyKind::Solid) {
        return Err(MeshError::BadInput("the body is not a solid".into()));
    }
    if spacing.is_some_and(|s| !(s > 0.0 && s.is_finite())) {
        return Err(MeshError::BadInput("spacing must be positive".into()));
    }
    let tess = kangal_geom::tess::tessellate_with(solid, REPORT_SEGMENTS);
    let mut meshed = vec![false; solid.faces.len()];
    for t in &tess.tris {
        meshed[t.face as usize] = true;
    }
    match meshed.iter().position(|m| !m) {
        Some(f) => Err(MeshError::Surface(format!(
            "face {f} could not be triangulated"
        ))),
        None => Ok(tess),
    }
}

type Thinnest = BTreeMap<(Space, FaceId, FaceId), Hit>;

/// The thinnest place measured between each two faces.
fn thin_pairs(probe: &Probe, spacing: Option<f64>, spaces: &'static [Space]) -> Thinnest {
    let mut best = Thinnest::new();
    let diagonal = probe.diagonal;
    let plan = Plan {
        spaces,
        spacing: probe.spacing(spacing.unwrap_or(diagonal / 50.0)),
        limit: |_| f64::INFINITY,
        resolve: move |h: &Hit| h.t.max(diagonal / 500.0),
    };
    probe.walk(
        &plan,
        |hit| {
            if !hit.sharp {
                keep_thinnest(&mut best, *hit);
            }
        },
        |_, _| {},
    );
    best
}
