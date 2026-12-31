// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closed forms the engine is measured against, each with its source, and
//! the plain meshes that go with them. Design: `docs/design/sound.md`.

use crate::Medium;
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::vec3::V3;
use kangal_field::{Mesh, TET_FACES};
use kangal_linsolve::c64;
use std::f64::consts::{PI, TAU};

/// A box from the origin with cells of about `size`; its sides are named
/// `x0`, `x1`, `y0` and so on.
pub fn boxed(sides: V3, size: f64) -> Mesh {
    let along = |l: f64| linspace(0.0, l, (l / size).round().max(1.0) as usize);
    let [x, y, z] = sides.map(along);
    box_with_sides(&x, &y, &z)
}

/// The same with the given planes of nodes.
pub fn box_with_sides(x: &[f64], y: &[f64], z: &[f64]) -> Mesh {
    let mut mesh = box_tet4(x, y, z);
    mesh.side_sets.clear();
    let faces = mesh.boundary_faces(0);
    let planes = [x, y, z].map(|p| [p[0], p[p.len() - 1]]);
    for (axis, ends) in planes.iter().enumerate() {
        for (side, at) in ends.iter().enumerate() {
            let own = on_plane(&mesh, &faces, axis, *at);
            let name = format!("{}{side}", ["x", "y", "z"][axis]);
            mesh.side_sets.insert(name, own);
        }
    }
    mesh
}

/// A chamber between two pipes along x, wider than they are along y only:
/// `along` are the four places where a piece begins or ends, `up` the height
/// of the pipes and of the chamber, `deep` the depth of all. The ends are
/// named `inlet` and `outlet`.
pub fn chamber(along: [f64; 4], up: [f64; 2], deep: f64, size: f64) -> Mesh {
    let join = |ends: &[f64]| {
        let mut out = vec![ends[0]];
        for w in ends.windows(2) {
            let cells = ((w[1] - w[0]) / size).round().max(1.0) as usize;
            out.extend(&linspace(w[0], w[1], cells)[1..]);
        }
        out
    };
    let mut mesh = box_tet4(
        &join(&along),
        &join(&[0.0, up[0], up[1]]),
        &join(&[0.0, deep]),
    );
    let nodes = &mesh.nodes;
    let inside = |c: &&[u32]| {
        let mean = |k: usize| 0.25 * c.iter().map(|n| nodes[*n as usize][k]).sum::<f64>();
        mean(1) < up[0] || (along[1]..along[2]).contains(&mean(0))
    };
    let kept: Vec<&[u32]> = mesh.blocks[0].conn.chunks_exact(4).filter(inside).collect();
    // Only nodes of what is kept.
    let mut number = vec![u32::MAX; nodes.len()];
    let mut places = Vec::new();
    let mut conn = Vec::with_capacity(4 * kept.len());
    for n in kept.into_iter().flatten() {
        let own = &mut number[*n as usize];
        if *own == u32::MAX {
            *own = places.len() as u32;
            places.push(nodes[*n as usize]);
        }
        conn.push(*own);
    }
    mesh.nodes = places;
    mesh.blocks[0].conn = conn;
    mesh.node_sets.clear();
    mesh.element_sets.clear();
    mesh.side_sets.clear();
    let faces = mesh.boundary_faces(0);
    for (name, x) in [("inlet", along[0]), ("outlet", along[3])] {
        let own = on_plane(&mesh, &faces, 0, x);
        mesh.side_sets.insert(name.into(), own);
    }
    mesh
}

/// Those of `faces` that lie where coordinate `axis` is `at`.
fn on_plane(mesh: &Mesh, faces: &[(usize, usize)], axis: usize, at: f64) -> Vec<(u32, u8)> {
    let on = |(e, f): &&(usize, usize)| {
        let c = mesh.blocks[0].element(*e);
        TET_FACES[*f].iter().all(|i| {
            let x = mesh.nodes[c[*i] as usize][axis];
            (x - at).abs() <= 1e-9 * (1.0 + at.abs())
        })
    };
    let own = faces.iter().filter(on);
    own.map(|(e, f)| (*e as u32, *f as u8)).collect()
}

/// The `count` lowest resonances of a box with rigid walls,
/// `c/2 sqrt((l/a)² + (m/b)² + (n/d)²)` (P. M. Morse and K. U. Ingard,
/// Theoretical Acoustics, 1968, section 9.5).
pub fn box_resonances(sides: V3, speed: f64, count: usize) -> Vec<f64> {
    let most = count + 1;
    let mut all = Vec::new();
    for l in 0..=most {
        for m in 0..=most {
            for n in 0..=most {
                let of = |i: usize, a: f64| (i as f64 / a).powi(2);
                let sum = of(l, sides[0]) + of(m, sides[1]) + of(n, sides[2]);
                all.push(0.5 * speed * sum.sqrt());
            }
        }
    }
    all.sort_by(f64::total_cmp);
    all[1..=count].to_vec()
}

