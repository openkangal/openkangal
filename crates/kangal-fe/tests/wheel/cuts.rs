// SPDX-License-Identifier: AGPL-3.0-or-later
//! The two cuts of a sector with other meshes: a ring against its closed
//! formula (docs/design/loaded-states.md, "Wheels").

use super::*;

const PIECES: usize = 12;

/// A piece of a ring 2 mm thick, 16 elements from the bore to the rim. On the
/// cuts `coarse` every other line of nodes is missing: there it has 8. The
/// nodes are moved outwards by up to `shift` on the low and the high cut. With
/// `bent` the middle nodes are moved on their own, so they leave the middle of
/// their edges a little.
fn ring(coarse: &[&str], shift: [f64; 2], bent: bool) -> Mesh {
    let (rows, steps) = (16, 4);
    let pitch = TAU / PIECES as f64;
    let mut grid = box_tet4(
        &linspace(BORE, RIM, rows),
        &linspace(0.0, pitch, steps),
        &linspace(0.0, 2.0, 2),
    );
    let thin = |step: usize| {
        let cut = [("low", 0), ("high", steps)];
        cut.iter()
            .any(|(name, at)| *at == step && coarse.contains(name))
    };
    let kept = |n: u32| {
        let (row, step) = (
            n as usize % (rows + 1),
            n as usize / (rows + 1) % (steps + 1),
        );
        n - u32::from(thin(step) && row % 2 == 1)
    };
    // An element that lost an edge is gone, the others close up.
    let tets = grid.blocks[0]
        .conn
        .chunks(4)
        .map(|t| [0, 1, 2, 3].map(|i| kept(t[i])));
    let whole = |t: &[u32; 4]| (1..4).all(|i| !t[..i].contains(&t[i]));
    grid.blocks[0].conn = tets.filter(whole).flatten().collect();
    grid.node_sets.clear();
    grid.side_sets.clear();
    let out_by = |p: &[f64; 3]| {
        let wave = (std::f64::consts::PI * (p[0] - BORE) / (RIM - BORE)).sin();
        let part = p[1] / pitch;
        p[0] + wave * (shift[0] * (1.0 - part) + shift[1] * part)
    };
    if !bent {
        grid.nodes.iter_mut().for_each(|p| p[0] = out_by(p));
    }
    let mut out = grid.to_tet10();
    let mut used: Vec<u32> = out.blocks[0].conn.clone();
    used.sort_unstable();
    used.dedup();
    for (name, axis, at) in [
        ("bore", 0, BORE),
        ("low", 1, 0.0),
        ("high", 1, pitch),
        ("foot", 2, 0.0),
    ] {
        let on = |n: &u32| (out.nodes[*n as usize][axis] - at).abs() < 1e-9;
        let own = used.iter().copied().filter(on).collect();
        out.node_sets.insert(name.to_string(), own);
    }
    for name in ["low", "high"] {
        let own = faces_on(&out, name);
        out.side_sets.insert(name.to_string(), own);
    }
    for p in &mut out.nodes {
        let r = if bent { out_by(p) } else { p[0] };
        let (s, c) = p[1].sin_cos();
        *p = [r * c, r * s, p[2]];
    }
    out
}

/// The von Mises stress of a turning thin ring at the radius `r`.
fn of_ring(r: f64, speed: f64) -> f64 {
    let (a, b, nu) = (BORE * BORE, RIM * RIM, STEEL.nu);
    let k = (3.0 + nu) / 8.0 * DENSITY * speed * speed;
    let far = a * b / (r * r);
    let radial = k * (a + b - far - r * r);
    let hoop = k * (a + b + far - (1.0 + 3.0 * nu) / (3.0 + nu) * r * r);
    (radial * radial - radial * hoop + hoop * hoop).sqrt()
}

/// The coarse cuts, how far the nodes on both are moved, and whether that bends
/// the edges. Cuts alike; one with half the elements of the other; and cuts of
/// which only the nodes at the bore and the rim meet, as in a mesh of a real
/// wheel. The coarse mesh on both cuts shows what is the error of the mesh.
const CUTS: [(&[&str], [f64; 2], bool); 12] = [
    (&[], [0.0, 0.0], false),
    (&["low", "high"], [0.0, 0.0], false),
    (&["low", "high"], [0.7, 0.7], false),
    (&["low", "high"], [0.7, 0.7], true),
    (&["high"], [0.0, 0.0], false),
    (&["low"], [0.0, 0.0], false),
    (&[], [0.0, 0.7], false),
    (&[], [0.0, 0.7], true),
    (&["high"], [0.0, 0.7], false),
    (&["high"], [0.0, 0.7], true),
    (&["low"], [0.0, 0.7], false),
    (&["low"], [0.0, 0.7], true),
];

/// The ring under `load`, held along the axis and around it, free to grow:
/// the displacements, and the stress as the case tells it.
fn on_ring(mesh: &Mesh, load: &LoadVector) -> (Vec<f64>, Vec<[f64; 6]>) {
    let mut problem = Problem::new(STEEL);
    problem.loads = load.to_loads();
    let foot = mesh.node_sets["foot"].iter();
    problem.slides.extend(foot.map(|&n| (n, [0.0, 0.0, 1.0])));
    for &n in &mesh.node_sets["bore"] {
        let [x, y, _] = mesh.nodes[n as usize].map(|x| x / BORE);
        problem.slides.push((n, [-y, x, 0.0]));
    }
    let [low, high] = sets();
    let sector = Sector {
        mesh,
        problem: &problem,
        springs: None,
        axis: axis(),
        count: PIECES,
        low: &low,
        high: &high,
    };
    let found = wheel_state(sector, &SolveOptions::default()).unwrap();
    let stress = sector_stress(&sector, &found.solution, &|| false).unwrap();
    (found.solution.displacement, stress)
}

