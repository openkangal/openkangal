// SPDX-License-Identifier: AGPL-3.0-or-later
//! A disc with blades: one sector against the whole wheel
//! (docs/design/loaded-states.md, "Wheels").

mod cuts;
mod unlike;

use kangal_fe::conditions::{
    body_force, solve_conditions, thermal_load, Axis, Conditions, LoadVector, PerElement, Springs,
    Temperatures, ThermalMaterial, NEWTON,
};
use kangal_fe::loaded::*;
use kangal_fe::*;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::{ElementBlock, Mesh, TET_FACES};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

const STEEL: Material = Material {
    e: 210_000.0,
    nu: 0.3,
};
const DENSITY: f64 = 7.85e-9;
const BLADES: usize = 6;
const BORE: f64 = 10.0;
const RIM: f64 = 30.0;
const TIP: f64 = 45.0;

/// `sectors` of the wheel: a disc of 3 mm with blades of a quarter of the
/// pitch, leaning a little, so nothing is symmetric to a plane through the
/// axis. `cells` across the pitch.
fn wheel(sectors: usize, cells: usize) -> Mesh {
    let pitch = TAU / BLADES as f64;
    let grid = box_tet4(
        &[BORE, 20.0, RIM, 37.0, TIP],
        &linspace(0.0, pitch * sectors as f64, cells * sectors),
        &[0.0, 3.0],
    );
    let grid = grid.to_tet10();
    let blade = |e: &[u32]| {
        let middle = |k: usize| {
            e[..4]
                .iter()
                .map(|&n| grid.nodes[n as usize][k])
                .sum::<f64>()
        };
        let part = (middle(1) / 4.0 / pitch).fract();
        middle(0) / 4.0 < RIM || (0.25..0.5).contains(&part)
    };
    let place = |p: [f64; 3]| {
        let lean = 0.15 * (p[2] / 3.0) * ((p[0] - RIM) / (TIP - RIM)).max(0.0);
        let (s, c) = (p[1] + lean).sin_cos();
        [p[0] * c, p[0] * s, p[2]]
    };
    // Only the nodes that are used, and those at the end of a full turn once.
    let mut number: BTreeMap<[i64; 3], u32> = BTreeMap::new();
    let mut out = Mesh::default();
    let mut conn = Vec::new();
    let block = &grid.blocks[0];
    for e in (0..block.len())
        .map(|e| block.element(e))
        .filter(|e| blade(e))
    {
        for &n in e {
            let p = place(grid.nodes[n as usize]);
            let next = out.nodes.len() as u32;
            let at = *number
                .entry(p.map(|x| (x * 1e6).round() as i64))
                .or_insert(next);
            if at == next {
                out.nodes.push(p);
            }
            conn.push(at);
        }
    }
    out.blocks.push(ElementBlock { ty: block.ty, conn });
    let nodes = |is: &dyn Fn(f64, f64) -> bool| -> Vec<u32> {
        let all = out.nodes.iter().enumerate();
        all.filter(|(_, p)| is(p[0].hypot(p[1]), p[1].atan2(p[0])))
            .map(|(n, _)| n as u32)
            .collect()
    };
    let sets = [
        ("bore", nodes(&|r, _| r < BORE + 1e-6)),
        ("low", nodes(&|_, t| t.abs() < 1e-9)),
        (
            "high",
            nodes(&|r, t| (t - pitch).abs() < 1e-9 && r < RIM + 1e-6),
        ),
    ];
    out.node_sets = sets.map(|(name, n)| (name.to_string(), n)).into();
    out
}

fn axis() -> Axis {
    Axis::new([0.0; 3], [0.0, 0.0, 1.0]).unwrap()
}

/// Held in the bore, turning, with the pull of it as load.
fn spinning(mesh: &Mesh, speed: f64) -> Problem {
    let mut p = Problem::new(STEEL);
    p.restrain_set(mesh, "bore", [true; 3], 0.0).unwrap();
    let field = |x: [f64; 3]| [x[0], x[1], 0.0].map(|r| DENSITY * speed * speed * r);
    p.loads = body_force(mesh, PerElement::One(1.0 / NEWTON), field)
        .unwrap()
        .to_loads();
    p
}

fn sets() -> [Vec<String>; 2] {
    ["low", "high"].map(|s| vec![s.to_string()])
}

#[track_caller]
fn near(what: &str, got: f64, want: f64, part: f64) {
    println!(
        "on {what}: {got:.8e}, wanted {want:.8e}, off {:.2e}",
        got / want - 1.0
    );
    assert!(
        (got - want).abs() <= part * want.abs(),
        "error in {what}: {got}, not {want}"
    );
}

fn state(displacement: Vec<f64>) -> Prestress {
    Prestress {
        displacement,
        ..Prestress::default()
    }
}

