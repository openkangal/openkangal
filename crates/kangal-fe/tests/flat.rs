// SPDX-License-Identifier: AGPL-3.0-or-later
//! Slices, flat and round, against closed formulas (Timoshenko and Goodier,
//! Theory of Elasticity).

use kangal_fe::flat::{
    mises, solve, At, End, Ends, FlatBody, FlatCase, FlatError, FlatFault, FlatLaw, FlatLoad,
    FlatMesh, FlatSolution, Hold, Slice, Warmth, P2,
};
use kangal_fe::Material;
use kangal_field::flat::generate::rectangle;
use kangal_field::generate::linspace;
use std::f64::consts::PI;

const E: f64 = 1000.0;
const NU: f64 = 0.3;

fn body() -> FlatBody {
    let law = FlatLaw::isotropic(Material { e: E, nu: NU }).unwrap();
    FlatBody {
        density: Some(2.0),
        expansion: [1e-3, 1e-3, 1e-3, 0.0],
        ..FlatBody::new(law)
    }
}

fn run(case: &FlatCase) -> FlatSolution {
    let out = solve(case, &|| false).unwrap();
    assert!(out.balance.left < 1e-9, "{:?}", out.balance);
    out
}

fn one(_: [usize; 2]) -> u32 {
    0
}

fn near(got: f64, want: f64, part: f64) {
    assert!((got - want).abs() <= part * want.abs(), "{got} for {want}");
}

/// The mean of `of` over the nodes of a line.
fn mean(mesh: &FlatMesh, line: &str, of: impl Fn(usize) -> f64) -> f64 {
    let nodes = mesh.line_nodes(line).unwrap();
    nodes.iter().map(|n| of(*n as usize)).sum::<f64>() / nodes.len() as f64
}

/// The stress at a node of a mesh of one body.
fn stress_at(mesh: &FlatMesh, out: &FlatSolution, place: P2) -> [f64; 4] {
    for (t, nodes) in mesh.triangles.iter().enumerate() {
        for (k, n) in nodes.iter().enumerate() {
            let p = mesh.nodes[*n as usize];
            if (p[0] - place[0]).hypot(p[1] - place[1]) < 1e-9 {
                return out.stress[t][k];
            }
        }
    }
    panic!("no node at {place:?}");
}

/// A quarter of a ring; the lines `x0` and `x1` are the inner and the outer
/// arc, `y0` lies on the axis `x`, `y1` on the axis `y`.
fn quarter(radii: &[f64], round: usize) -> FlatMesh {
    let mut mesh = rectangle(radii, &linspace(0.0, 0.5 * PI, round), one);
    mesh.map_nodes(|[r, a]| [r * a.cos(), r * a.sin()]);
    mesh
}

fn held_quarter(mesh: &FlatMesh, slice: Slice) -> FlatCase<'_> {
    let mut case = FlatCase::new(mesh, slice, vec![body()]);
    case.hold("y0", [false, true]);
    case.hold("y1", [true, false]);
    case
}

fn plate() -> Slice {
    Slice::FlatStress {
        thickness: vec![0.5],
    }
}

/// A strain given on the edge comes out inside, whatever the triangles.
#[test]
fn a_constant_strain_comes_out() {
    let mut mesh = rectangle(&linspace(0.0, 3.0, 3), &linspace(0.0, 2.0, 3), one);
    mesh.map_nodes(|[x, y]| {
        let bow = x * (3.0 - x) * y * (2.0 - y);
        [x + 0.1 * bow, y - 0.08 * bow]
    });
    let move_of = |[x, y]: P2| [1e-3 * x + 4e-4 * y, 2e-4 * x - 2e-3 * y];
    let nu = NU / (1.0 - NU);
    for (slice, across) in [
        (plate(), -nu * -1e-3),
        (Slice::FlatStrain { depth: 3.0 }, 0.0),
    ] {
        let mut case = FlatCase::new(&mesh, slice, vec![body()]);
        for line in ["x0", "x1", "y0", "y1"] {
            for n in mesh.line_nodes(line).unwrap() {
                case.holds.push(Hold {
                    at: At::Node(n),
                    moves: move_of(mesh.nodes[n as usize]).map(Some),
                });
            }
        }
        let out = run(&case);
        for (u, p) in out.displacement.iter().zip(&mesh.nodes) {
            let want = move_of(*p);
            assert!((0..2).all(|k| (u[k] - want[k]).abs() < 1e-12), "{p:?}");
        }
        let want = [1e-3, -2e-3, across, 6e-4];
        for strain in out.strain.iter().flatten() {
            assert!(
                (0..4).all(|k| (strain[k] - want[k]).abs() < 1e-12),
                "{strain:?}"
            );
        }
    }
}

