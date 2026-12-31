// SPDX-License-Identifier: AGPL-3.0-or-later
//! Buckling, and vibration under load and while turning, against closed forms
//! and published tables (docs/design/loaded-states.md).

use kangal_fe::conditions::Axis;
use kangal_fe::loaded::*;
use kangal_fe::*;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;
use std::f64::consts::PI;

/// N, mm, t.
const STEEL: Material = Material {
    e: 210_000.0,
    nu: 0.3,
};
const DENSITY: f64 = 7.85e-9;

/// A flat bar: length along x, width along y, thickness along z. It gives way
/// along z first.
struct Bar {
    l: f64,
    b: f64,
    h: f64,
    mesh: Mesh,
}

impl Bar {
    fn new(l: f64, b: f64, h: f64, cells: [usize; 3]) -> Bar {
        let mesh = box_tet4(
            &linspace(0.0, l, cells[0]),
            &linspace(0.0, b, cells[1]),
            &linspace(0.0, h, cells[2]),
        );
        Bar {
            l,
            b,
            h,
            mesh: mesh.to_tet10(),
        }
    }

    fn area(&self) -> f64 {
        self.b * self.h
    }

    fn bending(&self) -> f64 {
        STEEL.e * self.b * self.h.powi(3) / 12.0
    }

    /// Euler's force for the free length `k l`, less by the shear (Engesser).
    fn euler(&self, k: f64) -> f64 {
        let force = PI * PI * self.bending() / (k * self.l).powi(2);
        let shear = 5.0 / 6.0 * STEEL.e / (2.0 * (1.0 + STEEL.nu)) * self.area();
        force / (1.0 + force / shear)
    }

    fn hold(&self, p: &mut Problem, dofs: &[u8], at: impl Fn([f64; 3]) -> bool) {
        for (n, x) in self.mesh.nodes.iter().enumerate() {
            if at(*x) {
                p.restraints.extend(dofs.iter().map(|&dof| Restraint {
                    node: n as u32,
                    dof,
                    value: 0.0,
                }));
            }
        }
    }

    /// Pulls at the end `x` (0 or the length) with `force` away from the bar.
    fn pull(&self, p: &mut Problem, x: f64, force: f64) {
        let along = if x > 0.0 { force } else { -force };
        let traction = [along / self.area(), 0.0, 0.0];
        p.traction_on_faces(&self.mesh, traction, |c| {
            c.iter().all(|c| (c[0] - x).abs() < 1e-9)
        });
    }

    fn clamped(&self) -> Problem {
        let mut p = Problem::new(STEEL);
        self.hold(&mut p, &[0, 1, 2], |x| x[0] == 0.0);
        p
    }

    /// Both ends turn about their middle lines and may come closer; loaded at
    /// both.
    fn pinned(&self, force: f64) -> Problem {
        let mut p = Problem::new(STEEL);
        let middle = |x: [f64; 3]| (x[2] - self.h / 2.0).abs() < 1e-9;
        let end = |x: [f64; 3]| x[0] < 1e-9 || x[0] > self.l - 1e-9;
        self.hold(&mut p, &[1, 2], |x| end(x) && middle(x));
        self.hold(&mut p, &[0], |x| {
            (x[0] - self.l / 2.0).abs() < 1e-9 && middle(x)
        });
        self.pull(&mut p, 0.0, force);
        self.pull(&mut p, self.l, force);
        p
    }

    fn state(&self, p: &Problem) -> [Prestress; 1] {
        [Prestress {
            displacement: solve(&self.mesh, p).unwrap().displacement,
            ..Prestress::default()
        }]
    }

    fn factors(
        &self,
        p: &Problem,
        growing: &[Prestress],
        standing: Option<&[Prestress]>,
        [positive, negative]: [usize; 2],
        options: &SolveOptions,
    ) -> Result<Buckling, LoadedError> {
        let subject = Subject::One {
            mesh: &self.mesh,
            problem: p,
        };
        let request = BucklingRequest {
            growing,
            standing,
            positive,
            negative,
            ..BucklingRequest::default()
        };
        buckling(subject, &request, options)
    }

