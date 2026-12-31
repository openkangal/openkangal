// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh of a solid: how good it is, what the mesher could not do as
//! asked, a value of each element to colour it by, and the outside of a part
//! of it (docs/design/analysis-options.md, "Mesh").

use glam::DVec3;
use kangal_field::solid::{functions, stiffness_rule, Solid};
use kangal_field::Mesh;
use kangal_heat::LinearPieces;
use kangal_volmesh::mesh_view::{mesh_view, CutPlane, ViewFilter};
use kangal_volmesh::quality::{element_quality, ElementQuality, QualityError};
use kangal_volmesh::quality_limits::{Grade, Measure, QualityLimits};
use kangal_volmesh::quality_report::{elements_graded, report_of, worst_elements};
use kangal_volmesh::quality_report::{QualityReport, WorstElement};
use kangal_volmesh::{MeshStats, NodeOn, Unmet, VolumeMesh};
use std::sync::{Arc, OnceLock};

/// A mesh of a solid, for the cases computed on it.
#[derive(Clone, Debug)]
pub struct Meshed {
    pub(crate) mesh: Arc<Mesh>,
    stats: MeshStats,
    unmet: Vec<Unmet>,
    /// Where each node lies on the part, of a mesh that was made in this process.
    on: Option<Arc<Vec<NodeOn>>>,
    /// The measures of every element, worked out when first asked for.
    judged: OnceLock<Result<Vec<ElementQuality>, QualityError>>,
}

/// The outside of the elements behind a plane, or of all.
#[derive(Clone, Debug, Default)]
pub struct Outside {
    /// Triangles outwards; true: seen only because of the cut.
    pub triangles: Vec<([DVec3; 3], bool)>,
    /// The element of each triangle, counted through the blocks.
    pub owners: Vec<usize>,
    /// The edges of the elements, each once.
    pub edges: Vec<[DVec3; 2]>,
    /// How many elements are shown.
    pub elements: usize,
}

/// Which elements are looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    /// A point of a plane and the direction taken away.
    pub cut: Option<[DVec3; 2]>,
    /// Only those beyond a limit.
    pub doubtful: bool,
}

/// What an element is coloured by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// The mean length of its edges, mm.
    Size,
    Measure(Measure),
}

impl Meshed {
    pub(crate) fn new(m: VolumeMesh) -> Meshed {
        let unmet = m.proximity.map_or_else(Vec::new, |p| p.unmet);
        Meshed {
            on: Some(Arc::new(m.node_on)),
            ..Meshed::from_parts(m.mesh, m.stats, unmet)
        }
    }

    pub(crate) fn from_parts(mesh: Mesh, stats: MeshStats, unmet: Vec<Unmet>) -> Meshed {
        Meshed {
            mesh: Arc::new(mesh),
            stats,
            unmet,
            on: None,
            judged: OnceLock::new(),
        }
    }

    /// The mesh the temperatures of a course over time are linear on, with the
    /// same nodes and, for shapes other than tetrahedra, some more after them
    /// (`docs/design/heat.md`, "Over time"); `None` for a mesh with
    /// an element that cannot be cut, on which no course is computed.
    pub(crate) fn in_pieces(&self) -> Option<LinearPieces> {
        kangal_heat::linear_pieces(&self.mesh).ok()
    }

    /// The mesh itself, for what computes on it by itself.
    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// Where each node lies on the part, when that is known.
    pub(crate) fn on(&self) -> Option<&[NodeOn]> {
        self.on.as_ref().map(|on| &on[..])
    }

    /// The same with what is known of `other`, a mesh with the same nodes.
    pub(crate) fn lying_as(self, other: &Meshed) -> Meshed {
        Meshed {
            on: other.on.clone(),
            ..self
        }
    }

    pub fn nodes(&self) -> usize {
        self.mesh.nodes.len()
    }

    /// With one more remark on how the meshing went.
    #[must_use]
    pub fn with_note(mut self, note: String) -> Meshed {
        self.stats.notes.push(note);
        self
    }

    /// Where the nodes are.
    pub fn places(&self) -> Vec<DVec3> {
        self.mesh.nodes.iter().copied().map(DVec3::from).collect()
    }

