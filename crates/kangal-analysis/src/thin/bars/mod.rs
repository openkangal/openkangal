// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars drawn as solids, computed as beams: struts, rails, frames of profiles
//! (docs/design/frame-case.md).
//!
//! `shape.rs` finds the line and the section of a solid, `run.rs` those of a pipe with
//! bends (`stretch.rs`), `way.rs` those of another one that is bent or tapered (`cut.rs`
//! cuts it, `section.rs` is what a section is to a beam), `places.rs` says where on its
//! beams a place of a face is, `joints.rs` where bars are joined, `hinges.rs` how their ends
//! are let go, `corners.rs` lays bends where pipes meet, `pipes.rs` knows the pressure in them
//! and their stress, `ground.rs` the soil beside a bar, `build.rs` puts all that with
//! restraints and loads into one model, `solve.rs` solves it,
//! `far.rs` bends it far, with ropes (`rope.rs`) among the bars, `waves.rs` is the sea round them. [`super::frame`] is the door
//! for frames that are given as points and profiles.

mod among;
mod build;
mod corners;
mod cut;
mod far;
mod ground;
mod hinges;
mod joints;
mod pipes;
mod places;
mod rope;
mod run;
mod section;
mod shape;
mod solve;
mod stretch;
mod waves;
mod way;

pub use among::BarMost;
pub(super) use among::{bars, bars_and_ropes, most, pieces};
pub(super) use cut::axes;
pub use far::{compute_bars_far, BarsFar, RopeResult};
pub use ground::{Ground, GroundResult, Soil};
pub use hinges::{EndHinge, LetGo};
pub(super) use pipes::on_skin;
pub use pipes::BendResult;
pub use run::Tube;
pub use shape::{bar_from, bar_of, BarShape};
pub use solve::{
    compute_bars, compute_bars_buckling, compute_bars_modes, BarPlace, BarResult, BarsBuckling,
    BarsModes, BarsResult,
};
pub use stretch::{Run, Stretch, Turn};

pub use kangal_float::train::{Law, Train};
pub use waves::{Crest, SeaWaves, WaveNow};

use crate::{Load, Material, Restraint};
use kangal_geom::brep::Solid;

/// A bar with what holds and loads it.
#[derive(Clone, Debug)]
pub struct BarPart<'a> {
    /// What it is called in messages.
    pub name: &'a str,
    pub solid: &'a Solid,
    pub shape: &'a BarShape,
    pub material: Material,
    /// kg/m³.
    pub density: f64,
    /// Those of the whole, in the same order for every bar; one without a face
    /// on this bar does nothing here.
    pub restraints: Vec<Restraint>,
    pub loads: Vec<Load>,
    /// What lets its ends go against what joins and holds them.
    pub hinges: Vec<EndHinge>,
    /// Waves that pass it, the same for every bar.
    pub waves: Vec<WaveNow>,
}

/// Which ends of bars keep an open section flat that warps when it twists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlatEnds {
    /// None: the ends are joined by their webs, or by bolts.
    Nowhere,
    /// Those that are clamped.
    #[default]
    Clamped,
    /// All: every end is welded to a stiff plate.
    All,
}

/// How round pipes among the bars are taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pipes {
    /// Bends are laid in where the ends of two pipes meet in a corner, with this
    /// radius over their outer diameter; none: a corner stays stiff.
    pub bent: Option<f64>,
    /// Ends that nothing is joined to let the pressure out; else they are closed.
    pub open: bool,
    /// The pressure holds the section of a bend round.
    pub stiffened: bool,
}

impl Default for Pipes {
    fn default() -> Pipes {
        Pipes {
            bent: None,
            open: false,
            stiffened: true,
        }
    }
}

/// What no face of the bars says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    pub flat: FlatEnds,
    pub pipes: Pipes,
    pub ground: Vec<Ground>,
}

impl From<FlatEnds> for Asked {
    fn from(flat: FlatEnds) -> Asked {
        Asked {
            flat,
            ..Asked::default()
        }
    }
}