/// A round bar pulled along its axis, with triangles on the axis.
#[test]
fn a_pulled_round_bar_is_even() {
    let mut mesh = rectangle(&linspace(0.0, 2.0, 3), &linspace(0.0, 3.0, 3), one);
    mesh.map_nodes(|[x, y]| {
        let bow = x * (2.0 - x) * y * (3.0 - y);
        [x + 0.08 * bow, y + 0.1 * bow]
    });
    let mut case = FlatCase::new(&mesh, Slice::Round, vec![body()]);
    case.hold("y0", [false, true]);
    let force = 5.0 * PI * 4.0;
    case.loads.push(FlatLoad::Force {
        line: "y1".into(),
        force: [0.0, force],
    });
    let out = run(&case);
    for (u, p) in out.displacement.iter().zip(&mesh.nodes) {
        let want = [-NU * 5e-3 * p[0], 5e-3 * p[1]];
        assert!(
            (0..2).all(|k| (u[k] - want[k]).abs() < 1e-12),
            "{p:?} {u:?}"
        );
    }
    for s in out.stress.iter().flatten() {
        let want = [0.0, 5.0, 0.0, 0.0];
        assert!((0..4).all(|k| (s[k] - want[k]).abs() < 1e-9), "{s:?}");
    }
    near(out.balance.loads[1], force, 1e-12);
    near(out.balance.reactions[1], -force, 1e-12);
    near(out.energy, 0.5 * force * 5e-3 * 3.0, 1e-12);
}

/// Lame's tube with the radii 1 and 2 under the pressure 10 inside, without
/// stress along it: the displacement at `r`, the hoop stress there.
fn tube(r: f64) -> (f64, f64) {
    let share = 10.0 / (4.0 - 1.0);
    let u = share / E * ((1.0 - NU) * r + (1.0 + NU) * 4.0 / r);
    (u, share * (1.0 + 4.0 / (r * r)))
}

fn inside(pressure: f64) -> FlatLoad {
    FlatLoad::Pressure {
        line: "x0".into(),
        pressure,
    }
}

#[test]
fn a_tube_under_pressure_round_and_flat() {
    // Round: its length is free.
    let mesh = rectangle(&linspace(1.0, 2.0, 8), &[0.0, 0.25], one);
    let mut case = FlatCase::new(&mesh, Slice::Round, vec![body()]);
    case.hold("y0", [false, true]);
    case.loads.push(inside(10.0));
    let round = run(&case);
    near(
        mean(&mesh, "x0", |n| round.displacement[n][0]),
        tube(1.0).0,
        1e-4,
    );
    near(
        mean(&mesh, "x1", |n| round.displacement[n][0]),
        tube(2.0).0,
        1e-4,
    );
    near(stress_at(&mesh, &round, [1.0, 0.0])[2], tube(1.0).1, 0.01);

    // Flat: a thin ring, and a long tube whose ends are free, are the same.
    let mesh = quarter(&linspace(1.0, 2.0, 8), 12);
    let ends = Ends::free([0.0, 0.0]);
    for slice in [plate(), Slice::FlatEnds { depth: 2.0, ends }] {
        let long = slice != plate();
        let mut case = held_quarter(&mesh, slice);
        case.loads.push(inside(10.0));
        let out = run(&case);
        let radial = |n: usize| out.displacement[n][0].hypot(out.displacement[n][1]);
        near(mean(&mesh, "x0", radial), tube(1.0).0, 1e-4);
        near(mean(&mesh, "x1", radial), tube(2.0).0, 1e-4);
        near(stress_at(&mesh, &out, [1.0, 0.0])[1], tube(1.0).1, 0.01);
        if long {
            // It grows shorter as a whole and does not tilt.
            near(out.ends[0], -2.0 * NU * 10.0 / 3.0 / E, 1e-3);
            assert!(out.ends[1].abs() < 1e-5 && out.ends[2].abs() < 1e-5);
            assert!(out.end_forces.iter().all(|f| f.abs() < 1e-9));
        }
    }

    // Held ends, round and flat: the hand value with the constants of flat
    // strain.
    let (e, nu) = (E / (1.0 - NU * NU), NU / (1.0 - NU));
    let want = 10.0 / 3.0 / e * ((1.0 - nu) + (1.0 + nu) * 4.0);
    let mut case = held_quarter(&mesh, Slice::FlatStrain { depth: 1.0 });
    case.loads.push(inside(10.0));
    let out = run(&case);
    near(
        mean(&mesh, "x0", |n| {
            out.displacement[n][0].hypot(out.displacement[n][1])
        }),
        want,
        1e-4,
    );
    // The stress along the tube is even: ν times the sum of the others.
    let area = 0.25 * PI * 3.0;
    near(out.end_forces[0], NU * 2.0 * 10.0 / 3.0 * area, 1e-3);
}