    fn modes(
        &self,
        p: &Problem,
        count: usize,
        stress: &[Prestress],
        turning: Option<Turning>,
    ) -> LoadedModes {
        let subject = Subject::One {
            mesh: &self.mesh,
            problem: p,
        };
        let request = LoadedRequest {
            densities: &[DENSITY],
            count,
            stress: Some(stress),
            turning,
        };
        let out = loaded_modes(subject, &request, &SolveOptions::default()).unwrap();
        let left = out.modes.iter().map(|m| m.remainder);
        let left: Vec<f64> = left.collect();
        // Rounding alone leaves 2e-5 of the slow swing on a pin, whose forces are
        // 1e-11 of those the stiffness holds against each other.
        assert!(left.iter().all(|m| *m < 3e-5), "remainder {left:?}");
        out
    }
}

#[track_caller]
fn near(what: &str, got: f64, want: f64, part: f64) {
    println!(
        "on {what}: {got:.6e}, wanted {want:.6e}, off {:.2e}",
        got / want - 1.0
    );
    assert!(
        (got - want).abs() <= part * want.abs(),
        "error in {what}: {got}, not {want}"
    );
}

#[test]
fn a_column_buckles_at_eulers_force() {
    let bar = Bar::new(200.0, 12.0, 6.0, [24, 2, 2]);
    let direct = SolveOptions::default();
    // One end free.
    let mut free = bar.clamped();
    bar.pull(&mut free, bar.l, -1000.0);
    let state = bar.state(&free);
    let found = bar.factors(&free, &state, None, [3, 0], &direct).unwrap();
    near(
        "one end free",
        1000.0 * found.modes[0].factor,
        bar.euler(2.0),
        0.01,
    );
    // The second one bends across the width: twice as thick, four times the
    // force.
    near(
        "the other way",
        found.modes[1].factor / found.modes[0].factor,
        4.0,
        0.01,
    );
    assert!(found.complete && found.modes.iter().all(|m| m.remainder < 1e-4));

    let pinned = bar.pinned(-1000.0);
    let state = bar.state(&pinned);
    let found = bar.factors(&pinned, &state, None, [1, 0], &direct).unwrap();
    near(
        "both ends hinged",
        1000.0 * found.modes[0].factor,
        bar.euler(1.0),
        0.01,
    );

    // Both ends clamped, pressed by moving one towards the other.
    let mut clamped = bar.clamped();
    for &node in &bar.mesh.node_sets["x1"] {
        for dof in 0..3 {
            let value = if dof == 0 { -0.01 } else { 0.0 };
            clamped.restraints.push(Restraint { node, dof, value });
        }
    }
    let solution = solve(&bar.mesh, &clamped).unwrap();
    let force: f64 = (bar.mesh.node_sets["x0"].iter())
        .map(|n| solution.reaction[3 * *n as usize])
        .sum();
    let state = [Prestress {
        displacement: solution.displacement,
        ..Prestress::default()
    }];
    let found = bar
        .factors(&clamped, &state, None, [1, 0], &direct)
        .unwrap();
    near(
        "both ends clamped",
        force * found.modes[0].factor,
        bar.euler(0.5),
        0.015,
    );
}

#[test]
fn the_iteration_gives_the_same_factors() {
    let bar = Bar::new(120.0, 12.0, 6.0, [12, 2, 1]);
    let mut p = bar.clamped();
    bar.pull(&mut p, bar.l, -1000.0);
    let state = bar.state(&p);
    let direct = bar.factors(&p, &state, None, [2, 0], &SolveOptions::default());
    let iterative = SolveOptions {
        direct_corner_nodes: 0,
        ..SolveOptions::default()
    };
    let iterative = bar.factors(&p, &state, None, [2, 0], &iterative).unwrap();
    for (a, b) in direct.unwrap().modes.iter().zip(&iterative.modes) {
        near("a factor by iteration", b.factor, a.factor, 1e-6);
    }
}

#[test]
fn a_pulled_bar_does_not_buckle_and_the_load_turned_round_does() {
    let bar = Bar::new(200.0, 12.0, 6.0, [24, 2, 2]);
    let pulled = bar.pinned(1000.0);
    let state = bar.state(&pulled);
    let direct = SolveOptions::default();
    let none = bar.factors(&pulled, &state, None, [2, 0], &direct).unwrap();
    assert!(none.modes.is_empty() && none.complete, "error: {none:?}");
    assert_eq!(none.first(), None);
    let both = bar.factors(&pulled, &state, None, [2, 1], &direct).unwrap();
    assert_eq!(both.modes.len(), 1);
    near(
        "turned round",
        -1000.0 * both.modes[0].factor,
        bar.euler(1.0),
        0.01,
    );
}

