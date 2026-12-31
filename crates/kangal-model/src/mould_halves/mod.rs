// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Halves (docs/design/mould-halves.md): a block around a part, scaled for
//! the shrinkage, parted in a cavity and a core. The feature begins the body
//! of the cavity; the core is a Piece of it (docs/adr/0013-several-bodies.md).

mod making;
mod opening;
#[cfg(test)]
mod tests;

use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::links::{LinkVisitor, Links};
use crate::pieces::Piece;
use serde::{Deserialize, Serialize};

pub(crate) use making::found;
pub use making::{halves, tool, Halves, Volumes};

/// The number of the parting face in the keys of the pieces: the core lies
/// behind it, the cavity in front.
pub const PARTING: u32 = 0;

/// Which half makes the walls that stand along the pull.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Walls {
    /// The line runs along their upper end.
    #[default]
    Core,
    /// Along their lower end.
    Cavity,
    /// The line parts them at a height.
    Height,
}

impl Walls {
    pub const ALL: [Walls; 3] = [Walls::Core, Walls::Cavity, Walls::Height];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MouldHalves {
    /// The body to be moulded; it stays as it is.
    pub body: Option<FeatureId>,
    /// The way the cavity goes off; none: z.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<Reference>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
    /// The shrinkage along x, y and z of the part, in percent.
    pub shrinkage: [f64; 3],
    /// Multiply by one more than the shrinkage, in place of dividing by one
    /// less.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub times: bool,
    #[serde(default)]
    pub walls: Walls,
    /// With [`Walls::Height`]: of the line, along the pull from the zero of the
    /// part, in the scaled part, mm.
    #[serde(default)]
    pub height: f64,
    /// A surface through the whole block that parts it, in place of a flat face.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<Reference>,
    /// A round block about the middle of the part.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub round: bool,
    /// The block beyond the part: at the sides, above and below, mm.
    pub side: f64,
    pub above: f64,
    pub below: f64,
}

impl Default for MouldHalves {
    fn default() -> MouldHalves {
        MouldHalves {
            body: None,
            pull: None,
            reversed: false,
            shrinkage: [0.5; 3],
            times: false,
            walls: Walls::Core,
            height: 0.0,
            surface: None,
            round: false,
            side: 30.0,
            above: 40.0,
            below: 40.0,
        }
    }
}

impl MouldHalves {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let refs = self.pull.iter().chain(&self.surface);
        self.body.into_iter().chain(refs.flat_map(|r| r.features()))
    }

    /// How much longer than the part the mould is along x, y and z; `None` for
    /// a shrinkage that cannot be.
    pub fn factors(&self) -> Option<[f64; 3]> {
        let sound = |s: &f64| s.is_finite() && (0.0..50.0).contains(s);
        let factor = |s: f64| match self.times {
            true => 1.0 + s / 100.0,
            false => 1.0 / (1.0 - s / 100.0),
        };
        (self.shrinkage.iter().all(sound)).then(|| self.shrinkage.map(factor))
    }
}

impl Links for MouldHalves {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(body) = &mut self.body {
            v.feature(body);
        }
        for r in self.pull.iter_mut().chain(&mut self.surface) {
            v.reference(r);
        }
    }
}

impl Document {
    /// Adds the two bodies of a mould: the cavity, which begins with the
    /// feature, and the core. The feature's id. Within the undo step of the
    /// caller.
    pub fn add_mould(&mut self, data: MouldHalves) -> FeatureId {
        let kind = FeatureKind::MouldHalves(data);
        let id = self.add_body_of(Some("Cavity"), "MouldHalves", kind);
        let core = Piece {
            of: id,
            behind: vec![PARTING],
        };
        self.add_body_of(Some("Core"), "Piece", FeatureKind::Piece(core));
        id
    }
}
