// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Trim of curves that keeps the pieces between their crossings named one by
//! one (docs/design/cutting-tools.md, "Curves trimmed by their pieces").

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::naming::SubRef;
use crate::operations::{edge_name, BodyOf};
use crate::surface_trim::{Trim, TrimPiece};
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::gsd_wire::crossing::{crossing, CrossPiece, Crossing, CrossingError};
use kangal_kernel::gsd_wire::plane_normal;
use kangal_kernel::sew::{self, JoinOptions};
use kangal_kernel::wireframe::Piece;
use std::sync::Arc;

/// The curves of a Trim cut at all their crossings.
pub struct TrimPieces {
    curves: Vec<Arc<Body>>,
    found: Crossing,
}

fn mark(p: &CrossPiece) -> TrimPiece {
    let by = |c: Option<usize>| c.map(|c| c as u32);
    TrimPiece {
        element: p.curve as u32,
        from: by(p.cut_by[0]),
        to: by(p.cut_by[1]),
        nth: p.nth as u32,
    }
}

impl TrimPieces {
    /// The pieces of the elements of `def`, which are curves.
    pub fn of(
        doc: &Document,
        built: &Build,
        def: &Trim,
        body_of: BodyOf,
    ) -> Result<TrimPieces, Failure> {
        let mut curves = Vec::new();
        for r in def.elements() {
            let body = crate::cutting::element(doc, built, r, body_of)?;
            if body.solid.kind() != Some(BodyKind::Wire) {
                return Err("err_gsd_trim_pieces_kind".into());
            }
            curves.push(body);
        }
        if curves.len() < 2 {
            return Err("err_gsd_trim_no_second".into());
        }
        let solids: Vec<&Solid> = curves.iter().map(|b| &b.solid).collect();
        let found = crossing(&solids).map_err(|e| Failure {
            key: match e {
                CrossingError::Overlap { .. } => "err_gsd_trim_overlap",
                CrossingError::Unread { .. } => "err_cut_undecided",
            },
            detail: Some(Detail::raw(e.to_string())),
        })?;
        Ok(TrimPieces { curves, found })
    }

    fn solids(&self) -> Vec<&Solid> {
        self.curves.iter().map(|b| &b.solid).collect()
    }

    pub fn len(&self) -> usize {
        self.found.pieces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.found.pieces.is_empty()
    }

    /// How a Trim names piece `k`.
    pub fn mark(&self, k: usize) -> TrimPiece {
        mark(&self.found.pieces[k])
    }

    /// The piece a Trim names, if it is still there.
    pub fn meant(&self, name: &TrimPiece) -> Option<usize> {
        self.found.pieces.iter().position(|p| mark(p) == *name)
    }

    /// The middle of every piece.
    pub fn middles(&self) -> Vec<DVec3> {
        let solids = self.solids();
        (0..self.len())
            .map(|k| self.found.middle(&solids, k))
            .collect()
    }

    pub fn nearest(&self, p: DVec3) -> Option<usize> {
        self.found.nearest(&self.solids(), p).map(|x| x.0)
    }

    /// The pieces of the line round all the curves, which lie in one plane.
    pub fn outline(&self) -> Result<Vec<TrimPiece>, &'static str> {
        let all: Vec<Piece> = (self.curves.iter())
            .flat_map(|b| {
                b.solid
                    .edges
                    .iter()
                    .map(|e| (e.curve.clone(), [e.t0, e.t1]))
            })
            .collect();
        let normal = plane_normal(&all).ok_or("err_gsd_trim_not_flat")?;
        let line = self.found.outline(&self.solids(), normal);
        let line = line.ok_or("err_gsd_trim_no_outline")?;
        Ok(line.into_iter().map(|k| self.mark(k)).collect())
    }

    /// The curve made of the pieces `names`.
    pub(crate) fn kept(&self, names: &[TrimPiece], me: FeatureId) -> Result<Body, Failure> {
        let mut chosen = Vec::new();
        for name in names {
            let k = self.meant(name).ok_or("err_cut_piece_gone")?;
            if !chosen.contains(&k) {
                chosen.push(k);
            }
        }
        // Where three kept pieces meet there is no one way on.
        for node in 0..self.found.nodes.len() {
            let ends = chosen.iter().flat_map(|&k| self.found.pieces[k].nodes);
            if ends.filter(|&n| n == node).count() > 2 {
                return Err("err_gsd_trim_branch".into());
            }
        }
        let mut wires = Vec::new();
        for &k in &chosen {
            let piece = &self.found.pieces[k];
            let edges = &self.curves[piece.curve].solid.edges;
            let runs: Vec<Piece> = (piece.runs.iter())
                .map(|&(e, range)| (edges[e].curve.clone(), range))
                .collect();
            wires.push(
                kangal_kernel::body::wire(&runs).map_err(|_| Failure::from("err_cut_failed"))?,
            );
        }
        let solids: Vec<&Solid> = wires.iter().collect();
        let options = JoinOptions {
            connexity: false,
            ..JoinOptions::default()
        };
        let joined =
            sew::join(&solids, &options).map_err(|_| Failure::from("err_gsd_trim_join"))?;
        let names = joined.edges.iter().map(|&(w, i)| {
            let piece = &self.found.pieces[chosen[w]];
            let edge = piece.runs[i].0;
            let name = edge_name(&self.curves[piece.curve], edge, me);
            (name, piece.curve as u32 + 1)
        });
        let names = crate::operations::copied(names, me);
        let lone = (names.into_iter().enumerate()).map(|(e, n)| (SubRef::Edge(e), n));
        Ok(Body::with_lone(joined.body, lone.collect()))
    }
}
