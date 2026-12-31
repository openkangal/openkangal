// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `mesh_view`: counts known from the grid.

use super::*;
use crate::quality::element_quality;
use crate::quality_report::{elements_graded, quality_report};
use crate::test_meshes::{cube, shift_diagonal};

fn cut(x: f64, normal: f64, crossing: bool) -> ViewFilter {
    ViewFilter {
        cut: Some(CutPlane {
            point: [x, 0.0, 0.0],
            normal: [normal, 0.0, 0.0],
            crossing,
        }),
        marked: None,
    }
}

#[test]
fn the_whole_mesh_shows_its_skin() {
    let mesh = cube(2);
    let v = mesh_view(&mesh, &ViewFilter::default()).unwrap();
    // 6 sides of 4 squares; a closed triangle surface has 3/2 edges a face.
    assert_eq!((v.elements, v.faces.len(), v.edges.len()), (48, 48, 72));
    assert!(v.faces.iter().all(|f| !f.inner && f.middles.is_none()));
    let at = |n: u32| DVec3::from(mesh.nodes[n as usize]);
    for f in &v.faces {
        let [a, b, c] = [0, 1, 2].map(|k| at(f.corners[k]));
        // Outward: away from the middle of the cube.
        assert!((b - a).cross(c - a).dot(a - DVec3::ONE) > 0.0);
        assert_eq!(f.triangles().concat(), f.corners);
    }
}

#[test]
fn a_cut_keeps_whole_elements() {
    let mesh = cube(2);
    // Through the grid plane x = 1: one half, with 8 new faces on the cut.
    let v = mesh_view(&mesh, &cut(1.0, 3.0, false)).unwrap();
    assert_eq!((v.elements, v.faces.len(), v.edges.len()), (24, 32, 48));
    let inner: Vec<_> = v.faces.iter().filter(|f| f.inner).collect();
    assert_eq!(inner.len(), 8);
    for f in inner {
        assert!(f.corners.iter().all(|&n| mesh.nodes[n as usize][0] == 1.0));
    }
    // The elements only touching the plane are not crossed by it.
    let touching = mesh_view(&mesh, &cut(1.0, 1.0, true)).unwrap();
    assert_eq!(touching.elements, 24);
    // Through the middle of the cells: they are kept whole or left out.
    let count = |f: ViewFilter| mesh_view(&mesh, &f).unwrap().elements;
    assert_eq!(count(cut(1.5, 1.0, false)), 0);
    assert_eq!(count(cut(1.5, 1.0, true)), 24);
    assert_eq!(count(cut(1.5, -1.0, false)), 24);
    assert_eq!(count(cut(1.5, -1.0, true)), 48);
}

#[test]
fn parabolic_faces_and_edges_carry_their_middle_nodes() {
    let mesh = cube(2).to_tet10();
    let v = mesh_view(&mesh, &ViewFilter::default()).unwrap();
    assert_eq!((v.faces.len(), v.edges.len()), (48, 72));
    let at = |n: u32| DVec3::from(mesh.nodes[n as usize]);
    for f in &v.faces {
        let m = f.middles.as_ref().unwrap();
        for j in 0..3 {
            let middle = (at(f.corners[j]) + at(f.corners[(j + 1) % 3])) * 0.5;
            assert_eq!(at(m[j]), middle);
        }
        // The four triangles have the area and the turn of the face.
        let normal = |t: [u32; 3]| {
            let [a, b, c] = t.map(at);
            (b - a).cross(c - a)
        };
        let sum: DVec3 = f.triangles().iter().map(|t| normal(*t)).sum();
        assert!((sum - normal([0, 1, 2].map(|k| f.corners[k]))).length() < 1e-12);
        assert_eq!(f.triangles().len(), 4);
    }
}

