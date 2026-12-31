// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a structure gives (docs/design/analysis-bodies.md). The fields of
//! all bodies stand one after the other in one [`StaticResult`] or
//! [`FrequencyResult`], so everything that draws or measures a single body
//! works on them unchanged; [`BodyRange`] says what belongs to which body.

use super::fastener::Fastened;
use super::statics::{add_skin, places};
use crate::{FrequencyResult, Meshed, StaticResult};
use glam::DVec3;
use std::ops::Range;

/// The nodes and skin triangles of one body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BodyRange {
    pub nodes: Range<usize>,
    pub skin: Range<usize>,
}

/// The surface of meshed bodies, one after the other, as results draw it.
#[derive(Clone, Debug, Default)]
pub struct Skins {
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    pub bodies: Vec<BodyRange>,
}

/// For results that are not computed on the meshes themselves.
pub fn skin_of(meshed: &[&Meshed]) -> Skins {
    let mut out = Skins::default();
    for m in meshed {
        let first = out.nodes.len();
        let skin = add_skin(&mut out.triangles, &m.mesh, first);
        out.nodes.extend(places(&m.mesh));
        let nodes = first..out.nodes.len();
        out.bodies.push(BodyRange { nodes, skin });
    }
    out
}

#[derive(Clone, Debug)]
pub struct StructureResult {
    /// All bodies together. Stresses are never averaged from one body to
    /// the next.
    pub field: StaticResult,
    pub bodies: Vec<BodyRange>,
    /// In the order of the joints.
    pub joints: Vec<JointResult>,
    /// What passes along welds, connectors and layers of glue.
    pub fastened: Fastened,
    /// The pressure between touching faces at each node, MPa; zero where
    /// nothing touches.
    pub pressure: Vec<f64>,
    /// How many times the equations were solved: 1 when nothing can open.
    pub steps: usize,
    /// What the user should know, in words.
    pub notes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct StructureModes {
    pub field: FrequencyResult,
    pub bodies: Vec<BodyRange>,
    pub notes: Vec<String>,
}

/// How a joint stands under the loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointState {
    /// All that touched at the start still does, and nothing slides.
    Holding,
    /// All that touches slides, or some of it does and nothing parted.
    Sliding,
    /// Some of it parted, and the rest does not slide as a whole.
    PartlyOpen,
    /// Nothing touches any more.
    Open,
}

/// What a joint carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointResult {
    /// The force (N) and the moment (N·mm) on the first side, about `at`.
    pub force: DVec3,
    pub moment: DVec3,
    pub at: DVec3,
    /// The area that touches, mm²; of a bolt what it presses on under its
    /// head; zero for springs.
    pub area: f64,
    /// The largest pressure between the faces, of a bolt the mean one under
    /// its head, MPa.
    pub pressure: f64,
    /// The largest distance the faces parted, mm.
    pub gap: f64,
    /// The tension of a bolt with all loads acting, N.
    pub tension: Option<f64>,
    pub state: JointState,
}
