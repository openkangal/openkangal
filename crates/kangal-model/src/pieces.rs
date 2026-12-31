// SPDX-License-Identifier: AGPL-3.0-or-later
//! One feature that makes several bodies (docs/adr/0013-several-bodies.md): the
//! pieces a Split with several cutting elements leaves (the bars of a Frame are in
//! `frame`), what each is known by, and the feature a piece's own body begins with.

use crate::body::{self, Body, Detail, Failure, Word};
use crate::build::Build;
use crate::cutting::{cutter, split_failed, Cutter, Split};
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::operations::BodyOf;
use crate::sketch::ElementId;
use kangal_kernel::boolean::split::{self as cut, Keep, SplitError};
use kangal_kernel::brep::Solid;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::recent;
use serde::{Deserialize, Serialize};

/// The most cutting elements beside the first: 26 pieces of a block.
pub const MORE_TOOLS: usize = 4;

/// A cutting element of a Split beside its first one, whose id is 0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SplitTool {
    /// Its number in this Split, kept while others come and go.
    pub id: u32,
    pub cutter: Reference,
    /// The Split's own body keeps the side the normal points away from.
    pub other_side: bool,
}

/// What the body of a piece begins with: one of the results of `of`, a Split or a
/// Frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub of: FeatureId,
    /// The key of the result: the cutting elements it lies behind, ascending; of a
    /// frame that of the bar or plate.
    pub behind: Vec<u32>,
}

/// One result of a Split or a Frame.
#[derive(Clone, Debug)]
pub struct Found {
    pub behind: Vec<u32>,
    pub body: Body,
}

impl Split {
    /// The key of the piece the Split's own body keeps.
    pub fn own_key(&self) -> Vec<u32> {
        let more = self.more.iter().filter(|t| t.other_side).map(|t| t.id);
        self.other_side
            .then_some(0)
            .into_iter()
            .chain(more)
            .collect()
    }

    /// The ids of its cutting elements.
    pub fn tool_ids(&self) -> Vec<u32> {
        std::iter::once(0)
            .chain(self.more.iter().map(|t| t.id))
            .collect()
    }

    /// Does it need more than one cut that keeps one side?
    pub(crate) fn is_plain(&self) -> bool {
        self.more.is_empty() && !self.all
    }
}

/// A cutting element with the sheets that bound its two sides: one sheet, or
/// two with the gap between them.
struct Tool {
    id: u32,
    other_side: bool,
    front: Body,
    back: Body,
}

/// `cutter` moved by `by` along its normal. Only a plane keeps its sides in one
/// known distance; a moved surface would be another surface.
fn moved(cutter: &Cutter, by: f64, around: &Solid) -> Result<Body, Failure> {
    if by == 0.0 {
        return Ok(cutter.body.clone());
    }
    let plane = cutter.body.solid.faces.first().and_then(|f| f.plane());
    let Some(plane) = plane.filter(|_| cutter.plane) else {
        return Err("err_pd_split_gap_surface".into());
    };
    let n = plane.normal();
    let sheet = cut::plane_cutter(plane.origin + by * n, n, around).ok_or("err_cut_failed")?;
    Ok(Body::new(sheet, cutter.body.faces.clone()))
}

fn tools(
    doc: &Document,
    built: &Build,
    def: &Split,
    feature: Option<FeatureId>,
    input: &Body,
    body_of: BodyOf,
) -> Result<Vec<Tool>, Failure> {
    let first = def.cutter.as_ref().ok_or("err_pd_split_no_cutter")?;
    let more = def.more.iter().map(|t| (t.id, &t.cutter, t.other_side));
    let all: Vec<(u32, &Reference, bool)> = std::iter::once((0, first, def.other_side))
        .chain(more)
        .collect();
    let gap = if def.all { def.gap } else { 0.0 };
    if !(gap.is_finite() && gap >= 0.0) {
        return Err("err_pd_split_gap".into());
    }
    let mut out = Vec::new();
    for (k, &(id, r, other_side)) in all.iter().enumerate() {
        if all[..k].iter().any(|t| t.1 == r) {
            return Err("err_cut_same".into());
        }
        let mut cutter = cutter(doc, built, r, feature, body_of, &input.solid)?;
        if cutter.plane {
            // The faces that close the cuts are told apart by the element.
            for name in &mut cutter.body.faces {
                name.element = ElementId(id);
            }
        }
        out.push(Tool {
            id,
            other_side,
            front: moved(&cutter, 0.5 * gap, &input.solid)?,
            back: moved(&cutter, -0.5 * gap, &input.solid)?,
        });
    }
    Ok(out)
}

/// The side of `sheet` all of `piece` lies on, which it does not cut: every
/// corner and the middle of every edge must agree.
fn whole_side(piece: &Solid, sheet: &Solid) -> Result<Keep, Failure> {
    let middles = piece.edges.iter().map(|e| e.eval(0.5 * (e.t0 + e.t1)));
    let points = piece.vertices.iter().copied().chain(middles);
    let mut sides = points.filter_map(|p| cut::side_of(sheet, p));
    let first = sides.next().ok_or("err_cut_undecided")?;
    match sides.all(|side| side == first) {
        true => Ok(first),
        false => Err("err_cut_undecided".into()),
    }
}

