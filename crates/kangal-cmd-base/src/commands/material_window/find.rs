// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page that finds materials by limits, the best for a purpose first.

use super::tree::Place;
use crate::command::{Cell, Field, FieldValue, Sheet, SheetRow};
use crate::material::{Library, FAMILY_KEYS};
use crate::units::{NumberFormat, Quantity};
use kangal_matdata::{Family, Material, ROOM_TEMPERATURE};

/// What comes first, in the order of [`ORDER_KEYS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Order {
    #[default]
    LightStrong,
    LightStiff,
    Lightest,
    Strongest,
    Name,
}

const ORDERS: [Order; 5] = [
    Order::LightStrong,
    Order::LightStiff,
    Order::Lightest,
    Order::Strongest,
    Order::Name,
];
const ORDER_KEYS: &[&str] = &[
    "matw_by_strength_weight",
    "matw_by_stiffness_weight",
    "matw_by_density",
    "matw_by_yield",
    "matw_by_name",
];
/// The families behind "any".
pub(super) const FAMILIES: &[&str] = &[
    "matw_any_family",
    FAMILY_KEYS[0],
    FAMILY_KEYS[1],
    FAMILY_KEYS[2],
    FAMILY_KEYS[3],
    FAMILY_KEYS[4],
];

/// The limits; zero is none.
#[derive(Default)]
pub(super) struct Find {
    min_yield: f64,
    min_tensile: f64,
    min_young: f64,
    max_density: f64,
    family: Option<Family>,
    order: Order,
    found: Vec<Found>,
}

/// A material that keeps the limits, with its plain values.
struct Found {
    place: Place,
    density: f64,
    young: f64,
    yields: f64,
    tensile: f64,
}

/// Strength (MPa) or stiffness over density, kN·m/kg.
fn per_weight(v: f64, density: f64) -> f64 {
    match density > 0.0 {
        true => v / density * 1000.0,
        false => 0.0,
    }
}

impl Find {
    pub fn fields(&self) -> Vec<Field> {
        let number = |key, v| Field {
            key,
            value: FieldValue::Number(v),
        };
        let choice = |key, options, selected| Field {
            key,
            value: FieldValue::Choice { options, selected },
        };
        vec![
            choice(
                "f_matw_find_family",
                FAMILIES,
                self.family.map_or(0, |f| f.index() + 1),
            ),
            number("f_matw_min_yield", self.min_yield),
            number("f_matw_min_tensile", self.min_tensile),
            number("f_matw_min_young", self.min_young),
            number("f_matw_max_density", self.max_density),
            choice(
                "f_matw_order",
                ORDER_KEYS,
                ORDERS.iter().position(|o| *o == self.order).unwrap_or(0),
            ),
            Field {
                key: "f_matw_found",
                value: FieldValue::Table {
                    rows: self.found.len(),
                    selected: None,
                },
            },
        ]
    }

    pub fn quantity(key: &str) -> Option<Quantity> {
        match key {
            "f_matw_min_yield" | "f_matw_min_tensile" | "f_matw_min_young" => {
                Some(Quantity::Pressure)
            }
            "f_matw_max_density" => Some(Quantity::Density),
            _ => None,
        }
    }

    /// Takes a limit; false: no row of this page.
    pub fn set(&mut self, library: &Library, key: &str, value: &FieldValue) -> bool {
        match (key, *value) {
            ("f_matw_min_yield", FieldValue::Number(v)) => self.min_yield = v,
            ("f_matw_min_tensile", FieldValue::Number(v)) => self.min_tensile = v,
            ("f_matw_min_young", FieldValue::Number(v)) => self.min_young = v,
            ("f_matw_max_density", FieldValue::Number(v)) => self.max_density = v,
            ("f_matw_find_family", FieldValue::Choice { selected, .. }) => {
                let at = selected.checked_sub(1);
                self.family = at.and_then(|i| Family::ALL.get(i).copied());
            }
            ("f_matw_order", FieldValue::Choice { selected, .. }) => {
                self.order = ORDERS.get(selected).copied().unwrap_or_default();
            }
            _ => return false,
        }
        self.search(library);
        true
    }

    fn keeps(&self, m: &Material, f: &Found) -> bool {
        // A value that is not known keeps no limit on it.
        let least = |limit: f64, v: f64| limit <= 0.0 || v >= limit;
        self.family.is_none_or(|x| x == m.family)
            && least(self.min_yield, f.yields)
            && least(self.min_tensile, f.tensile)
            && least(self.min_young, f.young)
            && (self.max_density <= 0.0 || (f.density > 0.0 && f.density <= self.max_density))
    }

    /// Looks through every library.
    pub fn search(&mut self, library: &Library) {
        let all = library.all().map(|(shelf, m)| {
            let b = m.basic_at(ROOM_TEMPERATURE);
            let found = Found {
                place: (shelf, m.name.clone()),
                density: b.density,
                young: b.young,
                yields: b.yield_strength,
                tensile: m.tensile_strength_at(ROOM_TEMPERATURE).unwrap_or(0.0),
            };
            (m, found)
        });
        let mut found: Vec<Found> = (all.filter(|(m, f)| self.keeps(m, f)))
            .map(|(_, f)| f)
            .collect();
        let most = |of: fn(&Found) -> f64| move |a: &Found, b: &Found| of(b).total_cmp(&of(a));
        match self.order {
            Order::LightStrong => found.sort_by(most(|f| per_weight(f.yields, f.density))),
            Order::LightStiff => found.sort_by(most(|f| per_weight(f.young, f.density))),
            Order::Lightest => found.sort_by(|a, b| a.density.total_cmp(&b.density)),
            Order::Strongest => found.sort_by(most(|f| f.yields)),
            Order::Name => found.sort_by(|a, b| a.place.1.cmp(&b.place.1)),
        }
        self.found = found;
    }

    pub fn place(&self, row: usize) -> Option<Place> {
        self.found.get(row).map(|f| f.place.clone())
    }

    pub fn sheet(&self, f: &NumberFormat) -> Sheet {
        let given = |q, v: f64| match v > 0.0 {
            true => Cell::text(f.number(q, v)),
            false => Cell::text("-"),
        };
        let row = |x: &Found| {
            SheetRow::of(vec![
                Cell::text(x.place.1.clone()),
                given(Quantity::Density, x.density),
                given(Quantity::Pressure, x.young),
                given(Quantity::Pressure, x.yields),
                given(Quantity::Pressure, x.tensile),
                given(Quantity::Real, per_weight(x.yields, x.density).round()),
            ])
        };
        let named = |name: &str, q| format!("{name} ({})", f.suffix(q).trim());
        Sheet {
            columns: vec![
                "Material".into(),
                named("Density", Quantity::Density),
                named("Young's modulus", Quantity::Pressure),
                named("Yield", Quantity::Pressure),
                named("Tensile", Quantity::Pressure),
                "Yield by weight (kN\u{b7}m/kg)".into(),
            ],
            rows: self.found.iter().map(row).collect(),
        }
    }
}
