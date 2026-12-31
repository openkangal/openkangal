// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of cells and of bodies made of them.

use crate::even_walls::{self, gyroid, schwarz_p, Sheet};
use crate::never;
use glam::DVec3;
use kangal_generate::{cubic_bases, shares, CellLaw};
use kangal_implicit::{BuildError, Graph, Tape, TpmsKind};
use kangal_topology::elastic::stiffness::isotropic;
use kangal_topology::elastic::{repeated, Force, Model, Solver, Tolerance};
use kangal_voxel::{Dense, Frame};

fn sheet(kind: TpmsKind) -> impl Fn(f64) -> Result<Tape, BuildError> {
    move |size| {
        let mut g = Graph::new();
        let node = g.tpms(kind, 1.0, size)?;
        Tape::new(&g, node)
    }
}

/// Sheet gyroid and Schwarz P with walls of 0.15 cells along the normal, base
/// material 3000 MPa and 0.3: the published values with periodic conditions
/// are `C11 = 808.7, C12 = 338.7, C44 = 275.3` and `522.6, 280.9, 222.2` MPa
/// (Bioengineering 2023, 10(5), 515, table 3). Voxels come from above: an
/// independent program gave 841, 834 and 826 for the first of them with 24, 32
/// and 40 along the cell.
#[test]
fn a_gyroid_and_a_schwarz_p_have_the_published_stiffness() {
    const VOXELS: usize = 24;
    let material = isotropic(3000.0, 0.3);
    for (name, sheet, want) in [
        ("gyroid", gyroid as Sheet, [808.74, 338.70, 275.30]),
        ("Schwarz P", schwarz_p as Sheet, [522.63, 280.93, 222.19]),
    ] {
        let share = even_walls::shares(sheet, 0.15, VOXELS);
        let even = repeated([VOXELS; 3], &share, &material, &never).unwrap();
        println!("{name}: {:?}, density {}", even.cubic(), even.density);
        for (got, want) in even.cubic().iter().zip(want) {
            assert!((got / want - 1.0).abs() < 0.06, "{name}: {got} for {want}");
        }
    }
}

/// The walls of a pattern are one thickness everywhere: it weighs and carries
/// what an independent program gives for such walls with as many voxels
/// (docs/design/geometry-from-results.md, the table of cells).
#[test]
fn walls_of_a_pattern_are_as_even_as_the_published_ones() {
    let law = CellLaw::measure(
        sheet(TpmsKind::Gyroid),
        &[0.10, 0.15],
        3000.0,
        0.3,
        24,
        &never,
    )
    .unwrap();
    let row = law.at(0.15);
    println!("{row:?}");
    assert!((row.density / 0.449 - 1.0).abs() < 0.015);
    assert!((row.stiffness[0] / 841.0 - 1.0).abs() < 0.02);
    let half = law.at(0.125);
    assert!(half.density > law.rows[0].density && half.density < row.density);
}

/// A bar of cells seen as one material pulled along its axis has the
/// stiffness of the cell.
#[test]
fn a_body_of_cells_is_judged_as_one_material() {
    let law = CellLaw::measure(
        sheet(TpmsKind::Gyroid),
        &[0.1, 0.2],
        1000.0,
        0.3,
        16,
        &never,
    )
    .unwrap();
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 2.0,
        dims: [20, 6, 6],
    };
    let inside = Dense::filled(frame, 1.0f32).unwrap();
    let mut model = Model::new(frame);
    for (axis, n) in DVec3::AXES.into_iter().zip(0..3) {
        model.hold_where(|p| p.dot(axis) == 0.0, [n == 0, n == 1, n == 2]);
    }
    let own = |e: usize| frame.cube(e)[0] == 19;
    let on = model
        .corners((0..frame.len()).filter(|e| own(*e)))
        .into_iter()
        .filter(|(n, _)| model.node(*n).x == 40.0)
        .map(|(n, w)| (n, DVec3::X * f64::from(w)))
        .collect();
    let force = Force { on };
    let material = isotropic(1000.0, 0.3);
    let solver = Solver::new(&model, &cubic_bases()).unwrap();
    let stretch = |solid: f64| {
        let (share, mass) = shares(&law, &inside, |_| 0.15, |_| solid, &material);
        let u = solver
            .solve(
                &share,
                std::slice::from_ref(&force),
                Tolerance::default(),
                &never,
            )
            .unwrap();
        let tip = model.nodes_where(|p| p == DVec3::new(40.0, 0.0, 0.0))[0];
        (solver.at_node(&u[0], tip).x, mass / 720.0)
    };
    // 36 squares of 4 N over 144 mm²: 1 MPa.
    let [a, b, _] = law.at(0.15).stiffness;
    let young = (a - b) * (a + 2.0 * b) / (a + b);
    let (cells, density) = stretch(0.0);
    assert!((cells * young / 40.0 - 1.0).abs() < 1e-5, "{cells}");
    assert!((density - law.at(0.15).density).abs() < 1e-6);
    let (full, density) = stretch(1.0);
    assert!((full * 1000.0 / 40.0 - 1.0).abs() < 1e-5 && (density - 1.0).abs() < 1e-6);
}
