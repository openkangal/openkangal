// SPDX-License-Identifier: AGPL-3.0-or-later
//! The changes with the shape against central differences at three steps, and
//! against two closed forms (docs/design/adjoint.md, "Proof"): every solution
//! of a difference is made anew on moved nodes.

use super::*;
use crate::conditions::test_parts::{block, faces, node_near, ring, DENSITY, STEEL};
use crate::conditions::vector::{cross, dot, norm, sub};
use crate::conditions::{
    body_force, hydrostatic, pressure, rotation, thermal_load, traction, Axis, LoadVector,
    PerElement, Temperatures, ThermalMaterial, NEWTON,
};
use crate::{load_vector, solve_and, FeError, Material, Problem, SolveOptions};
use kangal_field::generate::{box_tet4, linspace};
use kangal_linsolve::{never, SolveError};
use std::f64::consts::FRAC_PI_4;

const EXPANSION: f64 = 1.2e-5;
const STEPS: [f64; 3] = [1e-3, 3e-4, 1e-4];

/// A body, what acts on it and what holds it.
struct Part {
    mesh: Mesh,
    material: Material,
    acting: Acting,
    /// K, everywhere and on top of it at each node (empty: nowhere).
    rise: f64,
    uneven: Vec<f64>,
    hold: fn(&Mesh, &mut Problem),
}

#[derive(Clone, Copy)]
enum Of {
    /// Times what brings the mean to the largest one: the number the slopes
    /// are of.
    Stress {
        largest: f64,
        mean: f64,
    },
    Motion(u32, [f64; 3]),
    Work,
}

/// MPa for each K that cannot expand.
fn held_back(m: Material) -> f64 {
    m.e / (1.0 - 2.0 * m.nu) * EXPANSION
}

impl Part {
    fn new(mesh: Mesh, hold: fn(&Mesh, &mut Problem)) -> Part {
        Part {
            mesh,
            material: STEEL,
            acting: Acting::default(),
            rise: 0.0,
            uneven: Vec::new(),
            hold,
        }
    }

    /// The same of a material that hardly changes its volume.
    fn of_rubber(mut self) -> Part {
        self.material.nu = 0.499;
        self
    }

    fn push(mut self, set: &str, push: Push) -> Part {
        let sides = faces(&self.mesh, set);
        self.acting.faces.push(FaceLoad { sides, push });
        self
    }

    fn warm(mut self, rise: f64) -> Part {
        self.rise = rise;
        self.acting.warming.even = held_back(self.material) * rise;
        self
    }

    fn warm_unevenly(mut self, rise: fn([f64; 3]) -> f64) -> Part {
        self.uneven = self.mesh.nodes.iter().map(|p| rise(*p)).collect();
        let held = held_back(self.material);
        self.acting.warming.at_nodes = self.uneven.iter().map(|t| held * t).collect();
        self
    }

    /// The loads by the functions the cases use.
    fn forces(&self, mesh: &Mesh) -> LoadVector {
        let field = self.acting.body;
        let one = PerElement::One(1.0 / NEWTON);
        let mut out = body_force(mesh, one, |x| field.value(x)).unwrap();
        for l in &self.acting.faces {
            let unit = traction(mesh, &l.sides, |_| [1.0, 0.0, 0.0]).unwrap();
            let area: f64 = unit.values().iter().sum();
            let more = match l.push {
                Push::Pressure(p) => pressure(mesh, &l.sides, |_| p),
                Push::Total(f) => pressure(mesh, &l.sides, |_| f / area),
                Push::Force(f) => traction(mesh, &l.sides, |_| f.map(|f| f / area)),
                Push::Liquid {
                    surface,
                    down,
                    weight,
                } => hydrostatic(mesh, &l.sides, surface, down, weight),
            };
            out.add(&more.unwrap(), 1.0).unwrap();
        }
        out
    }

