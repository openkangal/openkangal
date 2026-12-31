// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stress of a region, the force on a support and the load factor of
//! buckling against central differences on moved nodes
//! (docs/design/adjoint.md, "Proof"), and the mesh that goes along with its
//! surface.

use super::*;
use crate::geometric::Prestress;
use crate::loaded::{buckling, BucklingRequest, Subject};

/// The nodes of `mesh` pushed by `h` along `way`.
fn pushed(mesh: &Mesh, way: &[[f64; 3]], h: f64) -> Mesh {
    let mut out = mesh.clone();
    for (p, w) in out.nodes.iter_mut().zip(way) {
        (0..3).for_each(|k| p[k] += h * w[k]);
    }
    out
}

/// Any movement of all nodes.
fn any_way(mesh: &Mesh) -> Vec<[f64; 3]> {
    (0..mesh.nodes.len())
        .map(|i| [7.0, 11.0, 13.0].map(|k| (k * i as f64).sin()))
        .collect()
}

#[track_caller]
fn against(mesh: &Mesh, slopes: &[[f64; 3]], value: impl Fn(&Mesh) -> f64, within: f64) {
    let way = any_way(mesh);
    let told: f64 = slopes.iter().zip(&way).map(|(s, w)| dot(*s, *w)).sum();
    for h in STEPS {
        let at = |h: f64| value(&pushed(mesh, &way, h));
        let seen = (at(h) - at(-h)) / (2.0 * h);
        let room = (within + 4000.0 * h * h) * seen.abs();
        assert!((told - seen).abs() <= room, "{told} for {seen} at {h}");
    }
}

fn sum(a: &mut [[f64; 3]], b: &[[f64; 3]], times: f64) {
    for (a, b) in a.iter_mut().zip(b) {
        (0..3).for_each(|k| a[k] += times * b[k]);
    }
}

#[test]
fn the_stress_of_a_region_follows_the_nodes() {
    let part = loaded_bar(2, true);
    let within = Some(Within {
        middle: [3.5, 1.0, 2.0],
        radius: 2.5,
    });
    let d = STEEL.d_matrix();
    let smooth = |mesh: &Mesh, u: &[f64]| {
        smooth_stress(&part.state(mesh, &d, u), 300.0, within, &never).unwrap()
    };
    let mut own = None;
    let mut then = |u: &[f64]| {
        let s = own.insert(smooth(&part.mesh, u));
        Ok::<_, FeError>(s.by_motion.clone())
    };
    let options = SolveOptions::default();
    let problem = part.problem(&part.mesh);
    let (s, w) = solve_and(&part.mesh, &problem, &options, &mut then).unwrap();
    let own = own.unwrap();
    let state = part.state(&part.mesh, &d, &s.displacement);
    let mut slopes = by_place(&state, &w, Terms::Balance, &never).unwrap();
    sum(&mut slopes, &own.by_place, 1.0);
    let value = |mesh: &Mesh| {
        let u = crate::solve(mesh, &part.problem(mesh))
            .unwrap()
            .displacement;
        300.0 / own.mean * smooth(mesh, &u).mean
    };
    against(&part.mesh, &slopes, value, 1e-4);
    // Of the root, where most of the stress is, nothing is left in it.
    let everywhere = smooth_stress(&state, 300.0, None, &never).unwrap().mean;
    assert!(own.mean < 0.8 * everywhere, "{} {everywhere}", own.mean);
}

/// A bar held at both ends: how much of the loads goes to one of them.
#[test]
fn the_force_on_a_support_follows_the_nodes() {
    let mut part = loaded_bar(2, true);
    part.hold = |mesh, out| {
        clamp(mesh, out);
        out.restrain_set(mesh, "x1", [false, true, true], 0.0)
            .unwrap();
    };
    let way = [0.0, 0.6, 0.8];
    let d = STEEL.d_matrix();
    let mut z = vec![0.0; 3 * part.mesh.nodes.len()];
    for &n in &part.mesh.node_sets["x1"] {
        (1..3).for_each(|k| z[3 * n as usize + k] = way[k]);
    }
    let pull = forces_of(&part.mesh, &d, &z, &never).unwrap();
    let mut then = |_: &[f64]| Ok::<_, FeError>(pull.iter().map(|v| -v).collect());
    let options = SolveOptions::default();
    let problem = part.problem(&part.mesh);
    let (s, w) = solve_and(&part.mesh, &problem, &options, &mut then).unwrap();
    let whole: Vec<f64> = z.iter().zip(&w).map(|(z, w)| z + w).collect();
    let state = part.state(&part.mesh, &d, &s.displacement);
    let mut slopes = by_place(&state, &whole, Terms::Balance, &never).unwrap();
    slopes.iter_mut().for_each(|s| *s = s.map(|v| -v));
    let value = |mesh: &Mesh| {
        let own = crate::solve(mesh, &part.problem(mesh)).unwrap();
        let on = &mesh.node_sets["x1"];
        let one = |n: &u32| -> f64 {
            (1..3)
                .map(|k| way[k] * own.reaction[3 * *n as usize + k])
                .sum()
        };
        on.iter().map(one).sum()
    };
    against(&part.mesh, &slopes, value, 1e-4);
}

