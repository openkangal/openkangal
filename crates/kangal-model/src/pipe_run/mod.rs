// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pipe Run (Part Design, docs/design/pipes.md): corner points, the sizes of a
//! class, and what stands in the run. Elbows, flanges, cut lengths and the
//! list of parts are worked out by `kangal_pipe` at every update; the feature
//! keeps none of them.
//!
//! A size with a height is a duct or, open above, a cable tray
//! (`section.rs`); a conduit is a round pipe that is bent. Holders are places,
//! told and listed, not drawn: they are parts of their own.
//!
//! Names of faces are those of a tube (`Side`, `StartCap`, `EndCap`); the
//! element tells which stretch or flange they belong to (`solid.rs`).

mod section;
mod sheets;
mod solid;
#[cfg(test)]
mod tests;
mod worked;

pub use sheets::parts;
pub use solid::{made, tool};
pub use worked::{worked, Finding, Worked};

use crate::cable_bundle::Down;
use crate::doc::{FeatureId, Reference};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PipeRun {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<PipePoint>,
    /// Valves, flange pairs and seams, in any order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<PipeItem>,
    /// The table of the class: a row for every size.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub class: Vec<PipeSize>,
    /// The row of the class this run takes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub size: String,
    #[serde(default)]
    pub corners: PipeCorners,
    /// A flange at the first point, at the last one.
    #[serde(default)]
    pub flanged: [bool; 2],
    /// The drop of level legs over their level length (parameter `Fall`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fall: f64,
    #[serde(default)]
    pub down: Down,
    /// So far an elbow is turned at its welds, rad (`Give`).
    pub give: f64,
    /// The thickness of a layer round the pipe, mm (`Cover`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cover: f64,
    /// Lost at every cut, mm (`SawCut`).
    pub saw: f64,
    /// Holders stand no farther apart than this, mm (`HolderSpacing`); 0: none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub holders: f64,
}

impl Default for PipeRun {
    fn default() -> Self {
        PipeRun {
            points: Vec::new(),
            items: Vec::new(),
            class: Vec::new(),
            size: String::new(),
            corners: PipeCorners::Long,
            flanged: [false; 2],
            fall: 0.0,
            down: Down::MinusZ,
            give: 1f64.to_radians(),
            cover: 0.0,
            saw: 3.0,
            holders: 0.0,
        }
    }
}

/// A corner or an end of the run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PipePoint {
    /// Where it is without `place`, mm.
    pub at: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Reference>,
}

/// Something that parts a leg.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PipeItem {
    /// As the list of parts calls it; empty: flanges or a weld alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The leg it stands in, from 1 on.
    pub leg: u32,
    /// From the first point of the leg, mm.
    pub at: f64,
    /// mm.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub length: f64,
    /// Between flanges; else welded in.
    pub flanged: bool,
}

impl Default for PipeItem {
    fn default() -> Self {
        PipeItem {
            name: String::new(),
            leg: 1,
            at: 0.0,
            length: 0.0,
            flanged: true,
        }
    }
}

/// A size of a class, mm. What is 0 the class does not have.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PipeSize {
    pub name: String,
    /// The diameter; of a duct or tray the width.
    pub outer: f64,
    pub wall: f64,
    /// Of a duct or tray (`section.rs`); 0: it is round.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub height: f64,
    /// Open above: a tray.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
    /// The radius of the middle line of a long and of a short elbow.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub long: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub short: f64,
    /// From the face of a flange to the pipe, with the gap of its weld.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub flange: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub flange_diameter: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub flange_thickness: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gasket: f64,
    /// Left open for a weld.
    pub gap: f64,
    /// The longest piece; 0: any.
    pub stock: f64,
    /// Of one flange joint, in words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bolts: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    /// The pressure the class is made for, MPa; 0: not told.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pressure: f64,
}

impl Default for PipeSize {
    fn default() -> Self {
        PipeSize {
            name: String::new(),
            outer: 0.0,
            wall: 0.0,
            height: 0.0,
            open: false,
            long: 0.0,
            short: 0.0,
            flange: 0.0,
            flange_diameter: 0.0,
            flange_thickness: 0.0,
            gasket: 0.0,
            gap: 2.0,
            stock: 6000.0,
            bolts: String::new(),
            material: String::new(),
            pressure: 0.0,
        }
    }
}

/// How a corner is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipeCorners {
    /// The long elbow of the class.
    #[default]
    Long,
    Short,
    /// The pipe itself is bent, to this radius of its middle line, mm.
    Bent(f64),
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl PipeRun {
    /// Features it is tied to.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let picked = self.points.iter().filter_map(|p| p.place.as_ref());
        picked.flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.points.iter_mut().filter_map(|p| p.place.as_mut())
    }

    /// The row of the class the run takes. A class of one row needs no name.
    pub fn row(&self) -> Option<&PipeSize> {
        match (self.size.as_str(), self.class.as_slice()) {
            ("", [only]) => Some(only),
            (name, all) => all.iter().find(|s| s.name == name),
        }
    }
}