    fn problem(&self, mesh: &Mesh) -> Problem {
        let mut out = Problem::new(self.material);
        out.loads = self.forces(mesh).to_loads();
        let mut at_nodes = vec![self.rise; mesh.nodes.len()];
        at_nodes
            .iter_mut()
            .zip(&self.uneven)
            .for_each(|(t, more)| *t += more);
        let temperatures = Temperatures {
            at_nodes: &at_nodes,
            reference: 0.0,
        };
        let material = PerElement::One(ThermalMaterial::isotropic(self.material, EXPANSION));
        let warm = thermal_load(mesh, material, temperatures).unwrap();
        out.loads.extend(warm.to_loads());
        (self.hold)(mesh, &mut out);
        out
    }

    fn state<'a>(&'a self, mesh: &'a Mesh, elastic: &'a [[f64; 6]; 6], u: &'a [f64]) -> State<'a> {
        State {
            mesh,
            elastic,
            round: None,
            acting: &self.acting,
            displacement: u,
        }
    }

    /// The result on the nodes `at`, from the beginning.
    fn value(&self, at: &Mesh, of: Of) -> f64 {
        let u = crate::solve(at, &self.problem(at)).unwrap().displacement;
        match of {
            Of::Motion(n, way) => (0..3).map(|k| u[3 * n as usize + k] * way[k]).sum(),
            Of::Work => {
                let f = self.forces(at);
                f.values().iter().zip(&u).map(|(f, u)| f * u).sum()
            }
            Of::Stress { largest, mean } => {
                let d = self.material.d_matrix();
                let now = smooth_stress(&self.state(at, &d, &u), largest, None, &never).unwrap();
                largest / mean * now.mean
            }
        }
    }

    /// The largest stress followed is this one, whatever the nodes say.
    fn stress(&self, largest: f64) -> Of {
        let u = crate::solve(&self.mesh, &self.problem(&self.mesh)).unwrap();
        let d = self.material.d_matrix();
        let state = self.state(&self.mesh, &d, &u.displacement);
        let mean = smooth_stress(&state, largest, None, &never).unwrap().mean;
        Of::Stress { largest, mean }
    }

    /// The change of the result with the place of every node.
    fn slopes(&self, of: Of) -> Vec<[f64; 3]> {
        let problem = self.problem(&self.mesh);
        let forces = self.forces(&self.mesh);
        let d = self.material.d_matrix();
        let mut explicit = vec![[0.0; 3]; self.mesh.nodes.len()];
        let mut follow = |u: &[f64]| {
            Ok::<Vec<f64>, FeError>(match of {
                Of::Motion(n, way) => {
                    let mut out = vec![0.0; u.len()];
                    out[3 * n as usize..][..3].copy_from_slice(&way);
                    out
                }
                Of::Work => forces.values().to_vec(),
                Of::Stress { largest, .. } => {
                    let state = self.state(&self.mesh, &d, u);
                    let s = smooth_stress(&state, largest, None, &never).unwrap();
                    explicit = s.by_place;
                    s.by_motion
                }
            })
        };
        let options = SolveOptions::default();
        let (s, w) = solve_and(&self.mesh, &problem, &options, &mut follow).unwrap();
        let state = self.state(&self.mesh, &d, &s.displacement);
        let mut out = by_place(&state, &w, Terms::Balance, &never).unwrap();
        if matches!(of, Of::Work) {
            explicit = by_place(&state, &s.displacement, Terms::Work, &never).unwrap();
        }
        for (a, b) in out.iter_mut().zip(explicit) {
            (0..3).for_each(|k| a[k] += b[k]);
        }
        out
    }

    /// `told` against the differences when the nodes go along `way`.
    #[track_caller]
    fn against(&self, of: Of, told: f64, way: &[[f64; 3]], within: f64) {
        for h in STEPS {
            let at = |h: f64| {
                let mut mesh = self.mesh.clone();
                for (p, w) in mesh.nodes.iter_mut().zip(way) {
                    (0..3).for_each(|k| p[k] += h * w[k]);
                }
                self.value(&mesh, of)
            };
            let seen = (at(h) - at(-h)) / (2.0 * h);
            // A larger step is off by its square.
            let room = (within + 2000.0 * h * h) * seen.abs();
            assert!((told - seen).abs() <= room, "{told} for {seen} at {h}");
        }
    }

