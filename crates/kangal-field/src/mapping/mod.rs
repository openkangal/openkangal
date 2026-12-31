// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fields carried from one mesh to another: options, reports and errors, with
//! the maps in the files beside this one. See docs/design/field-exchange.md.
//!
//! * [`FieldMap`] for values at a point: temperature, displacement, stress.
//! * [`FieldMap::apply_keeping_total`] for densities: heat per volume.
//! * [`LoadMap`] for totals per node: forces in N, heat in W.

use std::fmt;

use crate::{FieldLocation, MeshFault};

mod field_map;
mod load_map;
mod rows;

pub use field_map::FieldMap;
pub use load_map::LoadMap;

/// What a target point outside the source gets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outside {
    /// No value: it is listed, reads NaN, and [`Mapped::complete`] refuses.
    Missing,
    /// This value in every component, still listed: for a source that covers
    /// a part of the target on purpose, such as heat in one region.
    Value(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapOptions {
    /// A point outside the source but at most this far from its skin takes the
    /// value of the nearest point of the skin, mm.
    pub tolerance: f64,
    /// What a point farther away gets.
    pub outside: Outside,
    /// Largest correction [`FieldMap::apply_keeping_total`] may make, as a
    /// part of the values.
    pub max_correction: f64,
}

impl MapOptions {
    /// Points farther than `tolerance` stay without a value; a total may be
    /// corrected by a tenth.
    pub fn new(tolerance: f64) -> MapOptions {
        MapOptions {
            tolerance,
            outside: Outside::Missing,
            max_correction: 0.1,
        }
    }
}

/// Where the points of a map were found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PointReport {
    /// Points looked up: nodes, or integration points of elements.
    pub points: usize,
    /// Points inside an element.
    pub inside: usize,
    /// Points that took the nearest point of the skin, within the tolerance.
    pub nearest: usize,
    /// Points beyond the tolerance.
    pub beyond: usize,
    /// Nodes or elements with a point beyond the tolerance: of the target for
    /// a [`FieldMap`], loaded nodes of the source for a [`LoadMap`].
    pub outside: Vec<u32>,
    /// Largest distance to the skin among the points that were used, mm.
    pub largest_used_distance: f64,
    /// Largest distance to the skin among all points, mm.
    pub largest_distance: f64,
}

/// Totals before and after, one entry per component: volume integrals for a
/// field, plain sums for loads.
#[derive(Clone, Debug, PartialEq)]
pub struct Totals {
    pub source: Vec<f64>,
    pub target: Vec<f64>,
    /// Total of the absolute values on the source, the scale of a change.
    pub scale: Vec<f64>,
}

impl Totals {
    /// Target minus source, per component.
    pub fn change(&self) -> Vec<f64> {
        self.target
            .iter()
            .zip(&self.source)
            .map(|(t, s)| t - s)
            .collect()
    }

    /// Largest change of a component as a part of the largest scale; infinite
    /// when something came from nothing.
    pub fn relative_change(&self) -> f64 {
        let change = crate::largest(self.change().iter().map(|c| c.abs()));
        let scale = crate::largest(self.scale.iter().copied());
        if change == 0.0 {
            0.0
        } else {
            change / scale
        }
    }
}

/// Quality of one mapping.
#[derive(Clone, Debug, PartialEq)]
pub struct MapReport {
    pub points: PointReport,
    /// `None` when target values are missing, so there is no total.
    pub totals: Option<Totals>,
    /// Per component, the part of its own size each value was changed by to
    /// keep the total. Empty when no correction was asked for.
    pub correction: Vec<f64>,
}

/// Mapped values with their report.
#[derive(Clone, Debug)]
pub struct Mapped {
    /// All components of each target node or element in turn. NaN where a
    /// value is missing.
    pub values: Vec<f64>,
    pub report: MapReport,
    lacking: bool,
}

impl Mapped {
    /// Whether every target value is there and no load was lost.
    pub fn is_complete(&self) -> bool {
        !self.lacking
    }

    /// The values, or the refusal when some are missing or a load was lost.
    pub fn complete(self) -> Result<Vec<f64>, MapError> {
        if self.lacking {
            return Err(MapError::Outside {
                count: self.report.points.outside.len(),
                largest_distance: self.report.points.largest_distance,
            });
        }
        Ok(self.values)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum MapError {
    Source(MeshFault),
    Target(MeshFault),
    /// The tolerance or the allowed correction is negative or not a number.
    BadOption,
    /// Element fields stand on one block; this mesh has several.
    SeveralBlocks,
    /// The field stands on nodes and the map takes elements, or the reverse.
    WrongLocation {
        expected: FieldLocation,
    },
    WrongSize {
        expected: usize,
        got: usize,
    },
    /// A source value is not a finite number.
    NotFinite {
        index: usize,
    },
    /// Nodes or elements lie farther outside than the tolerance.
    Outside {
        count: usize,
        largest_distance: f64,
    },
    /// Keeping the total needs a larger correction than allowed.
    CorrectionTooLarge {
        component: usize,
        needed: f64,
        allowed: f64,
    },
}

impl fmt::Display for MapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MapError::Source(e) => write!(f, "source mesh: {e}"),
            MapError::Target(e) => write!(f, "target mesh: {e}"),
            MapError::BadOption => write!(f, "the tolerance and the allowed correction must be zero or more"),
            MapError::SeveralBlocks => write!(f, "element fields can only be mapped on meshes with one element block"),
            MapError::WrongLocation { expected } => match expected {
                FieldLocation::Node => write!(f, "this map takes values at nodes"),
                FieldLocation::Element => write!(f, "this map takes values of elements"),
            },
            MapError::WrongSize { expected, got } => write!(f, "{expected} values expected, {got} given"),
            MapError::NotFinite { index } => write!(f, "source value {index} is not a finite number"),
            MapError::Outside { count, largest_distance } => write!(
                f,
                "{count} nodes or elements lie outside the other mesh, up to {largest_distance:.4} mm away"
            ),
            MapError::CorrectionTooLarge { component, needed, allowed } => write!(
                f,
                "keeping the total of component {component} needs a correction of {:.3} %, {:.3} % is allowed",
                100.0 * needed,
                100.0 * allowed
            ),
        }
    }
}

impl std::error::Error for MapError {}
