// SPDX-License-Identifier: AGPL-3.0-or-later
//! The readings of kept measures as values that formulas, rules and checks can
//! read (docs/design/values.md): `Gap\Distance`, `Weight\Mass`.

use super::Report;
use crate::command::{FieldValue, Unit};
use crate::doc::FeatureId;
use crate::params::expr::FormulaError;
use crate::params::ParamKind;
use std::sync::Arc;

/// The rows of a report that are values: the row, the path, the kind.
const NUMBERS: &[(&str, &str, ParamKind)] = &[
    ("f_m_distance", "Distance", ParamKind::Length),
    (
        "f_m_distance_greatest",
        "GreatestDistance",
        ParamKind::Length,
    ),
    ("f_m_dx", "DX", ParamKind::Length),
    ("f_m_dy", "DY", ParamKind::Length),
    ("f_m_dz", "DZ", ParamKind::Length),
    ("f_m_angle", "Angle", ParamKind::Angle),
    ("f_m_arc_angle", "ArcAngle", ParamKind::Angle),
    ("f_m_half_angle", "HalfAngle", ParamKind::Angle),
    ("f_m_length", "Length", ParamKind::Length),
    ("f_m_radius", "Radius", ParamKind::Length),
    ("f_m_diameter", "Diameter", ParamKind::Length),
    ("f_m_major_radius", "MajorRadius", ParamKind::Length),
    ("f_m_minor_radius", "MinorRadius", ParamKind::Length),
    ("f_m_perimeter", "Perimeter", ParamKind::Length),
    ("f_m_boundary_length", "Perimeter", ParamKind::Length),
    ("f_m_area", "Area", ParamKind::Area),
    ("f_m_surface_area", "Area", ParamKind::Area),
    ("f_m_cavity_area", "CavityArea", ParamKind::Area),
    ("f_m_volume", "Volume", ParamKind::Volume),
    ("f_m_size_x", "SizeX", ParamKind::Length),
    ("f_m_size_y", "SizeY", ParamKind::Length),
    ("f_m_size_z", "SizeZ", ParamKind::Length),
];

/// The rows that are a place: its three coordinates are values.
const PLACES: &[(&str, [&str; 3])] = &[
    ("f_m_coordinates", ["X", "Y", "Z"]),
    ("f_m_center", ["CenterX", "CenterY", "CenterZ"]),
    ("f_m_cog", ["GravityX", "GravityY", "GravityZ"]),
    ("f_m_area_center", ["GravityX", "GravityY", "GravityZ"]),
    ("f_m_center_of_area", ["GravityX", "GravityY", "GravityZ"]),
];

/// The mass of a body: its volume times the density of its material.
pub const MASS: &str = "Mass";

/// Every path a measure can have, each once.
pub fn paths() -> impl Iterator<Item = &'static str> {
    let mut all: Vec<&'static str> = Vec::new();
    let numbers = NUMBERS.iter().map(|n| n.1);
    let places = PLACES.iter().flat_map(|p| p.1);
    for path in numbers.chain([MASS]).chain(places) {
        if !all.contains(&path) {
            all.push(path);
        }
    }
    all.into_iter()
}

/// The path as it is written here for one typed in any case.
pub fn path_of(typed: &str) -> Option<&'static str> {
    paths().find(|p| p.eq_ignore_ascii_case(typed))
}

/// What a reading of this path is.
pub fn kind_of(path: &str) -> Option<ParamKind> {
    if path == MASS {
        return Some(ParamKind::Mass);
    }
    if PLACES.iter().any(|p| p.1.contains(&path)) {
        return Some(ParamKind::Length);
    }
    NUMBERS.iter().find(|n| n.1 == path).map(|n| n.2)
}

/// The values of `report`, in its order; `density` (kg/mm³) of the measured
/// body gives its mass.
pub fn values_of(report: &Report, density: Option<f64>) -> Vec<(&'static str, f64)> {
    let mut out: Vec<(&'static str, f64)> = Vec::new();
    let mut add = |path, v: f64| {
        if v.is_finite() && !out.iter().any(|o| o.0 == path) {
            out.push((path, v));
        }
    };
    for row in &report.rows {
        match row.value {
            FieldValue::Reading { value, unit, .. } => {
                if let Some(n) = NUMBERS.iter().find(|n| n.0 == row.key) {
                    add(n.1, value);
                }
                if let (Unit::Volume, Some(d)) = (unit, density) {
                    add(MASS, value * d);
                }
            }
            FieldValue::ReadingPoint { v, .. } => {
                if let Some(p) = PLACES.iter().find(|p| p.0 == row.key) {
                    p.1.iter().zip(v).for_each(|(path, v)| add(path, v));
                }
            }
            _ => {}
        }
    }
    out
}

/// What the kept measures read at the last update, and why some read nothing:
/// not part of the file.
#[derive(Clone, Debug, Default)]
pub struct Readings {
    values: Arc<Vec<(FeatureId, Vec<(&'static str, f64)>)>>,
    faults: Arc<Vec<(FeatureId, FormulaError)>>,
}

impl Readings {
    pub fn value(&self, measure: FeatureId, path: &str) -> Option<f64> {
        let own = self.values.iter().find(|v| v.0 == measure)?;
        own.1.iter().find(|v| v.0 == path).map(|v| v.1)
    }

    pub fn fault(&self, measure: FeatureId) -> Option<&FormulaError> {
        self.faults.iter().find(|f| f.0 == measure).map(|f| &f.1)
    }

    pub fn set_values(&mut self, values: Vec<(FeatureId, Vec<(&'static str, f64)>)>) {
        self.values = Arc::new(values);
    }

    pub fn set_faults(&mut self, faults: Vec<(FeatureId, FormulaError)>) {
        self.faults = Arc::new(faults);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{item, Element};
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::make_box;

    #[test]
    fn a_body_gives_its_volume_and_its_mass() {
        let solid = make_box(&Frame::WORLD, 100.0, 50.0, 20.0).unwrap();
        let report = item(&Element::Body(solid));
        let values = values_of(&report, Some(7850e-9));
        let of = |path| values.iter().find(|v| v.0 == path).map(|v| v.1).unwrap();
        assert!((of("Volume") - 100_000.0).abs() < 1e-6);
        assert!((of("Area") - 16_000.0).abs() < 1e-6);
        assert!((of("GravityX") - 50.0).abs() < 1e-9);
        // 100 cm³ of steel: 0.785 kg.
        assert!((of(MASS) - 0.785).abs() < 1e-9);
        assert!(values.iter().all(|v| kind_of(v.0).is_some()));
        assert_eq!(path_of("volume"), Some("Volume"));
        assert_eq!(kind_of("Mass"), Some(ParamKind::Mass));
    }
}