/// A flat strut under pressure and warmth.
fn strut(of: fn(Part) -> Part) -> Part {
    let mesh = block([30.0, 3.0, 2.0], [6, 1, 1], true);
    of(Part::new(mesh, clamp))
        .push("x1", Push::Force([-40.0, 3.0, 1.0]))
        .push("z1", Push::Pressure(0.4))
        .warm(15.0)
}

/// The load factor of `part` with its slopes, held against moved nodes.
fn followed_factor(part: &Part) -> (f64, Vec<[f64; 3]>) {
    let d = part.material.d_matrix();
    let first = |mesh: &Mesh, u: &[f64]| {
        let state = [Prestress {
            displacement: u.to_vec(),
            free_strain: EXPANSION * part.rise,
            ..Prestress::default()
        }];
        let request = BucklingRequest {
            growing: &state,
            positive: 1,
            ..BucklingRequest::default()
        };
        let problem = part.problem(mesh);
        let subject = Subject::One {
            mesh,
            problem: &problem,
        };
        let found = buckling(subject, &request, &SolveOptions::default()).unwrap();
        found.modes[0].clone()
    };
    let mut own = None;
    let mut then = |u: &[f64]| {
        let mode = first(&part.mesh, u);
        let state = part.state(&part.mesh, &d, u);
        let by = load_factor(&state, mode.factor, &mode.shape, &never).unwrap();
        Ok::<_, FeError>(own.insert((mode.factor, by)).1.by_motion.clone())
    };
    let options = SolveOptions::default();
    let problem = part.problem(&part.mesh);
    let (s, w) = solve_and(&part.mesh, &problem, &options, &mut then).unwrap();
    let (factor, by) = own.unwrap();
    let state = part.state(&part.mesh, &d, &s.displacement);
    let mut slopes = by_place(&state, &w, Terms::Balance, &never).unwrap();
    sum(&mut slopes, &by.by_place, 1.0);
    let value = |mesh: &Mesh| {
        let u = crate::solve(mesh, &part.problem(mesh))
            .unwrap()
            .displacement;
        first(mesh, &u).factor
    };
    assert!((value(&part.mesh) / factor - 1.0).abs() < 1e-9);
    against(&part.mesh, &slopes, value, 2e-3);
    (factor, slopes)
}

/// With one change of volume in each element.
#[test]
fn a_load_factor_of_rubber_follows_the_nodes() {
    followed_factor(&strut(Part::of_rubber));
}

/// It bends out the thin way.
#[test]
fn a_load_factor_follows_the_nodes() {
    let part = strut(|p| p);
    let (factor, slopes) = followed_factor(&part);
    // Euler: with the third power of its thin side.
    let all: FaceSides = [(0, faces(&part.mesh, "z1"))].into();
    let (pieces, raw) = on_skin(&part.mesh, slopes, &all, &[], &[], &never).unwrap();
    let whole: f64 = pieces.iter().zip(raw).map(|(p, r)| r * norm(p.area)).sum();
    let told = whole * 2.0 / factor;
    assert!((2.4..3.2).contains(&told), "{told}");
}

/// The mesh of a hole that grows: its wall where it is told, its middle nodes in
/// the middle, no element spoilt, and as much volume gone as the wall says.
#[test]
fn a_mesh_goes_along_with_its_surface() {
    let mesh = plate(5.0);
    let names = ["x0", "x1", "y0", "y1", "z0", "z1"];
    let all: FaceSides = (0u32..).zip(names.map(|n| faces(&mesh, n))).collect();
    let nothing = vec![[0.0; 3]; mesh.nodes.len()];
    let corners = on_corners(&mesh, nothing.clone(), &all, &[], &never).unwrap();
    let mut given = nothing;
    let mut free = vec![left_free(&[]); mesh.nodes.len()];
    let mut normals: std::collections::BTreeMap<u32, Vec<[f64; 3]>> = Default::default();
    let mut gone = 0.0;
    for c in &corners {
        normals.entry(c.node).or_default().push(c.normal);
        if c.faces == [0] {
            // The hole becomes wider by 1.
            given[c.node as usize] = c.way.map(|v| -v);
            gone += c.area;
        }
    }
    for (n, all) in normals {
        free[n as usize] = left_free(&all);
    }
    let moved = moved_mesh(&mesh, &given, &free, &never).unwrap();
    let radius = |mesh: &Mesh, n: u32| mesh.nodes[n as usize][0].hypot(mesh.nodes[n as usize][1]);
    for c in corners.iter().filter(|c| c.faces == [0]) {
        assert!((radius(&moved, c.node) - 6.0).abs() < 0.02);
    }
    assert!(least_volume_kept(&moved, &mesh).unwrap() > 0.3);
    let volume = |mesh: &Mesh| -> f64 {
        let part = Part::new(mesh.clone(), quarter);
        let field = BodyField::of(|_| [1.0, 0.0, 0.0]);
        let body = body_force(&part.mesh, PerElement::One(1.0 / NEWTON), |x| {
            field.value(x)
        });
        body.unwrap().values().iter().sum()
    };
    let lost = volume(&mesh) - volume(&moved);
    // A quarter of a ring from 5 to 6, 2 thick.
    let ring = FRAC_PI_4 * 11.0 * 2.0;
    assert!((lost / ring - 1.0).abs() < 0.01, "{lost} for {ring}");
    assert!(
        (gone / (FRAC_PI_4 * 10.0 * 2.0) - 1.0).abs() < 0.01,
        "{gone}"
    );
}
