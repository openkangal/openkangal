// SPDX-License-Identifier: AGPL-3.0-or-later
//! Report and picture of a meshed bracket: they agree with the mesher's own
//! statistics, the measures of the B-rep and the side sets.

mod common;

use common::*;
use kangal_volmesh::mesh_view::{mesh_counts, mesh_view, CutPlane, ViewFilter};
use kangal_volmesh::quality::{element_quality, volume};
use kangal_volmesh::quality_limits::{Measure, QualityLimits};
use kangal_volmesh::quality_report::{quality_report, Rating};
use kangal_volmesh::{mesh_solid, MeshOptions};

#[test]
fn bracket_report_and_picture() {
    let s = bracket();
    let vm = mesh_solid(&s, &MeshOptions::new(6.0)).unwrap();
    let mesh = &vm.mesh;
    let quality = element_quality(mesh).unwrap();
    let r = quality_report(mesh, &QualityLimits::default(), 10).unwrap();
    println!("{:?}", r.verdict);
    assert_eq!(r.elements, vm.stats.tets);
    let least = r.measure(Measure::MinDihedral).unwrap().min;
    let most = r.measure(Measure::MaxDihedral).unwrap().max;
    assert!((least - vm.stats.min_dihedral).abs() < 1e-9);
    assert!((most - vm.stats.max_dihedral).abs() < 1e-9);
    // Never better than the few points the mesher looks at.
    let jacobian = r.measure(Measure::ScaledJacobian).unwrap().min;
    assert!(jacobian <= vm.stats.min_jacobian_ratio + 0.011);
    let sum: f64 = quality.iter().map(|q| q.volume).sum();
    assert!(rel(sum, volume(mesh)) < 1e-12);
    assert_ne!(r.verdict.rating, Rating::NotUsable, "{}", r.verdict.reason);

    // Every worst element is near a face of the bracket, by name.
    assert_eq!(r.worst.len(), 10);
    for w in &r.worst {
        assert!(mesh.side_sets.contains_key(&w.near.as_ref().unwrap().name));
    }

    // The skin is the side sets; a cut has a closed skin as well.
    let whole = mesh_view(mesh, &ViewFilter::default()).unwrap();
    assert_eq!(whole.faces.len(), vm.stats.boundary_triangles);
    assert_eq!(2 * whole.edges.len(), 3 * whole.faces.len());
    let half = mesh_view(
        mesh,
        &ViewFilter {
            cut: Some(CutPlane {
                point: [0.0, -20.0, 0.0],
                normal: [0.0, 1.0, 0.0],
                crossing: false,
            }),
            marked: None,
        },
    )
    .unwrap();
    assert!(half.elements > 0 && half.elements < r.elements);
    assert!(half.faces.iter().any(|f| f.inner));

    let counts = mesh_counts(mesh).unwrap();
    assert_eq!(counts.faces.len(), s.faces.len());
    for f in &counts.faces {
        assert_eq!(f.nodes, mesh.node_sets[&f.name].len(), "{}", f.name);
        assert_eq!(f.elements, mesh.element_sets[&f.name].len());
    }
}
