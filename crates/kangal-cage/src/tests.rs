// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin against answers known without this code (docs/design/cage.md §6).

use crate::cage::{Cage, CageError, ENDLESS};
use crate::mesh::{Mesh, Names};
use crate::skin::skin;
use crate::start::{ball, block, outline, tube};
use crate::through::{on_skin, pull, through_points};
use glam::{DVec2, DVec3};
use kangal_geom::surface::Surface;

fn cube() -> Cage {
    block(DVec3::ZERO, DVec3::splat(2.0), [1; 3]).unwrap()
}

/// The point of the cage at a place.
fn at(cage: &Cage, p: [f64; 3]) -> u32 {
    let p = DVec3::from_array(p);
    let k = cage.points.iter().position(|q| q.distance(p) < 1e-9);
    k.expect("a point there") as u32
}

fn refined(cage: &Cage, times: usize) -> Mesh {
    let mut names = Names::default();
    let mut mesh = Mesh::of(cage, &mut names);
    for _ in 0..times {
        mesh = mesh.refined(&mut names);
    }
    mesh
}

/// By hand: (9 + 4 - 1) / 24 of the corner.
#[test]
fn the_skin_of_a_cube_at_its_corners() {
    let cage = cube();
    let k = at(&cage, [1.0; 3]) as usize;
    let half = on_skin(&cage).unwrap()[k];
    assert!(half.distance(DVec3::splat(0.5)) < 1e-12, "{half}");
    for (times, x) in [(3, 0.50154), (4, 0.50026), (5, 0.50004)] {
        let p = refined(&cage, times).points[k];
        assert!(p.distance(DVec3::splat(x)) < 1e-5 * 2.0, "{times}: {p}");
    }
}

#[test]
fn the_volume_within_the_skin_of_a_cube() {
    for (times, volume) in [(3, 2.57696), (4, 2.60947), (5, 2.61768)] {
        let mesh = refined(&cube(), times);
        let around = mesh.around(&mesh.ways());
        let p = |k: usize| mesh.limit(&around, k);
        let six: f64 = (mesh.faces.iter())
            .map(|f| {
                let [a, b, c, d] = [0, 1, 2, 3].map(|k| p(f.at[k]));
                a.dot(b.cross(c)) + a.dot(c.cross(d))
            })
            .sum();
        assert!((six / 6.0 - volume).abs() < 1e-5, "{times}: {}", six / 6.0);
    }
}

/// Four top edges, sharper and sharper.
#[test]
fn a_sharper_edge_draws_the_corner_up() {
    let known = [
        (0.0, 0.5003),
        (0.5, 0.6255),
        (1.0, 0.7508),
        (2.0, 0.8773),
        (3.0, 0.9444),
        (ENDLESS, 1.0),
    ];
    for (sharp, z) in known {
        let mut cage = cube();
        let top = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];
        for k in 0..4 {
            let ends = [top[k], top[(k + 1) % 4]].map(|[x, y]| at(&cage, [x, y, 1.0]));
            cage.set_sharp(ends, sharp);
        }
        let k = at(&cage, [1.0; 3]) as usize;
        let p = refined(&cage, 4).points[k];
        assert!((p.z - z).abs() < 1e-4, "{sharp}: {p}");
        if sharp == ENDLESS {
            assert!((p.x - 0.66797).abs() < 1e-5 && (p.x - p.y).abs() < 1e-12);
            let end = on_skin(&cage).unwrap()[k];
            assert!(end.distance(DVec3::new(2.0 / 3.0, 2.0 / 3.0, 1.0)) < 1e-12);
        }
    }
}

