// SPDX-License-Identifier: AGPL-3.0-or-later
//! Welds as things of a product (docs/design/welds.md): where a seam runs, its
//! size and how it is made, kept once. The list, the mass, the sign on a
//! drawing and the study all read it here, by its number.

pub mod lines;
mod metal;
mod run;
#[cfg(test)]
mod tests;
pub mod words;

/// The formulas of the section and of the wire.
pub use kangal_standard::weld as section;
pub use metal::{Bar, Metal};
pub use run::{now, of, weighs, Now, Run};

use crate::asm_constraint::ElementRef;
use crate::product::{ComponentId, Product};
use kangal_standard::weld::{leg_of, Groove, Prepared};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Shares the ids of components and constraints (`Product::next_id`).
pub type SeamId = u64;

/// kg/m3, of a filler for steel.
pub const FILLER: f64 = 7850.0;

fn filler() -> f64 {
    FILLER
}

fn is_filler(v: &f64) -> bool {
    *v == FILLER
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// A weld between two parts of a product.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seam {
    pub id: SeamId,
    /// On the drawing, in the list and in the study; never given twice.
    pub number: u32,
    /// `Weld.1`.
    pub name: String,
    /// The faces of the first part and those of the second.
    pub sides: [Vec<ElementRef>; 2],
    /// The edges it runs along; none: they are found from the faces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<ElementRef>,
    pub bead: Bead,
    /// Left free at the start and at the end, mm.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub start: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub end: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pieces: Option<Pieces>,
    /// Made where the thing is put up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_site: bool,
    /// The process and the quality, as they go on the drawing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub process: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quality: String,
    /// Of the filler, kg/m3.
    #[serde(default = "filler", skip_serializing_if = "is_filler")]
    pub density: f64,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Bead {
    /// In a corner.
    Fillet {
        size: Size,
        /// How far its face bulges, mm.
        #[serde(default, skip_serializing_if = "is_zero")]
        raised: f64,
    },
    /// Between the ends of two plates, its faces flush.
    Butt {
        #[serde(default)]
        groove: Groove,
        gap: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        land: f64,
        /// Of a V the whole angle, else that of one plate, rad.
        #[serde(default, skip_serializing_if = "is_zero")]
        angle: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        radius: f64,
        /// How deep it holds, mm. Absent: through.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth: Option<f64>,
    },
}

/// The size of a fillet, mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Size {
    /// `a`: the height of its triangle.
    Throat(f64),
    /// `z`: along both plates.
    Leg(f64),
    /// Along the first and along the second.
    Legs(f64, f64),
}

/// Pieces of `length` with `gap` clear between them, mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pieces {
    pub length: f64,
    pub gap: f64,
}

impl Size {
    /// The legs in a corner of `angle`.
    pub fn legs(self, angle: f64) -> [f64; 2] {
        match self {
            Size::Throat(a) => [leg_of(a, angle); 2],
            Size::Leg(z) => [z; 2],
            Size::Legs(a, b) => [a, b],
        }
    }
}

impl Bead {
    pub fn groove(&self) -> Option<Prepared> {
        match *self {
            Bead::Butt {
                groove,
                gap,
                land,
                angle,
                radius,
                ..
            } => Some(Prepared {
                groove,
                gap,
                land,
                angle,
                radius,
            }),
            Bead::Fillet { .. } => None,
        }
    }

    fn sound(&self) -> bool {
        let above = |v: f64| v.is_finite() && v > 0.0;
        let good = |v: f64| v.is_finite() && v >= 0.0;
        match *self {
            Bead::Fillet { size, raised } => {
                good(raised)
                    && match size {
                        Size::Throat(v) | Size::Leg(v) => above(v),
                        Size::Legs(a, b) => above(a) && above(b),
                    }
            }
            Bead::Butt {
                gap,
                land,
                angle,
                radius,
                depth,
                ..
            } => [gap, land, angle, radius].into_iter().all(good) && depth.is_none_or(above),
        }
    }
}

impl Seam {
    pub fn sound(&self) -> bool {
        let good = |v: f64| v.is_finite() && v >= 0.0;
        self.sides.iter().all(|s| !s.is_empty())
            && self.bead.sound()
            && good(self.start)
            && good(self.end)
            && (self.density.is_finite() && self.density > 0.0)
            && (self.pieces).is_none_or(|p| p.length.is_finite() && p.length > 0.0 && good(p.gap))
    }

    fn elements(&self) -> impl Iterator<Item = &ElementRef> {
        self.sides.iter().flatten().chain(&self.edges)
    }
}

impl Product {
    pub fn seam(&self, id: SeamId) -> Option<&Seam> {
        self.welds.iter().find(|w| w.id == id)
    }

    /// Adds `seam` under a new id, number and name.
    pub fn add_seam(&mut self, mut seam: Seam) -> SeamId {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let last = self.welds.iter().map(|w| w.number).max().unwrap_or(0);
        self.next_weld = self.next_weld.max(last + 1);
        (seam.id, seam.number) = (id, self.next_weld);
        seam.name = format!("Weld.{}", seam.number);
        self.next_weld += 1;
        self.welds.push(seam);
        id
    }

    pub fn remove_seams(&mut self, ids: &[u64]) {
        self.welds.retain(|w| !ids.contains(&w.id));
    }

    /// Drops the welds of parts that are gone; `ids` are the components left.
    pub(crate) fn prune_seams(&mut self, ids: &[ComponentId]) {
        let there = |w: &Seam| w.elements().all(|e| ids.contains(&e.component));
        self.welds.retain(there);
    }

    pub(crate) fn check_seams(&self, seen: &mut Vec<u64>) -> Result<(), (&'static str, String)> {
        for (i, w) in self.welds.iter().enumerate() {
            let twice = self.welds[..i].iter().any(|o| o.number == w.number);
            if seen.contains(&w.id) || w.id >= self.next_id || twice || w.number == 0 {
                return Err(("chk_weld_id", w.name.clone()));
            }
            seen.push(w.id);
            if !w.sound() {
                return Err(("chk_weld_values", w.name.clone()));
            }
        }
        Ok(())
    }
}