/// What closes the ends of a pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    /// Both closed or both open.
    Alike,
    OneOpen,
}

/// Resonance number `n`, from 1, of a narrow pipe: whole numbers of half
/// waves, or odd numbers of quarter waves. An open end is taken as a pressure
/// of zero there, without the piece of air before the mouth.
pub fn pipe_resonance(length: f64, speed: f64, ends: Ends, n: usize) -> f64 {
    let n = n as f64;
    match ends {
        Ends::Alike => 0.5 * n * speed / length,
        Ends::OneOpen => 0.25 * (2.0 * n - 1.0) * speed / length,
    }
}

/// The transmission loss of a chamber of this `length` between two equal
/// pipes, `10 lg(1 + (m - 1/m)²/4 sin² k l)` with the ratio `m` of the areas
/// (M. L. Munjal, Acoustics of Ducts and Mufflers, 1987, section 2.8), dB.
pub fn chamber_loss(ratio: f64, length: f64, wave: f64) -> f64 {
    let step = 0.5 * (ratio - 1.0 / ratio) * (wave * length).sin();
    10.0 * (1.0 + step * step).log10()
}

/// Pressure over velocity on the skin of a ball that breathes in the open,
/// `rho c j ka / (1 + j ka)`, in units of `rho c` (P. M. Morse and K. U.
/// Ingard, Theoretical Acoustics, 1968, section 7.2).
pub fn breathing_ball(ka: f64) -> c64 {
    c64::new(0.0, ka) / c64::new(1.0, ka)
}

/// The same at the pole of a ball that swings to and fro as a whole:
/// `j ka (1 + j ka) / (2 + 2 j ka - (ka)²)`; elsewhere it goes with the
/// cosine of the angle from the pole.
pub fn swinging_ball(ka: f64) -> c64 {
    c64::new(0.0, ka) * c64::new(1.0, ka) / c64::new(2.0 - ka * ka, 2.0 * ka)
}

/// The size of the pressure on the axis of a round piston in a wall, at the
/// distance `z`: `2 |sin(k/2 (sqrt(z² + a²) - z))|`, in units of `rho c v`
/// (section 7.4 there).
pub fn on_axis(wave: f64, radius: f64, z: f64) -> f64 {
    2.0 * (0.5 * wave * (z.hypot(radius) - z)).sin().abs()
}

/// A rigid plate on a spring at the end of a column of fluid.
#[derive(Clone, Copy, Debug)]
pub struct Column {
    pub stiffness: f64,
    pub mass: f64,
    pub area: f64,
    pub length: f64,
    /// The pressure is zero at the other end; else it is closed.
    pub open: bool,
}

/// Mode number `n`, from 0, of such a plate: the zeros of
/// `k - w² m - A rho c w tan(w l / c)` with an open end and of
/// `k - w² m + A rho c w cot(w l / c)` with a closed one, from the plane wave
/// in the column. Both fall between two poles of the last term, so there is
/// one zero in each piece.
pub fn piston_on_column(column: &Column, medium: &Medium, n: usize) -> f64 {
    let left = |w: f64| {
        let (sin, cos) = (w * column.length / medium.speed).sin_cos();
        let by = column.area * medium.impedance() * w;
        let own = column.stiffness - w * w * column.mass;
        // Times the sine or the cosine, whose sign is that of the piece.
        if column.open {
            own * cos - by * sin
        } else {
            own * sin + by * cos
        }
    };
    let quarter = 0.5 * PI * medium.speed / column.length;
    let n = n as f64;
    let (mut low, mut high) = if column.open {
        (
            (2.0 * n - 1.0).max(0.0) * quarter,
            (2.0 * n + 1.0) * quarter,
        )
    } else {
        (2.0 * n * quarter, 2.0 * (n + 1.0) * quarter)
    };
    // Just inside the piece, away from the zeros at its ends.
    let inset = 1e-9 * quarter;
    (low, high) = (low + inset, high - inset);
    let sign = left(low) > 0.0;
    for _ in 0..200 {
        let middle = 0.5 * (low + high);
        if (left(middle) > 0.0) == sign {
            low = middle;
        } else {
            high = middle;
        }
    }
    0.5 * (low + high) / TAU
}

/// Sloshing number `n`, from 1, of a liquid in a basin with rigid upright
/// walls: `w² = g k tanh(k h)` with `k = n pi / l` (H. Lamb, Hydrodynamics,
/// 1932, section 257).
pub fn sloshing(length: f64, depth: f64, gravity: f64, n: usize) -> f64 {
    let k = n as f64 * PI / length;
    (gravity * k * (k * depth).tanh()).sqrt() / TAU
}
