// SPDX-License-Identifier: AGPL-3.0-or-later
//! Known answers of the last way: a ball and a box by count and volume, cuts
//! by chance within the guaranteed angles, and a slit closed by a ball.

use super::close::Closed;
use super::*;
use crate::predicates::{dihedral_range, volume6};
use crate::NodeOn;
use kangal_geom::geom::Frame;
use std::f64::consts::PI;

struct Ball;

impl Ball {
    const MIDDLE: DVec3 = DVec3::new(0.13, 0.21, 0.07);
    const RADIUS: f64 = 10.0;
}

impl Level for Ball {
    fn sign(&self, p: DVec3, tiny: f64) -> i8 {
        let f = Ball::RADIUS - p.distance(Ball::MIDDLE);
        if f.abs() <= tiny {
            return 0;
        }
        if f > 0.0 {
            1
        } else {
            -1
        }
    }
}

/// Inside or outside by chance, the same at every asking.
struct Chance;

impl Level for Chance {
    fn sign(&self, p: DVec3, _: f64) -> i8 {
        let x = p.dot(DVec3::new(12.9898, 78.233, 37.719)).sin() * 43758.5453;
        if x - x.floor() > 0.5 {
            1
        } else {
            -1
        }
    }
}

/// `n` cubes of side `h` with a corner in the origin.
fn mesh_of(level: &impl Level, h: f64, n: usize) -> Tets {
    let lattice = Lattice {
        low: DVec3::splat(-h * (n / 2) as f64),
        h,
        n: [n; 3],
    };
    let opts = MeshOptions::new(h);
    let cutting = Cutting::new(level, lattice, &opts).unwrap();
    cutting.elements(level, &opts).unwrap()
}

