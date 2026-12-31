// SPDX-License-Identifier: AGPL-3.0-or-later
//! How single parts and single edges of a view are drawn (docs/design/
//! drawing-parts.md, "Parts and edges"): a part left out, thin or as a
//! neighbour, an edge not drawn or with another line.

use crate::drawing::{View, ViewCache};
use crate::drawing_dim::GeomRef;
use serde::{Deserialize, Serialize};

/// The line an edge is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EdgePen {
    /// As every edge of its kind.
    #[default]
    Own,
    /// Not at all; its dimensions stay.
    Off,
    Thin,
    Dashed,
    /// Thin, a long dash and two dots: what is not part of the piece, or is
    /// shown in another place.
    Phantom,
}

impl EdgePen {
    pub const ALL: [EdgePen; 5] = [
        EdgePen::Off,
        EdgePen::Thin,
        EdgePen::Dashed,
        EdgePen::Phantom,
        EdgePen::Own,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_edge_off",
        "drw_edge_thin",
        "drw_edge_dashed",
        "drw_edge_phantom",
        "drw_edge_own",
    ];

    pub fn is_own(&self) -> bool {
        *self == EdgePen::Own
    }
}

/// An edge drawn otherwise; it is looked up again like that of a dimension.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgeRule {
    pub at: GeomRef,
    pub pen: EdgePen,
}

/// How a part of a product is drawn in a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PartShow {
    /// As any other.
    #[default]
    Whole,
    Off,
    Thin,
    /// As a neighbour: thin with two dots, and never cut.
    Phantom,
}

impl PartShow {
    pub const ALL: [PartShow; 4] = [
        PartShow::Whole,
        PartShow::Off,
        PartShow::Thin,
        PartShow::Phantom,
    ];

    pub fn key(self) -> &'static str {
        match self {
            PartShow::Whole => "drw_part_whole",
            PartShow::Off => "drw_part_off",
            PartShow::Thin => "drw_part_thin",
            PartShow::Phantom => "drw_part_phantom",
        }
    }

    /// The one after it, for a row that is clicked.
    pub fn next(self) -> PartShow {
        let at = PartShow::ALL.iter().position(|s| *s == self).unwrap_or(0);
        PartShow::ALL[(at + 1) % PartShow::ALL.len()]
    }

    pub(crate) fn pen(self) -> EdgePen {
        match self {
            PartShow::Whole | PartShow::Off => EdgePen::Own,
            PartShow::Thin => EdgePen::Thin,
            PartShow::Phantom => EdgePen::Phantom,
        }
    }
}

/// A part drawn otherwise, by its part number.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartRule {
    pub part: String,
    pub show: PartShow,
}

/// How part `name` is drawn; the last rule for it counts.
pub fn show_of(rules: &[PartRule], name: &str) -> PartShow {
    let rule = rules.iter().rev().find(|r| r.part == name);
    rule.map_or(PartShow::Whole, |r| r.show)
}

fn give(cache: &mut ViewCache, r: &EdgeRule) {
    let edge = Some(r.at.edge);
    for e in cache.edges.iter_mut().filter(|e| e.source == edge) {
        e.pen = r.pen;
    }
}

/// Looks the edges with a line of their own up again after a projection and
/// gives them that line. One that is not found waits for its edge.
pub fn follow_edges(v: &mut View) {
    let rules = &mut v.look.edges;
    for r in rules {
        if r.at.resolve(&v.cache) {
            give(&mut v.cache, r);
        }
    }
}

/// Draws the edge `at` of `v` with `pen` from now on.
pub fn draw_edge(v: &mut View, at: GeomRef, pen: EdgePen) {
    v.look.edges.retain(|r| r.at.edge != at.edge);
    let rule = EdgeRule { at, pen };
    give(&mut v.cache, &rule);
    if !pen.is_own() {
        v.look.edges.push(rule);
    }
}
