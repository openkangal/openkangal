// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thickness of a part as a picture in steps (docs/design/
//! manufacturability.md, "Thickness in colours").

use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::geom::Mesh;
use kangal_kernel::measure::Walls;
use kangal_kernel::{interrupt, parallel};

/// Triangles longer than this part of the body are parted before anything is
/// read, so that a wide face over a step is not read at its corners only.
const COARSE: f64 = 1.0 / 24.0;
/// How often a triangle is parted in four for that, at most.
const COARSE_DEPTH: usize = 5;
/// And how often where a limit runs through it.
const FINE_DEPTH: usize = 3;
/// How far a corner is moved into its triangle to be read.
const INWARDS: f64 = 0.01;

/// What a place is read by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    /// The largest ball inside that touches it.
    #[default]
    Ball,
    /// Straight through.
    Ray,
}

/// A piece of the skin: below the least, inside, above the largest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Below,
    Inside,
    Above,
    /// Nothing lies opposite: no wall.
    NoWall,
}

impl Band {
    pub const ALL: [Band; 4] = [Band::Below, Band::Inside, Band::Above, Band::NoWall];

    pub fn of(value: Option<f64>, [least, most]: [f64; 2]) -> Band {
        match value {
            None => Band::NoWall,
            // A wall drawn at the limit is no finding.
            Some(v) if v < least * (1.0 - 1e-6) => Band::Below,
            Some(v) if v > most * (1.0 + 1e-6) => Band::Above,
            Some(_) => Band::Inside,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub pieces: Vec<([DVec3; 3], Band)>,
    /// The share of the skin in each of [`Band::ALL`], 0 to 1.
    pub shares: [f64; 4],
    /// The thinnest and the thickest place read.
    pub least: Option<(f64, DVec3)>,
    pub most: Option<(f64, DVec3)>,
}

/// The skin `mesh` of the solid `walls` was made of. `None`: stopped.
pub fn picture(walls: &Walls, mesh: &Mesh, by: Reading, limits: [f64; 2]) -> Option<Picture> {
    let (lo, hi) = mesh
        .tris
        .iter()
        .flat_map(|t| t.p)
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        });
    let look = Look {
        walls,
        by,
        limits,
        coarse: COARSE * (hi - lo).length(),
    };
    let made = parallel::map(mesh.tris.len(), |i| {
        let t = &mesh.tris[i];
        let mut own = Own::default();
        look.part(t.face as FaceId, t.p, [0, 0], &mut own);
        own
    });
    if interrupt::stopped() {
        return None;
    }
    let mut out = Picture::default();
    let mut whole = 0.0;
    for own in made {
        for (p, band) in own.pieces {
            let area = 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
            let at = Band::ALL.iter().position(|b| *b == band).unwrap_or(0);
            out.shares[at] += area;
            whole += area;
            out.pieces.push((p, band));
        }
        for (v, p) in own.ends.into_iter().flatten() {
            if out.least.is_none_or(|l| v < l.0) {
                out.least = Some((v, p));
            }
            if out.most.is_none_or(|m| v > m.0) {
                out.most = Some((v, p));
            }
        }
    }
    if whole > 0.0 {
        out.shares = out.shares.map(|a| a / whole);
    }
    Some(out)
}

struct Look<'a> {
    walls: &'a Walls,
    by: Reading,
    limits: [f64; 2],
    coarse: f64,
}

/// What one triangle of the skin gives.
#[derive(Default)]
struct Own {
    pieces: Vec<([DVec3; 3], Band)>,
    /// The thinnest and the thickest place.
    ends: [Option<(f64, DVec3)>; 2],
}

impl Look<'_> {
    fn read(&self, face: FaceId, p: DVec3, out: &mut Own) -> Band {
        let value = match self.by {
            Reading::Ball => self.walls.ball_at(face, p),
            Reading::Ray => self.walls.across_at(face, p),
        };
        if let Some(v) = value {
            let [least, most] = &mut out.ends;
            if least.is_none_or(|l| v < l.0) {
                *least = Some((v, p));
            }
            if most.is_none_or(|m| v > m.0) {
                *most = Some((v, p));
            }
        }
        Band::of(value, self.limits)
    }

    /// `depth`: how often it was parted for its size and at a limit.
    fn part(&self, face: FaceId, t: [DVec3; 3], depth: [usize; 2], out: &mut Own) {
        if interrupt::poll() {
            return;
        }
        let [a, b, c] = t;
        let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
        if longest > self.coarse && depth[0] < COARSE_DEPTH {
            for q in quarters(t) {
                self.part(face, q, [depth[0] + 1, depth[1]], out);
            }
            return;
        }
        let middle = (a + b + c) / 3.0;
        let band = self.read(face, middle, out);
        let corners = t.map(|p| self.read(face, p.lerp(middle, INWARDS), out));
        if corners.iter().any(|k| *k != band) && depth[1] < FINE_DEPTH {
            for q in quarters(t) {
                self.part(face, q, [depth[0], depth[1] + 1], out);
            }
            return;
        }
        out.pieces.push((t, band));
    }
}

fn quarters([a, b, c]: [DVec3; 3]) -> [[DVec3; 3]; 4] {
    let (ab, bc, ca) = (0.5 * (a + b), 0.5 * (b + c), 0.5 * (c + a));
    [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
}
