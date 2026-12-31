// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pieces the cutting elements of a Split leave, and the Split that keeps
//! some of them (docs/design/cutting-tools.md, "Pieces chosen one by one").
//!
//! A piece hangs together over edges no cut made. It is told by the side of
//! every cutting element it lies on and, among pieces on the same sides, by a
//! point of it: the areas of all pieces add up to the element's.

use crate::body::{Body, Failure};
use crate::build::Build;
use crate::cutter_reach::size;
use crate::cutting::{kept_wire, number, split_failed, Cut, SplitPiece, SurfaceSplit};
use crate::doc::{Document, FeatureId};
use crate::naming::SubRef;
use crate::operations::BodyOf;
use kangal_kernel::boolean::split as cut;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::gsd_ops::{gap_to, point_inside};
use kangal_kernel::sew::{self, JoinOptions};
use std::sync::Arc;

/// Refused before a view of rings and a sum of cuts get out of hand.
const MOST: usize = 256;

/// One piece the cuts leave.
#[derive(Clone, Debug)]
pub struct CutPiece {
    pub body: Body,
    /// How a Split names it.
    pub mark: SplitPiece,
}

/// Every piece the cutting elements of `def` leave of its element.
pub fn cut_pieces(
    doc: &Document,
    built: &Build,
    def: &SurfaceSplit,
    feature: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Vec<CutPiece>, Failure> {
    let r = def.element.as_ref().ok_or("err_gsd_split_no_element")?;
    let element = crate::cutting::element(doc, built, r, body_of)?;
    let cut = Cut {
        doc,
        built,
        def,
        feature,
        body_of,
    };
    pieces(&cut, element)
}

fn pieces(cut: &Cut, element: Arc<Body>) -> Result<Vec<CutPiece>, Failure> {
    let cuts = cut.def.cuts();
    if cuts.is_empty() {
        return Err("err_gsd_split_no_cutter".into());
    }
    let mut all: Vec<(Body, Vec<bool>)> = vec![(Arc::unwrap_or_clone(element), Vec::new())];
    for (r, _) in &cuts {
        let mut next = Vec::new();
        let mut parted = false;
        for (body, sides) in all {
            let parts = halves(cut, &body, r)?;
            parted |= parts.len() > 1;
            for (part, side) in parts {
                let sides = sides.iter().copied().chain([side]).collect();
                next.push((part, sides));
            }
            if next.len() > MOST {
                return Err("err_cut_pieces_many".into());
            }
        }
        if !parted {
            return Err("err_cut_no_intersection".into());
        }
        all = next;
    }
    let marked = all.into_iter().map(|(body, sides)| {
        let at = point_inside(&body.solid).ok_or("err_cut_undecided")?;
        Ok(CutPiece {
            body,
            mark: SplitPiece {
                sides,
                at: at.to_array(),
            },
        })
    });
    marked.collect()
}

/// What one cutting element makes of a piece: connected parts, each with the
/// side it lies on. A piece it does not reach stays whole.
fn halves(
    cut: &Cut,
    piece: &Body,
    r: &crate::doc::Reference,
) -> Result<Vec<(Body, bool)>, Failure> {
    let me = cut.feature.unwrap_or(FeatureId(0));
    if piece.solid.kind() == Some(BodyKind::Wire) {
        if let Some(geo) = cut.curves(r) {
            let found = cut::curve_segments(&piece.solid, &geo.curves, &geo.points);
            return match found {
                Ok(parts) => (parts.into_iter().enumerate())
                    .map(|(k, part)| Ok((kept_wire(piece, part, me)?, k > 0)))
                    .collect(),
                Err(cut::SplitError::NoIntersection) => Ok(vec![(piece.clone(), false)]),
                Err(e) => Err(split_failed(e)),
            };
        }
    }
    let whole = size(&piece.solid);
    let mut out = Vec::new();
    let mut missed = 0;
    for side in [false, true] {
        match cut.by(piece, r, side) {
            // All of it lies on this side.
            Ok(made) if size(&made.solid) >= whole * (1.0 - 1e-9) => {
                return Ok(vec![(piece.clone(), side)]);
            }
            Ok(made) => {
                for part in apart(&made)? {
                    out.push((part, side));
                }
            }
            Err(e) if matches!(e.key, "err_cut_no_intersection" | "err_cut_empty") => missed += 1,
            Err(e) => return Err(e),
        }
    }
    if missed == 2 {
        out.push((piece.clone(), false));
    }
    Ok(out)
}

/// The connected parts of a sheet or curve with their names.
fn apart(body: &Body) -> Result<Vec<Body>, Failure> {
    let cells =
        sew::disassemble(&body.solid, false).map_err(|_| Failure::from("err_cut_failed"))?;
    if cells.len() < 2 {
        return Ok(vec![body.clone()]);
    }
    let parts = cells.into_iter().map(|cell| {
        if cell.faces.is_empty() {
            let lone = (cell.edges.iter().enumerate())
                .filter_map(|(new, &old)| {
                    let name = body.lone.iter().find(|(s, _)| *s == SubRef::Edge(old))?.1;
                    Some((SubRef::Edge(new), name))
                })
                .collect();
            Body::with_lone(cell.body, lone)
        } else {
            let names = cell.faces.iter().map(|&f| body.faces[f]).collect();
            Body::new(cell.body, names)
        }
    });
    Ok(parts.collect())
}

/// Which of `pieces` the mark means: the nearest on its sides.
pub fn meant(pieces: &[CutPiece], mark: &SplitPiece) -> Option<usize> {
    let p = glam::DVec3::from(mark.at);
    let same = (0..pieces.len()).filter(|&k| pieces[k].mark.sides == mark.sides);
    let with = same.map(|k| (gap_to(&pieces[k].body.solid, p), k));
    with.min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

/// The piece nearest to a point of the view.
pub fn at_point(pieces: &[CutPiece], p: glam::DVec3) -> Option<usize> {
    let with = (0..pieces.len()).map(|k| (gap_to(&pieces[k].body.solid, p), k));
    with.min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

/// The Split that keeps the pieces its definition names, sewn where they meet.
pub(crate) fn kept(cut: &Cut, element: Arc<Body>) -> Result<Body, Failure> {
    let all = pieces(cut, element)?;
    let mut chosen = Vec::new();
    for mark in &cut.def.pieces {
        let k = meant(&all, mark).ok_or("err_cut_piece_gone")?;
        if !chosen.contains(&k) {
            chosen.push(k);
        }
    }
    chosen.sort_unstable();
    if let [one] = chosen[..] {
        return Ok(all[one].body.clone());
    }
    let solids: Vec<&Solid> = chosen.iter().map(|&k| &all[k].body.solid).collect();
    let options = JoinOptions {
        connexity: false,
        ..JoinOptions::default()
    };
    let joined = sew::join(&solids, &options).map_err(|_| Failure::from("err_cut_pieces_join"))?;
    let body = |k: usize| &all[chosen[k]].body;
    if joined.body.kind() == Some(BodyKind::Wire) {
        let me = cut.feature.unwrap_or(FeatureId(0));
        let names = joined.edges.iter();
        let mut names: Vec<_> = names
            .map(|&(k, e)| crate::operations::edge_name(body(k), e, me))
            .collect();
        number(&mut names);
        let lone = (names.into_iter().enumerate()).map(|(e, n)| (SubRef::Edge(e), n));
        return Ok(Body::with_lone(joined.body, lone.collect()));
    }
    let mut names: Vec<_> = joined
        .faces
        .iter()
        .map(|&(k, f)| body(k).faces[f])
        .collect();
    number(&mut names);
    Ok(Body::new(joined.body, names))
}
