// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh as plain data for a picture: the outer faces and element edges of
//! the elements shown (all, those on one side of a plane, only marked ones),
//! their colours by a measure, and counts per face. Nothing is drawn here.
//!
//! Points are node numbers, not coordinates, so the same picture serves the
//! mesh, a deformed shape or any field on the nodes.
//!
//! Design: `docs/design/mesh-quality.md`.

use crate::quality::{check_mesh, elements, ElementQuality, QualityError};
use crate::quality_limits::{Grade, QualityLimits};
use crate::quality_report::MeasureReport;
use glam::DVec3;
use kangal_field::{ElementType, Mesh};
use std::collections::BTreeSet;

/// A plane that keeps the elements on the side its normal points to. No
/// element is divided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutPlane {
    pub point: [f64; 3],
    /// Of any length but zero.
    pub normal: [f64; 3],
    /// Keep the elements the plane passes through as well.
    pub crossing: bool,
}

/// Which elements to show; both conditions count. The default shows all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewFilter {
    pub cut: Option<CutPlane>,
    /// One mark per element, as from
    /// [`crate::quality_report::elements_graded`].
    pub marked: Option<Vec<bool>>,
}

/// An element face at the outside of what is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewFace {
    /// Counted through the blocks.
    pub element: u32,
    /// As in [`ElementType::faces`].
    pub local: u8,
    /// Seen from outside the element, against the clock.
    pub corners: Vec<u32>,
    /// Middle nodes of the edges of a parabolic element, the first after the
    /// first corner.
    pub middles: Option<Vec<u32>>,
    /// Flat triangles between these nodes.
    cut: Vec<[u32; 3]>,
    /// The face is inside the mesh and only seen because its neighbour is
    /// not shown.
    pub inner: bool,
}

/// An element edge at the outside of what is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewEdge {
    pub ends: [u32; 2],
    /// Middle node of a parabolic element: the edge is the parabola through
    /// the three nodes.
    pub middle: Option<u32>,
}

/// The picture of a mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshView {
    /// In the order of element and local face.
    pub faces: Vec<ViewFace>,
    /// Each edge once.
    pub edges: Vec<ViewEdge>,
    /// Number of elements shown.
    pub elements: usize,
}

impl ViewFace {
    /// Flat triangles for the face, through its middle nodes too.
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.cut
    }
}

impl ViewEdge {
    /// Points along the edge, `pieces` straight pieces for a curved one. The
    /// positions may be those of the mesh or displaced ones.
    pub fn points(&self, positions: &[[f64; 3]], pieces: usize) -> Vec<[f64; 3]> {
        let at = |n: u32| DVec3::from(positions[n as usize]);
        let (a, b) = (at(self.ends[0]), at(self.ends[1]));
        let Some(m) = self.middle.map(at) else {
            return vec![a.to_array(), b.to_array()];
        };
        let pieces = pieces.max(1);
        (0..=pieces)
            .map(|i| {
                let t = i as f64 / pieces as f64;
                let p = a * ((1.0 - t) * (1.0 - 2.0 * t))
                    + m * (4.0 * t * (1.0 - t))
                    + b * (t * (2.0 * t - 1.0));
                p.to_array()
            })
            .collect()
    }
}

/// The outer faces and edges of the elements that pass `filter`. Nothing
/// left to show is an empty view, not an error.
pub fn mesh_view(mesh: &Mesh, filter: &ViewFilter) -> Result<MeshView, QualityError> {
    check_mesh(mesh)?;
    let shown = shown_elements(mesh, filter)?;

    // All faces, those of neighbours side by side.
    let mut sides: Vec<([u32; 4], u32, u8)> = Vec::with_capacity(shown.len() * 4);
    for (e, ty, c) in elements(mesh) {
        for (k, f) in ty.faces().iter().enumerate() {
            // The last place of a triangle is empty.
            let mut key = [u32::MAX; 4];
            key.iter_mut().zip(*f).for_each(|(k, i)| *k = c[*i]);
            key.sort_unstable();
            sides.push((key, e as u32, k as u8));
        }
    }
    sides.sort_unstable();
    let mut outer: Vec<(u32, u8, bool)> = Vec::new();
    for group in sides.chunk_by(|a, b| a.0 == b.0) {
        let mut owners = group.iter().filter(|s| shown[s.1 as usize]);
        if let (Some(&(_, e, k)), None) = (owners.next(), owners.next()) {
            outer.push((e, k, group.len() > 1));
        }
    }
    outer.sort_unstable();

    let list: Vec<(ElementType, &[u32])> = elements(mesh).map(|(_, ty, c)| (ty, c)).collect();
    let mut view = MeshView {
        elements: shown.iter().filter(|s| **s).count(),
        ..MeshView::default()
    };
    for (element, local, inner) in outer {
        let (ty, c) = list[element as usize];
        let (corners, middles) = side_nodes(ty, c, local);
        for (j, &a) in corners.iter().enumerate() {
            let b = corners[(j + 1) % corners.len()];
            view.edges.push(ViewEdge {
                ends: [a.min(b), a.max(b)],
                middle: middles.as_ref().map(|m| m[j]),
            });
        }
        let cut = ty.face_triangles(local as usize).into_iter();
        view.faces.push(ViewFace {
            element,
            local,
            corners,
            middles,
            cut: cut.map(|t| t.map(|i| c[i])).collect(),
            inner,
        });
    }
    view.edges.sort_unstable_by_key(|e| (e.ends, e.middle));
    view.edges.dedup();
    Ok(view)
}

