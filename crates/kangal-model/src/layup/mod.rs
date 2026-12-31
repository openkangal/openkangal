// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies laid on a surface (docs/design/composites.md, "In a part").
//!
//! One feature holds all that is laid on one surface: the ply materials, the
//! direction of 0 degrees, and either the plies themselves or zones with a
//! laminate each, from which the plies follow. Its solid is that of the plies
//! with steps where they end. What the commands ask of it (the layers at a
//! point, draping, flat patterns, the ply book) comes from [`resolve`], which
//! needs no solid.

mod after;
mod book;
mod build;
mod cell_net;
mod cut;
mod draped;
mod file;
mod mirrored;
mod on_cells;
pub(crate) mod out_of;
mod seam;
mod start;
mod table;
mod zero;

pub use after::{after, After};
pub use book::{book, book_after, BookRow, Cut, Left};
pub use build::{resolve, tool, Laid};
pub use cell_net::{cells_of, CellNet};
pub use draped::cloths;
pub use file::{FileError, LayupFile};
pub use kangal_layup::out_of::{Squeezed, Told};
pub use kangal_layup::{Cloth, LayupError};
pub use mirrored::Mirrored;
pub use on_cells::{on_cells, OnCells};
pub use out_of::{OutOf, OutOfCore, Source};
pub use seam::{Against, SeamRules, Seamed};
pub use table::{BorderRow, Ending, TableRow};

use crate::doc::{FeatureId, Reference};
use kangal_composite::{typical::typical, CompositeError, Layer, PlyMaterial, Stack};
pub use kangal_composite::{Core as PlyCore, Kind as PlyKind, NamedStack};
use serde::{Deserialize, Serialize};

/// One ply, the first one on the surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlyRow {
    pub name: String,
    /// Which one of [`Layup::materials`].
    pub material: usize,
    /// Degrees from the direction of the layup, anticlockwise seen from the top.
    pub angle: f64,
    /// The closed curves around it; `None`: the whole surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contour: Option<Reference>,
    /// Curves from edge to edge along which it is cut into pieces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<Reference>,
    /// More such cuts, straight through the start of the ply: degrees from the
    /// direction of the layup there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cut_angles: Vec<f64>,
    /// How far it is cut back from its contour all round; below 0 let out, mm.
    #[serde(default, skip_serializing_if = "is_none")]
    pub back: f64,
    /// In place of a contour a rule that says where it lies, as
    /// [`kangal_layup::Rule`] reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
}

/// What 0 degrees is measured by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZeroBy {
    /// One direction, or curves with [`Layup::follow`].
    #[default]
    Direction,
    /// Round the axis that is picked.
    Round,
    /// Away from the axis or the point that is picked.
    Radial,
}

impl ZeroBy {
    fn is_direction(&self) -> bool {
        *self == ZeroBy::Direction
    }
}

/// 0 degrees turned at a place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TurnRow {
    /// mm.
    pub at: [f64; 3],
    /// Degrees, anticlockwise seen from the top.
    pub angle: f64,
}

/// A part of the surface with the same laminate all over.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZoneRow {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contour: Option<Reference>,
    /// From the surface up, as it is written: `[45/-45/0/90]s`; stacks of
    /// [`Layup::stacks`] may stand in it by their names.
    pub laminate: String,
    /// As that of a ply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// In place of a contour a cell of [`Layup::net`]: so many of its curves of
    /// either direction lie before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<[usize; 2]>,
    /// It is a strip between two zones: it has no laminate, and the plies that
    /// end between the two end spread over it. The share of its width that is
    /// left free at both sides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strip: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layup {
    /// A whole surface; `None` until one is picked.
    pub surface: Option<Reference>,
    /// Laid on the side against the normal of the surface.
    pub flip: bool,
    /// The direction of 0 degrees: a line, an edge, an axis.
    pub direction: Option<Reference>,
    /// `direction` holds curves, and 0 degrees follows them over the surface.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow: bool,
    /// `direction` holds an axis or a point, and 0 degrees goes round it or
    /// away from it.
    #[serde(default, skip_serializing_if = "ZeroBy::is_direction")]
    pub zero: ZeroBy,
    /// By how much 0 degrees is turned at places; between them it is mixed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub turns: Vec<TurnRow>,
    /// Laminates with names, which the written ones may use.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stacks: Vec<NamedStack>,
    /// Between the edges of a core and the surface, degrees; 0: upright.
    #[serde(default, skip_serializing_if = "is_none")]
    pub slant: f64,
    pub materials: Vec<PlyMaterial>,
    pub plies: Vec<PlyRow>,
    /// Zones in place of plies: the plies are made from them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<ZoneRow>,
    /// Curves over the surface whose cells are zones.
    #[serde(default, skip_serializing_if = "CellNet::is_empty")]
    pub net: CellNet,
    /// Plies that fill a solid, in place of plies and zones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_of: Option<OutOf>,
    /// The plies told by the zones they lie in; then the laminates of the
    /// zones do not count.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub table: Vec<TableRow>,
    /// Borders of two zones with steps of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub borders: Vec<BorderRow>,
    /// Closed curves around fields in which no ply should end and no seam
    /// lies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_free: Option<Reference>,
    /// How much wider these fields are taken, mm.
    #[serde(default, skip_serializing_if = "is_none")]
    pub keep_margin: f64,
    /// Plies that are wider than their roll are divided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seams: Option<SeamRules>,
    /// Length over height of the steps between zones (parameter `Slope`); out of
    /// a solid what they are held against.
    pub slope: f64,
    /// It is the picture of another layup, and only `solid` counts beside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<Mirrored>,
    /// Without it the plies leave the body as it is.
    pub solid: bool,
    /// What is cut around every ply and trimmed off after curing, mm.
    #[serde(default, skip_serializing_if = "is_none")]
    pub border: f64,
    /// How far the pieces of a ply lie on each other where they meet; below 0
    /// the gap between them, mm.
    #[serde(default, skip_serializing_if = "is_none")]
    pub joint: f64,
    /// How far the straight cuts of plies that are cut alike are moved apart,
    /// mm.
    #[serde(default, skip_serializing_if = "is_none")]
    pub stagger: f64,
    /// Over so many places the joints of plies cut alike are spread.
    #[serde(default = "three", skip_serializing_if = "is_three")]
    pub places: usize,
}