    pub fn elements(&self) -> usize {
        self.mesh.element_count()
    }

    /// How the meshing went: angles, times of the stages, notes.
    pub fn stats(&self) -> &MeshStats {
        &self.stats
    }

    /// How long making it took, seconds.
    pub fn seconds(&self) -> f64 {
        self.stats.seconds.iter().sum()
    }

    /// The volume of the elements, mm³.
    pub fn volume(&self) -> f64 {
        kangal_volmesh::quality::volume(&self.mesh)
    }

    /// The middle of the volume of the elements; `None` when they have none.
    pub fn centre(&self) -> Option<DVec3> {
        let (mut volume, mut moment) = (0.0, DVec3::ZERO);
        for (_, ty, own) in self.mesh.elements() {
            if !ty.is_tet() {
                let solid = Solid::of(&self.mesh, ty, own).linear();
                for (p, w) in stiffness_rule(ty.linear()) {
                    let part = 6.0 * w * solid.det(p);
                    volume += part;
                    moment += part * DVec3::from(solid.place(p));
                }
                continue;
            }
            let at = |i: usize| DVec3::from(self.mesh.nodes[own[i] as usize]);
            let [a, b, c, d] = [at(0), at(1), at(2), at(3)];
            let part = (b - a).cross(c - a).dot(d - a);
            volume += part;
            moment += part * 0.25 * (a + b + c + d);
        }
        (volume > 0.0).then(|| moment / volume)
    }

    /// The mean over the volume of what has `values` at the nodes; `None` when
    /// there is not one for each, or the elements have no volume.
    pub fn mean(&self, values: &[f64]) -> Option<f64> {
        if values.len() != self.nodes() {
            return None;
        }
        let (mut volume, mut sum) = (0.0, 0.0);
        for (_, ty, own) in self.mesh.elements() {
            let of = |i: &u32| values[*i as usize];
            if !ty.is_tet() {
                for (p, part) in Solid::of(&self.mesh, ty, own).volume_points() {
                    let n = functions(ty, p).n;
                    volume += part;
                    sum += part * own.iter().zip(n).map(|(i, n)| n * of(i)).sum::<f64>();
                }
                continue;
            }
            let at = |i: usize| DVec3::from(self.mesh.nodes[own[i] as usize]);
            let [a, b, c, d] = [at(0), at(1), at(2), at(3)];
            let part = (b - a).cross(c - a).dot(d - a) / 6.0;
            let corners: f64 = own[..4].iter().map(of).sum();
            // The functions of the corners of a parabolic element take
            // -1/20 of its volume each, those of the edges 1/5.
            let mean = match own.len() {
                10 => 0.2 * own[4..].iter().map(of).sum::<f64>() - 0.05 * corners,
                _ => 0.25 * corners,
            };
            volume += part;
            sum += part * mean;
        }
        (volume > 0.0).then(|| sum / volume)
    }

    /// Which nodes belong to one of the elements that `whole` says are left,
    /// counted through the blocks.
    pub fn nodes_of(&self, whole: &[bool]) -> Vec<bool> {
        let mut out = vec![false; self.nodes()];
        let mut first = 0;
        for block in &self.mesh.blocks {
            let left = whole.get(first..first + block.len()).unwrap_or_default();
            for (e, _) in left.iter().enumerate().filter(|e| *e.1) {
                for n in block.element(e) {
                    out[*n as usize] = true;
                }
            }
            first += block.len();
        }
        out
    }

    /// What the mesher did differently from what was asked, in plain words.
    pub fn notes(&self) -> &[String] {
        &self.stats.notes
    }

    /// Why the mesh follows the part only nearly; `None` for an exact one.
    pub fn rough(&self) -> Option<&str> {
        let mut notes = self.stats.notes.iter();
        // Of several bodies the name goes before it.
        let found = notes.find(|n| n.contains(kangal_volmesh::NOT_EXACT));
        found.map(String::as_str)
    }

    /// The walls and gaps with fewer elements across than asked for,
    /// thinnest first.
    pub fn unmet(&self) -> &[Unmet] {
        &self.unmet
    }

