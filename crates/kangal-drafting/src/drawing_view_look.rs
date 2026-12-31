// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a view shows beyond its kind (docs/design/product-drawing-options.md):
//! how the edges between tangent faces are drawn, its label, whether it keeps
//! in line with its parent, and of a section what is cut, how deep it looks and
//! how each part is hatched; also the settings a new view starts with. The
//! defaults add nothing.

use crate::drawing::{View, ViewCache};
use crate::drawing_source::Resolved;
use crate::view_pictures::CornerCut;
use crate::view_rules::{EdgeRule, PartRule, PartShow};
use glam::DVec3;
use kangal_kernel::hlr::Rib;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn is_default<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}

/// How the edges between faces that meet tangent are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TangentEdges {
    /// As any other edge.
    #[default]
    Shown,
    Thin,
    Hidden,
}

impl TangentEdges {
    pub const ALL: [TangentEdges; 3] = [
        TangentEdges::Shown,
        TangentEdges::Thin,
        TangentEdges::Hidden,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_tangent_shown",
        "drw_tangent_thin",
        "drw_tangent_hidden",
    ];
}

/// The hatching of a section's cut faces.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HatchLook {
    /// Degrees from the sheet's x.
    #[serde(default = "deg45", skip_serializing_if = "is_45")]
    pub angle: f64,
    /// Paper mm between the lines.
    #[serde(default = "mm2_5", skip_serializing_if = "is_2_5")]
    pub spacing: f64,
    /// Every part of a product its own angle and spacing (ISO 128-50).
    #[serde(default, skip_serializing_if = "is_default")]
    pub per_part: bool,
    /// What is too thin for lines to be seen is filled.
    #[serde(default, skip_serializing_if = "is_default")]
    pub thin_black: bool,
}

fn deg45() -> f64 {
    45.0
}
fn mm2_5() -> f64 {
    crate::drawing_pens::HATCH.1
}
fn is_45(v: &f64) -> bool {
    *v == deg45()
}
fn is_2_5(v: &f64) -> bool {
    *v == mm2_5()
}

impl Default for HatchLook {
    fn default() -> Self {
        HatchLook {
            angle: deg45(),
            spacing: mm2_5(),
            per_part: false,
            thin_black: false,
        }
    }
}

impl HatchLook {
    /// The angle (radians) and spacing for part `row`: neighbours in the
    /// bill of material lean the other way, then stand closer, then at
    /// another angle.
    pub fn pattern(&self, row: usize) -> (f64, f64) {
        const TURN: [(f64, f64); 6] = [
            (0.0, 1.0),
            (90.0, 1.0),
            (0.0, 0.6),
            (90.0, 0.6),
            (-15.0, 1.0),
            (105.0, 1.0),
        ];
        let (turn, share) = if self.per_part {
            TURN[row % TURN.len()]
        } else {
            TURN[0]
        };
        (
            (self.angle + turn).to_radians(),
            (self.spacing * share).max(0.2),
        )
    }
}

impl HatchLook {
    /// The angle (radians) and spacing of cut face `i` of `cache`.
    pub fn of_face(&self, cache: &ViewCache, i: usize) -> (f64, f64) {
        let part = cache.hatch_parts.get(i).copied().unwrap_or(0);
        let look = cache.hatch_looks.get(i).filter(|_| self.per_part);
        let (angle, spacing) = match look {
            Some(k) => {
                let (turn, share) = crate::hatch_looks::look(*k);
                let spacing = (self.spacing * share).max(0.2);
                ((self.angle + turn).to_radians(), spacing)
            }
            None => self.pattern(part),
        };
        match cache.hatch_tilts.get(i) {
            // The direction of the plane takes the place of the usual 45.
            Some(tilt) => (angle + (tilt - deg45()).to_radians(), spacing),
            None => (angle, spacing),
        }
    }
}

