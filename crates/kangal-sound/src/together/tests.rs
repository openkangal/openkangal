// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::hand::{boxed, piston_on_column, Column};
use crate::Medium;
use kangal_field::Mesh;
use kangal_linsolve::never;

/// A rigid plate on a spring that moves along x.
struct Plate {
    nodes: usize,
    stiffness: f64,
    mass: f64,
}

impl Elastic for Plate {
    fn size(&self) -> usize {
        1
    }
    fn stiffness(&self, x: &[f64], y: &mut [f64]) {
        y[0] = self.stiffness * x[0];
    }
    fn mass(&self, x: &[f64], y: &mut [f64]) {
        y[0] = self.mass * x[0];
    }
    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        Ok(b.iter().map(|b| vec![b[0] / self.stiffness]).collect())
    }
    fn expand(&self, x: &[f64]) -> Vec<f64> {
        [x[0], 0.0, 0.0].repeat(self.nodes)
    }
    fn gather(&self, forces: &[f64]) -> Vec<f64> {
        vec![forces.iter().step_by(3).sum()]
    }
}

const LENGTH: f64 = 1.0;
const SIDE: f64 = 0.1;

/// The plate closes the lower end of a column of fluid; its mesh does not
/// match that of the fluid.
fn parts() -> (Mesh, Mesh) {
    let mut plate = boxed([0.02, SIDE, SIDE], 0.021);
    plate.map_nodes(|[x, y, z]| [x - 0.02, y, z]);
    (boxed([LENGTH, SIDE, SIDE], 0.05).to_tet10(), plate)
}

fn modes(open: bool, count: usize) -> (Vec<Common>, Column) {
    let (column, plate) = parts();
    let medium = Medium::new(1000.0, 1450.0);
    let space = Space::of(&column, medium, &never).unwrap();
    let wall = Walls {
        mesh: &plate,
        faces: &plate.side_sets["x1"],
    };
    let faces = space.faces("x0").unwrap().to_vec();
    let wet = Wet::of(&space, &faces, &[wall], 1e-6).unwrap();
    assert!((wet.touching - SIDE * SIDE).abs() < 1e-12);
    assert!((wet.area - wet.touching).abs() < 1e-12);
    let part = Plate {
        nodes: plate.nodes.len(),
        stiffness: 2e7,
        mass: 4.0,
    };
    let top = space.nodes_on(space.faces("x1").unwrap());
    let filling = Filling {
        space: &space,
        wet: &wet,
        open: if open { &top } else { &[] },
        surface: None,
    };
    let known = Column {
        stiffness: part.stiffness,
        mass: part.mass,
        area: SIDE * SIDE,
        length: LENGTH,
        open,
    };
    (common_modes(&part, &filling, count, &never).unwrap(), known)
}

#[test]
fn a_plate_on_a_column_of_water_meets_its_closed_form() {
    for open in [true, false] {
        let (found, column) = modes(open, 3);
        for (n, m) in found.iter().enumerate() {
            let known = piston_on_column(&column, &Medium::new(1000.0, 1450.0), n);
            let off = (m.frequency / known - 1.0).abs();
            assert!(off < 2e-3, "{open} {n}: {} for {known}", m.frequency);
            assert!((0.0..=1.0).contains(&m.in_part));
        }
        // They are different motions with different shares.
        assert!((found[0].in_part - found[1].in_part).abs() > 0.05);
    }
}

/// What the closed column loses in volume it gains in pressure.
#[test]
fn a_closed_column_is_compressed_by_the_plate() {
    let (found, _) = modes(false, 1);
    let (u, p) = (found[0].displacement[0], &found[0].pressure);
    // The plate moves to -x, out of the fluid: the pressure falls.
    let mean = p.iter().sum::<f64>() / p.len() as f64;
    assert!(u * mean > 0.0 && u != 0.0);
}

#[test]
fn a_surface_sloshes() {
    let basin = boxed([1.0, 0.1, 0.5], 0.1).to_tet10();
    let space = Space::of(&basin, Medium::new(1000.0, 1450.0), &never).unwrap();
    // A very stiff wall at one end; the surface is on top.
    let mut plate = boxed([0.1, 0.1, 0.5], 0.1);
    plate.map_nodes(|[x, y, z]| [x - 0.1, y, z]);
    let wall = Walls {
        mesh: &plate,
        faces: &plate.side_sets["x1"],
    };
    let faces = space.faces("x0").unwrap().to_vec();
    let wet = Wet::of(&space, &faces, &[wall], 1e-6).unwrap();
    let part = Plate {
        nodes: plate.nodes.len(),
        stiffness: 1e12,
        mass: 1.0,
    };
    let top = space.faces("z1").unwrap().to_vec();
    let filling = Filling {
        space: &space,
        wet: &wet,
        open: &[],
        surface: Some((&top, 9.81)),
    };
    let found = common_modes(&part, &filling, 2, &never).unwrap();
    for (n, m) in found.iter().enumerate() {
        let known = crate::hand::sloshing(1.0, 0.5, 9.81, n + 1);
        assert!(
            (m.frequency / known - 1.0).abs() < 5e-3,
            "{} for {known}",
            m.frequency
        );
        assert!(m.in_part < 0.01);
    }
}

#[test]
fn faces_out_of_reach_are_no_wet_faces() {
    let (column, plate) = parts();
    let space = Space::of(&column, Medium::new(1.0, 1.0), &never).unwrap();
    let wall = Walls {
        mesh: &plate,
        faces: &plate.side_sets["x1"],
    };
    let far = space.faces("x1").unwrap().to_vec();
    let got = Wet::of(&space, &far, &[wall], 0.01);
    assert!(matches!(got, Err(SoundError::BadReference(_))));
}
