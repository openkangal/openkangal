// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls and flanges on a part of their edge, the reliefs beside them, and
//! where a bend line lies in its bend (docs/design/general-options.md, "Sheet
//! metal").

use crate::body::{Detail, Failure, Word};
use crate::doc::{is_default, SheetMetalParameters, SmExtremity};
use kangal_kernel::sheet::{BendLimits, BendLinePlace, BendRelief};
use serde::{Deserialize, Serialize};

/// The relief beside a bend that stops short of its edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmBendRelief {
    /// As the sheet metal parameters' bend extremity says.
    #[default]
    Part,
    /// None: the sheet is slit along the end of the bend.
    None,
    /// A square slot, `relief_l1` deep and `relief_l2` wide.
    Square,
    /// The same slot with a round bottom.
    Round,
}

/// How the part of an edge is told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmLimitWay {
    /// By its distances from both ends of the edge.
    #[default]
    Distances,
    /// By its width and where on the edge its middle lies.
    Centred,
    /// By its distance from the start of the edge and its width.
    FromStart,
    /// By its distance from the end of the edge and its width.
    FromEnd,
}

/// The part of its edge a wall or flange stands on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmLimits {
    /// The distance from the start of the edge, mm, >= 0 (parameter
    /// `StartOffset`).
    pub start: f64,
    /// The distance from its end, mm, >= 0 (parameter `EndOffset`).
    pub end: f64,
    #[serde(default, skip_serializing_if = "is_default")]
    pub relief: SmBendRelief,
    /// Which of the lengths count: kept as it is told, so that a width stays
    /// when the edge grows.
    #[serde(default, skip_serializing_if = "is_default")]
    pub way: SmLimitWay,
    /// How much of the edge the wall takes, mm (parameter `Width`); not with
    /// `Distances`.
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: f64,
    /// `Centred`: where the middle of the wall lies, as a share of the edge
    /// from its start (parameter `Centre`).
    #[serde(default = "half", skip_serializing_if = "is_half")]
    pub centre: f64,
    /// The depth and the width of the relief here, mm (parameters
    /// `ReliefDepth`, `ReliefWidth`); `None` takes the part's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relief_depth: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relief_width: Option<f64>,
}

fn half() -> f64 {
    0.5
}

fn is_half(v: &f64) -> bool {
    *v == half()
}

impl Default for SmLimits {
    fn default() -> Self {
        SmLimits {
            start: 0.0,
            end: 0.0,
            relief: SmBendRelief::Part,
            way: SmLimitWay::Distances,
            width: 0.0,
            centre: half(),
            relief_depth: None,
            relief_width: None,
        }
    }
}

impl SmLimits {
    /// The distances from the start and the end of an edge `length` long.
    fn distances(self, length: f64) -> Result<[f64; 2], Failure> {
        let start = match self.way {
            SmLimitWay::Distances => return Ok([self.start, self.end]),
            SmLimitWay::Centred => self.centre * length - self.width / 2.0,
            SmLimitWay::FromStart => self.start,
            SmLimitWay::FromEnd => length - self.end - self.width,
        };
        let end = length - start - self.width;
        let fits = |d: f64| d.is_finite() && d >= -1e-6;
        match self.width > 1e-6 && fits(start) && fits(end) {
            true => Ok([start.max(0.0), end.max(0.0)]),
            false => Err(Failure {
                key: "err_sm_limit_width",
                detail: Some(Detail(vec![Word::Raw(format!("{length:.3} mm"))])),
            }),
        }
    }

    /// The kernel's limits on an edge `length` long.
    pub(super) fn kernel(
        self,
        params: &SheetMetalParameters,
        length: f64,
    ) -> Result<BendLimits, Failure> {
        let [start, end] = self.distances(length)?;
        Ok(BendLimits {
            start,
            end,
            relief: self.relief_of(params),
        })
    }

    /// The relief beside the wall: its type and lengths its own or the part's
    /// (L1 and L2).
    pub(super) fn relief_of(self, params: &SheetMetalParameters) -> BendRelief {
        let depth = self.relief_depth.unwrap_or(params.relief_l1);
        let width = self.relief_width.unwrap_or(params.relief_l2);
        match (self.relief, params.extremity) {
            (SmBendRelief::Square, _) | (SmBendRelief::Part, SmExtremity::Square) => {
                BendRelief::Square { depth, width }
            }
            (SmBendRelief::Round, _) | (SmBendRelief::Part, SmExtremity::Round) => {
                BendRelief::Round { depth, width }
            }
            _ => BendRelief::None,
        }
    }
}

/// Where the drawn line lies in its bend (Bend From Flat).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmBendLine {
    /// In the middle of the bend.
    #[default]
    Middle,
    /// Where the bend starts, at the side that stays.
    Start,
    /// Where the bend ends, at the side that turns.
    End,
    /// Where the outer faces of both walls meet: the side that stays keeps
    /// the outer size it is drawn with.
    Outer,
}

impl SmBendLine {
    pub(super) fn kernel(self) -> BendLinePlace {
        match self {
            SmBendLine::Middle => BendLinePlace::Middle,
            SmBendLine::Start => BendLinePlace::Fixed,
            SmBendLine::End => BendLinePlace::Moving,
            SmBendLine::Outer => BendLinePlace::Mould,
        }
    }
}
