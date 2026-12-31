// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::smoothing::smooth;
use crate::Samples;

type Mesh = (Vec<DVec3>, Vec<[u32; 3]>);

/// A plate with a round hole through it, as a mesh of `n` steps around: the
/// top, the outer and the inner wall, and the underside if `whole`.
fn washer(n: u32, whole: bool) -> Mesh {
    let (outer, inner, high) = (20.0, 8.0, 6.0);
    let mut points = Vec::new();
    for (r, z) in [(outer, 0.0), (outer, high), (inner, high), (inner, 0.0)] {
        for k in 0..n {
            let a = f64::from(k) / f64::from(n) * std::f64::consts::TAU;
            points.push(DVec3::new(r * a.cos(), r * a.sin(), z));
        }
    }
    let mut triangles = Vec::new();
    for ring in 0..if whole { 4 } else { 3 } {
        let (a, b) = (ring * n, (ring + 1) % 4 * n);
        for k in 0..n {
            let l = (k + 1) % n;
            triangles.push([a + k, a + l, b + l]);
            triangles.push([a + k, b + l, b + k]);
        }
    }
    (points, triangles)
}

fn volume_of(n: u32) -> f64 {
    let a = std::f64::consts::TAU / f64::from(n);
    0.5 * f64::from(n) * a.sin() * (400.0 - 64.0) * 6.0
}

fn options(voxel: f64) -> Options {
    Options {
        voxel,
        band: 4.0 * voxel,
        holes: 0.0,
        pieces: 0.02,
    }
}

fn never() -> bool {
    false
}

fn volume(grid: &Sparse) -> f64 {
    let f = *grid.frame();
    let share = |n: usize| {
        let d = f64::from(grid.value(f.cube(n))) / f.cell;
        (0.5 - d).clamp(0.0, 1.0)
    };
    (0..f.len()).map(share).sum::<f64>() * f.cell_volume()
}

fn push_ball(mesh: &mut Mesh, at: DVec3, r: f64) {
    let from = mesh.0.len() as u32;
    let axes = [DVec3::X, DVec3::Y, DVec3::Z];
    for a in axes {
        mesh.0.extend([at + r * a, at - r * a]);
    }
    for n in 0..8u32 {
        let (x, y, z) = (n & 1, 2 + (n >> 1 & 1), 4 + (n >> 2 & 1));
        let turned = (n.count_ones() % 2) == 1;
        let t = if turned { [x, z, y] } else { [x, y, z] };
        mesh.1.push(t.map(|i| from + i));
    }
}

#[test]
fn the_winding_number_is_one_inside_and_none_outside() {
    let (p, t) = washer(64, true);
    let tree = Tree::new(t.iter().map(|t| t.map(|i| p[i as usize])).collect());
    for (at, want) in [
        (DVec3::new(14.0, 0.0, 3.0), 1.0),
        (DVec3::new(0.0, -19.9, 0.1), 1.0),
        (DVec3::new(0.0, 0.0, 3.0), 0.0),
        (DVec3::new(0.0, 15.0, 6.1), 0.0),
        (DVec3::new(300.0, 0.0, 3.0), 0.0),
    ] {
        let w = tree.winding(at);
        assert!((w - want).abs() < 0.03, "{w} at {at}");
    }
}

#[test]
fn an_open_underside_is_closed_and_the_bore_stays_open() {
    let (p, t) = washer(96, false);
    let (grid, told) = grid_of(&p, &t, &options(0.5), &never).unwrap();
    assert_eq!((told.holes, told.pieces), (2, 0));
    assert!((told.largest - 40.0).abs() < 0.05, "{}", told.largest);
    let v = volume(&grid);
    assert!((v / volume_of(96) - 1.0).abs() < 0.01, "{v}");
    let at = |p: DVec3| grid.value(grid.frame().cube_at(p).unwrap());
    // In the bore, where the two caps lie on each other: far from any wall.
    assert!(at(DVec3::new(0.2, 0.2, 0.1)) >= 2.0);
    // On the lid and just within.
    assert!(at(DVec3::new(14.0, 0.0, 0.6)) < 0.0);
    assert!(at(DVec3::new(14.0, 0.0, -0.6)) > 0.0);
    // The same as from the closed mesh.
    let (p, t) = washer(96, true);
    let (closed, told) = grid_of(&p, &t, &options(0.5), &never).unwrap();
    assert_eq!(told, Report::default());
    assert!((volume(&closed) / v - 1.0).abs() < 2e-3);
}