/// Twice as many triangles across divide the error of the energy by about 16.
#[test]
fn the_error_falls_with_the_fourth_power() {
    let off = |n: usize| {
        let mesh = rectangle(&linspace(1.0, 2.0, n), &[0.0, 0.5 / n as f64], one);
        let mut case = FlatCase::new(&mesh, Slice::Round, vec![body()]);
        case.hold("y0", [false, true]);
        case.loads.push(inside(10.0));
        let area = 2.0 * PI * 0.5 / n as f64;
        run(&case).energy / (0.5 * 10.0 * area * tube(1.0).0) - 1.0
    };
    let (coarse, fine) = (off(4).abs(), off(8).abs());
    assert!(fine < coarse / 10.0, "{coarse} {fine}");
}

/// A bar of 2 x 3 pulled and bent at its flat ends: `E A` and `E I`.
#[test]
fn flat_ends_pull_and_tilt() {
    let mesh = rectangle(&linspace(0.0, 2.0, 2), &linspace(0.0, 3.0, 3), one);
    let (area, by_x, by_y) = (6.0, 3.0 * 8.0 / 12.0, 2.0 * 27.0 / 12.0);
    let hold = |case: &mut FlatCase| {
        for (at, moves) in [
            ([0.0, 0.0], [Some(0.0); 2]),
            ([2.0, 0.0], [None, Some(0.0)]),
        ] {
            let n = mesh.nodes.iter().position(|p| *p == at).unwrap() as u32;
            let at = At::Node(n);
            case.holds.push(Hold { at, moves });
        }
    };
    // The length of the body does not change what its ends carry.
    let slice = |stretch, tilt| Slice::FlatEnds {
        depth: 2.5,
        ends: Ends {
            about: [1.0, 1.5],
            stretch,
            tilt,
        },
    };
    let loaded = slice(End::Loaded(12.0), [End::Loaded(6.0), End::Loaded(-9.0)]);
    let mut case = FlatCase::new(&mesh, loaded, vec![body()]);
    hold(&mut case);
    let out = run(&case);
    let want = [12.0 / (E * area), 6.0 / (E * by_x), -9.0 / (E * by_y)];
    (0..3).for_each(|k| near(out.ends[k], want[k], 1e-10));
    for (own, nodes) in out.stress.iter().zip(&mesh.triangles) {
        for (s, n) in own.iter().zip(nodes) {
            let [x, y] = mesh.nodes[*n as usize];
            let along = E * (want[0] + want[1] * (x - 1.0) + want[2] * (y - 1.5));
            assert!((s[2] - along).abs() < 1e-9, "{s:?}");
            assert!([s[0], s[1], s[3]].iter().all(|v| v.abs() < 1e-9), "{s:?}");
        }
    }
    // Given motions ask for the same forces.
    let held = slice(End::Held(want[0]), [End::Held(want[1]), End::Loaded(-9.0)]);
    let mut case = FlatCase::new(&mesh, held, vec![body()]);
    hold(&mut case);
    let out = run(&case);
    for (got, want) in out.end_forces.into_iter().zip([12.0, 6.0, -9.0]) {
        near(got, want, 1e-10);
    }
}

/// A turning ring with a hole and a turning full disc, both thin.
#[test]
fn turning_discs_round_and_flat() {
    let (inner, outer, speed): (f64, f64, f64) = (1.0, 4.0, 3.0);
    let pull = 2.0 * speed * speed;
    let turning = || FlatLoad::Turning {
        about: [0.0, 0.0],
        speed,
    };
    // The hoop stress at the hole.
    let hole = pull / 4.0 * ((3.0 + NU) * outer * outer + (1.0 - NU) * inner * inner);
    let mesh = quarter(&linspace(inner, outer, 16), 12);
    let mut case = held_quarter(&mesh, plate());
    case.loads.push(turning());
    let out = run(&case);
    near(stress_at(&mesh, &out, [1.0, 0.0])[1], hole, 0.01);

    let thin = [-0.02, 0.0, 0.02];
    let mesh = rectangle(&linspace(inner, outer, 24), &thin, one);
    let mut case = FlatCase::new(&mesh, Slice::Round, vec![body()]);
    case.holds.push(Hold {
        at: At::Node(0),
        moves: [None, Some(0.0)],
    });
    case.loads.push(turning());
    let out = run(&case);
    near(stress_at(&mesh, &out, [1.0, 0.0])[2], hole, 0.01);

    // In the middle of a full disc both stresses are the same.
    let mesh = rectangle(&linspace(0.0, outer, 24), &thin, one);
    let mut case = FlatCase::new(&mesh, Slice::Round, vec![body()]);
    case.holds.push(Hold {
        at: At::Node(0),
        moves: [None, Some(0.0)],
    });
    case.loads.push(turning());
    let out = run(&case);
    let middle = stress_at(&mesh, &out, [0.0, 0.0]);
    let want = pull * (3.0 + NU) / 8.0 * outer * outer;
    near(middle[0], want, 0.01);
    near(middle[2], want, 0.01);
}

