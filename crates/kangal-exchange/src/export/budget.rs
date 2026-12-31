// SPDX-License-Identifier: AGPL-3.0-or-later
//! How fine a body is meshed for a file, and where that ends
//! (docs/design/step-export.md, "How fine").
//!
//! One number of segments per turn serves the whole body. A free-form tube
//! of two metres length, a few millimetres thick, would get hundreds of
//! segments around for the sake of its long way: millions of triangles, and
//! minutes. Beyond [`MOST`] triangles a body is meshed as finely as they
//! allow, and how far that lies off the faces is told.

use super::{segments_for, Tolerance};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::tessellate_with;

/// The triangles of one body, about 50 MB of binary STL.
pub const MOST: usize = 1_000_000;

/// The segments of the first look.
const FIRST: usize = 64;

/// How many triangles are held against their faces.
const LOOKS: usize = 1000;

/// The mesh of `solid` at the given tolerance; where that would take more
/// than about [`MOST`] triangles a coarser one, with how far it lies off (mm).
pub fn mesh_within(solid: &Solid, tol: Tolerance) -> (Mesh, Option<f64>) {
    let asked = segments_for(solid, tol);
    let (mesh, segments) = affordable(solid, asked, MOST);
    let off = (segments < asked).then(|| lies_off(solid, &mesh));
    (mesh, off.filter(|off| *off > tol.linear))
}

/// The mesh with `asked` segments, or with as many as give about `most`
/// triangles. The segments are doubled step by step, as each step tells how
/// many triangles the next one takes: with a cylinder they double, with a
/// free-form face they may grow fourfold, and stop where it is flat enough.
fn affordable(solid: &Solid, asked: usize, most: usize) -> (Mesh, usize) {
    let mut segments = asked.min(FIRST);
    let mut mesh = tessellate_with(solid, segments);
    let mut grows: f64 = 2.0;
    while segments < asked {
        let count = mesh.tris.len().max(1) as f64;
        let room = (most as f64 / count).max(1.0);
        let next = asked.min(2 * segments);
        let times = next as f64 / segments as f64;
        if times.powf(grows) > room {
            // The first step is a guess: what it takes at most.
            let fits = segments as f64 * room.powf(1.0 / grows);
            let fits = (fits as usize).clamp(segments, next);
            if fits > segments + segments / 8 {
                (mesh, segments) = (tessellate_with(solid, fits), fits);
            }
            break;
        }
        let finer = tessellate_with(solid, next);
        grows = (finer.tris.len().max(1) as f64 / count).ln() / times.ln();
        grows = grows.clamp(0.1, 2.0);
        (mesh, segments) = (finer, next);
    }
    (mesh, segments)
}

/// How far the middles of triangles and of their sides lie off their faces,
/// measured at some of them.
fn lies_off(solid: &Solid, mesh: &Mesh) -> f64 {
    let step = mesh.tris.len().div_ceil(LOOKS).max(1);
    let looked = mesh.tris.iter().step_by(step);
    let off = looked.filter_map(|t| {
        let surface = &solid.faces.get(t.face as usize)?.surface;
        let [a, b, c] = t.p;
        let places = [
            (a + b + c) / 3.0,
            (a + b) / 2.0,
            (b + c) / 2.0,
            (c + a) / 2.0,
        ];
        let off = places.map(|p| surface.eval(surface.project(p)).distance(p));
        Some(off.into_iter().fold(0.0, f64::max))
    });
    off.fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_cylinder, make_torus};

    #[test]
    fn a_body_that_would_take_too_many_triangles_gets_fewer_segments() {
        let ring = make_torus(&Frame::WORLD, 1000.0, 4.0).unwrap();
        let asked = segments_for(&ring, Tolerance::default());
        let most = 60_000;
        let (mesh, got) = affordable(&ring, asked, most);
        assert!(got < asked, "{got} of {asked}");
        let count = mesh.tris.len();
        assert!(count <= most * 11 / 10 && count > most / 2, "{count}");
        // The chords of the large circle: r (1 - cos(pi / n)).
        let sag = 1004.0 * (1.0 - (std::f64::consts::PI / got as f64).cos());
        let off = lies_off(&ring, &mesh);
        assert!(off < 1.1 * sag && off > 0.7 * sag, "{off} {sag}");
    }

    #[test]
    fn a_large_drum_keeps_what_was_asked() {
        let drum = make_cylinder(&Frame::WORLD, 1000.0, 10.0).unwrap();
        let tol = Tolerance::default();
        let asked = segments_for(&drum, tol);
        assert!(asked > 128);
        assert_eq!(affordable(&drum, asked, 10_000).1, asked);
        assert_eq!(mesh_within(&drum, tol).1, None);
    }
}