#[test]
fn a_hole_over_the_limit_is_refused_with_its_size() {
    let (p, t) = washer(96, false);
    let mut o = options(0.5);
    o.holes = 20.0;
    match grid_of(&p, &t, &o, &never) {
        Err(ScanError::Open { holes: 1, largest }) => assert!((largest - 40.0).abs() < 0.05),
        other => panic!("{other:?}"),
    }
}

#[test]
fn holes_that_meet_in_a_point_are_two() {
    let (p, mut t) = washer(24, true);
    // Two triangles of the top that share one corner only.
    let at = t.iter().position(|t| *t == [24, 25, 49]).unwrap();
    let gone = t.remove(at);
    let other = t
        .iter()
        .position(|t| t.iter().filter(|i| gone.contains(i)).count() == 1)
        .unwrap();
    t.remove(other);
    let holes = caps::holes(&p, &t, &never);
    let sides: Vec<usize> = holes.iter().map(|h| h.cap.len()).collect();
    assert_eq!(sides, [1, 1]);
}

/// Where a mesh was refined on one side only, its triangles share corners
/// but not edges, and noise opens a tear: long, but no hole across the part.
#[test]
fn a_tear_all_round_is_closed_across() {
    let (mut p, mut t) = washer(96, true);
    let from = p.len() as u32;
    // The inner wall and the top part along their ring.
    for k in 0..96 {
        let q = p[2 * 96 + k];
        p.push(q + DVec3::Z * 0.02 * (k % 3) as f64);
    }
    for t in t[4 * 96..6 * 96].iter_mut() {
        for i in t.iter_mut().filter(|i| (192..288).contains(*i)) {
            *i = from + *i - 192;
        }
    }
    let (grid, told) = grid_of(&p, &t, &options(0.5), &never).unwrap();
    assert_eq!(told.holes, 1);
    assert!(told.largest < 2.0, "{}", told.largest);
    assert!((volume(&grid) / volume_of(96) - 1.0).abs() < 0.01);
    let bore = grid.frame().cube_at(DVec3::new(0.2, 0.2, 3.0)).unwrap();
    assert!(grid.value(bore) >= 2.0);
}

/// The same between shared points: the sides of a triangle beside two of
/// half its size. Every one is a small hole of its own.
#[test]
fn a_seam_of_unequal_triangles_is_many_small_holes() {
    let (mut p, mut t) = washer(48, true);
    for k in 0..48u32 {
        let (a, b) = (48 + k, 48 + (k + 1) % 48);
        // Halves on the top along the outer edge; the wall keeps its own.
        let at = t
            .iter()
            .position(|t| t[0] == a && t[1] == b)
            .expect("a triangle of the top at each edge");
        let tip = t[at][2];
        let m = p.len() as u32;
        p.push(0.5 * (p[a as usize] + p[b as usize]) + DVec3::Z * 0.05);
        t[at] = [a, m, tip];
        t.push([m, b, tip]);
    }
    let (grid, told) = grid_of(&p, &t, &options(0.5), &never).unwrap();
    assert_eq!(told.holes, 48);
    assert!(told.largest < 1.0, "{}", told.largest);
    assert!((volume(&grid) / volume_of(48) - 1.0).abs() < 0.01);
}

/// A disc of which only the rim was scanned: its two open sides are near to
/// each other, but no gap in one surface.
#[test]
fn both_sides_of_a_thin_disc_get_a_lid() {
    let n = 96;
    let (p, t) = washer(n, true);
    let wall: Vec<[u32; 3]> = t[..2 * n as usize].to_vec();
    let (grid, told) = grid_of(&p, &wall, &options(0.5), &never).unwrap();
    assert_eq!(told.holes, 2);
    let disc = volume_of(n) * 400.0 / 336.0;
    assert!((volume(&grid) / disc - 1.0).abs() < 0.02);
}

