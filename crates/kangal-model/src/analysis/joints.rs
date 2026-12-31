// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the solution of several bodies gives besides its values
//! (docs/design/analysis-bodies.md): which part of the fields belongs to
//! which body, and what each connection carries.

use super::ItemId;
use serde::{Deserialize, Serialize};

/// The nodes and skin triangles of one body in the fields of a solution:
/// the first one and the one after the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolvedBody {
    /// The analysed body.
    pub body: ItemId,
    pub nodes: [usize; 2],
    pub skin: [usize; 2],
}

/// How a connection stands under the loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JointCondition {
    /// All that touched still does, and nothing slides.
    Holding,
    /// Some or all of it slides.
    Sliding,
    /// Some of it parted.
    PartlyOpen,
    /// Nothing touches any more.
    Open,
}

impl JointCondition {
    pub fn key(self) -> &'static str {
        match self {
            JointCondition::Holding => "ana_joint_holding",
            JointCondition::Sliding => "ana_joint_sliding",
            JointCondition::PartlyOpen => "ana_joint_partly_open",
            JointCondition::Open => "ana_joint_open",
        }
    }
}

/// What a connection carries: the force (N) and the moment (N·m) on its
/// first side, about `at` (mm). A weld on several lines has one for each.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointValue {
    pub connection: ItemId,
    pub at: [f64; 3],
    pub force: [f64; 3],
    pub moment: [f64; 3],
    /// The area that touches, mm²; 0 for bolts and springs.
    #[serde(default)]
    pub area: f64,
    /// The largest pressure between the faces, MPa.
    #[serde(default)]
    pub pressure: f64,
    /// The largest distance the faces parted, mm.
    #[serde(default)]
    pub gap: f64,
    /// The tension of a bolt with all loads acting, N.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tension: Option<f64>,
    pub state: JointCondition,
    /// What a weld, a joint of a mechanism or a layer of glue carries
    /// besides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<JointDetail>,
    /// What rules ask of it, where they were asked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub demands: Vec<Demand>,
    /// What to know of these, in words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remarks: Vec<String>,
}

impl JointValue {
    /// How much of what is allowed it uses, by the demand that uses most;
    /// `None`: not judged.
    pub fn used(&self) -> Option<f64> {
        self.demands.iter().map(Demand::used).reduce(f64::max)
    }

    /// The demand that uses most.
    pub fn worst(&self) -> Option<&Demand> {
        let all = self.demands.iter();
        all.max_by(|a, b| a.used().total_cmp(&b.used()))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum JointDetail {
    Weld {
        /// Along the seam, or one for each spot.
        pieces: Vec<WeldPieceValue>,
        /// The length over which the bending of a seam is averaged, mm.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        averaged_over: Option<f64>,
    },
    /// A joint of a mechanism or a strut: how its second side moved against
    /// the first along and about its axes (mm, rad), and what acts on the
    /// first (N, N·m).
    Motion {
        axes: [[f64; 3]; 3],
        motion: [f64; 6],
        force: [f64; 6],
    },
    Glue {
        /// The area that holds and the one that let go, mm².
        holds: f64,
        gone: f64,
        /// How much of its strength it uses where it holds.
        used: f64,
    },
}

/// What passes through a piece of a seam or a spot, on the first side.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeldPieceValue {
    /// mm.
    pub at: [f64; 3],
    /// mm; 0 for a spot.
    pub length: f64,
    /// N/mm of a seam, N of a spot.
    pub force: [f64; 3],
    /// N·mm/mm of a seam, N·mm of a spot.
    pub bending: f64,
    /// How much of what is allowed is used here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<f64>,
}

/// One demand of a rule: what acts and what is allowed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Demand {
    /// In words.
    pub what: String,
    pub acting: f64,
    pub allowed: f64,
    pub of: DemandOf,
}

/// What a demand compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DemandOf {
    /// MPa.
    Stress,
    /// N.
    Force,
    /// Plain numbers.
    Share,
}

impl Demand {
    /// The part of the allowed that acts; above 1 it does not hold.
    pub fn used(&self) -> f64 {
        /// Nothing is allowed: far beyond, and still a number in a file.
        const FAR: f64 = 1e6;
        if self.acting <= 0.0 {
            0.0
        } else if self.allowed > 0.0 {
            (self.acting / self.allowed).min(FAR)
        } else {
            FAR
        }
    }
}