/// Half of what makes it buckle stands already: the other half may grow. More
/// than all of it: the state itself is refused.
#[test]
fn a_standing_load_takes_its_part_of_the_factor() {
    let bar = Bar::new(200.0, 12.0, 6.0, [24, 2, 2]);
    let direct = SolveOptions::default();
    let force = bar.euler(1.0);
    let p = bar.pinned(-force);
    let state = bar.state(&p);
    let alone = bar.factors(&p, &state, None, [1, 0], &direct).unwrap();
    let alone = alone.first().unwrap();
    let part = |part: f64| {
        let mut s = state.clone();
        s[0].displacement.iter_mut().for_each(|u| *u *= part);
        s
    };
    let half = bar
        .factors(&p, &state, Some(&part(0.5)), [1, 0], &direct)
        .unwrap();
    near(
        "beside half of it",
        half.first().unwrap(),
        alone - 0.5,
        1e-4,
    );
    let pulled = bar
        .factors(&p, &state, Some(&part(-1.0)), [1, 0], &direct)
        .unwrap();
    near("beside a pull", pulled.first().unwrap(), alone + 1.0, 1e-4);
    let over = bar.factors(&p, &state, Some(&part(1.2)), [1, 0], &direct);
    assert_eq!(over.unwrap_err(), LoadedError::Unstable);
}

/// `4 pi² D / b²` per length for a square plate on supports that let it turn.
#[test]
fn a_square_plate_buckles_in_one_half_wave() {
    let plate = Bar::new(100.0, 100.0, 2.0, [16, 16, 1]);
    let (b, h) = (plate.b, plate.h);
    let mut p = Problem::new(STEEL);
    let middle = |x: [f64; 3]| (x[2] - h / 2.0).abs() < 1e-9;
    let edge = |v: f64| v < 1e-9 || v > b - 1e-9;
    plate.hold(&mut p, &[2], |x| middle(x) && (edge(x[0]) || edge(x[1])));
    plate.hold(&mut p, &[0], |x| middle(x) && (x[0] - b / 2.0).abs() < 1e-9);
    plate.hold(&mut p, &[1], |x| middle(x) && (x[1] - b / 2.0).abs() < 1e-9);
    plate.pull(&mut p, 0.0, -b * h);
    plate.pull(&mut p, b, -b * h);
    let state = plate.state(&p);
    let found = plate.factors(&p, &state, None, [2, 0], &SolveOptions::default());
    let found = found.unwrap();
    let stress = PI * PI * STEEL.e / (12.0 * (1.0 - STEEL.nu.powi(2))) * (h / b).powi(2);
    near("one half wave", found.modes[0].factor, 4.0 * stress, 0.015);
    // Two half waves along the load: (2 + 1/2)².
    near("two half waves", found.modes[1].factor, 6.25 * stress, 0.02);
}

/// `w² = (pi / l)² (T + (pi / l)² E I) / (rho A)`: nearly a string.
#[test]
fn a_taut_bar_sounds_like_a_string() {
    let bar = Bar::new(400.0, 4.0, 2.0, [40, 1, 1]);
    let force = 40_000.0;
    let p = bar.pinned(force);
    let found = bar.modes(&p, 1, &bar.state(&p), None);
    let k2 = (PI / bar.l).powi(2);
    let (string, stiff) = (force, k2 * bar.bending());
    assert!(string > 100.0 * stiff);
    let want = k2 * (string + stiff) / (DENSITY * bar.area());
    near(
        "the square of the frequency",
        found.modes[0].omega2,
        want,
        0.01,
    );
}

