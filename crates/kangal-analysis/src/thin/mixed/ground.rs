// SPDX-License-Identifier: AGPL-3.0-or-later
//! What something can stand on: triangles of the skin of a solid or of the
//! middle of a wall, found by place.

use crate::thin::faces::{Faces, OnFace};
use glam::DVec3;
use kangal_field::Mesh;
use kangal_geom::bvh::Bvh;
use kangal_midsurface::nearest;
use kangal_shell::Place;
use std::collections::{BTreeMap, BTreeSet};

/// The least share of a corner: the places something moves with then never lie
/// in one line.
const LEAST: f64 = 1e-3;

struct Piece {
    corners: [Place; 3],
    at: [DVec3; 3],
    /// How far from it a body touches it.
    reach: f64,
}

pub(in crate::thin) struct Ground {
    pieces: Vec<Piece>,
    index: Bvh,
    far: f64,
}

/// A place on a ground.
pub(in crate::thin) struct Foot {
    pub of: [(Place, f64); 3],
    pub at: DVec3,
}

impl Ground {
    fn new(pieces: Vec<Piece>) -> Ground {
        let boxes: Vec<(DVec3, DVec3)> = (pieces.iter())
            .map(|p| {
                let [a, b, c] = p.at;
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        Ground {
            index: Bvh::new(&boxes),
            far: pieces
                .iter()
                .map(|p| p.reach)
                .fold(0.0, kangal_field::larger),
            pieces,
        }
    }

    /// The skin of a solid.
    pub fn of_skin(mesh: &Mesh, body: u32, triangles: &[[u32; 3]]) -> Ground {
        let piece = |t: &[u32; 3]| Piece {
            corners: t.map(|node| Place::Solid { body, node }),
            at: t.map(|n| DVec3::from(mesh.nodes[n as usize])),
            reach: 0.0,
        };
        Ground::new(triangles.iter().map(piece).collect())
    }

    /// The middle of the walls whose sides `on` are; `first`: the first point of
    /// the walls in the model.
    pub fn of_walls(faces: &Faces, first: u32, on: &[OnFace]) -> Ground {
        let sides = on.iter().filter_map(|f| match f {
            OnFace::Side(all) => Some(all),
            OnFace::End(_) => None,
        });
        let shells: BTreeSet<usize> = sides.flatten().map(|s| s.0).collect();
        let mut pieces = Vec::new();
        for shell in shells {
            let aside = faces.up(shell) * faces.offsets[shell];
            for t in faces.middle.cells[shell].triangles() {
                let t = faces.middle.triangles[t];
                pieces.push(Piece {
                    corners: t.map(|p| Place::Point(p + first)),
                    at: t.map(|p| faces.middle.points[p as usize] + aside),
                    // Half would do for a flat one.
                    reach: 0.65 * faces.reach(shell),
                });
            }
        }
        Ground::new(pieces)
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    /// The place next to `x`, when it is no further than `beyond` the reach.
    pub fn under(&self, x: DVec3, beyond: f64) -> Option<Foot> {
        let far = DVec3::splat(self.far + beyond);
        let mut best: Option<(f64, Foot)> = None;
        for n in self.index.overlapping(x - far, x + far) {
            let p = &self.pieces[n];
            let shares = nearest(x, p.at);
            let at: DVec3 = (0..3).map(|k| p.at[k] * shares[k]).sum();
            let away = at.distance(x);
            if away <= p.reach + beyond && best.as_ref().is_none_or(|b| away < b.0) {
                let of = [0, 1, 2].map(|k| (p.corners[k], shares[k]));
                best = Some((away, Foot { of, at }));
            }
        }
        best.map(|b| b.1)
    }

    /// The places under an area given in pieces, each with its share; `None`
    /// when less than a fifth of it stands here.
    pub fn below(&self, area: &[(DVec3, f64)], beyond: f64) -> Option<Vec<(Place, f64)>> {
        let whole: f64 = area.iter().map(|a| a.1).sum();
        let mut out: BTreeMap<Place, f64> = BTreeMap::new();
        let mut stands = 0.0;
        for (x, own) in area {
            let Some(foot) = self.under(*x, beyond) else {
                continue;
            };
            stands += own;
            for (place, share) in foot.of {
                *out.entry(place).or_default() += share.max(LEAST) * own / whole;
            }
        }
        (stands >= 0.2 * whole && whole > 0.0).then(|| out.into_iter().collect())
    }
}

impl Foot {
    /// With points of walls alone: what the points of a link are.
    pub fn points(&self) -> Option<Vec<(u32, f64)>> {
        let own = self.of.iter().map(|(place, share)| match place {
            Place::Point(p) => Some((*p, *share)),
            Place::Solid { .. } => None,
        });
        own.collect()
    }

    /// The same for a mean, which wants more than a line.
    pub fn spread(&self) -> Vec<(Place, f64)> {
        self.of.iter().map(|o| (o.0, o.1.max(LEAST))).collect()
    }
}
