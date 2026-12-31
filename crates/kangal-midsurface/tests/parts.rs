// SPDX-License-Identifier: AGPL-3.0-or-later
//! Midsurfaces of parts made with the kernel, and what their shells do.

use glam::{DVec2, DVec3};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Plane;
use kangal_geom::prism::prism;
use kangal_geom::profile::{find_loops, regions, Curve2};
use kangal_midsurface::{midsurface, Midsurface, MidsurfaceError, Thin};
use kangal_shell::*;
use kangal_volmesh::MeshOptions;

/// A polygon in the xy plane, extruded along z.
fn extruded(points: &[[f64; 2]], height: f64) -> Solid {
    let curves: Vec<Curve2> = (0..points.len())
        .map(|n| Curve2::Line {
            a: DVec2::from_array(points[n]),
            b: DVec2::from_array(points[(n + 1) % points.len()]),
        })
        .collect();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    prism(&plane, &regions(&find_loops(&curves, 1e-9)), 0.0, height).0
}

fn middle(solid: &Solid, size: f64) -> Midsurface {
    midsurface(solid, &MeshOptions::new(size), &Thin::default()).unwrap()
}

/// How many points lie on a rim that nothing continues or carries.
fn is_whole(m: &Midsurface) -> bool {
    let mut group: Vec<usize> = (0..m.points.len()).collect();
    fn top(g: &mut [usize], mut n: usize) -> usize {
        while g[n] != n {
            g[n] = g[g[n]];
            n = g[n];
        }
        n
    }
    let ties = m.ties.iter().map(|(p, of)| [*p, of[0].0, of[1].0, of[2].0]);
    let ties: Vec<_> = ties.collect();
    let all = m
        .triangles
        .iter()
        .map(|t| &t[..])
        .chain(ties.iter().map(|t| &t[..]));
    for t in all {
        for p in &t[1..] {
            let (a, b) = (top(&mut group, t[0] as usize), top(&mut group, *p as usize));
            group[a] = b;
        }
    }
    let first = top(&mut group, 0);
    (0..m.points.len()).all(|n| top(&mut group, n) == first)
}

#[test]
fn a_plate_has_its_middle() {
    let m = middle(
        &extruded(&[[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]], 2.0),
        8.0,
    );
    let off = m
        .points
        .iter()
        .map(|p| (p.z - 1.0).abs())
        .fold(0.0, f64::max);
    println!("{off:e} off the middle");
    assert!(off < 1e-9, "{off:e}");
    assert!(m.thickness.iter().all(|t| (t - 2.0).abs() < 1e-6));
    assert!((m.volume - 1.0).abs() < 1e-9 && m.ties.is_empty() && m.left.is_empty());
}

/// An angle: both middles meet in one line, with common points.
#[test]
fn walls_meet_in_a_corner() {
    let outline = [
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 2.0],
        [2.0, 2.0],
        [2.0, 30.0],
        [0.0, 30.0],
    ];
    let m = middle(&extruded(&outline, 50.0), 6.0);
    println!("{} of the volume, {} ties", m.volume, m.ties.len());
    assert!((m.volume - 1.0).abs() < 0.03);
    let corner = m
        .points
        .iter()
        .filter(|p| (p.x - 1.0).abs() + (p.y - 1.0).abs() < 1e-6);
    assert!(corner.count() > 5);
    assert!(is_whole(&m));
}

/// A wall on a plate: it follows the plate's middle. Clamped at its foot plate
/// and pushed at its top it bends like the wall alone.
#[test]
fn a_wall_stands_on_a_plate() {
    let (h, t, long) = (30.0, 2.0, 20.0);
    let outline = [
        [-20.0, 0.0],
        [20.0, 0.0],
        [20.0, 3.0],
        [1.0, 3.0],
        [1.0, 3.0 + h],
        [-1.0, 3.0 + h],
        [-1.0, 3.0],
        [-20.0, 3.0],
    ];
    let m = middle(&extruded(&outline, long), 5.0);
    println!("{} of the volume, {} ties", m.volume, m.ties.len());
    assert!((m.volume - 1.0).abs() < 0.05);
    assert!(!m.ties.is_empty() && is_whole(&m));
    let steel = Ply::even(210_000.0, 0.0, 0.0);
    let mut model = m.model(steel, |_| DVec3::Z).unwrap();
    let tied: Vec<u32> = m.ties.iter().map(|t| t.0).collect();
    for n in 0..model.points.len() as u32 {
        let p = model.points[n as usize];
        if (p.y - 1.5).abs() < 1e-6 && !tied.contains(&n) {
            model.hold(n, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
        }
    }
    let top: Vec<u32> = (0..model.points.len() as u32)
        .filter(|n| (model.points[*n as usize].y - 3.0 - h).abs() < 1e-6)
        .collect();
    let loads = top.iter().map(|n| Load::Force {
        place: Place::Point(*n),
        force: DVec3::X * (100.0 / top.len() as f64),
        moment: DVec3::ZERO,
    });
    let r = model.rest(&[loads.collect()], &|| false).unwrap().remove(0);
    let got = r.at(Place::Point(top[0])).unwrap()[0].x;
    let i = long * t * t * t / 12.0;
    let want = 100.0 * h * h * h / (3.0 * 210_000.0 * i);
    println!("{got} for {want}");
    assert!((got / want - 1.0).abs() < 0.03);
}

/// A closed tube with sharp corners, and one of another thickness on one side.
#[test]
fn a_channel_with_uneven_walls() {
    let outline = [
        [0.0, 0.0],
        [50.0, 0.0],
        [50.0, 25.0],
        [48.0, 25.0],
        [48.0, 3.0],
        [1.0, 3.0],
        [1.0, 25.0],
        [0.0, 25.0],
    ];
    let m = middle(&extruded(&outline, 80.0), 8.0);
    assert!((m.volume - 1.0).abs() < 0.05 && is_whole(&m));
    for (want, wall) in [(3.0, DVec3::Y), (2.0, DVec3::X), (1.0, DVec3::NEG_X)] {
        let own = m.triangles.iter().zip(&m.thickness).filter(|(t, _)| {
            let [a, b, c] = t.map(|p| m.points[p as usize]);
            (b - a).cross(c - a).normalize().dot(wall).abs() > 0.99
                && (want == 3.0 || (a.x > 25.0) == (want == 2.0))
        });
        let own: Vec<f64> = own.map(|(_, h)| *h).collect();
        assert!(
            !own.is_empty() && own.iter().all(|h| (h - want).abs() < 1e-6),
            "{own:?}"
        );
    }
}

#[test]
fn a_block_is_refused() {
    let block = extruded(&[[0.0, 0.0], [30.0, 0.0], [30.0, 25.0], [0.0, 25.0]], 20.0);
    let e = midsurface(&block, &MeshOptions::new(8.0), &Thin::default()).unwrap_err();
    assert!(matches!(e, MidsurfaceError::NoWalls), "{e}");
    // A thick block at the end of a sheet.
    let outline = [
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 2.0],
        [20.0, 2.0],
        [20.0, 20.0],
        [0.0, 20.0],
    ];
    let e = midsurface(
        &extruded(&outline, 40.0),
        &MeshOptions::new(8.0),
        &Thin::default(),
    );
    let e = e.unwrap_err();
    println!("{e}");
    assert!(
        matches!(e, MidsurfaceError::NotThin { ref faces, .. } if !faces.is_empty()),
        "{e}"
    );
}