/// A blade that turns, held at the axis: Wright, Smith, Thresher and Wang,
/// Journal of Applied Mechanics 49 (1982), first flapping frequency over
/// `sqrt(E I / (rho A l⁴))` by the speed in the same unit. Across it, in the
/// plane of turning, `w² = flap² - speed²` for a section as stiff that way.
#[test]
fn a_turning_blade_gets_stiffer_out_of_the_plane_than_in_it() {
    let bar = Bar::new(200.0, 6.0, 6.0, [24, 2, 2]);
    let p = bar.clamped();
    let unit = (bar.bending() / (DENSITY * bar.area() * bar.l.powi(4))).sqrt();
    let axis = Axis::new([0.0, 3.0, 3.0], [0.0, 0.0, 1.0]).unwrap();
    for (speed, flap) in [(0.0, 3.5160), (2.0, 4.1373), (5.0, 6.4495)] {
        let mut loaded = p.clone();
        let speed_now = speed * unit;
        let pull = |x: [f64; 3]| DENSITY * speed_now.powi(2) * x[0];
        // The pull of the turning, a body force with t and mm.
        let load = conditions::body_force(
            &bar.mesh,
            conditions::PerElement::One(1.0 / conditions::NEWTON),
            |x| [pull(x), DENSITY * speed_now.powi(2) * (x[1] - 3.0), 0.0],
        );
        loaded.loads = load.unwrap().to_loads();
        let turning = Turning {
            axis,
            speed: speed_now,
        };
        let found = bar.modes(&p, 2, &bar.state(&loaded), Some(turning));
        let mut square: Vec<f64> = found
            .modes
            .iter()
            .map(|m| m.omega2 / unit.powi(2))
            .collect();
        square.sort_by(f64::total_cmp);
        near(
            "in the plane",
            square[0].sqrt(),
            (flap * flap - speed * speed).sqrt(),
            0.01,
        );
        near("out of the plane", square[1].sqrt(), flap, 0.01);
    }
}

/// A stiff bar on a pin along the axis it turns about, `r` away from it: in the
/// plane of turning it swings with `w² = speed² 3 r / 2 l`. What the pull gives,
/// `1 + 3 r / 2 l`, less the softening; the state alone says both.
#[test]
fn a_bar_on_a_pin_beside_the_axis_swings_like_a_pendulum() {
    let bar = Bar::new(200.0, 6.0, 6.0, [24, 2, 2]);
    let mut p = Problem::new(STEEL);
    bar.hold(&mut p, &[0, 1, 2], |x| {
        x[0] == 0.0 && (x[1] - 3.0).abs() < 1e-9
    });
    let unit = (bar.bending() / (DENSITY * bar.area() * bar.l.powi(4))).sqrt();
    // Far below its bending, so that it stays straight.
    let square = (0.2 * unit).powi(2);
    for beside in [50.0, 100.0] {
        let mut loaded = p.clone();
        let load = conditions::body_force(
            &bar.mesh,
            conditions::PerElement::One(1.0 / conditions::NEWTON),
            |x| [x[0] + beside, x[1] - 3.0, 0.0].map(|r| DENSITY * square * r),
        );
        loaded.loads = load.unwrap().to_loads();
        let mut state = bar.state(&loaded);
        state[0].pull = [-square, 0.0, 0.0, 0.0, -square, 0.0, 0.0, 0.0, 0.0];
        let found = bar.modes(&p, 1, &state, None).modes[0].omega2;
        near("on the pin", found / square, 1.5 * beside / bar.l, 0.01);
    }
}

/// A round of the shaft itself: seen from outside it swings at its frequency
/// at rest with and against the turning; on the shaft that is less and more
/// by the speed.
#[test]
fn the_coriolis_forces_split_the_bending_of_a_shaft() {
    let bar = Bar::new(200.0, 6.0, 6.0, [20, 2, 2]);
    let p = bar.clamped();
    let rest = [Prestress {
        displacement: vec![0.0; 3 * bar.mesh.nodes.len()],
        ..Prestress::default()
    }];
    let still = bar.modes(&p, 2, &rest, None).modes[0].omega2.sqrt();
    let speed = 0.4 * still;
    let axis = Axis::new([0.0, 3.0, 3.0], [1.0, 0.0, 0.0]).unwrap();
    let found = bar.modes(&p, 6, &rest, Some(Turning { axis, speed }));
    let whirls = found.coriolis.unwrap().whirls().unwrap();
    near("with the turning", whirls[0].omega, still - speed, 2e-3);
    near("against it", whirls[1].omega, still + speed, 2e-3);
    near("its sense", whirls[0].sense, 1.0, 0.01);
    near("the other sense", whirls[1].sense, -1.0, 0.01);
    near(
        "from outside",
        whirls[0].of_shaft_from_outside(speed),
        still,
        2e-3,
    );
    near(
        "against, from outside",
        whirls[1].of_shaft_from_outside(speed),
        -still,
        2e-3,
    );
    // Faster than it swings, the shaft has no balance of its own any more.
    let fast = LoadedRequest {
        densities: &[DENSITY],
        count: 2,
        stress: None,
        turning: Some(Turning {
            axis,
            speed: 1.1 * still,
        }),
    };
    let subject = Subject::One {
        mesh: &bar.mesh,
        problem: &p,
    };
    let refused = loaded_modes(subject, &fast, &SolveOptions::default());
    assert_eq!(refused.unwrap_err(), LoadedError::Unstable);
}