    /// Of any movement of all nodes, inside too: nothing is left out.
    #[track_caller]
    fn check_nodes(&self, of: Of, within: f64) {
        let way: Vec<[f64; 3]> = (0..self.mesh.nodes.len())
            .map(|i| [7.0, 11.0, 13.0].map(|k| (k * i as f64).sin()))
            .collect();
        let slopes = self.slopes(of);
        let told = slopes.iter().zip(&way).map(|(s, w)| dot(*s, *w)).sum();
        self.against(of, told, &way, within);
    }

    /// The change when the surface `set` goes outward by 1 mm.
    fn outward(&self, of: Of, set: &str) -> f64 {
        let names = ["x0", "x1", "y0", "y1", "z0", "z1"];
        let sides = names.map(|n| faces(&self.mesh, n));
        let all: FaceSides = (0u32..).zip(sides).collect();
        let (pieces, raw) = on_skin(&self.mesh, self.slopes(of), &all, &[], &[], &never).unwrap();
        let own = names.iter().position(|n| *n == set).unwrap() as u32;
        let on = pieces.iter().zip(&raw).filter(|(p, _)| p.face == own);
        on.map(|(p, raw)| raw * norm(p.area)).sum()
    }
}

fn clamp(mesh: &Mesh, out: &mut Problem) {
    out.restrain_set(mesh, "x0", [true; 3], 0.0).unwrap();
}

/// A bar with everything on it that may act.
fn loaded_bar(across: usize, parabolic: bool) -> Part {
    let mesh = block([6.0, 2.0, 2.0], [3, across, 2], parabolic);
    loaded(Part::new(mesh, clamp))
}

fn loaded(part: Part) -> Part {
    let mut part = part
        .push("z1", Push::Pressure(5.0))
        .push("x1", Push::Force([3.0, -2.0, -40.0]))
        .push("y1", Push::Total(25.0))
        .push(
            "y0",
            Push::Liquid {
                surface: [0.0, 0.0, 3.0],
                down: [0.0, 0.0, -1.0],
                weight: 1.7,
            },
        )
        .warm(40.0);
    // About a line beside it, and its weight.
    let arm = |x: [f64; 3]| [0.0, 0.8 * (x[1] + 4.0), 0.8 * (x[2] - 1.0)];
    part.acting.body = BodyField::of(arm);
    part.acting.body.add(BodyField::of(|_| [0.0, 0.3, -1.1]));
    part
}

#[test]
fn every_result_of_a_bar_follows_its_nodes_under_every_load() {
    for parabolic in [true, false] {
        let part = loaded_bar(2, parabolic);
        let tip = node_near(&part.mesh, [6.0, 2.0, 2.0]);
        part.check_nodes(Of::Motion(tip, [0.6, 0.0, 0.8]), 1e-4);
        part.check_nodes(Of::Work, 1e-4);
        part.check_nodes(part.stress(300.0), 1e-4);
    }
}

/// Also where the elements share their change of volume.
#[test]
fn a_bar_that_keeps_its_volume_follows_its_nodes() {
    let mesh = block([6.0, 2.0, 2.0], [3, 2, 2], true);
    let part = loaded(Part::new(mesh, clamp).of_rubber());
    let part = part.warm_unevenly(|p| 3.0 * p[0] - 2.0 * p[1] * p[2]);
    let tip = node_near(&part.mesh, [6.0, 2.0, 2.0]);
    part.check_nodes(Of::Motion(tip, [0.6, 0.0, 0.8]), 2e-4);
    part.check_nodes(Of::Work, 2e-4);
    part.check_nodes(part.stress(300.0), 2e-4);
}

/// Raising a side takes the nodes inside along by the way `carry` has, and
/// that gives the same.
#[test]
fn a_side_of_a_bar_moves_as_a_whole() {
    let part = loaded_bar(1, true);
    // Laplace's equation has a linear way here.
    let way: Vec<[f64; 3]> = part.mesh.nodes.iter().map(top_way).collect();
    for of in [part.stress(300.0), Of::Work] {
        let told = part.outward(of, "z1");
        part.against(of, told, &way, 2e-3);
    }
}