/// What a view shows beyond its kind.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct ViewLook {
    #[serde(default, skip_serializing_if = "is_default")]
    pub tangent: TangentEdges,
    /// No name and scale below it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub no_label: bool,
    /// It moves freely, not in line with its parent.
    #[serde(default, skip_serializing_if = "is_default")]
    pub free: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hatch: HatchLook,
    /// Section: the cut faces alone, nothing behind them.
    #[serde(default, skip_serializing_if = "is_default")]
    pub cut_only: bool,
    /// Section: nothing further than this behind the plane, model mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    /// Section: the part numbers of the components left whole.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uncut: Vec<String>,
    /// The flat pattern of the part's sheet metal, with its bend lines.
    #[serde(default, skip_serializing_if = "is_default")]
    pub unfolded: bool,
    /// Section: ribs, webs and stiffeners the plane runs along are not
    /// hatched.
    #[serde(default, skip_serializing_if = "is_default")]
    pub ribs_whole: bool,
    /// The named view of the product whose places its components have here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// The one whose places are drawn thin besides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<String>,
    /// Parts of the product drawn otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartRule>,
    /// Edges drawn otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeRule>,
    /// A quarter or half cut away in a picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner: Option<CornerCut>,
}

impl ViewLook {
    /// Is part `name` left whole in a section: asked for, or a neighbour?
    pub fn leaves_whole(&self, name: &String) -> bool {
        self.uncut.contains(name)
            || crate::view_rules::show_of(&self.parts, name) == PartShow::Phantom
    }

    pub fn is_default(&self) -> bool {
        is_default(self)
    }

    /// Does going from `self` to `other` change what is projected (not only
    /// how it is drawn)?
    pub fn projects_as(&self, other: &ViewLook) -> bool {
        self.cut_only == other.cut_only
            && self.depth == other.depth
            && self.uncut == other.uncut
            && self.unfolded == other.unfolded
            && self.ribs_whole == other.ribs_whole
            && self.scene == other.scene
            && self.second == other.second
            && self.parts == other.parts
            && self.corner == other.corner
    }
}

/// What a view dialog starts with and a view is made with.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ViewDress {
    pub hidden_lines: bool,
    pub axes: bool,
    pub center_marks: bool,
    pub threads: bool,
    pub look: ViewLook,
}

impl ViewDress {
    pub fn of(v: &View) -> ViewDress {
        ViewDress {
            hidden_lines: v.hidden_lines,
            axes: v.axes,
            center_marks: v.center_marks,
            threads: v.threads,
            look: v.look.clone(),
        }
    }

    pub fn put_on(&self, v: &mut View) {
        v.hidden_lines = self.hidden_lines;
        v.axes = self.axes;
        v.center_marks = self.center_marks;
        v.threads = self.threads;
        v.look = self.look.clone();
    }

    /// Does a view dressed as `other` show the same projection?
    pub fn projects_as(&self, other: &ViewDress) -> bool {
        (
            self.hidden_lines,
            self.axes,
            self.center_marks,
            self.threads,
        ) == (
            other.hidden_lines,
            other.axes,
            other.center_marks,
            other.threads,
        ) && self.look.projects_as(&other.look)
    }
}

/// What the Drafting dialogs remember while the program runs.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DraftingMemory {
    /// How the last dimension was written, with its arrows.
    pub dimension: crate::drawing_dim_look::DimLook,
    pub arrow: crate::drawing_dim::StoredArrow,
    /// How the last view of each kind (by command) was dressed.
    pub views: BTreeMap<&'static str, ViewDress>,
}

/// Which part each of a source's solids belongs to, and what it is called:
/// the rows of its bill of material (a part's solids: their place).
#[derive(Clone, Debug, Default)]
pub struct Parts {
    pub rows: Vec<usize>,
    pub names: Vec<String>,
    /// Their ribs, each with the direction across it.
    pub ribs: Vec<(Rib, DVec3)>,
}

impl Parts {
    pub fn of(r: &Resolved) -> Parts {
        Parts {
            rows: (0..r.solids.len())
                .map(|i| r.solid_rows.get(i).copied().flatten().unwrap_or(i))
                .collect(),
            names: r.bom.iter().map(|b| b.part_number.clone()).collect(),
            ribs: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbouring_parts_are_hatched_apart() {
        let mut h = HatchLook::default();
        assert_eq!(h.pattern(3), h.pattern(0));
        h.per_part = true;
        let all: Vec<_> = (0..6).map(|i| h.pattern(i)).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|b| a != b), "{all:?}");
        }
    }
}