/// A bar that nothing holds, pulled at one end: it goes away as one mass, the
/// rest is strained as by the inertia, `F K⁻¹ F = F² l / (3 E A)`, and its
/// first motion along itself swings with `c / 2 l`.
#[test]
fn a_free_bar_has_its_motions_as_a_whole() {
    let bar = Bar::new(200.0, 20.0, 20.0, [20, 2, 2]);
    let force = 1000.0;
    let problem = Problem::new(STEEL);
    // The end face, whose nodes share the force by their areas.
    let mut pulled = Problem::new(STEEL);
    bar.pull(&mut pulled, bar.l, force);
    let loads = kangal_fe::load_vector(&bar.mesh, &pulled).unwrap();
    let subject = Subject::One {
        mesh: &bar.mesh,
        problem: &problem,
    };
    let along = |of: &dyn Fn([f64; 3]) -> [f64; 3]| -> Vec<f64> {
        bar.mesh.nodes.iter().flat_map(|p| of(*p)).collect()
    };
    let free = [
        along(&|_| [1.0, 0.0, 0.0]),
        along(&|_| [0.0, 1.0, 0.0]),
        along(&|_| [0.0, 0.0, 1.0]),
        along(&|p| [0.0, -p[2], p[1]]),
        along(&|p| [p[2], 0.0, -p[0]]),
        along(&|p| [-p[1], p[0], 0.0]),
    ];
    let options = SolveOptions::default();
    let run = |count: usize, free: &[Vec<f64>], push: Push| {
        modal_basis(subject, &[DENSITY], count, &[push], free, None, &options)
    };
    let basis = run(12, &free, Push::Forces(&loads)).unwrap();
    assert_eq!(basis.modes.len(), 18);
    assert!(basis.modes[..6].iter().all(|m| m.omega2 == 0.0));
    let mass = DENSITY * bar.area() * bar.l;
    let own = &basis.pushed[0];
    // The part of the force in the motions as a whole, back at a node on the
    // axis: F / m.
    let middle = |p: &[f64; 3]| (p[0] - 100.0).abs() + (p[1] - 10.0).abs() + (p[2] - 10.0).abs();
    let node = bar
        .mesh
        .nodes
        .iter()
        .position(|p| middle(p) < 1e-6)
        .unwrap();
    let rigid = basis.modes[..6].iter().zip(&own.forces);
    let gone: f64 = rigid.map(|(m, f)| m.shape[3 * node] * f).sum();
    near("the way as a whole", gone, force / mass, 1e-6);
    let want = force * force * bar.l / (3.0 * STEEL.e * bar.area());
    near("the work at rest", own.whole, want, 0.02);
    let first = PI * (STEEL.e / DENSITY).sqrt() / bar.l;
    // An even pull at the end turns no section, so it finds that motion.
    let swinging = basis.modes[6..].iter().zip(&own.forces[6..]);
    let axial = swinging.max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
    near("along itself", axial.unwrap().0.omega2.sqrt(), first, 0.02);
    // The rest has nothing of the modes in it: with more of them the sum at
    // rest stays the same.
    let still = |b: &ModalBasis| {
        let p = &b.pushed[0];
        let modes = b.modes.iter().zip(&p.forces).skip(6);
        p.rest[3 * node]
            + modes
                .map(|(m, f)| m.shape[3 * node] * f / m.omega2)
                .sum::<f64>()
    };
    let fewer = run(3, &free, Push::Forces(&loads)).unwrap();
    let size = want / force;
    assert!((still(&fewer) - still(&basis)).abs() < 1e-3 * size);
    // Nothing to stand on, and a motion that is none.
    assert!(run(3, &free, Push::Base([1.0, 0.0, 0.0])).is_err());
    let bent = [along(&|p| [0.0, 0.0, p[0] * p[0]])];
    assert!(run(3, &bent, Push::Forces(&loads)).is_err());
}