#[test]
fn a_curved_edge_is_a_parabola() {
    let edge = ViewEdge {
        ends: [0, 1],
        middle: Some(2),
    };
    let nodes = [[0.0; 3], [2.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
    // y = 1 - (x - 1)²
    let points = edge.points(&nodes, 4);
    assert_eq!(points.len(), 5);
    for (i, p) in points.iter().enumerate() {
        let x = i as f64 / 2.0;
        assert!((p[0] - x).abs() < 1e-15);
        assert!((p[1] - (1.0 - (x - 1.0) * (x - 1.0))).abs() < 1e-15);
    }
    let straight = ViewEdge {
        middle: None,
        ..edge
    };
    assert_eq!(straight.points(&nodes, 4), [nodes[0], nodes[1]]);
}

#[test]
fn only_the_bad_elements_with_their_colours() {
    let n = 3;
    let mut mesh = cube(n).to_tet10();
    let first = shift_diagonal(&mut mesh, n, [1, 1, 1], 0.2);
    let limits = QualityLimits::default();
    let quality = element_quality(&mesh).unwrap();
    // 1 - 4 · 0.2 is the warning limit but for rounding: move it clear.
    let mut wider = limits.clone();
    wider
        .set(
            crate::quality_limits::Measure::ScaledJacobian,
            Some(0.3),
            Some(0.1),
        )
        .unwrap();
    let marked = elements_graded(&quality, &wider, None, Grade::Warning);
    let filter = ViewFilter {
        cut: None,
        marked: Some(marked),
    };
    let v = mesh_view(&mesh, &filter).unwrap();
    // The six elements of the middle cell: a cube of 12 triangles, inside.
    assert_eq!((v.elements, v.faces.len(), v.edges.len()), (6, 12, 18));
    assert!(v.faces.iter().all(|f| f.inner));
    assert!(v
        .faces
        .iter()
        .all(|f| (first..first + 6).contains(&(f.element as usize))));

    let report = quality_report(&mesh, &wider, 0).unwrap();
    let jacobian = report
        .measure(crate::quality_limits::Measure::ScaledJacobian)
        .unwrap();
    for c in colour_by_measure(&v, &quality, jacobian, &wider).unwrap() {
        assert!((c.value.unwrap() - 0.2).abs() < 1e-9);
        assert!((c.fraction.unwrap() - 0.2).abs() < 1e-9);
        assert_eq!(c.grade, Grade::Warning);
    }
    assert!(colour_by_measure(&v, &quality[..10], jacobian, &wider).is_err());

    // Both conditions together: nothing of the cell is right of x = 2.
    let both = ViewFilter {
        marked: filter.marked,
        ..cut(2.0, 1.0, false)
    };
    let v = mesh_view(&mesh, &both).unwrap();
    assert_eq!((v.elements, v.faces.len()), (0, 0));
}

#[test]
fn nodes_and_elements_per_face() {
    let linear = mesh_counts(&cube(2)).unwrap();
    assert_eq!((linear.nodes, linear.elements), (27, 48));
    assert_eq!(linear.faces.len(), 6);
    for f in &linear.faces {
        assert_eq!((f.nodes, f.sides, f.elements), (9, 8, 8), "{}", f.name);
    }
    let parabolic = mesh_counts(&cube(2).to_tet10()).unwrap();
    assert_eq!((parabolic.nodes, parabolic.elements), (125, 48));
    for f in &parabolic.faces {
        assert_eq!((f.nodes, f.sides), (25, 8), "{}", f.name);
    }
}

#[test]
fn bad_filters_are_refused() {
    let mesh = cube(1);
    let none = mesh_view(&mesh, &cut(0.0, 0.0, false));
    assert_eq!(none, Err(QualityError::BadPlane));
    let nowhere = mesh_view(&mesh, &cut(f64::NAN, 1.0, false));
    assert_eq!(nowhere, Err(QualityError::BadPlane));
    let short = ViewFilter {
        cut: None,
        marked: Some(vec![true; 2]),
    };
    assert!(matches!(
        mesh_view(&mesh, &short),
        Err(QualityError::WrongLength {
            expected: 6,
            got: 2
        })
    ));
    assert!(mesh_view(&Mesh::default(), &ViewFilter::default()).is_err());
}

/// Bricks beside wedges: faces with four sides and with three, each edge once,
/// and nothing between the two.
#[test]
fn faces_with_four_sides_are_shown_whole() {
    use kangal_field::generate::{box_mixed, Cell};
    let one = [0.0, 1.0];
    let kinds = [Cell::Brick, Cell::Wedges];
    let mesh = box_mixed(&[0.0, 1.0, 2.0], &one, &one, |[i, _, _]| kinds[i]);
    for (mesh, cut) in [(mesh.to_parabolic(), [6, 4]), (mesh, [2, 1])] {
        let v = mesh_view(&mesh, &ViewFilter::default()).unwrap();
        // The brick shows 5 faces, the wedges 3 with four sides and 4 with
        // three; 20 edges of the two cells and the 2 diagonals.
        assert_eq!((v.elements, v.faces.len(), v.edges.len()), (3, 12, 22));
        let mut area = 0.0;
        for f in &v.faces {
            assert_eq!(f.triangles().len(), cut[usize::from(f.corners.len() == 3)]);
            for t in f.triangles() {
                let [a, b, c] = t.map(|n| DVec3::from(mesh.nodes[n as usize]));
                area += 0.5 * (b - a).cross(c - a).length();
            }
        }
        assert!((area - 10.0).abs() < 1e-12, "{area}");
    }
}