#[test]
fn loose_specks_are_left_out() {
    let mut mesh = washer(48, false);
    push_ball(&mut mesh, DVec3::new(26.0, 0.0, 3.0), 1.0);
    push_ball(&mut mesh, DVec3::new(-26.0, 0.0, 9.0), 0.5);
    let (grid, told) = grid_of(&mesh.0, &mesh.1, &options(0.5), &never).unwrap();
    assert_eq!((told.holes, told.pieces), (2, 2));
    assert!((volume(&grid) / volume_of(48) - 1.0).abs() < 0.01);
    let all = Options {
        pieces: 0.0,
        ..options(0.5)
    };
    let (_, told) = grid_of(&mesh.0, &mesh.1, &all, &never).unwrap();
    assert_eq!(told.pieces, 0);
}

#[test]
fn a_mesh_turned_inside_out_is_the_same_body() {
    let (p, mut t) = washer(48, false);
    let (a, _) = grid_of(&p, &t, &options(0.6), &never).unwrap();
    t.iter_mut().for_each(|t| t.swap(0, 1));
    let (b, _) = grid_of(&p, &t, &options(0.6), &never).unwrap();
    assert!((volume(&a) / volume(&b) - 1.0).abs() < 1e-3);
}

#[test]
fn only_bricks_at_the_surface_are_filled() {
    let (p, t) = washer(96, true);
    let (grid, _) = grid_of(&p, &t, &options(0.1), &never).unwrap();
    let (own, all) = grid.bricks();
    // 60 voxels high and 400 wide: the inside is full of empty bricks.
    assert!(own * 2 < all, "{own} of {all}");
}

#[test]
fn smoothing_takes_the_noise_and_keeps_volume_and_edges() {
    let (mut p, t) = washer(128, true);
    let (clean, _) = grid_of(&p, &t, &options(0.5), &never).unwrap();
    // Every point off its place. A wall is one triangle high, so only the
    // neighbours to the sides even it out.
    let mut seed = 7u32;
    for q in &mut p {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let r = f64::from(seed >> 16) / 65536.0 - 0.5;
        *q += 0.3 * r * DVec3::new(q.x, q.y, 0.0).normalize();
    }
    let (mut grid, _) = grid_of(&p, &t, &options(0.5), &never).unwrap();
    let off = |g: &Sparse| {
        let f = *g.frame();
        let near = (0..f.len()).filter_map(|n| {
            let q = f.centre(f.cube(n));
            let d = (q.x * q.x + q.y * q.y).sqrt() - 20.0;
            (d.abs() < 0.5 && q.z > 2.0 && q.z < 4.0).then(|| f64::from(g.value(f.cube(n))) - d)
        });
        let all: Vec<f64> = near.collect();
        (all.iter().map(|e| e * e).sum::<f64>() / all.len() as f64).sqrt()
    };
    let before = (volume(&grid), off(&grid));
    smooth(&mut grid, 1.0, &never);
    let after = (volume(&grid), off(&grid));
    assert!(
        (after.0 / before.0 - 1.0).abs() < 1e-3,
        "{before:?} {after:?}"
    );
    assert!(after.1 < 0.8 * before.1, "{before:?} {after:?}");
    // A clean body stays as it is, to its edges.
    let mut same = clean.clone();
    smooth(&mut same, 1.0, &never);
    let f = *clean.frame();
    let most = (0..f.len())
        .filter(|&n| clean.value(f.cube(n)).abs() < 0.5)
        .map(|n| (clean.value(f.cube(n)) - same.value(f.cube(n))).abs())
        .fold(0.0, f32::max);
    assert!(most < 0.2, "{most}");
}

#[test]
fn the_usual_voxel_is_as_large_as_the_triangles() {
    let (p, t) = washer(96, true);
    let v = usual_voxel(&p, &t).unwrap();
    assert!((0.15..=0.97).contains(&v), "{v}");
    assert_eq!(usual_voxel(&p, &[]), None);
}
