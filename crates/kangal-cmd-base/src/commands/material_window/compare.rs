// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page that sets two or three materials side by side.

use super::tree::Place;
use super::values::number_text;
use crate::command::{Cell, Sheet, SheetRow};
use crate::material::Library;
use kangal_matdata::{Material, Slot, TemperatureUnit};

/// How many stand side by side.
const MOST: usize = 3;

/// The materials compared, in the order they were taken.
#[derive(Default)]
pub(super) struct Compare {
    places: Vec<Place>,
}

impl Compare {
    /// Takes a material into the comparison, or out of it. The first one goes
    /// when there are too many.
    pub fn toggle(&mut self, place: &Place) {
        match self.places.iter().position(|p| p == place) {
            Some(i) => drop(self.places.remove(i)),
            None => {
                self.places.push(place.clone());
                if self.places.len() > MOST {
                    self.places.remove(0);
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.places.clear();
    }

    pub fn len(&self) -> usize {
        self.places.len()
    }

    /// Every value one of them has, in one unit, at `celsius`.
    pub fn sheet(&self, library: &Library, celsius: f64) -> Sheet {
        let of = |(shelf, name): &Place| library.on(*shelf).iter().find(|m| m.name == *name);
        let materials: Vec<&Material> = self.places.iter().filter_map(of).collect();
        let kelvin = TemperatureUnit::Celsius.to_kelvin(celsius);
        let shown = |slot: &&Slot| materials.iter().any(|m| m.slot(**slot).is_some());
        let row = |slot: &Slot| {
            let unit = slot.usual_unit();
            let label = match unit.text() {
                "1" => slot.label().to_owned(),
                text => format!("{} ({text})", slot.label()),
            };
            let value = |m: &&Material| {
                let v = m.slot(*slot).map(|v| v.in_unit_at(kelvin, unit));
                match v {
                    None => "-".to_owned(),
                    Some(Err(_)) => "not at this temperature".to_owned(),
                    Some(Ok(v)) => number_text(rounded(v)),
                }
            };
            let cells = std::iter::once(label).chain(materials.iter().map(value));
            SheetRow::of(cells.map(Cell::text).collect())
        };
        let names = materials.iter().map(|m| m.name.clone());
        Sheet {
            columns: std::iter::once("Property".to_owned())
                .chain(names)
                .collect(),
            rows: Slot::ALL.iter().filter(shown).map(row).collect(),
        }
    }
}

/// Without the last digits that a change of units leaves.
fn rounded(v: f64) -> f64 {
    format!("{v:.9e}").parse().unwrap_or(v)
}