/// How many nodes of the low cut the turn brings onto one of the high cut.
fn twins(mesh: &Mesh) -> usize {
    let polar = |cut: &str| -> Vec<[f64; 2]> {
        let nodes = mesh.node_sets[cut].iter().map(|&n| mesh.nodes[n as usize]);
        nodes.map(|p| [p[0].hypot(p[1]), p[2]]).collect()
    };
    let high = polar("high");
    let same = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
    let low = polar("low");
    low.iter()
        .filter(|a| high.iter().any(|b| same(a, b)))
        .count()
}

/// Every node of both cuts has the stress of the closed formula. It tells
/// nodes of one side that just follow the points under them (43 % off where
/// some of the finer side are left over), and the coarser side taken for the
/// finer one, as faces with bent edges are cut into four pieces (3.5 %).
#[test]
fn unlike_cuts_have_the_stress_of_a_ring() {
    let speed = 5000.0;
    let mut worst = 0.0f64;
    for (coarse, shift, bent) in CUTS {
        let mesh = ring(coarse, shift, bent);
        let pull = |x: [f64; 3]| [x[0], x[1], 0.0].map(|r| DENSITY * speed * speed * r);
        let load = body_force(&mesh, PerElement::One(1.0 / NEWTON), pull).unwrap();
        let got = von_mises(&on_ring(&mesh, &load).1);
        let off = ["low", "high"].map(|cut| {
            let off = mesh.node_sets[cut].iter().map(|&n| {
                let [x, y, _] = mesh.nodes[n as usize];
                (got[n as usize] / of_ring(x.hypot(y), speed) - 1.0).abs()
            });
            off.fold(0.0, f64::max)
        });
        println!(
            "stress, coarse {coarse:?}, moved {shift:?}, bent {bent}: {} and {} nodes, {} meet; low off by {:.2} %, high {:.2} %",
            mesh.node_sets["low"].len(),
            mesh.node_sets["high"].len(),
            twins(&mesh),
            100.0 * off[0],
            100.0 * off[1]
        );
        worst = worst.max(off[0]).max(off[1]);
    }
    assert!(worst < 0.03, "error: {worst}");
}

/// Warmed alike everywhere the ring grows without a stress of its own: the
/// tie passes a motion that is linear in the place exactly.
#[test]
fn unlike_cuts_let_a_warm_ring_grow_freely() {
    let strain = 1e-3;
    let pressed = STEEL.e * strain / (1.0 - 2.0 * STEEL.nu);
    let mut worst = [0.0f64; 2];
    for (coarse, shift, bent) in CUTS {
        let mesh = ring(coarse, shift, bent);
        let warm = vec![1.0; mesh.nodes.len()];
        let load = thermal_load(
            &mesh,
            PerElement::One(ThermalMaterial::isotropic(STEEL, strain)),
            Temperatures {
                at_nodes: &warm,
                reference: 0.0,
            },
        );
        let (moved, stress) = on_ring(&mesh, &load.unwrap());
        let mut used = mesh.blocks[0].conn.clone();
        used.sort_unstable();
        used.dedup();
        let (mut off, mut left) = (0.0f64, 0.0f64);
        for n in used.into_iter().map(|n| n as usize) {
            for k in 0..3 {
                off = off.max((moved[3 * n + k] - strain * mesh.nodes[n][k]).abs());
                left = left
                    .max((stress[n][k] - pressed).abs())
                    .max(stress[n][3 + k].abs());
            }
        }
        println!("warm, coarse {coarse:?}, moved {shift:?}, bent {bent}: off by {off:.1e} mm, {left:.1e} MPa");
        worst = [worst[0].max(off), worst[1].max(left)];
    }
    assert!(
        worst[0] < 1e-9 * RIM && worst[1] < 1e-6 * pressed,
        "error: {worst:?}"
    );
}

/// Displacements that no wheel has: the two cuts move apart. That is refused,
/// not averaged away.
#[test]
fn cuts_that_move_apart_are_refused() {
    let [low, high] = sets();
    let mesh = ring(&["high"], [0.0; 2], false);
    let problem = Problem::new(STEEL);
    let sector = Sector {
        mesh: &mesh,
        problem: &problem,
        springs: None,
        axis: axis(),
        count: PIECES,
        low: &low,
        high: &high,
    };
    let still = Solution {
        displacement: mesh
            .nodes
            .iter()
            .flat_map(|p| [1e-3 * p[0], 0.0, 0.0])
            .collect(),
        reaction: vec![0.0; 3 * mesh.nodes.len()],
    };
    let refused = sector_stress(&sector, &still, &|| false).unwrap_err();
    println!("{refused:?}");
    assert!(matches!(refused, LoadedError::CutsApart(part) if (part - 0.5).abs() < 1e-3));
}