fn top_way(p: &[f64; 3]) -> [f64; 3] {
    [0.0, 0.0, p[2] / 2.0]
}

/// The deflection of a cantilever goes with the third power of its height.
#[test]
fn a_cantilever_follows_beam_theory() {
    let mesh = block([80.0, 4.0, 8.0], [16, 1, 2], true);
    let end = node_near(&mesh, [80.0, 4.0, 8.0]);
    let part = Part::new(mesh, clamp).push("x1", Push::Force([0.0, 0.0, -50.0]));
    let of = Of::Motion(end, [0.0, 0.0, -1.0]);
    let down = part.value(&part.mesh, of);
    let beam = 50.0 * 80.0f64.powi(3) / (3.0 * STEEL.e * 4.0 * 8.0f64.powi(3) / 12.0);
    assert!((down / beam - 1.0).abs() < 0.03, "{down} for {beam}");
    let height = part.outward(of, "z1");
    let told = -3.0 * beam / 8.0;
    assert!((height / told - 1.0).abs() < 0.04, "{height} for {told}");
    // And with one over its width.
    let width = part.outward(of, "y1");
    let told = -beam / 4.0;
    assert!((width / told - 1.0).abs() < 0.04, "{width} for {told}");
}

/// Symmetry on both ends of a sector and below.
fn sector(mesh: &Mesh, out: &mut Problem) {
    out.restrain_set(mesh, "z0", [false, false, true], 0.0)
        .unwrap();
    for (set, angle) in [("y0", 0.0f64), ("y1", FRAC_PI_4)] {
        for &n in &mesh.node_sets[set] {
            out.slides.push((n, [-angle.sin(), angle.cos(), 0.0]));
        }
    }
}

const INNER: f64 = 20.0;
const OUTER: f64 = 60.0;
/// rad/s.
const SPEED: f64 = 2000.0;

fn disc() -> Part {
    let mesh = ring(&linspace(INNER, OUTER, 8), [0.0, FRAC_PI_4], 4, 3.0);
    let mut part = Part::new(mesh, sector);
    let turns = DENSITY * NEWTON * SPEED * SPEED;
    part.acting.body = BodyField::of(|x| [turns * x[0], turns * x[1], 0.0]);
    part
}

/// The load of the solver and the one followed are the same.
#[test]
fn a_spin_is_a_field_that_grows_evenly() {
    let part = disc();
    let axis = Axis::new([0.0; 3], [0.0, 0.0, 1.0]).unwrap();
    let density = PerElement::One(DENSITY);
    let own = rotation(&part.mesh, density, &axis, SPEED, 0.0).unwrap();
    let mut off = part.forces(&part.mesh);
    off.add(&own, -1.0).unwrap();
    let size = own.values().iter().fold(0.0f64, |a, v| a.max(v.abs()));
    assert!(off.values().iter().all(|v| v.abs() < 1e-9 * size));
    assert!(load_vector(&part.mesh, &part.problem(&part.mesh)).is_ok());
}