    fn judged(&self) -> Result<&[ElementQuality], QualityError> {
        let of = self.judged.get_or_init(|| element_quality(&self.mesh));
        of.as_deref().map_err(Clone::clone)
    }

    /// Every element judged against the usual limits, and the `worst`.
    pub fn quality(&self, worst: usize) -> Result<QualityReport, QualityError> {
        self.quality_within(&QualityLimits::default(), worst)
    }

    /// Every element judged against `limits`, and the `worst`.
    pub fn quality_within(
        &self,
        limits: &QualityLimits,
        worst: usize,
    ) -> Result<QualityReport, QualityError> {
        report_of(&self.mesh, self.judged()?, limits, worst)
    }

    /// The `n` worst elements by one measure alone.
    pub fn worst_by(
        &self,
        measure: Measure,
        limits: &QualityLimits,
        n: usize,
    ) -> Result<Vec<WorstElement>, QualityError> {
        worst_elements(&self.mesh, self.judged()?, limits, Some(measure), n)
    }

    /// The value of every element, for its colour; `None` where a measure
    /// says nothing of an element.
    pub fn values(&self, paint: Paint) -> Result<Vec<Option<f64>>, QualityError> {
        Ok(match paint {
            Paint::Measure(m) => self.judged()?.iter().map(|q| m.of(q)).collect(),
            Paint::Size => {
                let all = 0..self.elements();
                all.map(|e| self.size_of(e)).collect()
            }
        })
    }

    /// The outside of the mesh; with `cut` (a point and the direction taken
    /// away) of the whole elements behind the plane.
    pub fn outside(&self, cut: Option<[DVec3; 2]>) -> Result<Outside, QualityError> {
        let shown = Shown {
            cut,
            ..Shown::default()
        };
        self.outside_of(shown, &QualityLimits::default())
    }

    /// The outside of the elements `shown`, judged by `limits`.
    pub fn outside_of(
        &self,
        shown: Shown,
        limits: &QualityLimits,
    ) -> Result<Outside, QualityError> {
        let marked = match shown.doubtful {
            true => Some(elements_graded(
                self.judged()?,
                limits,
                None,
                Grade::Warning,
            )),
            false => None,
        };
        let filter = ViewFilter {
            cut: shown.cut.map(|[point, normal]| CutPlane {
                point: point.into(),
                normal: (-normal).into(),
                crossing: true,
            }),
            marked,
        };
        let view = mesh_view(&self.mesh, &filter)?;
        let at = |n: u32| DVec3::from(self.mesh.nodes[n as usize]);
        let mut out = Outside {
            edges: view.edges.iter().flat_map(|e| pieces(e, &at)).collect(),
            elements: view.elements,
            ..Outside::default()
        };
        for f in &view.faces {
            for t in f.triangles() {
                out.triangles.push((t.map(at), f.inner));
                out.owners.push(f.element as usize);
            }
        }
        Ok(out)
    }

    /// The corners of element `e`, counted through the blocks.
    pub fn corners(&self, e: usize) -> Option<Vec<DVec3>> {
        let (ty, own) = self.mesh.find_element(e)?;
        let at = |n: &u32| DVec3::from(self.mesh.nodes[*n as usize]);
        Some(own[..ty.corner_count()].iter().map(at).collect())
    }

    /// The edges of element `e` from corner to corner.
    pub fn edges(&self, e: usize) -> Option<Vec<[DVec3; 2]>> {
        let (ty, _) = self.mesh.find_element(e)?;
        let c = self.corners(e)?;
        let edges = ty.edges().iter();
        Some(edges.map(|&(a, b)| [c[a], c[b]]).collect())
    }
}

/// An element edge as straight pieces: two through the middle node.
fn pieces(e: &kangal_volmesh::mesh_view::ViewEdge, at: &impl Fn(u32) -> DVec3) -> Vec<[DVec3; 2]> {
    let [a, b] = e.ends.map(at);
    match e.middle {
        Some(m) => vec![[a, at(m)], [at(m), b]],
        None => vec![[a, b]],
    }
}
