// SPDX-License-Identifier: AGPL-3.0-or-later
//! The data of a kept pattern of sketch elements: which elements are copies
//! of which, and how they are laid out (docs/design/sketch-options.md).

use crate::sketch::{ConstraintKind, ElementId, Ref};
use serde::{Deserialize, Serialize};

/// One copy of a pattern.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PatternCopy {
    /// The copies of the pattern's elements, in their order.
    pub elements: Vec<Ref>,
    /// How many steps it stands from the original along each direction
    /// (around the centre: the first).
    pub step: [i32; 2],
}

/// One direction of a pattern in rows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PatternAlong {
    /// The line or axis it runs along; free to turn without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<Ref>,
    /// Against the line's direction.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
}

/// How the copies of a pattern are laid out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PatternLayout {
    /// Rows and columns with one step each, free or along a line or axis;
    /// the steps are held by ordinary dimensions between the original and
    /// its neighbours.
    Rows { directions: [PatternAlong; 2] },
    /// Around a point, `value` radians from one copy to the next.
    Circle {
        center: Ref,
        value: f64,
        /// The copies turn with their place; otherwise they stay upright.
        turned: bool,
    },
    /// At even steps along a curve, measured on it, from the place on it
    /// nearest to the original.
    Curve {
        curve: Ref,
        step: CurveStep,
        /// Against the curve's direction.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        reversed: bool,
        /// The copies turn with the curve; otherwise they stay upright.
        turned: bool,
        /// The original too is held: one step from the curve's start (or
        /// its end, reversed).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        inset: bool,
    },
}

/// How far it is from one copy to the next along a curve.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum CurveStep {
    /// This many steps fill what the curve has from the original on, or all
    /// of a closed curve.
    Share(i32),
    /// This length of the curve, mm.
    Length(f64),
}

impl PatternLayout {
    pub fn refs(&self) -> Vec<Ref> {
        match self {
            PatternLayout::Rows { directions } => {
                directions.iter().filter_map(|d| d.line).collect()
            }
            PatternLayout::Circle { center, .. } => vec![*center],
            PatternLayout::Curve { curve, .. } => vec![*curve],
        }
    }

    pub fn map(&mut self, mut f: impl FnMut(&mut Ref)) {
        match self {
            PatternLayout::Rows { directions } => directions
                .iter_mut()
                .filter_map(|d| d.line.as_mut())
                .for_each(f),
            PatternLayout::Circle { center, .. } => f(center),
            PatternLayout::Curve { curve, .. } => f(curve),
        }
    }
}

/// `kind` (a pattern) without element `id`: a copy goes alone, an element of
/// the original goes with its copies' place in the pattern. `None` when
/// nothing of the pattern is left or it has lost its centre or direction.
/// Other kinds are `None`.
pub fn without(kind: &ConstraintKind, id: ElementId) -> Option<ConstraintKind> {
    let ConstraintKind::Pattern {
        source,
        copies,
        layout,
    } = kind
    else {
        return None;
    };
    let is = |r: &Ref| r.element() == Some(id);
    if layout.refs().iter().any(is) {
        return None;
    }
    let keep: Vec<bool> = source.iter().map(|r| !is(r)).collect();
    let kept = |refs: &[Ref]| -> Vec<Ref> {
        refs.iter()
            .zip(&keep)
            .filter(|(_, k)| **k)
            .map(|(r, _)| *r)
            .collect()
    };
    let copies: Vec<PatternCopy> = copies
        .iter()
        .filter(|c| !c.elements.iter().any(is))
        .map(|c| PatternCopy {
            elements: kept(&c.elements),
            step: c.step,
        })
        .collect();
    let source = kept(source);
    (!source.is_empty() && !copies.is_empty()).then(|| ConstraintKind::Pattern {
        source,
        copies,
        layout: layout.clone(),
    })
}