fn three() -> usize {
    3
}

fn is_three(v: &usize) -> bool {
    *v == three()
}

fn is_none(v: &f64) -> bool {
    *v == 0.0
}

impl Default for Layup {
    fn default() -> Self {
        Layup {
            surface: None,
            flip: false,
            direction: None,
            follow: false,
            zero: ZeroBy::Direction,
            turns: Vec::new(),
            stacks: Vec::new(),
            slant: 0.0,
            materials: typical(),
            plies: Vec::new(),
            zones: Vec::new(),
            net: CellNet::default(),
            out_of: None,
            table: Vec::new(),
            borders: Vec::new(),
            keep_free: None,
            keep_margin: 0.0,
            seams: None,
            slope: 20.0,
            mirrored: None,
            solid: true,
            border: 0.0,
            joint: 0.0,
            stagger: 0.0,
            places: three(),
        }
    }
}

impl Layup {
    /// Of the plies and zones, with the cuts and the fields kept free, and the
    /// plane of a picture.
    fn contours(&self) -> impl Iterator<Item = &Reference> {
        let plies = (self.plies.iter()).flat_map(|p| p.contour.iter().chain(&p.cut));
        let zones = self.zones.iter().flat_map(|z| &z.contour);
        let net = self.net.curves.iter().flatten();
        let mirror = self.mirrored.iter().map(|m| &m.plane);
        let own = plies.chain(zones).chain(net).chain(&self.keep_free);
        own.chain(mirror)
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let own = self.surface.iter().chain(&self.direction);
        let read = own.chain(self.contours()).flat_map(|r| r.features());
        let first = self.mirrored.iter().map(|m| m.layup);
        read.chain(self.solid_of()).chain(first)
    }

    /// The body the plies come from: it is read as it is at its end.
    pub fn solid_of(&self) -> Option<FeatureId> {
        self.out_of.as_ref().and_then(|o| o.solid)
    }

    /// Does the feature make the core of a solid, and not its plies?
    pub fn makes_core(&self) -> bool {
        let core = self.out_of.as_ref().and_then(|o| o.core);
        core.is_some_and(|c| c.body)
    }

    /// Does it make the solid of its plies, which later features can cut?
    pub fn makes_plies(&self) -> bool {
        self.solid && !self.makes_core()
    }

    /// All references but the body of [`Layup::solid_of`], to be changed.
    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        let plies = (self.plies.iter_mut()).flat_map(|p| p.contour.iter_mut().chain(&mut p.cut));
        let zones = self.zones.iter_mut().flat_map(|z| &mut z.contour);
        let own = self.surface.iter_mut().chain(&mut self.direction);
        let net = self.net.curves.iter_mut().flatten();
        let mirror = self.mirrored.iter_mut().map(|m| &mut m.plane);
        let more = net.chain(&mut self.keep_free).chain(mirror);
        own.chain(plies).chain(zones).chain(more)
    }

    /// Plies over the whole surface in place of those that are there, from a
    /// written laminate of one material.
    pub fn write(&mut self, laminate: &str, material: usize) -> Result<(), CompositeError> {
        let stack = Stack::read_with(laminate, material, &self.stacks)?;
        self.zones.clear();
        self.table.clear();
        self.borders.clear();
        self.plies.clear();
        for layer in stack.layers {
            self.add(layer.material, layer.angle);
        }
        Ok(())
    }

    /// One more ply on top, over the whole surface.
    pub fn add(&mut self, material: usize, angle: f64) {
        self.plies.push(PlyRow {
            name: self.free_name(),
            material,
            angle,
            contour: None,
            cut: None,
            cut_angles: Vec::new(),
            back: 0.0,
            rule: None,
        });
    }

    fn free_name(&self) -> String {
        let taken = |n: &String| self.plies.iter().any(|p| p.name == *n);
        let mut names = (self.plies.len() + 1..).map(|n| format!("Ply.{n}"));
        names.find(|n| !taken(n)).unwrap_or_default()
    }

    /// The other half: the plies again in the opposite order.
    pub fn mirror(&mut self) {
        for n in (0..self.plies.len()).rev() {
            let own = PlyRow {
                name: self.free_name(),
                ..self.plies[n].clone()
            };
            self.plies.push(own);
        }
    }

    /// The laminate where all plies lie.
    pub fn stack(&self) -> Stack {
        let layer = |p: &PlyRow| Layer::new(p.material, p.angle);
        Stack::new(self.plies.iter().map(layer).collect())
    }
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod file_tests;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "surface_tests.rs"]
mod surface_tests;