/// The corners of a side of an element, and the middle nodes of a parabolic
/// one.
fn side_nodes(ty: ElementType, c: &[u32], local: u8) -> (Vec<u32>, Option<Vec<u32>>) {
    let own = ty.face_nodes(local as usize);
    let mut corners: Vec<u32> = own.iter().map(|i| c[*i]).collect();
    let middles = corners.split_off(ty.faces()[local as usize].len());
    (corners, ty.is_parabolic().then_some(middles))
}

fn shown_elements(mesh: &Mesh, filter: &ViewFilter) -> Result<Vec<bool>, QualityError> {
    let total = mesh.element_count();
    let mut shown = match &filter.marked {
        Some(marks) if marks.len() != total => {
            return Err(QualityError::WrongLength {
                expected: total,
                got: marks.len(),
            })
        }
        Some(marks) => marks.clone(),
        None => vec![true; total],
    };
    if let Some(cut) = &filter.cut {
        let point = DVec3::from(cut.point);
        let normal = DVec3::from(cut.normal)
            .try_normalize()
            .filter(|_| point.is_finite())
            .ok_or(QualityError::BadPlane)?;
        let height: Vec<f64> = mesh
            .nodes
            .iter()
            .map(|p| (DVec3::from(*p) - point).dot(normal))
            .collect();
        // A node on the plane belongs to both sides.
        let slack = 1e-9 * mesh_extent(mesh);
        for (e, _, c) in elements(mesh) {
            let mut heights = c.iter().map(|&n| height[n as usize]);
            shown[e] &= if cut.crossing {
                heights.any(|h| h > slack)
            } else {
                heights.all(|h| h >= -slack)
            };
        }
    }
    Ok(shown)
}

/// Diagonal of the box around the mesh.
fn mesh_extent(mesh: &Mesh) -> f64 {
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for p in &mesh.nodes {
        lo = lo.min(DVec3::from(*p));
        hi = hi.max(DVec3::from(*p));
    }
    lo.distance(hi)
}

/// The colour data of one face of a view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceColour {
    /// `None` where the measure does not apply to the element.
    pub value: Option<f64>,
    /// Place on the colour strip, 0 at the first edge of the measure's
    /// histogram and 1 at the last; `None` as for the value.
    pub fraction: Option<f64>,
    /// Against the limits of this measure.
    pub grade: Grade,
}

/// Colour the faces of a view by a measure of their elements, one entry per
/// face. The scale is that of the report's histogram, so it stays the same
/// when the view is cut.
pub fn colour_by_measure(
    view: &MeshView,
    quality: &[ElementQuality],
    report: &MeasureReport,
    limits: &QualityLimits,
) -> Result<Vec<FaceColour>, QualityError> {
    let measure = report.measure;
    view.faces
        .iter()
        .map(|f| {
            let q = quality
                .get(f.element as usize)
                .ok_or(QualityError::WrongLength {
                    expected: f.element as usize + 1,
                    got: quality.len(),
                })?;
            let value = measure.of(q);
            Ok(FaceColour {
                value,
                fraction: value.map(|v| report.histogram.fraction(v)),
                grade: value.map_or(Grade::Good, |v| limits.grade(measure, v)),
            })
        })
        .collect()
}

/// Size of a mesh, and what lies on each of its faces.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshCounts {
    pub nodes: usize,
    pub elements: usize,
    /// By name, one per side set.
    pub faces: Vec<FaceCount>,
}

/// What lies on one face.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceCount {
    pub name: String,
    /// Nodes on the face, middle nodes and those on its edges included.
    pub nodes: usize,
    /// Elements with at least one side on the face.
    pub elements: usize,
    /// Element sides on the face.
    pub sides: usize,
}

/// Count the nodes and elements of a mesh and of each of its faces.
pub fn mesh_counts(mesh: &Mesh) -> Result<MeshCounts, QualityError> {
    check_mesh(mesh)?;
    let list: Vec<(ElementType, &[u32])> = elements(mesh).map(|(_, ty, c)| (ty, c)).collect();
    let faces = mesh
        .side_sets
        .iter()
        .map(|(name, sides)| {
            let mut nodes = BTreeSet::new();
            let mut elements = BTreeSet::new();
            for &(e, k) in sides {
                let (ty, c) = list[e as usize];
                nodes.extend(ty.face_nodes(k as usize).into_iter().map(|i| c[i]));
                elements.insert(e);
            }
            FaceCount {
                name: name.clone(),
                nodes: nodes.len(),
                elements: elements.len(),
                sides: sides.len(),
            }
        })
        .collect();
    Ok(MeshCounts {
        nodes: mesh.nodes.len(),
        elements: mesh.element_count(),
        faces,
    })
}

#[cfg(test)]
#[path = "mesh_view_tests.rs"]
mod tests;
