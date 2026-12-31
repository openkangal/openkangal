// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the cells of a flow take from the mesh step all studies share: the sizes on faces and
//! in regions (docs/design/flow-mesh.md).

use super::input::faces;
use super::{BodyOf, Job};
use crate::analysis::{turned_axes, FlowLayers, Layers, LocalSize, MeshPart, Region, Shared};
use crate::analysis_bodies as structure;
use glam::DVec3;
use kangal_analysis::flow::{Finer, FlatCells, Space};
use kangal_analysis::structure::BodyFace;

#[derive(Default)]
pub(crate) struct Sizes {
    pub on_faces: Vec<(BodyFace, f64)>,
    pub within: Vec<Finer>,
    pub flat: Option<FlatCells>,
}

impl Sizes {
    pub fn of(job: &Job, bodies: &[BodyOf]) -> Sizes {
        let mut out = Sizes::default();
        for mesh in meshes(job) {
            for local in mesh.local_sizes.iter().filter(|l| l.what.is_size()) {
                let size = local.what.size;
                if let Some(r) = local.what.region {
                    let place = space(r).map(|place| Finer { place, size });
                    out.within.extend(place);
                    continue;
                }
                let on = job.a.with_groups(&local.supports, &local.groups);
                let whole: Vec<_> = on.into_iter().filter(|s| s.edge.is_none()).collect();
                out.on_faces
                    .extend(faces(bodies, &whole).into_iter().map(|f| (f, size)));
            }
        }
        out.flat = flat(job, bodies);
        out
    }
}

/// The thin layers of the mesh. A corner between two faces belongs to both, so all have the
/// same heights: those with the lowest first one.
fn flat(job: &Job, bodies: &[BodyOf]) -> Option<FlatCells> {
    let mut on: Vec<BodyFace> = Vec::new();
    let mut lowest: Option<Layers> = None;
    for mesh in meshes(job) {
        for local in &mesh.local_sizes {
            let Some(own) = local.what.layers else {
                continue;
            };
            let supports = job.a.with_groups(&local.supports, &local.groups);
            let whole: Vec<_> = supports.into_iter().filter(|s| s.edge.is_none()).collect();
            on.extend(faces(bodies, &whole));
            if lowest.is_none_or(|l| own.first < l.first) {
                lowest = Some(own);
            }
        }
    }
    lowest.map(|l| FlatCells::On {
        faces: on,
        first: l.first,
        growth: l.growth,
        count: l.count,
    })
}

/// The mesh of the study and those of the bodies; none when nothing leads to its mesh.
fn meshes(job: &Job) -> Vec<MeshPart> {
    if job.study.is_open(Shared::Mesh) {
        return Vec::new();
    }
    let own = job.a.mesh_of(job.study).clone();
    let each = (job.a.bodies.iter()).map(|b| structure::mesh_of_body(job.a, job.study, b));
    std::iter::once(own).chain(each).collect()
}

/// `None` for another body, which is no simple shape.
fn space(r: Region) -> Option<Space> {
    Some(match r {
        Region::Ball { center, radius } => Space::Ball {
            middle: center.into(),
            radius,
        },
        Region::Box {
            center,
            sides,
            turned,
        } => {
            let (middle, half) = (DVec3::from(center), DVec3::from(sides) / 2.0);
            match turned == [0.0; 3] {
                true => Space::Block {
                    low: middle - half,
                    high: middle + half,
                },
                false => Space::Turned {
                    middle,
                    axes: turned_axes(turned),
                    half,
                },
            }
        }
        Region::Body { .. } => return None,
        Region::Cylinder { ends, radius } => Space::Rod {
            ends: ends.map(DVec3::from),
            radius,
        },
    })
}

/// For a study whose cells come from its own settings alone: that the mesh does nothing for it.
pub(crate) fn not_from_mesh(job: &Job) -> Option<String> {
    let asked = meshes(job).iter().any(|m| !m.local_sizes.is_empty());
    asked.then(|| {
        "The cells of this study come from its own settings: sizes and thin layers of the mesh do \
         nothing for it. Halving the cells at walls more often makes them finer there"
            .to_owned()
    })
}

/// What of the mesh is not taken as it is typed, in words.
pub(crate) fn unused(job: &Job) -> Option<String> {
    let all = meshes(job);
    let mut out: Vec<&str> = Vec::new();
    let sizes = || all.iter().flat_map(|m| &m.local_sizes);
    let layers: Vec<Layers> = sizes().filter_map(|l| l.what.layers).collect();
    let own = job.study.kind.flowing().map(|f| f.layers);
    if !layers.is_empty() && own.is_none() {
        out.push(
            "The thin layers of the mesh are not for the cells of this study, which are cubes: a \
             size on the same faces makes them smaller there",
        );
    } else if !layers.is_empty() && own.is_some_and(|l| l != FlowLayers::Mesh) {
        out.push(
            "The study puts thin layers of its own on all walls, so those of the mesh do nothing \
             for it",
        );
    } else if layers.iter().any(|l| *l != layers[0]) {
        out.push(
            "The thin layers of the mesh differ from face to face. In a flow all are as those with \
             the lowest first one",
        );
    }
    let inside =
        |l: &crate::analysis::Item<LocalSize>| matches!(l.what.region, Some(Region::Body { .. }));
    if sizes().any(inside) {
        out.push(
            "The size inside another body is not for the cells of a flow: a box, a ball or a \
             cylinder in its place makes them smaller there",
        );
    }
    (!out.is_empty()).then(|| out.join(". "))
}
