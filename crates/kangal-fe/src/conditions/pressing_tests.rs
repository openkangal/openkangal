// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports that press but do not pull, against statics by hand; each way to
//! solve a model gives the same.

use super::test_parts::{block, faces, near, node_near, STEEL};
use super::*;
use crate::coupling::{CouplingError, Model};
use crate::nonlinear::{run, Law, Study, Watch};
use crate::Problem;

/// ν = 0: a beam bends as in the theory of beams.
fn law() -> crate::Material {
    crate::Material { nu: 0.0, ..STEEL }
}

/// A beam along x that lies on z = 0 and slides along x only at its far end.
fn beam(size: [f64; 3], cells: [usize; 3], across: f64) -> (Mesh, Conditions) {
    let mesh = block(size, cells, true);
    let mut c = Conditions::new(&mesh);
    c.supports
        .symmetry_plane(
            &mesh,
            &mesh.node_sets["x1"],
            [size[0], 0.0, 0.0],
            [1.0, 0.0, 0.0],
        )
        .unwrap();
    c.supports
        .symmetry_plane(&mesh, &mesh.node_sets["y0"], [0.0; 3], [0.0, 1.0, 0.0])
        .unwrap();
    c.rests
        .foundation(&mesh, &faces(&mesh, "z0"), across, 0.0)
        .unwrap();
    (mesh, c)
}

fn solved(mesh: &Mesh, c: &Conditions) -> StaticSolution {
    let elastic = PerElement::One(law().elastic().unwrap());
    solve_conditions(mesh, elastic, c).unwrap()
}

/// A heavy beam on a bed of the stiffness k, lifted at one end by F. With
/// the weight q per length and λ = (4 E I / k b)^¼ it leaves the bed over
/// a = 2 F / q - λ, and the end is then
/// q (a⁴ + 4 λ a³ + 6 λ² a² + 6 λ³ a) / 24 E I above it: the statics of a beam
/// whose one part is free and whose other part lies on springs, the same in
/// deflection, slope, moment and shear where they meet. On a rigid floor λ is
/// zero.
#[test]
fn a_heavy_beam_lifts_off_the_floor_as_far_as_the_hand_formula_says() {
    let ([l, b, h], q, a) = ([100.0, 2.0, 2.0], 0.02, 50.0);
    let bending = STEEL.e * b * h * h * h / 12.0;
    // The last is what a support that does not give way gets on this mesh.
    for (k, off) in [(1e3, 0.02), (1e7, 0.04)] {
        let (mesh, mut c) = beam([l, b, h], [40, 1, 2], k);
        let reach = (4.0 * bending / (k * b)).powf(0.25);
        let force = 0.5 * q * (a + reach);
        let weight = body_force(&mesh, PerElement::One(1.0 / NEWTON), |_| {
            [0.0, 0.0, -q / (b * h)]
        });
        let lift = traction(&mesh, &faces(&mesh, "x0"), |_| [0.0, 0.0, force / (b * h)]);
        c.load = weight.unwrap();
        c.load.add(&lift.unwrap(), 1.0).unwrap();
        let out = solved(&mesh, &c);
        let up = |x: f64| out.displacement[3 * node_near(&mesh, [x, 0.0, 0.0]) as usize + 2];
        let terms = [
            a.powi(4),
            4.0 * reach * a.powi(3),
            6.0 * (reach * a).powi(2),
            6.0 * reach.powi(3) * a,
        ];
        let want = q * terms.iter().sum::<f64>() / (24.0 * bending);
        println!("k {k}: {} of {want}", up(0.0));
        near(up(0.0), want, off * want);
        // Free before the end of the lifted part, on the floor behind it.
        assert!(up(42.5) > 1e-5 * want, "{}", up(42.5));
        assert!(up(55.0) < 1e-5 * want, "{}", up(55.0));
        // The floor takes what is left of the weight and pulls nowhere.
        let balance = out.balance(&mesh, &c.load, [0.0; 3]).unwrap();
        near(balance.spring.force[2], q * l - force, 1e-6);
        assert!(balance.error < 1e-8, "{balance:?}");
    }
}

