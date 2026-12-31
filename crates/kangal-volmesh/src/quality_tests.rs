// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `quality`.

use super::*;

#[test]
fn straight_tet10_jacobian_is_six_volumes() {
    let mut x = [DVec3::ZERO; 10];
    x[1] = DVec3::X;
    x[2] = DVec3::Y;
    x[3] = DVec3::Z;
    for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
        x[4 + k] = (x[a] + x[b]) * 0.5;
    }
    for l in check_points() {
        assert!((tet10_det(&x, l) - 1.0).abs() < 1e-14);
    }
    assert!((jacobian_ratio(&x) - 1.0).abs() < 1e-14);
}

use crate::test_meshes::{add_tet, cube, curved, sliver, CORNER};

fn close(got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-10 * want.abs().max(1.0),
        "{got} instead of {want}"
    );
}

#[test]
fn regular_tet_is_perfect() {
    // Alternate corners of a cube of side 2: edges 2√2, volume 8/3.
    let q = tet4_quality([
        DVec3::new(1.0, 1.0, 1.0),
        DVec3::new(-1.0, 1.0, -1.0),
        DVec3::new(1.0, -1.0, -1.0),
        DVec3::new(-1.0, -1.0, 1.0),
    ]);
    let angle = (1.0f64 / 3.0).acos().to_degrees();
    close(q.min_dihedral, angle);
    close(q.max_dihedral, angle);
    close(q.aspect_ratio, 1.0);
    close(q.shape, 1.0);
    close(q.edge_ratio, 1.0);
    close(q.volume, 8.0 / 3.0);
    assert_eq!(q.scaled_jacobian, None);
}

#[test]
fn corner_tet_by_hand() {
    let q = tet4_quality(CORNER);
    close(q.min_dihedral, (1.0 / 3f64.sqrt()).acos().to_degrees());
    close(q.max_dihedral, 90.0);
    // Inscribed radius (3 - √3) / 6.
    close(q.aspect_ratio, (1.0 + 3f64.sqrt()) / 2.0);
    close(q.shape, 12.0 * 0.5f64.powf(2.0 / 3.0) / 9.0);
    close(q.edge_ratio, 2f64.sqrt());
    close(q.volume, 1.0 / 6.0);
}

#[test]
fn sliver_by_hand() {
    for h in [0.2, 0.05, 1e-3] {
        let q = tet4_quality(sliver(h));
        let hh = h * h;
        // acos loses digits near 0 and 180 degrees.
        let small = (0.5 / (0.5 + hh)).acos().to_degrees();
        let large = ((hh - 0.5) / (hh + 0.5)).acos().to_degrees();
        assert!((q.min_dihedral - small).abs() < 1e-6, "{}", q.min_dihedral);
        assert!((q.max_dihedral - large).abs() < 1e-6, "{}", q.max_dihedral);
        close(q.volume, h / 3.0);
        close(q.aspect_ratio, 4.0 * (0.5 + hh).sqrt() / (24f64.sqrt() * h));
        close(q.shape, 12.0 * h.powf(2.0 / 3.0) / (8.0 + 4.0 * hh));
        close(q.edge_ratio, (2.0 / (1.0 + hh)).sqrt());
    }
}

#[test]
fn measures_do_not_depend_on_size() {
    let a = tet4_quality(sliver(0.1));
    for scale in [1e-3, 1e4] {
        let b = tet4_quality(sliver(0.1).map(|p| p * scale));
        close(b.min_dihedral, a.min_dihedral);
        close(b.aspect_ratio, a.aspect_ratio);
        close(b.shape, a.shape);
        close(b.edge_ratio, a.edge_ratio);
        close(b.volume / scale.powi(3), a.volume);
    }
}

#[test]
fn flat_inverted_and_collapsed_tets() {
    let flat = tet4_quality(sliver(0.0));
    assert_eq!((flat.min_dihedral, flat.max_dihedral), (0.0, 180.0));
    assert_eq!((flat.shape, flat.volume), (0.0, 0.0));
    assert_eq!(flat.aspect_ratio, f64::INFINITY);

    let [a, b, c, d] = CORNER;
    let inverted = tet4_quality([a, c, b, d]);
    close(inverted.volume, -1.0 / 6.0);
    assert_eq!(inverted.shape, 0.0);
    let q = tet10_quality(&curved([a, c, b, d], [DVec3::ZERO; 6]));
    assert_eq!(q.scaled_jacobian, Some(-1.0));

    assert_eq!(tet4_quality([a, a, b, d]).edge_ratio, f64::INFINITY);
    // All corners in one point: still no NaN.
    let point = tet4_quality([a; 4]);
    assert_eq!(point.edge_ratio, f64::INFINITY);
    assert_eq!(point.shape, 0.0);
}