/// A hole in a wide plate pulled along `x` (Kirsch): three times the stress at
/// its side, and once, pressed, at its front. The motion of the wide plate is
/// given at ten radii.
#[test]
fn a_hole_in_a_wide_plate() {
    let radii: Vec<f64> = (0..=20).map(|i| 10f64.powf(i as f64 / 20.0)).collect();
    let mesh = quarter(&radii, 16);
    let mut case = FlatCase::new(&mesh, plate(), vec![body()]);
    let kappa = (3.0 - NU) / (1.0 + NU);
    let unit = (1.0 + NU) / (4.0 * E);
    for n in mesh.line_nodes("x1").unwrap() {
        let [x, y] = mesh.nodes[n as usize];
        let (r, a) = (x.hypot(y), y.atan2(x));
        let (one, three) = (2.0 / r, 2.0 / r.powi(3));
        let u = r * (kappa + 1.0) * a.cos() + one * ((1.0 + kappa) * a.cos() + (3.0 * a).cos())
            - three * (3.0 * a).cos();
        let v = r * (kappa - 3.0) * a.sin() + one * ((1.0 - kappa) * a.sin() + (3.0 * a).sin())
            - three * (3.0 * a).sin();
        case.holds.push(Hold {
            at: At::Node(n),
            moves: [Some(unit * u), Some(unit * v)],
        });
    }
    case.hold("y0", [false, true]);
    case.hold("y1", [true, false]);
    let out = run(&case);
    near(stress_at(&mesh, &out, [0.0, 1.0])[0], 3.0, 0.02);
    near(stress_at(&mesh, &out, [1.0, 0.0])[1], -1.0, 0.03);
    // The whole hole turns into an ellipse: 3 a / E wide.
    let side = mesh.nodes.iter().position(|p| *p == [1.0, 0.0]).unwrap();
    near(out.displacement[side][0], 3.0 / E, 1e-3);
}

/// Warm bodies that are free grow without stress; one that is held is pressed.
#[test]
fn warmth_stretches_and_presses() {
    let mesh = rectangle(&linspace(0.0, 2.0, 2), &linspace(0.0, 1.0, 2), one);
    let slope = |[x, _]: P2| 300.0 + 10.0 * x;
    for slice in [plate(), Slice::Round] {
        let round = slice == Slice::Round;
        let mut case = FlatCase::new(&mesh, slice, vec![body()]);
        case.hold("y0", [false, true]);
        let node = mesh.nodes.iter().position(|p| *p == [0.0, 0.0]).unwrap();
        case.holds.push(Hold {
            at: At::Node(node as u32),
            moves: [Some(0.0), None],
        });
        case.warmth = Some(Warmth {
            nodes: vec![320.0; mesh.nodes.len()],
            start: 300.0,
        });
        let out = run(&case);
        for (u, p) in out.displacement.iter().zip(&mesh.nodes) {
            assert!(
                (0..2).all(|k| (u[k] - 0.02 * p[k]).abs() < 1e-12),
                "{round}"
            );
        }
        assert!(out.stress.iter().flatten().all(|s| mises(s) < 1e-9));
        assert!(out.energy.abs() < 1e-12);
    }

    // Flat ends that may tilt: a slope of the warmth leaves no stress at all.
    let ends = Ends::free([1.0, 0.5]);
    let mut case = FlatCase::new(&mesh, Slice::FlatEnds { depth: 1.0, ends }, vec![body()]);
    for (at, moves) in [
        ([0.0, 0.0], [Some(0.0); 2]),
        ([0.0, 1.0], [Some(0.0), None]),
    ] {
        let n = mesh.nodes.iter().position(|p| *p == at).unwrap() as u32;
        case.holds.push(Hold {
            at: At::Node(n),
            moves,
        });
    }
    case.warmth = Some(Warmth {
        nodes: mesh.nodes.iter().map(|p| slope(*p)).collect(),
        start: 300.0,
    });
    let out = run(&case);
    near(out.ends[0], 0.01, 1e-9);
    near(out.ends[1], 0.01, 1e-9);
    assert!(out.stress.iter().flatten().all(|s| mises(s) < 1e-9));

    // Held on all sides and across: pressed evenly by E a dT / (1 - 2 nu).
    let mut case = FlatCase::new(&mesh, Slice::FlatStrain { depth: 1.0 }, vec![body()]);
    for line in ["x0", "x1", "y0", "y1"] {
        case.hold(line, [true, true]);
    }
    case.warmth = Some(Warmth {
        nodes: vec![310.0; mesh.nodes.len()],
        start: 300.0,
    });
    let out = run(&case);
    for s in out.stress.iter().flatten() {
        (0..3).for_each(|k| near(s[k], -E * 0.01 / (1.0 - 2.0 * NU), 1e-9));
    }
}

