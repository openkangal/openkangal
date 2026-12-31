// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads that differ from sector to sector, and a ring that buckles under
//! outer pressure (docs/design/loaded-states.md, "Wheels").

use super::*;

/// Forces on the tips of some blades: the sum of the waves is what the
/// whole wheel does, displacement and stress, on every sector.
#[test]
fn loads_on_some_sectors_are_those_on_the_whole_wheel() {
    let speed = 3000.0;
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
    let tip = |p: &[f64; 3]| p[0].hypot(p[1]) > TIP - 1e-6;
    let push = [3.0, -7.0, 5.0];
    let mut forces = vec![0.0; 3 * one.nodes.len()];
    for (n, _) in one.nodes.iter().enumerate().filter(|n| tip(n.1)) {
        forces[3 * n..3 * n + 3].copy_from_slice(&push);
    }
    let parts = vec![1.0, 0.0, -2.0, 0.0, 0.5, 0.0];
    let more = [SectorLoad {
        forces,
        parts: parts.clone(),
    }];
    let state = unlike_state(sector, &more, &SolveOptions::default()).unwrap();
    assert!(state.remainder < 1e-8, "{}", state.remainder);
    assert_eq!(state.waves().collect::<Vec<_>>(), [0, 1, 2, 3]);

    let turned = |v: [f64; 3], j: usize| {
        let (s, c) = (j as f64 * TAU / BLADES as f64).sin_cos();
        [c * v[0] - s * v[1], s * v[0] + c * v[1], v[2]]
    };
    let twins: Vec<Vec<usize>> = (0..BLADES)
        .map(|j| {
            let of = |p: &[f64; 3]| {
                let there = turned(*p, j);
                let same = |q: &[f64; 3]| (0..3).all(|k| (q[k] - there[k]).abs() < 1e-6);
                all.nodes.iter().position(same).expect("the same node")
            };
            one.nodes.iter().map(of).collect()
        })
        .collect();
    let mut whole = spinning(&all, speed);
    for (j, part) in parts.iter().enumerate() {
        for (n, _) in one.nodes.iter().enumerate().filter(|n| tip(n.1)) {
            whole.loads.push(Load::Nodal {
                node: twins[j][n] as u32,
                force: turned(push, j).map(|f| part * f),
            });
        }
    }
    let want = solve(&all, &whole).unwrap();
    let stress = von_mises(&recover(&all, &whole, &want).unwrap().nodal);
    let most = |v: &[f64]| v.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let (longest, highest) = (most(&want.displacement), most(&stress));
    let mut seen = 0;
    let mut check = |j: usize, u: Vec<f64>, s: Vec<[f64; 6]>| {
        let own = von_mises(&s);
        for (n, twin) in twins[j].iter().enumerate() {
            let moved = turned([u[3 * n], u[3 * n + 1], u[3 * n + 2]], j);
            for (k, moved) in moved.iter().enumerate() {
                let off = (moved - want.displacement[3 * twin + k]).abs();
                assert!(off < 1e-7 * longest, "sector {j}, node {n}: {off}");
            }
            let off = (own[n] - stress[*twin]).abs();
            assert!(off < 1e-6 * highest, "sector {j}, node {n}: {off} MPa");
        }
        seen += 1;
    };
    state.each_sector(&sector, &|| false, &mut check).unwrap();
    assert_eq!(seen, BLADES);
}

const SECTORS: usize = 24;
const MIDDLE: f64 = 100.0;
const THICK: f64 = 2.0;
/// Half the width: the ring goes on beyond the plane it slides on.
const WIDE: f64 = 4.0;

/// A piece of a thin ring; the pressure acts on "rim".
fn thin_ring() -> Mesh {
    let pitch = TAU / SECTORS as f64;
    let (inner, outer) = (MIDDLE - 0.5 * THICK, MIDDLE + 0.5 * THICK);
    let grid = box_tet4(&[inner, outer], &linspace(0.0, pitch, 4), &[0.0, WIDE]);
    let mut out = grid.to_tet10();
    out.node_sets.clear();
    out.side_sets.clear();
    for (name, axis, at) in [
        ("bore", 0, inner),
        ("rim", 0, outer),
        ("low", 1, 0.0),
        ("high", 1, pitch),
        ("foot", 2, 0.0),
    ] {
        let on = |n: &u32| (out.nodes[*n as usize][axis] - at).abs() < 1e-9;
        let own = (0..out.nodes.len() as u32).filter(on).collect();
        out.node_sets.insert(name.to_string(), own);
    }
    for p in &mut out.nodes {
        let (s, c) = p[1].sin_cos();
        *p = [p[0] * c, p[0] * s, p[2]];
    }
    out
}

/// `p R³ / (E I)` for `n` waves is `n² - 1` when the pressure stays square to
/// the ring and `n²` when it keeps its direction.
#[test]
fn a_ring_buckles_earlier_when_the_pressure_turns_with_it() {
    let mesh = thin_ring();
    let rim = faces_on(&mesh, "rim");
    let mut problem = Problem::new(STEEL);
    let pushed = kangal_fe::conditions::pressure(&mesh, &rim, |_| 1.0).unwrap();
    problem.loads = pushed.to_loads();
    let foot = mesh.node_sets["foot"].iter();
    problem.slides.extend(foot.map(|&n| (n, [0.0, 0.0, 1.0])));
    // Only so that it does not float; far too soft to be felt.
    let mut bed = Springs::default();
    let bore = faces_on(&mesh, "bore");
    bed.foundation(&mesh, &bore, 0.0, 1e-5).unwrap();
    let [low, high] = sets();
    let sector = Sector {
        mesh: &mesh,
        problem: &problem,
        springs: Some(&bed),
        axis: axis(),
        count: SECTORS,
        low: &low,
        high: &high,
    };
    let options = SolveOptions::default();
    let still = wheel_state(sector, &options).unwrap().solution;
    let still = state(still.displacement);
    let following = [Following {
        body: 0,
        faces: &rim,
        pressure: 1.0,
    }];
    // The load on the middle line for 1 MPa on the rim, over that of E I / R³.
    let second = WIDE * THICK.powi(3) / 12.0;
    let line = WIDE * (MIDDLE + 0.5 * THICK) / MIDDLE;
    let one = line * MIDDLE.powi(3) / (STEEL.e * second);
    let run = |with: &[Following]| {
        let found = wheel_buckling(sector, &still, &[2, 3], 1, with, 0.0, &options).unwrap();
        // The rim is open at the end that does not slide on a plane: what the
        // turning does along that edge has no balance and has to be told.
        assert_eq!(found.one_sided > 1e-3, !with.is_empty());
        let list = found.found.iter();
        list.map(|m| (m.diameters, m.factor * one))
            .collect::<Vec<_>>()
    };
    let (turning, keeping) = (run(&following), run(&[]));
    for (i, n) in [2.0f64, 3.0].into_iter().enumerate() {
        assert_eq!((turning[i].0, keeping[i].0), (n as usize, n as usize));
        near("the turning pressure", turning[i].1, n * n - 1.0, 0.05);
        near("the kept direction", keeping[i].1, n * n, 0.05);
        let ratio = turning[i].1 / keeping[i].1;
        // The pressure acts half of the wall, a hundredth of the radius, outside of
        // the line both forms count with.
        near("the ratio of both", ratio, 1.0 - 1.0 / (n * n), 0.02);
    }
}