/// More rings, smaller angles; the patches close, and lie on the points of the
/// skin.
#[test]
fn the_patches_of_a_cube() {
    for (rounds, angle, faces) in [(0, 2.62, 24), (1, 1.15, 72), (2, 0.50, 120), (3, 0.21, 168)] {
        let made = skin(&cube(), rounds).unwrap();
        assert_eq!(made.sheet.faces.len(), faces);
        assert_eq!(made.owners.len(), faces);
        assert_eq!(made.odd.len(), 8);
        assert!(made.sheet.free_edges().is_empty());
        // The angle was read at nine places there and at three here.
        let own = made.angle.to_degrees();
        assert!(own <= angle + 0.006 && own > 0.5 * angle, "{rounds}: {own}");
        for p in &made.odd {
            let near = made.sheet.vertices.iter().map(|q| q.distance(*p));
            assert!(near.fold(f64::MAX, f64::min) < 1e-12);
        }
    }
}

/// A flat cage of 5 x 5 squares with one point lifted: a cubic B-spline.
#[test]
fn an_even_cage_is_a_b_spline() {
    let at = |i: usize, j: usize| (j * 6 + i) as u32;
    let mut cage = Cage::default();
    for j in 0..6 {
        for i in 0..6 {
            cage.points.push(DVec3::new(i as f64, j as f64, 0.0));
        }
    }
    for j in 0..5 {
        for i in 0..5 {
            cage.faces
                .push(vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    cage.points[at(2, 2) as usize].z = 1.0;
    let made = skin(&cage, 2).unwrap();
    assert!(made.odd.is_empty());
    assert_eq!(made.sheet.faces.len(), 25);
    let k = (made.owners.iter()).position(|o| *o == [12, 0]).unwrap();
    let Surface::Bspline(s) = &made.sheet.faces[k].surface else {
        panic!("a B-spline");
    };
    // The third of the four weights of a uniform cubic at t.
    let weights = |t: f64| {
        let u = 1.0 - t;
        [
            u * u * u / 6.0,
            (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0,
            (3.0 * u * u * u - 6.0 * u * u + 4.0) / 6.0,
            t * t * t / 6.0,
        ]
    };
    for [u, v] in [[0.0, 0.0], [0.3, 0.8], [0.5, 0.5], [1.0, 0.25]] {
        let p = s.eval(DVec2::new(u, v));
        // The middle face runs from (2, 2) to (3, 3), its first corner there.
        let z = weights(u)[1] * weights(v)[1];
        assert!(p.distance(DVec3::new(2.0 + u, 2.0 + v, z)) < 1e-12, "{p}");
    }
    // The border is straight and ends at the corners.
    let ends = [DVec3::ZERO, DVec3::new(5.0, 5.0, 0.0)];
    for e in ends {
        assert!(made.sheet.vertices.iter().any(|p| p.distance(e) < 1e-12));
    }
}

/// All edges sharp: the box itself, six planes and twelve edges.
#[test]
fn a_box_of_sharp_edges_is_a_box() {
    let mut cage = block(DVec3::ZERO, DVec3::new(4.0, 2.0, 1.0), [2, 1, 1]).unwrap();
    for e in cage.edges() {
        let [a, b] = e.map(|p| cage.points[p as usize]);
        // Not those round the middle.
        if a.x != 0.0 || b.x != 0.0 {
            cage.set_sharp(e, ENDLESS);
        }
    }
    let made = skin(&cage, 3).unwrap();
    assert_eq!(made.sheet.faces.len(), 6);
    assert_eq!(made.sheet.edges.len(), 12);
    assert_eq!(made.sheet.vertices.len(), 8);
    assert!((made.sheet.faces.iter()).all(|f| matches!(f.surface, Surface::Plane(_))));
}

/// Only the top is sharp: it is one plane, the rest runs down smoothly.
#[test]
fn a_sharp_top_is_one_plane() {
    let mut cage = cube();
    let top: Vec<[u32; 2]> = (cage.edges().into_iter())
        .filter(|e| e.iter().all(|p| cage.points[*p as usize].z > 0.0))
        .collect();
    top.iter().for_each(|e| cage.set_sharp(*e, ENDLESS));
    let made = skin(&cage, 2).unwrap();
    let is_plane = |f: &&kangal_geom::brep::Face| matches!(f.surface, Surface::Plane(_));
    assert_eq!(made.sheet.faces.iter().filter(is_plane).count(), 1);
    assert!(made.sheet.free_edges().is_empty());
}

/// Half sharp edges are rounded and the whole still closes.
#[test]
fn half_sharp_edges_close() {
    let mut cage = cube();
    let e = cage.edges()[0];
    cage.set_sharp(e, 1.5);
    let made = skin(&cage, 1).unwrap();
    assert!(made.sheet.free_edges().is_empty());
}

#[test]
fn starts_lie_where_they_say() {
    let c = DVec3::new(1.0, 2.0, 3.0);
    let round = ball(c, 5.0).unwrap();
    assert_eq!(round.faces.len(), 24);
    assert!(round.is_closed());
    for p in on_skin(&round).unwrap() {
        assert!((p.distance(c) - 5.0).abs() < 1e-8);
    }
    let pipe = tube(c, DVec3::Z * 10.0, 4.0, [6, 3]).unwrap();
    assert!(!pipe.is_closed());
    for p in on_skin(&pipe).unwrap() {
        assert!(((p - c).truncate().length() - 4.0).abs() < 1e-12);
    }
    let ends = skin(&pipe, 3).unwrap();
    assert!(ends.odd.is_empty());
    assert_eq!(ends.sheet.free_edges().len(), 12);
    let corner = [
        [0.0, 0.0],
        [4.0, 0.0],
        [4.0, 1.0],
        [1.0, 1.0],
        [1.0, 3.0],
        [0.0, 3.0],
    ];
    let corner = corner.map(|[x, y]| DVec3::new(x, y, 0.0));
    let flat = skin(&outline(&corner).unwrap(), 3).unwrap();
    assert_eq!((flat.sheet.faces.len(), flat.sheet.edges.len()), (1, 6));
}

/// `n (n + 5) / n^2` while the others stay: 24/9 at three edges.
#[test]
fn how_far_a_point_is_pulled() {
    let cage = cube();
    assert!((pull(&cage, 0).unwrap() - 24.0 / 9.0).abs() < 1e-9);
    let fine = block(DVec3::ZERO, DVec3::splat(2.0), [2; 3]).unwrap();
    let k = at(&fine, [0.0, 0.0, 1.0]) as usize;
    assert!((pull(&fine, k).unwrap() - 36.0 / 16.0).abs() < 1e-9);
}

#[test]
fn a_skin_through_the_points() {
    let mut cage = block(DVec3::ZERO, DVec3::splat(2.0), [2; 3]).unwrap();
    let k = at(&cage, [1.0, 0.0, 0.0]) as usize;
    cage.points[k].x = 1.6;
    let out = through_points(&cage).unwrap();
    for (p, q) in on_skin(&out).unwrap().iter().zip(&cage.points) {
        assert!(p.distance(*q) < 1e-8);
    }
    // One corner alone of a box of six faces: no skin follows it.
    let mut cage = cube();
    cage.points[0] *= 1.2;
    assert_eq!(through_points(&cage), Err(CageError::NotThrough));
}

#[test]
fn what_is_no_cage() {
    assert_eq!(Cage::default().check(), Err(CageError::Empty));
    let mut cage = cube();
    cage.faces[0].reverse();
    assert!(matches!(cage.check(), Err(CageError::Edge(_))));
    // Two faces that touch at one point only.
    let cage = Cage {
        points: [[0, 0], [1, 0], [0, 1], [-1, 0], [0, -1]]
            .map(|[x, y]| DVec3::new(f64::from(x), f64::from(y), 0.0))
            .to_vec(),
        faces: vec![vec![0, 1, 2], vec![0, 3, 4]],
        ..Cage::default()
    };
    assert_eq!(cage.check(), Err(CageError::Point(0)));
}
