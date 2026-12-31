// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pins and holes of a solid: cylinder faces that go around, faces of
//! one cylinder taken together (docs/design/connections.md, "Bolts").

use crate::body::Corners;
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::surface::Surface;

/// Faces of one cylinder that together cover less than this part of it are
/// neither a pin nor a hole, unless they are on every side of it.
const AROUND: f64 = 0.6;

/// The sectors a cylinder is parted into to see how far round its faces go.
const SECTORS: usize = 24;

/// Two directions this close (sine of the angle) are one.
pub(crate) const SAME_DIRECTION: f64 = 1e-3;

#[derive(Clone, Debug)]
pub(crate) struct Round {
    pub origin: DVec3,
    pub dir: DVec3,
    pub radius: f64,
    /// A pin (the material inside), not a hole.
    pub pin: bool,
    pub faces: Vec<FaceId>,
    /// From where to where it runs along `dir`, from `origin`.
    pub span: [f64; 2],
}

/// The distance of `p` from the axis through `origin` along `dir`.
pub(crate) fn off_axis(p: DVec3, origin: DVec3, dir: DVec3) -> f64 {
    (p - origin).reject_from_normalized(dir).length()
}

impl Round {
    /// Where the round runs along another axis lying (about) along its own:
    /// from that axis' origin, in increasing order.
    pub fn span_along(&self, origin: DVec3, dir: DVec3) -> [f64; 2] {
        let at = |t: f64| (self.origin + self.dir * t - origin).dot(dir);
        let (a, b) = (at(self.span[0]), at(self.span[1]));
        [a.min(b), a.max(b)]
    }

    /// How far the middle of the round is from another axis, `None` when
    /// they do not run the same way.
    pub fn off(&self, origin: DVec3, dir: DVec3) -> Option<f64> {
        if self.dir.cross(dir).length() > SAME_DIRECTION {
            return None;
        }
        let mid = self.origin + self.dir * (self.span[0] + self.span[1]) / 2.0;
        Some(off_axis(mid, origin, dir))
    }
}

/// The pins and holes of `solid`, whose faces have the triangles `tris` of
/// total area `area`.
pub(crate) fn rounds(solid: &Solid, tris: &[Vec<Corners>], area: &[f64]) -> Vec<Round> {
    struct Found {
        round: Round,
        area: f64,
        /// The sectors around the axis the faces reach.
        reached: [bool; SECTORS],
    }
    let mut found: Vec<Found> = Vec::new();
    for (f, face) in solid.faces.iter().enumerate() {
        let Surface::Cylinder(c) = &face.surface else {
            continue;
        };
        let (origin, dir) = (c.frame.origin, c.frame.z);
        let pin = !face.reversed;
        let span = |o: DVec3, d: DVec3| {
            tris[f]
                .iter()
                .flatten()
                .map(|p| (*p - o).dot(d))
                .fold([f64::INFINITY, f64::NEG_INFINITY], |s, t| {
                    [s[0].min(t), s[1].max(t)]
                })
        };
        if tris[f].is_empty() {
            continue;
        }
        let near = 1e-6 * (1.0 + c.radius);
        // Faces of one cylinder that follow each other: two bores on one
        // axis with a gap between them stay two holes.
        let same = found.iter_mut().find(|x| {
            let r = &x.round;
            let s = span(r.origin, r.dir);
            r.pin == pin
                && (r.radius - c.radius).abs() <= near
                && r.dir.cross(dir).length() <= 1e-6
                && off_axis(origin, r.origin, r.dir) <= 10.0 * near
                && s[0] <= r.span[1] + near
                && s[1] >= r.span[0] - near
        });
        if let Some(x) = same {
            let s = span(x.round.origin, x.round.dir);
            x.round.span = [x.round.span[0].min(s[0]), x.round.span[1].max(s[1])];
            x.round.faces.push(f);
            x.area += area[f];
            reach(&mut x.reached, &x.round, &tris[f]);
        } else {
            let round = Round {
                origin,
                dir,
                radius: c.radius,
                pin,
                faces: vec![f],
                span: span(origin, dir),
            };
            let mut reached = [false; SECTORS];
            reach(&mut reached, &round, &tris[f]);
            found.push(Found {
                round,
                area: area[f],
                reached,
            });
        }
    }
    found
        .into_iter()
        .filter(|x| {
            let r = &x.round;
            let whole = std::f64::consts::TAU * r.radius * (r.span[1] - r.span[0]);
            // The crest of a cut thread is a narrow strip that winds round
            // and round: little area, but on every side.
            whole > 0.0 && (x.area >= AROUND * whole || x.reached == [true; SECTORS])
        })
        .map(|x| x.round)
        .collect()
}

/// Marks the sectors around the axis of `round` where `tris` lie: by their
/// corners and the middles of their sides, for a coarse triangle may span two
/// sectors.
fn reach(reached: &mut [bool; SECTORS], round: &Round, tris: &[Corners]) {
    let x = round.dir.any_orthonormal_vector();
    let y = round.dir.cross(x);
    let points = |t: &Corners| {
        let [a, b, c] = *t;
        [a, b, c, a.midpoint(b), b.midpoint(c), c.midpoint(a)]
    };
    for p in tris.iter().flat_map(points) {
        let out = p - round.origin;
        let turn = out.dot(y).atan2(out.dot(x)) / std::f64::consts::TAU + 0.5;
        reached[((turn * SECTORS as f64) as usize).min(SECTORS - 1)] = true;
    }
}
