// SPDX-License-Identifier: AGPL-3.0-or-later
//! Trim (docs/design/cutting-tools.md, surface-options.md §13): two or more
//! surfaces, or curves, cut by each other, each keeping one side, the kept
//! pieces joined into one surface or curve. A geometry feature.
//!
//! From the third element on, each one and what the elements before it have
//! made cut each other. Names: a kept face (or edge) is the input's, copied
//! by the feature as copy `k + 1` for element `k`.

use crate::body::{Body, Failure};
use crate::build::Build;
use crate::cutting::{element, keep, split_failed};
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::FaceName;
use crate::operations::BodyOf;
use kangal_kernel::boolean::split as cut;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::sew::{self, JoinOptions};
use kangal_kernel::wireframe::Piece;
use serde::{Deserialize, Serialize};

pub use crate::surface_trim_pieces::TrimPieces;

/// Trim: two surfaces, or curves, cut by each other, and more that are cut with
/// what these make.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trim {
    /// The first whole surface; `None` until one is picked.
    pub first: Option<Reference>,
    /// The second whole surface.
    pub second: Option<Reference>,
    /// The first keeps the side the second's normal points away from
    /// (Other side / next element on the first).
    pub other_first: bool,
    /// The second keeps the side the first's normal points away from.
    pub other_second: bool,
    /// The elements after the second, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<TrimNext>,
    /// Of curves: the pieces between their crossings that are kept, when they
    /// were chosen one by one; the sides then have no say.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<TrimPiece>,
}

/// A piece of a curve between two crossings: its curve and the curves that
/// cross it at its ends, by their places among the elements (from 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrimPiece {
    pub element: u32,
    /// Absent: the piece begins where its curve does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<u32>,
    /// Absent: it ends where its curve does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<u32>,
    /// Which of the pieces between the same two, along the curve.
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub nth: u32,
}

/// An element after the second one of a Trim.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrimNext {
    pub element: Reference,
    /// It keeps the other side of what the elements before it made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub other_side: bool,
    /// What the elements before it made keeps its other side.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub other_before: bool,
}

impl Trim {
    pub fn new() -> Trim {
        Trim::default()
    }

    /// Every element, in order.
    pub fn elements(&self) -> impl Iterator<Item = &Reference> {
        let two = self.first.iter().chain(self.second.iter());
        two.chain(self.more.iter().map(|m| &m.element))
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.elements().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        let two = self.first.iter_mut().chain(self.second.iter_mut());
        two.chain(self.more.iter_mut().map(|m| &mut m.element))
    }
}

/// An element, or what several have made so far, with the input name and the
/// copy number of every face (of every edge of a curve).
struct Part {
    solid: Solid,
    names: Vec<(FaceName, u32)>,
}

impl Part {
    fn is_curve(&self) -> bool {
        self.solid.kind() == Some(BodyKind::Wire)
    }
}

/// The result of a Trim: each element cut by the others, the kept pieces
/// joined.
pub fn trim(
    doc: &Document,
    built: &Build,
    def: &Trim,
    feature: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let me = feature.unwrap_or(FeatureId(0));
    let a = def.first.as_ref().ok_or("err_gsd_trim_no_first")?;
    let b = def.second.as_ref().ok_or("err_gsd_trim_no_second")?;
    let elements: Vec<&Reference> = def.elements().collect();
    let twice = |k: usize| {
        elements[..k]
            .iter()
            .any(|r| r.features() == elements[k].features())
    };
    if (1..elements.len()).any(twice) {
        return Err("err_cut_same".into());
    }
    if !def.pieces.is_empty() {
        return TrimPieces::of(doc, built, def, body_of)?.kept(&def.pieces, me);
    }
    let part = |r: &Reference, number: u32| -> Result<Part, Failure> {
        let body = element(doc, built, r, body_of)?;
        let names: Vec<FaceName> = match body.solid.kind() {
            Some(BodyKind::Sheet) => body.faces.clone(),
            Some(BodyKind::Wire) => (0..body.solid.edges.len())
                .map(|e| crate::operations::edge_name(&body, e, me))
                .collect(),
            _ => return Err("err_gsd_trim_curves".into()),
        };
        Ok(Part {
            solid: body.solid.clone(),
            names: names.into_iter().map(|n| (n, number)).collect(),
        })
    };
    let mut made = together(
        part(a, 1)?,
        part(b, 2)?,
        [def.other_first, def.other_second],
    )?;
    for (k, next) in def.more.iter().enumerate() {
        let sides = [next.other_before, next.other_side];
        made = together(made, part(&next.element, k as u32 + 3)?, sides)?;
    }
    let curve = made.is_curve();
    let names = made.names.into_iter();
    Ok(if curve {
        crate::operations::named_wire(made.solid, names, me)
    } else {
        Body::new(made.solid, crate::operations::copied(names, me))
    })
}

/// Two parts cut by each other, each keeping its `other` side or the usual
/// one, joined.
fn together(a: Part, b: Part, other: [bool; 2]) -> Result<Part, Failure> {
    let pieces = match (a.is_curve(), b.is_curve()) {
        (true, true) => [curve_cut(&a, &b, other[0])?, curve_cut(&b, &a, other[1])?],
        (false, false) => [
            surface_cut(&a, &b, other[0])?,
            surface_cut(&b, &a, other[1])?,
        ],
        _ => return Err("err_gsd_trim_curves".into()),
    };
    let joined = sew::join(
        &[&pieces[0].solid, &pieces[1].solid],
        &JoinOptions::default(),
    )
    .map_err(|_| Failure::from("err_gsd_trim_join"))?;
    let from = if a.is_curve() {
        &joined.edges
    } else {
        &joined.faces
    };
    let names = from.iter().map(|&(k, i)| pieces[k].names[i]).collect();
    Ok(Part {
        solid: joined.body,
        names,
    })
}

/// The kept side of a surface.
fn surface_cut(part: &Part, by: &Part, other: bool) -> Result<Part, Failure> {
    let made = cut::split(&part.solid, &by.solid, keep(other)).map_err(split_failed)?;
    let names = (made.history.faces.iter())
        .map(|f| part.names[f.source.face])
        .collect();
    Ok(Part {
        solid: made.body,
        names,
    })
}

/// The kept piece of a curve: the one from its start to where the other
/// crosses it (orientation 1, measured), or the one to its end.
fn curve_cut(part: &Part, by: &Part, other: bool) -> Result<Part, Failure> {
    let crossing: Vec<Piece> = (by.solid.edges.iter())
        .map(|e| (e.curve.clone(), [e.t0, e.t1]))
        .collect();
    let kept = cut::split_curve(&part.solid, &crossing, &[], other).map_err(split_failed)?;
    let curves: Vec<_> = kept.iter().map(|(c, t, _)| (c.clone(), *t)).collect();
    Ok(Part {
        solid: kangal_kernel::body::wire(&curves).map_err(|_| Failure::from("err_cut_failed"))?,
        names: kept.iter().map(|p| part.names[p.2]).collect(),
    })
}
