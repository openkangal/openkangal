// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve from a Table (docs/design/table-curve.md): a curve through the
//! points of a table kept in the part, typed, pasted or read from a file:
//! the flank of a cam, a measured outline, a hull's section.
//!
//! | file | holds |
//! |---|---|
//! | `mod.rs` | the feature's values |
//! | `read.rs` | the points of a text of numbers |
//! | `build.rs` | the wire |
//! | `cam.rs` | a cam: the points from the lift of its follower |
//! | `sheet.rs` | the surface over rows of points |
//! | `on_sketch.rs` | its place given in the axes of a sketch |

mod build;
mod cam;
mod on_sketch;
mod read;
#[cfg(test)]
mod read_tests;
mod sheet;

pub use build::{curve_of, table_curve, Reading};
pub use cam::{CamLift, CamMade};
pub use on_sketch::on_sketch;
pub use read::{read, shape_of, NumberTable, ReadError, TableShape, MAX_POINTS};
pub use sheet::TableSheet;

use crate::doc::{FeatureId, Reference};
use kangal_kernel::point_curve::Way;
use serde::{Deserialize, Serialize};

/// The dialog row that takes the text of a file: its place, a line break,
/// what it holds.
pub const FILE_ROW: &str = "f_tc_file_text";
/// The commands whose dialog has that row: for a part and for a sketch.
pub const COMMANDS: [&str; 2] = ["gsd_table_curve", "sketch_table_curve"];

/// The unit of the numbers in a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableUnit {
    Micrometre,
    #[default]
    Millimetre,
    Centimetre,
    Metre,
    Inch,
    Foot,
}

impl TableUnit {
    pub const ALL: [TableUnit; 6] = [
        TableUnit::Micrometre,
        TableUnit::Millimetre,
        TableUnit::Centimetre,
        TableUnit::Metre,
        TableUnit::Inch,
        TableUnit::Foot,
    ];
    pub const OPTIONS: &'static [&'static str] = &[
        "opt_tc_um",
        "opt_tc_mm",
        "opt_tc_cm",
        "opt_tc_m",
        "opt_tc_in",
        "opt_tc_ft",
    ];

    /// mm in one.
    pub fn factor(self) -> f64 {
        match self {
            TableUnit::Micrometre => 1.0e-3,
            TableUnit::Millimetre => 1.0,
            TableUnit::Centimetre => 10.0,
            TableUnit::Metre => 1.0e3,
            TableUnit::Inch => 25.4,
            TableUnit::Foot => 304.8,
        }
    }
}

/// How the curve follows its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableWay {
    /// A spline through every point.
    #[default]
    Through,
    /// A smoother spline within the tolerance of every point.
    Smoothed,
    /// Straight from point to point.
    Lines,
}

impl TableWay {
    pub const ALL: [TableWay; 3] = [TableWay::Through, TableWay::Smoothed, TableWay::Lines];
    pub const OPTIONS: &'static [&'static str] =
        &["opt_tc_through", "opt_tc_smoothed", "opt_tc_lines"];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableCurve {
    /// The table as it was typed, pasted or read.
    pub text: String,
    /// Where it was read from; Update reads it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The columns (from 1) of the three coordinates; 0: always zero.
    pub columns: [usize; 3],
    #[serde(default)]
    pub unit: TableUnit,
    /// Lines left out at the top; `None`: all before the first with numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip: Option<usize>,
    #[serde(default)]
    pub way: TableWay,
    /// mm; parameter `Tolerance` (smoothed only).
    pub tolerance: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// The points (from 1) where the curve has a corner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corners: Vec<usize>,
    /// Radians: a corner wherever the points turn by more; parameter
    /// `CornerAngle`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_angle: Option<f64>,
    /// The directions at the first and the last point of an open curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Reference>,
    /// The plane whose axes and normal the coordinates are along; `None`:
    /// the axes of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<Reference>,
    /// mm; where the table's origin lies on that plane and off it;
    /// parameters `X`, `Y`, `Z`.
    #[serde(default)]
    pub at: [f64; 3],
    /// Parameter `Scale`.
    pub scale: f64,
    /// Radians about the table's origin, in the plane; parameter `Angle`.
    #[serde(default)]
    pub angle: f64,
    /// The second coordinate counts the other way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirrored: bool,
    /// The curve is the outline of a cam: its points come from the lift of the
    /// follower, not from the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cam: Option<CamLift>,
    /// One surface over the rows of the table instead of a curve; `way`,
    /// `tolerance` and `closed` (along the rows) hold for it, corners and end
    /// directions do not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<TableSheet>,
}

impl Default for TableCurve {
    fn default() -> TableCurve {
        TableCurve {
            text: String::new(),
            file: None,
            columns: [1, 2, 3],
            unit: TableUnit::default(),
            skip: None,
            way: TableWay::default(),
            tolerance: 0.01,
            closed: false,
            corners: Vec::new(),
            corner_angle: None,
            start: None,
            end: None,
            plane: None,
            at: [0.0; 3],
            scale: 1.0,
            angle: 0.0,
            mirrored: false,
            cam: None,
            sheet: None,
        }
    }
}

impl TableCurve {
    /// Takes another table; its columns and corners are set anew where the
    /// old ones do not fit it.
    pub fn take_text(&mut self, text: &str, file: Option<String>) {
        self.text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.file = file;
        let Some(shape) = shape_of(&self.text) else {
            return;
        };
        if self.columns.iter().any(|c| *c > shape.columns) || self.points().is_err() {
            self.columns = shape.suggested;
        }
        self.corners.retain(|c| *c <= shape.rows);
    }

    /// The table's points, mm, not placed yet.
    pub fn points(&self) -> Result<NumberTable, ReadError> {
        if let Some(cam) = &self.cam {
            return cam.points();
        }
        read(&self.text, self.columns, self.skip, self.unit.factor())
    }

    pub(crate) fn kernel_way(&self) -> Way {
        match self.way {
            TableWay::Through => Way::Through,
            TableWay::Smoothed => Way::Smoothed(self.tolerance),
            TableWay::Lines => Way::Lines,
        }
    }

    /// Do directions at the ends say anything?
    pub fn has_ends(&self) -> bool {
        !self.closed && self.way != TableWay::Lines && self.sheet.is_none()
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        [&self.start, &self.end, &self.plane]
            .into_iter()
            .flatten()
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [&mut self.start, &mut self.end, &mut self.plane]
            .into_iter()
            .flatten()
    }
}