/// The frequencies of the whole wheel, each as often as it occurs.
fn whole(mesh: &Mesh, speed: f64, count: usize) -> (Solution, Vec<f64>) {
    let p = spinning(mesh, speed);
    let still = solve(mesh, &p).unwrap();
    let stress = [state(still.displacement.clone())];
    let request = LoadedRequest {
        densities: &[DENSITY],
        count,
        stress: Some(&stress),
        turning: Some(Turning {
            axis: axis(),
            speed,
        }),
    };
    let found = loaded_modes(
        Subject::One { mesh, problem: &p },
        &request,
        &SolveOptions::default(),
    );
    let omega = found
        .unwrap()
        .modes
        .iter()
        .map(|m| m.omega2.sqrt())
        .collect();
    (still, omega)
}

#[test]
fn a_sector_stands_for_the_wheel() {
    let speed = 5000.0;
    let (one, all) = (wheel(1, 4), wheel(BLADES, 4));
    assert_eq!(all.blocks[0].len(), BLADES * one.blocks[0].len());
    let problem = spinning(&one, speed);
    let [low, high] = sets();
    let sector = Sector {
        mesh: &one,
        problem: &problem,
        springs: None,
        axis: axis(),
        count: BLADES,
        low: &low,
        high: &high,
    };
    let options = SolveOptions::default();
    let part = wheel_state(sector, &options).unwrap();
    assert!(part.remainder < 1e-9, "error: {}", part.remainder);
    let (still, want) = whole(&all, speed, 24);
    // The same displacement at the same place, on another piece too.
    let turned = of_piece(&sector, 0, 2, &part.solution.displacement, &[]);
    let largest = still
        .displacement
        .iter()
        .fold(0.0f64, |m, x| m.max(x.abs()));
    let mut met = 0;
    for (n, p) in one.nodes.iter().enumerate() {
        let (s, c) = (2.0 * TAU / BLADES as f64).sin_cos();
        let there = [c * p[0] - s * p[1], s * p[0] + c * p[1], p[2]];
        let twin = (all.nodes.iter()).position(|q| (0..3).all(|k| (q[k] - there[k]).abs() < 1e-6));
        let twin = twin.expect("the same node in the wheel");
        for k in 0..3 {
            let off = turned[3 * n + k] - still.displacement[3 * twin + k];
            assert!(off.abs() < 1e-8 * largest, "error at node {n}: {off}");
        }
        met += 1;
    }
    assert!(met > 50);

    // The modes: those of all nodal diameters together, pairs twice.
    let stress = state(part.solution.displacement.clone());
    let diameters: Vec<usize> = (0..=sector.most_diameters()).collect();
    let request = WheelRequest {
        density: DENSITY,
        count: 10,
        diameters: &diameters,
        stress: Some(&stress),
        speed: 0.0,
    };
    // At rest but under the stress of the turning: the softening is looked at
    // in the next test.
    let mut found: Vec<(f64, usize)> = Vec::new();
    for m in wheel_modes(sector, &request, &options).unwrap() {
        assert!(m.remainder < 1e-5 && m.runs == 0);
        let times = if m.im.is_empty() { 1 } else { 2 };
        found.extend(vec![(m.omega, m.diameters); times]);
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let all_problem = spinning(&all, speed);
    let whole_stress = [state(still.displacement)];
    let request = LoadedRequest {
        densities: &[DENSITY],
        count: 24,
        stress: Some(&whole_stress),
        turning: None,
    };
    let subject = Subject::One {
        mesh: &all,
        problem: &all_problem,
    };
    let modes = loaded_modes(subject, &request, &options).unwrap().modes;
    for (i, m) in modes.iter().enumerate() {
        near(
            &format!("mode {i}, {} diameters", found[i].1),
            found[i].0,
            m.omega2.sqrt(),
            1e-6,
        );
    }
    // The softening of the turning lowers them.
    assert!(want[0] < modes[0].omega2.sqrt());
}

/// Turning, with the Coriolis forces: the waves with and against the turning
/// are the whirls of the whole wheel. Both are cut off at some modes, so they
/// agree well for the lowest ones only.
#[test]
fn waves_run_with_and_against_the_turning() {
    let speed = 8000.0;
    let (one, all) = (wheel(1, 4), wheel(BLADES, 4));
    let problem = spinning(&one, speed);
    let [low, high] = sets();
    let sector = Sector {
        mesh: &one,
        problem: &problem,
        springs: None,
        axis: axis(),
        count: BLADES,
        low: &low,
        high: &high,
    };
    let options = SolveOptions::default();
    let stress = state(wheel_state(sector, &options).unwrap().solution.displacement);
    let request = WheelRequest {
        density: DENSITY,
        count: 12,
        diameters: &[1],
        stress: Some(&stress),
        speed,
    };
    let waves = wheel_modes(sector, &request, &options).unwrap();
    let p = spinning(&all, speed);
    let whole_stress = [state(solve(&all, &p).unwrap().displacement)];
    let request = LoadedRequest {
        densities: &[DENSITY],
        count: 72,
        stress: Some(&whole_stress),
        turning: Some(Turning {
            axis: axis(),
            speed,
        }),
    };
    let whole = loaded_modes(
        Subject::One {
            mesh: &all,
            problem: &p,
        },
        &request,
        &options,
    );
    let whirls = whole.unwrap().coriolis.unwrap().whirls().unwrap();
    let mut both = [false; 2];
    for w in &waves[..4] {
        both[usize::from(w.runs > 0)] = true;
        let near_it = whirls.iter().map(|o| o.omega / w.omega - 1.0);
        let off = near_it.fold(f64::MAX, |m, x| if x.abs() < f64::abs(m) { x } else { m });
        println!(
            "on a wave: {:.1} rad/s, runs {}, off {off:.2e}",
            w.omega, w.runs
        );
        assert!(off.abs() < 1e-3, "error: {off}");
    }
    assert!(
        both[0] && both[1],
        "error: {:?}",
        waves.iter().map(|w| w.runs).collect::<Vec<_>>()
    );
}

/// Faces that are no two sides of one cut, and meshes that do not match.
#[test]
fn cut_faces_must_belong_together() {
    let one = wheel(1, 4);
    let problem = spinning(&one, 1000.0);
    let [low, high] = sets();
    let sector = |count: usize| Sector {
        mesh: &one,
        problem: &problem,
        springs: None,
        axis: axis(),
        count,
        low: &low,
        high: &high,
    };
    let refused = wheel_state(sector(7), &SolveOptions::default()).unwrap_err();
    assert!(matches!(refused, LoadedError::BadInput(e) if e.contains("cut faces")));
    assert_eq!(driven_diameter(7, 6), (1, -1));
    assert_eq!(driven_diameter(5, 6), (1, 1));
}

/// The element faces whose corners all are in the node set `name`.
fn faces_on(mesh: &Mesh, name: &str) -> Vec<(u32, u8)> {
    let on = &mesh.node_sets[name];
    let block = &mesh.blocks[0];
    let all = (0..block.len()).flat_map(|e| (0..4).map(move |f| (e, f)));
    all.filter(|&(e, f)| {
        let conn = block.element(e);
        TET_FACES[f].iter().all(|&c| on.contains(&conn[c]))
    })
    .map(|(e, f)| (e as u32, f as u8))
    .collect()
}

fn von_mises(s: &[[f64; 6]]) -> Vec<f64> {
    s.iter().map(kangal_fe::von_mises).collect()
}

/// The stress of a turning sector.
fn stress_of(mesh: &Mesh, speed: f64) -> Vec<[f64; 6]> {
    let problem = spinning(mesh, speed);
    let [low, high] = sets();
    let sector = Sector {
        mesh,
        problem: &problem,
        springs: None,
        axis: axis(),
        count: BLADES,
        low: &low,
        high: &high,
    };
    let found = wheel_state(sector, &SolveOptions::default()).unwrap();
    sector_stress(&sector, &found.solution, &|| false).unwrap()
}

/// The stress at every node of the sector is that of the whole wheel, on both
/// cuts: a node there counts its elements in the next sector as well.
#[test]
fn both_cuts_have_the_stress_of_the_wheel() {
    let speed = 5000.0;
    let (one, all) = (wheel(1, 4), wheel(BLADES, 4));
    let part = stress_of(&one, speed);
    let p = spinning(&all, speed);
    let whole = recover(&all, &p, &solve(&all, &p).unwrap()).unwrap().nodal;
    let largest = von_mises(&whole).into_iter().fold(0.0, f64::max);
    let mut off = 0.0f64;
    for (n, p) in one.nodes.iter().enumerate() {
        let same = |q: &[f64; 3]| (0..3).all(|k| (q[k] - p[k]).abs() < 1e-6);
        let twin = all.nodes.iter().position(same).expect("the same node");
        let parts = (0..6).map(|k| (part[n][k] - whole[twin][k]).abs());
        off = parts.fold(off, f64::max);
    }
    println!("off by {off:.2e} of {largest:.1} MPa");
    assert!(off < 1e-7 * largest, "error: {off}");
}

/// The bore on a bed that gives way, on a sector and on the whole wheel: the
/// same displacements, and frequencies below those of the held bore.
#[test]
fn a_sector_rests_on_a_bed() {
    let speed = 5000.0;
    let (one, all) = (wheel(1, 4), wheel(BLADES, 4));
    let bed = |mesh: &Mesh| {
        let sides: Vec<(u32, u8)> = faces_on(mesh, "bore");
        let mut springs = Springs::default();
        springs.foundation(mesh, &sides, 400.0, 100.0).unwrap();
        springs
    };
    let free = |mesh: &Mesh| Problem {
        restraints: Vec::new(),
        ..spinning(mesh, speed)
    };
    let (problem, springs) = (free(&one), bed(&one));
    let [low, high] = sets();
    let on = |problem, springs| Sector {
        mesh: &one,
        problem,
        springs,
        axis: axis(),
        count: BLADES,
        low: &low,
        high: &high,
    };
    let sector = on(&problem, Some(&springs));
    let options = SolveOptions::default();
    let part = wheel_state(sector, &options).unwrap().solution.displacement;

    let pull = |x: [f64; 3]| [x[0], x[1], 0.0].map(|r| DENSITY * speed * speed * r);
    let conditions = Conditions {
        springs: bed(&all),
        load: body_force(&all, PerElement::One(1.0 / NEWTON), pull).unwrap(),
        ..Conditions::new(&all)
    };
    let elastic = PerElement::One(STEEL.elastic().unwrap());
    let want = solve_conditions(&all, elastic, &conditions).unwrap();
    let want = want.displacement;
    let largest = want.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let mut off = 0.0f64;
    for (n, p) in one.nodes.iter().enumerate() {
        let same = |q: &[f64; 3]| (0..3).all(|k| (q[k] - p[k]).abs() < 1e-6);
        let twin = all.nodes.iter().position(same).expect("the same node");
        let parts = (0..3).map(|k| (part[3 * n + k] - want[3 * twin + k]).abs());
        off = parts.fold(off, f64::max);
    }
    println!("off by {off:.2e} of {largest:.2e} mm");
    assert!(off < 1e-7 * largest, "error: {off}");

    let request = WheelRequest {
        density: DENSITY,
        count: 1,
        diameters: &[0, 1, 2],
        stress: None,
        speed: 0.0,
    };
    let held = spinning(&one, speed);
    let resting = wheel_modes(sector, &request, &options).unwrap();
    let stiff = wheel_modes(on(&held, None), &request, &options).unwrap();
    for (a, b) in resting.iter().zip(&stiff) {
        println!(
            "{} waves: {:.0} and held {:.0} rad/s",
            a.diameters, a.omega, b.omega
        );
        assert!(a.omega < b.omega, "error: {} and {}", a.omega, b.omega);
    }
}

/// What the forced answer rests on (docs/design/wheel-response.md): the
/// elastic products of the waves at rest are their squared frequencies, and
/// the Coriolis products move the two ways apart as the modes with these
/// forces are.
#[test]
fn products_of_the_waves_fit_their_frequencies() {
    let one = wheel(1, 4);
    let speed = 300.0;
    let problem = spinning(&one, speed);
    let [low, high] = sets();
    let sector = Sector {
        mesh: &one,
        problem: &problem,
        springs: None,
        axis: axis(),
        count: BLADES,
        low: &low,
        high: &high,
    };
    let options = SolveOptions::default();
    let still = WheelRequest {
        density: DENSITY,
        count: 2,
        diameters: &[0, 1],
        stress: None,
        speed: 0.0,
    };
    let waves = wheel_waves(sector, &still, &options).unwrap();
    assert_eq!(waves.len(), 4);
    let strain = wave_strain(sector, &waves, &options).unwrap();
    let at = |i: usize, j: usize| strain[i * 8 + j];
    for a in 0..4 {
        for b in (0..4).filter(|b| waves[*b].diameters == waves[a].diameters) {
            let sum = at(2 * a, 2 * b) + at(2 * a + 1, 2 * b + 1);
            let want = if a == b { waves[a].omega2 } else { 0.0 };
            let off = (sum - want).abs() / waves[a].omega2;
            assert!(off < 1e-5, "error at {a} {b}: {off:.2e}");
        }
    }

    let slow = WheelRequest {
        count: 8,
        diameters: &[1],
        speed,
        ..still
    };
    let waves = wheel_waves(sector, &slow, &options).unwrap();
    let turning = wave_turning(sector, &waves, &slow, &options).unwrap();
    // `-w² + i w G + w0² = 0` with `G = i g`: `w = w0 - g / 2` for a wave
    // that runs as its shape says, against the turning.
    let g = turning[0][1];
    let w0 = waves[0].omega2.sqrt();
    assert!(g.abs() > 1e-3 * speed);
    let split = wheel_modes(sector, &slow, &options).unwrap();
    for w in &split[..2] {
        let want = w0 + 0.5 * f64::from(w.runs) * g;
        let off = (w.omega - want).abs();
        assert!(off < 0.05 * g.abs(), "error: {} not {want}", w.omega);
    }
}