/// Two layers side by side pulled as one: each keeps its own stress on the line
/// between them.
#[test]
fn a_jump_between_two_bodies_stays() {
    let mesh = rectangle(&linspace(0.0, 2.0, 2), &linspace(0.0, 1.0, 2), |[i, _]| {
        i as u32
    });
    let stiff = FlatLaw::isotropic(Material {
        e: 3.0 * E,
        nu: 0.0,
    })
    .unwrap();
    let soft = FlatLaw::isotropic(Material { e: E, nu: 0.0 }).unwrap();
    let slice = Slice::FlatStress {
        thickness: vec![1.0; 2],
    };
    let bodies = [stiff, soft].map(FlatBody::new).to_vec();
    let mut case = FlatCase::new(&mesh, slice, bodies);
    case.hold("y0", [true, true]);
    case.holds.push(Hold {
        at: At::Line("y1".into()),
        moves: [Some(0.0), Some(2e-3)],
    });
    let out = run(&case);
    for (own, body) in out.stress.iter().zip(&mesh.bodies) {
        let want = [6.0, 2.0][*body as usize];
        own.iter().for_each(|s| near(s[1], want, 1e-9));
    }
    near(mean(&mesh, "y1", |n| out.displacement[n][1]), 2e-3, 1e-12);
    let pull: f64 = (mesh.line_nodes("y1").unwrap().iter())
        .map(|n| out.reaction[*n as usize][1])
        .sum();
    near(pull, 8.0, 1e-9);
}

#[test]
fn what_cannot_be_is_refused_in_words() {
    let mesh = rectangle(&[0.0, 1.0], &[0.0, 1.0], one);
    let say = |case: &FlatCase| solve(case, &|| false).unwrap_err();
    let flat = || FlatCase::new(&mesh, plate(), vec![body()]);
    let round = || FlatCase::new(&mesh, Slice::Round, vec![body()]);

    assert_eq!(say(&flat()), FlatError::Loose(1));
    let mut case = flat();
    case.hold("y0", [false, true]);
    assert_eq!(say(&case), FlatError::Loose(1));
    assert_eq!(say(&round()), FlatError::Loose(1));

    let mut case = round();
    case.hold("y0", [false, true]);
    let good = case.clone();
    assert!(solve(&good, &|| false).is_ok());
    let force = [1.0, 0.0];
    for load in [
        FlatLoad::Force {
            line: "x1".into(),
            force,
        },
        FlatLoad::Weight(force),
        FlatLoad::Turning {
            about: [0.5, 0.0],
            speed: 1.0,
        },
    ] {
        case.loads = vec![load];
        assert!(matches!(say(&case), FlatError::BadValue(_)));
    }
    case.loads = vec![inside(1.0)];
    case.bodies[0].density = None;
    assert!(solve(&case, &|| false).is_ok());
    case.loads.push(FlatLoad::Weight([0.0, -1.0]));
    assert!(matches!(say(&case), FlatError::BadValue(_)));
    case.loads = vec![FlatLoad::Pressure {
        line: "top".into(),
        pressure: 1.0,
    }];
    let told = say(&case).to_string();
    assert_eq!(told, "the line top does not exist");

    let mut away = mesh.clone();
    away.map_nodes(|[x, y]| [x - 0.5, y]);
    let case = FlatCase::new(&away, Slice::Round, vec![body()]);
    let fault = say(&case);
    assert!(matches!(fault, FlatError::Mesh(FlatFault::OverAxis { .. })));
    assert_eq!(solve(&good, &|| true).unwrap_err().to_string(), "stopped");
}
