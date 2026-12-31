// SPDX-License-Identifier: AGPL-3.0-or-later
//! What standard parts are made of, as far as their mass needs it.

/// A material by its name in the program's library and its density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub name: &'static str,
    /// kg/m³.
    pub density: f64,
}

pub const STEEL: Material = Material {
    name: "Steel",
    density: 7850.0,
};

pub const STAINLESS: Material = Material {
    name: "Stainless steel 304",
    density: 7900.0,
};

pub const COPPER: Material = Material {
    name: "Copper Cu-ETP",
    density: 8930.0,
};

pub const NITRILE: Material = Material {
    name: "Rubber",
    density: 1200.0,
};

pub const BRASS: Material = Material {
    name: "Brass CuZn39Pb3",
    density: 8460.0,
};

/// For machined parts.
pub const ALUMINIUM: Material = Material {
    name: "Aluminium 6082-T6",
    density: 2700.0,
};

/// Soft enough to be set: rivets. Their standard leaves the alloy open.
pub const ALUMINIUM_SOFT: Material = Material {
    name: "Aluminium 5754-H111",
    density: 2670.0,
};

pub const POLYAMIDE: Material = Material {
    name: "PA6",
    density: 1140.0,
};

/// The material of a part whose class is what it is made of; steel for any
/// other name.
pub fn of_class(class: Option<&str>) -> Material {
    match class {
        Some("Brass") => BRASS,
        Some("Aluminium") => ALUMINIUM,
        Some("Stainless steel") => STAINLESS,
        Some("Polyamide") => POLYAMIDE,
        _ => STEEL,
    }
}
