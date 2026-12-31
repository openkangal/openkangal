// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cable Bundle (Part Design, docs/design/cable-bundles.md): points a bundle
//! passes, the runs between them and the wires that go through. The feature
//! keeps these tables; the lines, thicknesses and lengths are worked out by
//! `kangal_cable` at every update, so a bundle follows the part it is tied to.
//!
//! Names: `Side` with the number of the run, `StartCap` and `EndCap` with that
//! of the run that ends there, `OtherSide` with the number of the point for the
//! knot where runs meet.

mod sheets;
mod solid;
#[cfg(test)]
mod tests;
mod worked;

pub use sheets::{flat, lengths};
pub(crate) use solid::along_line;
pub use solid::{made, tool};
pub use worked::{worked, Finding, Worked, WorkedRun, WorkedWire};

use crate::doc::{FeatureId, Reference};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CableBundle {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<BundlePoint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<BundleRun>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wires: Vec<BundleWire>,
    /// The diameter of a run over the root of the sum of the squares of those
    /// of its wires (parameter `Packing`).
    pub packing: f64,
    /// The least radius of a bend over the diameter (`LeastBend`).
    pub least_bend: f64,
    /// Added to every wire at each end, mm (`Allowance`).
    pub allowance: f64,
    /// Lengths of wires go up to the next multiple of it, mm; 0: as they are
    /// (`Step`).
    pub step: f64,
    /// Against bending, N mm²; 0: that of the wires (`Stiffness`).
    pub stiffness: f64,
    /// Where its weight pulls.
    pub down: Down,
    /// Wound round all runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tape: Option<BundleTape>,
    /// The radius of the corners when it is drawn laid flat, mm; 0: sharp.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub board_radius: f64,
}

/// Tape wound round a bundle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BundleTape {
    /// mm (parameter `TapeWidth`).
    pub width: f64,
    /// mm (`TapeThickness`).
    pub thickness: f64,
    /// The part of a turn that lies on the one before (`TapeOverlap`).
    pub overlap: f64,
}

impl Default for BundleTape {
    fn default() -> Self {
        BundleTape {
            width: 19.0,
            thickness: 0.2,
            overlap: 0.5,
        }
    }
}

impl Default for CableBundle {
    fn default() -> Self {
        CableBundle {
            points: Vec::new(),
            runs: Vec::new(),
            wires: Vec::new(),
            packing: 1.25,
            least_bend: 10.0,
            allowance: 30.0,
            step: 1.0,
            stiffness: 0.0,
            down: Down::MinusZ,
            tape: None,
            board_radius: 0.0,
        }
    }
}

/// A place the bundle passes or ends at.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BundlePoint {
    /// Names its faces; stays when others go.
    pub id: u32,
    pub name: String,
    /// Where it is without `place`, mm.
    pub at: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Reference>,
    /// The direction of the bundle there: at an end out of the plug, at
    /// another point along the run. Without one a passed point takes that of
    /// its neighbours, an end turns freely.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<[f64; 3]>,
    /// Gives the direction in the place of `along`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
    /// At an end: how far it goes straight on, mm.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub straight: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BundleRun {
    pub id: u32,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub form: RunForm,
    /// Without one it follows from the wires, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f64>,
    /// The wall of a sleeve round it, mm.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub sleeve: f64,
    /// Groups of wires that do not go this way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not: Vec<String>,
}

/// How long a run is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunForm {
    #[default]
    Tight,
    /// Longer than tight by this part.
    Slack(f64),
    /// From point to point, mm.
    Length(f64),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BundleWire {
    pub name: String,
    pub from: String,
    pub to: String,
    /// Over its insulation, mm.
    pub diameter: f64,
    /// Of a metre, g; 0: not known.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mass: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// The way down in the part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Down {
    #[default]
    MinusZ,
    PlusZ,
    MinusY,
    PlusY,
    MinusX,
    PlusX,
    /// It has no weight.
    None,
}

impl Down {
    pub const ALL: [Down; 7] = [
        Down::MinusZ,
        Down::PlusZ,
        Down::MinusY,
        Down::PlusY,
        Down::MinusX,
        Down::PlusX,
        Down::None,
    ];

    pub fn vector(self) -> glam::DVec3 {
        use glam::DVec3;
        match self {
            Down::MinusZ => -DVec3::Z,
            Down::PlusZ => DVec3::Z,
            Down::MinusY => -DVec3::Y,
            Down::PlusY => DVec3::Y,
            Down::MinusX => -DVec3::X,
            Down::PlusX => DVec3::X,
            Down::None => DVec3::ZERO,
        }
    }
}

impl CableBundle {
    /// Features it is tied to.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let picked = self.points.iter().flat_map(|p| [&p.place, &p.direction]);
        picked.flatten().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        let picked = self.points.iter_mut();
        picked
            .flat_map(|p| [&mut p.place, &mut p.direction])
            .flatten()
    }

    /// A point more, called by the next free letter.
    pub fn add_point(&mut self) -> &mut BundlePoint {
        let id = next(self.points.iter().map(|p| p.id));
        let letters = ('A'..='Z').map(String::from);
        let names = letters.chain((1..).map(|n| format!("P{n}")));
        let taken = |n: &String| self.points.iter().any(|p| p.name == *n);
        let name = names.into_iter().find(|n| !taken(n)).unwrap_or_default();
        self.points.push(BundlePoint {
            id,
            name,
            ..BundlePoint::default()
        });
        let last = self.points.len() - 1;
        &mut self.points[last]
    }

    pub fn add_run(&mut self, from: &str, to: &str) -> &mut BundleRun {
        let id = next(self.runs.iter().map(|r| r.id));
        self.runs.push(BundleRun {
            id,
            from: from.into(),
            to: to.into(),
            ..BundleRun::default()
        });
        let last = self.runs.len() - 1;
        &mut self.runs[last]
    }

    /// Calls point `at` by another name; its runs and wires follow.
    pub fn rename(&mut self, at: usize, name: &str) {
        let Some(point) = self.points.get_mut(at) else {
            return;
        };
        let old = std::mem::replace(&mut point.name, name.to_owned());
        let runs = self.runs.iter_mut().flat_map(|r| [&mut r.from, &mut r.to]);
        let wires = self.wires.iter_mut().flat_map(|w| [&mut w.from, &mut w.to]);
        for end in runs.chain(wires).filter(|end| **end == old) {
            name.clone_into(end);
        }
    }
}

fn next(ids: impl Iterator<Item = u32>) -> u32 {
    ids.max().unwrap_or(0) + 1
}
