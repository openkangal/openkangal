// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::hand::boxed;
use kangal_linsolve::never;

fn times(a: &Csr, x: &[f64]) -> Vec<f64> {
    let mut y = vec![0.0; x.len()];
    a.matvec(x, &mut y);
    y
}

#[test]
fn a_straight_slope_has_its_energy_and_the_mass_is_the_volume() {
    for mesh in [
        boxed([0.5, 0.3, 0.2], 0.1),
        boxed([0.5, 0.3, 0.2], 0.1).to_tet10(),
    ] {
        let space = Space::of(&mesh, Medium::new(1.2, 340.0), &never).unwrap();
        assert!((space.volume - 0.03).abs() < 1e-12);
        let x: Vec<f64> = mesh.nodes.iter().map(|p| 2.0 * p[0] - p[2]).collect();
        let energy: f64 = x
            .iter()
            .zip(times(&space.stiffness, &x))
            .map(|(x, y)| x * y)
            .sum();
        assert!((energy - 5.0 * 0.03).abs() < 1e-12, "{energy}");
        assert_eq!(space.stiffness.indices, space.mass.indices);
        // The end of the box has its area, however it is asked for.
        let end = space.faces("x1").unwrap();
        let area: f64 = space.weights(end).iter().sum();
        let skin: f64 = space.skin(end).vals.iter().sum();
        assert!((area - 0.06).abs() < 1e-12 && (skin - 0.06).abs() < 1e-12);
        let nodes = space.nodes_on(end);
        assert!(nodes
            .iter()
            .all(|n| (mesh.nodes[*n as usize][0] - 0.5).abs() < 1e-12));
        assert!(space.parts().iter().all(|p| *p == 0));
    }
}

#[test]
fn what_cannot_be_computed_says_why() {
    let mesh = boxed([1.0; 3], 0.5);
    let air = Medium::new(1.2, 340.0);
    let space = Space::of(&mesh, air, &never).unwrap();
    assert!(matches!(
        space.faces("lid"),
        Err(SoundError::BadReference(_))
    ));
    let stopped = Space::of(&mesh, air, &|| true);
    assert_eq!(stopped.err(), Some(SoundError::Stopped));
    let mut flat = mesh.clone();
    flat.map_nodes(|[x, y, _]| [x, y, 0.0]);
    let flat = Space::of(&flat, air, &never);
    assert_eq!(flat.err(), Some(SoundError::BadElement(0)));
    let empty = Mesh::default();
    assert_eq!(
        Space::of(&empty, air, &never).err(),
        Some(SoundError::BadMesh)
    );
}