/// What of `piece` lies on the side `keep` of `sheet`; `None`: nothing.
pub(crate) fn side(piece: &Body, sheet: &Body, keep: Keep) -> Result<Option<Body>, Failure> {
    let made = recent::run("split", &[&piece.solid, &sheet.solid], &keep, || {
        cut::split(&piece.solid, &sheet.solid, keep)
    });
    match made {
        Ok(made) => {
            let history = &made.history;
            Ok(Some(body::from_history(made.body, history, piece, sheet)))
        }
        Err(SplitError::Empty) => Ok(None),
        Err(SplitError::NoIntersection) => {
            let here = whole_side(&piece.solid, &sheet.solid)? == keep;
            Ok(here.then(|| piece.clone()))
        }
        Err(e) => Err(split_failed(e)),
    }
}

/// Every piece the cutting elements leave of `input`, each with its key.
pub fn cut_all(
    doc: &Document,
    built: &Build,
    def: &Split,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<Vec<Found>, Failure> {
    let input = input.ok_or("err_pd_split_no_body")?;
    let mut found = vec![Found {
        behind: Vec::new(),
        body: input.clone(),
    }];
    for tool in tools(doc, built, def, feature, input, body_of)? {
        let mut next = Vec::new();
        for Found { mut behind, body } in found {
            if let Some(front) = side(&body, &tool.front, Keep::Front)? {
                next.push(Found {
                    behind: behind.clone(),
                    body: front,
                });
            }
            if let Some(back) = side(&body, &tool.back, Keep::Back)? {
                behind.push(tool.id);
                next.push(Found { behind, body: back });
            }
        }
        found = next;
    }
    check_sum(&input.solid, &found, def.gap)?;
    Ok(found)
}

/// Together the pieces are the whole, or less where the cuts have a width.
fn check_sum(whole: &Solid, found: &[Found], gap: f64) -> Result<(), Failure> {
    let Some(all) = solid_properties(whole) else {
        return Ok(());
    };
    let parts: Option<Vec<f64>> = (found.iter())
        .map(|f| solid_properties(&f.body.solid).map(|p| p.volume))
        .collect();
    let Some(parts) = parts else { return Ok(()) };
    let allowed = 1e-6 * all.volume + 1e-6 * all.area;
    let short = all.volume - parts.iter().sum::<f64>();
    if short < -allowed || (gap == 0.0 && short > allowed) {
        return Err("err_pd_split_sum".into());
    }
    Ok(())
}

/// The solid of the Split's own body, where it is not one plain cut. Pieces
/// that have no body are told in `note`.
pub(crate) fn own(
    doc: &Document,
    built: &Build,
    def: &Split,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    if !def.all {
        let input = input.ok_or("err_pd_split_no_body")?;
        let mut kept = input.clone();
        for tool in tools(doc, built, def, feature, input, body_of)? {
            let (sheet, keep) = match tool.other_side {
                false => (&tool.front, Keep::Front),
                true => (&tool.back, Keep::Back),
            };
            kept = side(&kept, sheet, keep)?.ok_or("err_pd_split_own_gone")?;
        }
        return Ok(kept);
    }
    let found = cut_all(doc, built, def, feature, input, body_of)?;
    let own = def.own_key();
    let loose = (found.iter())
        .filter(|f| f.behind != own && !def.bodies.contains(&f.behind))
        .count();
    if loose > 0 {
        *note = Some(Failure {
            key: "warn_pd_split_loose",
            detail: Some(Detail(vec![Word::Raw(loose.to_string())])),
        });
    }
    let mine = found.into_iter().find(|f| f.behind == own);
    Ok(mine.ok_or("err_pd_split_own_gone")?.body)
}

/// The solid a Piece begins its body with.
pub(crate) fn tool(
    doc: &Document,
    built: &Build,
    piece: &Piece,
    feature: FeatureId,
) -> Result<Body, Failure> {
    let Some(maker) = doc.feature(piece.of) else {
        return Err("err_ref_missing".into());
    };
    let made = built.pieces.iter().find(|p| p.0 == piece.of);
    let own = match &maker.kind {
        FeatureKind::Split(split) => Some(split.own_key()),
        FeatureKind::Frame(frame) => made.and_then(|p| crate::frame::own_key(frame, &p.1)),
        // The cavity, in front of the parting face.
        FeatureKind::MouldHalves(_) => Some(Vec::new()),
        _ => return Err("err_ref_missing".into()),
    };
    if own.as_ref() == Some(&piece.behind) {
        return Err("err_piece_taken".into());
    }
    let found = made.and_then(|p| p.1.iter().find(|f| f.behind == piece.behind));
    let found = found.ok_or_else(|| Failure {
        key: "err_piece_gone",
        detail: Some(Detail(vec![Word::Raw(maker.name.clone())])),
    })?;
    // Copied by the piece, so that a pick on it belongs to this body.
    let names = found.body.faces.iter().map(|n| (*n, 1));
    let faces = crate::operations::copied(names, feature);
    Ok(Body::new(found.body.solid.clone(), faces))
}