/// The bore of a thin disc widens by `a σ / E`, where the hoop stress there is
/// `(3 + ν) / 4 ρω² (b² + (1 - ν) / (3 + ν) a²)`.
#[test]
fn a_spinning_disc_follows_the_closed_form() {
    let part = disc();
    let of = Of::Motion(node_near(&part.mesh, [INNER, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    let turns = DENSITY * NEWTON * SPEED * SPEED * (3.0 + STEEL.nu) / 4.0;
    let rest = (1.0 - STEEL.nu) / (3.0 + STEEL.nu);
    let wide = INNER / STEEL.e * turns * (OUTER * OUTER + rest * INNER * INNER);
    let seen = part.value(&part.mesh, of);
    assert!((seen / wide - 1.0).abs() < 0.02, "{seen} for {wide}");
    let outer = part.outward(of, "x1");
    let told = INNER / STEEL.e * turns * 2.0 * OUTER;
    assert!((outer / told - 1.0).abs() < 0.03, "{outer} for {told}");
}

/// Warm and spinning, with curved elements: the rules of integration differ a
/// little there.
#[test]
fn a_warm_spinning_disc_follows_its_nodes() {
    let mut part = disc().warm(60.0).push("x0", Push::Pressure(30.0));
    part.mesh = ring(&linspace(INNER, OUTER, 3), [0.0, FRAC_PI_4], 2, 3.0);
    part.acting.faces[0].sides = faces(&part.mesh, "x0");
    let of = part.stress(400.0);
    part.check_nodes(of, 2e-3);
    let grow: Vec<[f64; 3]> = (part.mesh.nodes.iter())
        .map(|p| {
            let r = p[0].hypot(p[1]);
            let share = ((r - INNER) / (OUTER - INNER)).max(0.0);
            [share * p[0] / r, share * p[1] / r, 0.0]
        })
        .collect();
    let slopes = part.slopes(of);
    let told = slopes.iter().zip(&grow).map(|(s, w)| dot(*s, *w)).sum();
    part.against(of, told, &grow, 2e-3);
}

/// A quarter of a square plate with a round hole, pulled at one side.
fn plate(radius: f64) -> Mesh {
    let half = 20.0;
    let mut mesh = box_tet4(
        &[0.0, 0.08, 0.2, 0.4, 0.7, 1.0],
        &linspace(0.0, 1.0, 8),
        &[0.0, 2.0],
    )
    .to_tet10();
    mesh.map_nodes(|[s, t, z]| {
        let (sin, cos) = (t * 2.0 * FRAC_PI_4).sin_cos();
        let far = half / sin.max(cos);
        let r = radius + s * (far - radius);
        [r * cos, r * sin, z]
    });
    mesh
}

fn quarter(mesh: &Mesh, out: &mut Problem) {
    out.restrain_set(mesh, "y0", [false, true, false], 0.0)
        .unwrap();
    out.restrain_set(mesh, "y1", [true, false, false], 0.0)
        .unwrap();
    out.restrain_set(mesh, "z0", [false, false, true], 0.0)
        .unwrap();
}

/// The largest stress at the nodes, as a study shows it.
fn largest(part: &Part, mesh: &Mesh) -> f64 {
    let problem = part.problem(mesh);
    let solution = crate::solve(mesh, &problem).unwrap();
    let nodal = crate::recover(mesh, &problem, &solution).unwrap().nodal;
    nodal
        .iter()
        .map(crate::von_mises)
        .fold(0.0, kangal_field::larger)
}

/// The hole of a plate made larger, with the nodes where the drawing of the
/// larger one has them.
#[test]
fn the_stress_at_a_hole_follows_its_radius() {
    let mut part = Part::new(plate(5.0), quarter);
    let side: Vec<_> = (faces(&part.mesh, "x1").into_iter())
        .filter(|&(e, f)| {
            let c = part.mesh.blocks[0].element(e as usize);
            let on = |k: &usize| part.mesh.nodes[c[*k] as usize][0] > 20.0 - 1e-9;
            kangal_field::TET_FACES[f as usize].iter().all(on)
        })
        .collect();
    part.acting.faces.push(FaceLoad {
        sides: side,
        push: Push::Pressure(-100.0),
    });
    let of = part.stress(largest(&part, &part.mesh));
    let Of::Stress { largest: top, mean } = of else {
        panic!("a stress");
    };
    assert!(mean > 0.85 * top, "{mean} of {top}");
    let larger = plate(6.0);
    // Its nodes lie on straight ways of the radius.
    let way: Vec<[f64; 3]> = (larger.nodes.iter())
        .zip(&part.mesh.nodes)
        .map(|(a, b)| sub(*a, *b))
        .collect();
    let slopes = part.slopes(of);
    let told: f64 = slopes.iter().zip(&way).map(|(s, w)| dot(*s, *w)).sum();
    part.against(of, told, &way, 2e-3);
    // The largest stress itself, not the mean behind it, grows as much.
    let [more, less] = [0.02, -0.02].map(|h| {
        let mut mesh = part.mesh.clone();
        for (p, w) in mesh.nodes.iter_mut().zip(&way) {
            (0..3).for_each(|k| p[k] += h * w[k]);
        }
        largest(&part, &mesh)
    });
    let itself = (more - less) / 0.04;
    assert!((told / itself - 1.0).abs() < 0.03, "{told} for {itself}");
    // Read on the skin: the wall of the hole goes in, out of the plate's hole.
    let skin = -part.outward(of, "x0");
    assert!((skin / told - 1.0).abs() < 0.1, "{skin} for {told}");
}

/// A node on an edge goes with both sides.
#[test]
fn an_edge_shares_its_change_between_its_sides() {
    let mesh = block([2.0, 1.0, 1.0], [2, 1, 1], false);
    let names = ["x0", "x1", "y0", "y1", "z0", "z1"];
    let all: FaceSides = (0u32..).zip(names.map(|n| faces(&mesh, n))).collect();
    // The volume: a third of the area vectors at each node.
    let mut by_place = vec![[0.0; 3]; mesh.nodes.len()];
    for &(e, f) in all.values().flatten() {
        let c = mesh.blocks[0].element(e as usize);
        let t = kangal_field::TET_FACES[f as usize].map(|k| c[k] as usize);
        let [a, b, d] = t.map(|n| mesh.nodes[n]);
        let area = cross(sub(b, a), sub(d, a));
        for n in t {
            (0..3).for_each(|k| by_place[n][k] += area[k] / 6.0);
        }
    }
    let (pieces, raw) = on_skin(&mesh, by_place.clone(), &all, &[], &[], &never).unwrap();
    for (name, area) in [("x1", 1.0), ("y0", 2.0), ("z1", 2.0)] {
        let own = names.iter().position(|n| *n == name).unwrap() as u32;
        let on = pieces.iter().zip(&raw).filter(|(p, _)| p.face == own);
        let grown: f64 = on.map(|(p, raw)| raw * norm(p.area)).sum();
        assert!((grown - area).abs() < 1e-3, "{name}: {grown}");
    }
    // A held face has none; the others keep theirs up to its rim.
    let (pieces, held) = on_skin(&mesh, by_place, &all, &[1], &[], &never).unwrap();
    for ((p, a), b) in pieces.iter().zip(held).zip(raw) {
        assert_eq!(a, if p.face == 1 { 0.0 } else { b });
    }
}

/// Lists of another mesh are refused, and a stop is heard.
#[test]
fn what_is_not_of_the_mesh_is_refused() {
    let mesh = block([2.0, 1.0, 1.0], [2, 1, 1], false);
    let names = ["x0", "x1", "y0", "y1", "z0", "z1"];
    let all: FaceSides = (0u32..).zip(names.map(|n| faces(&mesh, n))).collect();
    let count = mesh.nodes.len();
    let ones = vec![[1.0; 3]; count];
    let refused = |by: &[[f64; 3]], all: &FaceSides, still: &[u32]| {
        on_skin(&mesh, by.to_vec(), all, &[], still, &never).is_err()
    };
    assert!(!refused(&ones, &all, &[0]));
    assert!(refused(&ones[1..], &all, &[]));
    assert!(refused(&ones, &all, &[count as u32]));
    let mut odd = all.clone();
    odd.entry(0).or_default().push((9999, 0));
    assert!(refused(&ones, &odd, &[]));
    odd.insert(0, vec![(0, 4)]);
    assert!(refused(&ones, &odd, &[]));
    let stopped = on_skin(&mesh, ones, &all, &[], &[], &|| true);
    assert!(matches!(
        stopped,
        Err(ConditionError::Fe(FeError::Solve(SolveError::Stopped)))
    ));
}

/// Warmer at one end: as a study of heat gives it.
#[test]
fn an_uneven_warming_follows_nodes_and_temperatures() {
    let warm = |p: [f64; 3]| 40.0 + 25.0 * (0.7 * p[0] + p[1] * p[2]).sin();
    let mut part = loaded_bar(2, true).warm_unevenly(warm);
    let tip = node_near(&part.mesh, [6.0, 2.0, 2.0]);
    let motion = Of::Motion(tip, [0.6, 0.0, 0.8]);
    part.check_nodes(motion, 1e-4);
    part.check_nodes(part.stress(300.0), 1e-4);

    // With the nodes held and the temperatures changed.
    let d = STEEL.d_matrix();
    let problem = part.problem(&part.mesh);
    let mut follow = |u: &[f64]| {
        let mut out = vec![0.0; u.len()];
        out[3 * tip as usize..][..3].copy_from_slice(&[0.6, 0.0, 0.8]);
        Ok::<Vec<f64>, FeError>(out)
    };
    let options = SolveOptions::default();
    let (s, w) = solve_and(&part.mesh, &problem, &options, &mut follow).unwrap();
    let state = part.state(&part.mesh, &d, &s.displacement);
    let slopes = by_warming(&state, &w, &never).unwrap();
    let way: Vec<f64> = (0..slopes.len()).map(|i| (5.0 * i as f64).sin()).collect();
    let told: f64 = slopes.iter().zip(&way).map(|(s, w)| s * w).sum::<f64>() * held_back(STEEL);
    // It is linear, so one step does.
    let before = part.value(&part.mesh, motion);
    part.uneven.iter_mut().zip(&way).for_each(|(t, w)| *t += w);
    let seen = part.value(&part.mesh, motion) - before;
    assert!((told / seen - 1.0).abs() < 1e-6, "{told} for {seen}");
}

/// t/mm³.
const TONNES: f64 = 7.85e-9;

fn tones(mesh: &Mesh) -> Vec<crate::Vibration> {
    let mut problem = Problem::new(STEEL);
    clamp(mesh, &mut problem);
    let found = crate::modes(mesh, &problem, TONNES, 4, &SolveOptions::default());
    found.unwrap().modes
}

/// The frequency of a bar goes with its height and the square of its length;
/// a square one has two modes at once, whose mean has a slope.
#[test]
fn a_frequency_follows_the_nodes_and_beam_theory() {
    for (thick, count) in [(3.0, 1), (2.0, 2)] {
        let part = Part::new(block([40.0, thick, 2.0], [8, 1, 1], true), clamp);
        let hertz = |mesh: &Mesh| {
            let sum: f64 = tones(mesh)[..count].iter().map(|m| m.omega2).sum();
            (sum / count as f64).sqrt() / std::f64::consts::TAU
        };
        let modes = tones(&part.mesh);
        let d = STEEL.d_matrix();
        let (value, slopes) = frequency(&part.mesh, &d, TONNES, &modes[..count], &never).unwrap();
        assert!((value / hertz(&part.mesh) - 1.0).abs() < 1e-9);
        let way: Vec<[f64; 3]> = (0..slopes.len())
            .map(|i| [7.0, 11.0, 13.0].map(|k| (k * i as f64).sin()))
            .collect();
        let told: f64 = slopes.iter().zip(&way).map(|(s, w)| dot(*s, *w)).sum();
        for h in STEPS {
            let at = |h: f64| {
                let mut mesh = part.mesh.clone();
                for (p, w) in mesh.nodes.iter_mut().zip(&way) {
                    (0..3).for_each(|k| p[k] += h * w[k]);
                }
                hertz(&mesh)
            };
            let seen = (at(h) - at(-h)) / (2.0 * h);
            assert!((told / seen - 1.0).abs() < 1e-3, "{told} for {seen} at {h}");
        }
        // A bar all of whose nodes are drawn out along it.
        let beam = 1.8751f64.powi(2) / std::f64::consts::TAU / 1600.0
            * (STEEL.e * 4.0 / 12.0 / TONNES).sqrt();
        let longer: f64 = slopes
            .iter()
            .zip(&part.mesh.nodes)
            .map(|(s, p)| s[0] * p[0])
            .sum();
        assert!(
            (longer / (-2.0 * beam) - 1.0).abs() < 0.04,
            "{longer} for {beam}"
        );
    }
}

#[path = "bent_tests.rs"]
mod bent;

#[path = "more_tests.rs"]
mod more;