/// The smallest and largest angle; every element is the right way round and
/// the skin has no open edge.
fn sound(mesh: &Tets) -> [f64; 2] {
    let mut range = [180.0f64, 0.0];
    for t in &mesh.tets {
        let p = t.map(|v| mesh.points[v as usize]);
        assert!(volume6(p[0], p[1], p[2], p[3]) > 0.0);
        let (low, high) = dihedral_range(p);
        range = [range[0].min(low), range[1].max(high)];
    }
    let mut edges: HashMap<(u32, u32), usize> = HashMap::default();
    for s in mesh.skin() {
        for k in 0..3 {
            let (a, b) = (s.nodes[k], s.nodes[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    assert!(edges.values().all(|n| n % 2 == 0));
    range
}

#[test]
fn a_ball_has_the_known_count_and_volume() {
    let whole = 4.0 / 3.0 * PI * Ball::RADIUS.powi(3);
    for (h, n, tets, volume) in [(4.0, 8, 863.0, 3998.74), (2.0, 14, 6894.0, 4146.43)] {
        let mesh = mesh_of(&Ball, h, n);
        let [low, high] = sound(&mesh);
        assert!(low > 9.3 && high < 161.7, "{low} {high}");
        let count = mesh.tets.len() as f64;
        assert!((count / tets - 1.0).abs() < 0.03, "{count}");
        let off = mesh.volume() - volume;
        assert!(off.abs() < 1e-3 * whole, "{off}");
        assert_eq!(lumps(&mesh), 1);
    }
}

#[test]
fn cuts_by_chance_leave_no_flat_element() {
    let [low, high] = sound(&mesh_of(&Chance, 1.0, 6));
    // The sine an element between moved corners may have at the least.
    assert!(low > 9.2 && high < 170.8, "{low} {high}");
}

fn block(at: DVec3, size: DVec3) -> Solid {
    let frame = Frame {
        origin: at,
        ..Frame::WORLD
    };
    kangal_geom::primitive::make_box(&frame, size.x, size.y, size.z).unwrap()
}

fn why() -> MeshError {
    MeshError::Surface("for the test".into())
}

#[test]
fn a_box_keeps_its_faces_corners_and_most_of_its_edges() {
    let solid = block(DVec3::ZERO, DVec3::new(20.0, 14.0, 10.0));
    let how = InAnyCase {
        faces: (0..6).collect(),
        ..InAnyCase::default()
    };
    let made = run(&solid, &MeshOptions::new(2.0), &how, &why()).unwrap();
    // Its edges cut off it would lack 1.9 percent.
    let volume = crate::quality::volume(&made.mesh);
    assert!((volume / 2800.0 - 1.0).abs() < 5e-3, "{volume}");
    assert_eq!(made.mesh.side_sets.len(), 6);
    assert!(made.stats.min_dihedral > 8.9);
    let corners = made
        .node_on
        .iter()
        .filter(|o| matches!(o, NodeOn::Vertex(_)));
    assert_eq!(corners.count(), 8);
    let sides: usize = made.mesh.side_sets.values().map(Vec::len).sum();
    assert_eq!(sides, made.mesh.boundary_faces(0).len());
    assert!(made.stats.notes[0].starts_with(NOT_EXACT));
    assert!(made.stats.notes[0].contains("for the test"));
}

#[test]
fn a_wall_too_thin_for_the_elements_is_refused() {
    let solid = block(DVec3::ZERO, DVec3::new(40.0, 40.0, 0.5));
    let e = run(
        &solid,
        &MeshOptions::new(4.0),
        &InAnyCase::default(),
        &why(),
    );
    let e = e.unwrap_err();
    assert_eq!(e.failure().unwrap().stage, FailedIn::AnyCase, "{e}");
}

/// A block of 20 with a slot from above, `wide` and 10 deep.
fn slotted(wide: f64) -> Skin {
    let slot = DVec3::new(wide, 11.0, 22.0);
    let slot = block(DVec3::new(10.0 - wide / 2.0, 10.0, -1.0), slot);
    let whole = block(DVec3::ZERO, DVec3::splat(20.0));
    let cut = kangal_geom::boolean::subtract(&whole, &slot).unwrap();
    let shown = kangal_geom::tess::tessellate(cut.solid().unwrap());
    let of = |t: &kangal_geom::geom::Tri| (t.p, t.face);
    let (triangles, faces) = shown.tris.iter().map(of).unzip();
    Skin::new(triangles, faces).unwrap()
}

#[test]
fn a_ball_closes_what_it_does_not_fit_in() {
    let opts = MeshOptions::new(2.0);
    // Radius 2: the ball sinks 0.677 into a slot of 3.
    let skin = slotted(3.0);
    let closed = Closed::new(&skin, 4.0, &opts).unwrap();
    assert!(closed.fills(DVec3::new(10.0, 19.0, 10.0)));
    assert!(closed.fills(DVec3::new(10.0, 11.0, 10.0)));
    assert!(!closed.fills(DVec3::new(10.0, 19.85, 10.0)));
    // Nothing grows on a flat face.
    assert!(!closed.fills(DVec3::new(4.0, 20.01, 10.0)));
    assert_eq!(closed.sign(DVec3::new(4.0, 19.99, 10.0), 1e-9), 1);
    // It fits into one of 5, but not into the corners at the bottom.
    let skin = slotted(5.0);
    let closed = Closed::new(&skin, 4.0, &opts).unwrap();
    assert!(!closed.fills(DVec3::new(10.0, 15.0, 10.0)));
    assert!(closed.fills(DVec3::new(7.6, 10.1, 10.0)));
}

#[test]
fn the_distance_told_holds_for_the_whole_triangle() {
    let at = |z: f64, s: f64| [[-s, -s], [s, -s], [0.0, s]].map(|[x, y]| DVec3::new(x, y, z));
    let floor = Tree::new(vec![at(0.0, 50.0)]);
    let away = told::away(&[at(1.0, 3.0)], &floor, 0.5, 0.9, &MeshOptions::new(1.0));
    let away = away.unwrap();
    assert!((away.most - 1.0).abs() < 1e-12);
    assert!(away.within >= 1.0 && away.within < 1.3);
    assert_eq!((away.beyond, away.triangle), (1.0, 0));
}