#[test]
fn moved_middle_node_gives_the_known_jacobian() {
    // Along its edge by d: det = 1 + 4 d (L0 - L1).
    for (d, want) in [(0.1, 0.6), (0.25, 0.0), (0.3, -0.2), (-0.2, 0.2)] {
        let mut moved = [DVec3::ZERO; 6];
        moved[0] = DVec3::X * d;
        let q = tet10_quality(&curved(CORNER, moved));
        let got = q.scaled_jacobian.unwrap();
        assert!((got - want).abs() < 1e-12, "{got} instead of {want}");
        close(q.volume, 1.0 / 6.0);
        // The corners have not moved.
        close(q.max_dihedral, 90.0);
    }
    // Across it by d: det = 1 - 4 d L1, volume (1 - d) / 6.
    let mut moved = [DVec3::ZERO; 6];
    moved[0] = DVec3::Y * 0.1;
    let q = tet10_quality(&curved(CORNER, moved));
    close(q.scaled_jacobian.unwrap(), 0.6);
    close(q.volume, 0.15);
}

#[test]
fn a_fold_between_the_check_points_is_found() {
    // Positive at all 15 check points, folded on the way between them (the
    // reference is a fine grid of points).
    let x = curved(
        CORNER,
        [
            DVec3::new(0.3, 0.0, 0.0),
            DVec3::new(0.3, 0.0, 0.2),
            DVec3::new(0.0, 0.0, -0.2),
            DVec3::ZERO,
            DVec3::new(0.0, 0.2, -0.2),
            DVec3::new(-0.3, 0.0, 0.0),
        ],
    );
    assert!(jacobian_ratio(&x) > 0.05, "{}", jacobian_ratio(&x));
    let n = 40;
    let mut least = f64::INFINITY;
    for i in 0..=n {
        for j in 0..=n - i {
            for k in 0..=n - i - j {
                let l = [i, j, k, n - i - j - k].map(|c| f64::from(c) / f64::from(n));
                least = least.min(tet10_det(&x, l));
            }
        }
    }
    let got = scaled_jacobian(&x);
    assert!(least < -0.2, "{least}");
    assert!(
        (got - least).abs() <= SCALED_JACOBIAN_TOLERANCE + 1e-3,
        "{got} {least}"
    );
}

#[test]
fn elements_are_counted_through_the_blocks() {
    let mut mesh = cube(1);
    let mut other = cube(1);
    add_tet(&mut other, sliver(0.1));
    let shift = mesh.nodes.len() as u32;
    mesh.nodes.extend(&other.nodes);
    let mut block = other.blocks.remove(0);
    block.conn.iter_mut().for_each(|n| *n += shift);
    mesh.blocks.push(block);
    let q = element_quality(&mesh).unwrap();
    assert_eq!(q.len(), 13);
    close(q[12].volume, 0.1 / 3.0);
    // The six tets of a cube: one sixth each, angles 45 and 90 degrees.
    for e in &q[..12] {
        close(e.volume, 1.0 / 6.0);
        close(e.min_dihedral, 45.0);
        close(e.max_dihedral, 90.0);
        close(e.edge_ratio, 3f64.sqrt());
    }
    close(q.iter().map(|e| e.volume).sum(), volume(&mesh));
}

#[test]
fn broken_meshes_are_refused() {
    assert_eq!(element_quality(&Mesh::default()), Err(QualityError::Empty));

    let mut m = cube(1);
    m.blocks[0].conn[5] = 99;
    let missing = QualityError::MissingNode {
        element: 1,
        node: 99,
    };
    assert_eq!(element_quality(&m), Err(missing));

    let mut m = cube(1);
    m.blocks[0].conn.pop();
    assert_eq!(
        element_quality(&m),
        Err(QualityError::BadBlock { block: 0 })
    );

    let mut m = cube(1);
    m.nodes[3][1] = f64::NAN;
    assert_eq!(element_quality(&m), Err(QualityError::BadNode { node: 3 }));

    let mut m = cube(1);
    m.side_sets.insert("top".into(), vec![(0, 4)]);
    let bad = QualityError::BadSideSet { name: "top".into() };
    assert_eq!(element_quality(&m), Err(bad));
}

#[test]
fn nothing_and_no_number_are_no_good_elements() {
    let nan = [DVec3::NAN; 10];
    assert_eq!(jacobian_ratio(&nan), -1.0);
    assert_eq!(scaled_jacobian(&nan), -1.0);
    assert_eq!(angles(&Mesh::default()).3, 0);
}