/// A stiff block on a soft bed under a force P beyond the middle third at
/// the distance e: pressed over 3 (l / 2 - e), with 2 P / (that · b) at the
/// edge.
fn tilted() -> (Mesh, Conditions, [f64; 2]) {
    let ([l, b, h], k, p, e) = ([60.0, 10.0, 60.0], 1.0, 600.0, 20.0);
    let mesh = block([l, b, h], [12, 2, 6], true);
    let mut c = Conditions::new(&mesh);
    c.supports
        .symmetry_plane(&mesh, &mesh.node_sets["y0"], [0.0; 3], [0.0, 1.0, 0.0])
        .unwrap();
    let corner = node_near(&mesh, [l, b, 0.0]);
    c.supports.hold(corner, [1.0, 0.0, 0.0], 0.0).unwrap();
    c.rests
        .foundation(&mesh, &faces(&mesh, "z0"), k, 0.0)
        .unwrap();
    // An uneven pressure with this sum and this place of its middle.
    let edge = 6.0 * e / l;
    let top = |at: &SurfacePoint| {
        let mean = p / (l * b);
        [
            0.0,
            0.0,
            -mean * (1.0 + edge * (2.0 * at.position[0] / l - 1.0)),
        ]
    };
    c.load = traction(&mesh, &faces(&mesh, "z1"), top).unwrap();
    let pressed = 3.0 * (0.5 * l - e);
    (mesh, c, [2.0 * p / (pressed * b) / k, pressed])
}

/// The displacement along z at the two lower ends of the block.
fn sunk(mesh: &Mesh, u: &[f64]) -> [f64; 2] {
    [60.0, 0.0].map(|x| u[3 * node_near(mesh, [x, 0.0, 0.0]) as usize + 2])
}

#[track_caller]
fn stands_as_by_hand([low, high]: [f64; 2], [deepest, pressed]: [f64; 2]) {
    near(low, -deepest, 0.01 * deepest);
    // Straight on: zero where the pressed part ends.
    let there = 60.0 * low / (low - high);
    near(there, pressed, 0.01 * pressed);
}

#[test]
fn a_block_under_a_force_far_from_its_middle_stands_on_a_part_of_its_bed() {
    let (mesh, c, by_hand) = tilted();
    let out = solved(&mesh, &c);
    stands_as_by_hand(sunk(&mesh, &out.displacement), by_hand);
    let balance = out.balance(&mesh, &c.load, [0.0; 3]).unwrap();
    near(balance.spring.force[2], 600.0, 1e-5);
}

/// The same block as a model of bodies.
fn as_model(mesh: Mesh, c: Conditions) -> Model {
    let mut model = Model::default();
    let mut problem = Problem::new(law());
    problem.loads = c.load.to_loads();
    model.body("Block", mesh, problem);
    (model.bodies[0].supports, model.bodies[0].rests) = (c.supports, c.rests);
    model
}

#[test]
fn a_model_of_bodies_and_a_nonlinear_study_find_the_same() {
    let (mesh, c, by_hand) = tilted();
    let model = as_model(mesh.clone(), c);
    let solution = model.solve().unwrap();
    let own = &solution.bodies[0];
    stands_as_by_hand(sunk(&mesh, &own.solution.displacement), by_hand);
    let held: f64 = own.beds.chunks_exact(3).map(|f| f[2]).sum();
    near(held, 600.0, 1e-5);

    let study = Study::new(
        &model,
        vec![Law::Elastic {
            young: STEEL.e,
            poisson: 0.0,
        }],
    );
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    let outcome = run(&study, &mut watch).unwrap();
    let last = outcome.kept.last().unwrap();
    stands_as_by_hand(sunk(&mesh, &last.bodies[0].displacement), by_hand);
}

#[test]
fn a_part_that_is_lifted_off_is_refused_unless_something_else_holds_it() {
    let (mesh, mut c, _) = tilted();
    c.load = traction(&mesh, &faces(&mesh, "z1"), |_| [0.0, 0.0, 1.0]).unwrap();
    let elastic = PerElement::One(law().elastic().unwrap());
    let why = solve_conditions(&mesh, elastic, &c).unwrap_err();
    assert_eq!(why, ConditionError::LiftsOff);
    let model = as_model(mesh.clone(), c.clone());
    assert_eq!(model.solve().unwrap_err(), CouplingError::LiftsOff);
    // Hung at its top it only leaves the bed, which then does nothing.
    c.supports.clamp(&mesh, &mesh.node_sets["z1"]).unwrap();
    // Evenly: a pull at one side would bend the other down on the bed.
    c.load = traction(&mesh, &faces(&mesh, "z0"), |_| [0.0, 0.0, 1.0]).unwrap();
    let hung = solved(&mesh, &c);
    c.rests = Rests::default();
    let free = solved(&mesh, &c);
    for (a, b) in hung.displacement.iter().zip(&free.displacement) {
        near(*a, *b, 1e-9);
    }
}
