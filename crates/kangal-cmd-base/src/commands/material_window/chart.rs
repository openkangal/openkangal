// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page that sets two properties of all materials against each other
//! (docs/design/materials.md, "On a chart"), with a line of equal merit: all
//! materials on it make a part that is equally good for its purpose, those
//! above it a better one (Ashby, Materials Selection in Mechanical Design).

use super::find::FAMILIES;
use super::rows::table;
use super::tree::Place;
use super::values::number_text;
use crate::command::{Axis, Cell, Chart, Dot, Field, FieldValue, Series, Sheet, SheetRow};
use crate::material::Library;
use kangal_matdata::{Family, Material, Slot, TemperatureUnit};

pub(super) const MAP: &str = "f_matw_map";
pub(super) const ROWS: &str = "f_matw_map_rows";
pub(super) const MISSING: &str = "f_matw_map_missing";
const PURPOSE: &str = "f_matw_map_purpose";
const ACROSS: &str = "f_matw_map_x";
const UP: &str = "f_matw_map_y";
const EVEN_X: &str = "f_matw_map_log_x";
const EVEN_Y: &str = "f_matw_map_log_y";
const SLOPE: &str = "f_matw_map_slope";
const FAMILY: &str = "f_matw_map_family";

/// What can be set against each other, in the order of [`SLOTS`].
const PROPERTIES: &[&str] = &[
    "matw_map_density",
    "matw_map_young",
    "matw_map_yield",
    "matw_map_tensile",
    "matw_map_compressive",
    "matw_map_toughness",
    "matw_map_expansion",
    "matw_map_conductivity",
    "matw_map_heat_capacity",
    "matw_map_service",
    "matw_map_melting",
    "matw_map_resistivity",
    "matw_map_dielectric",
    "matw_map_loss",
    "matw_map_machinability",
];
const SLOTS: [Slot; 15] = [
    Slot::Density,
    Slot::Young,
    Slot::Yield,
    Slot::Tensile,
    Slot::Compressive,
    Slot::FractureToughness,
    Slot::Expansion,
    Slot::Conductivity,
    Slot::HeatCapacity,
    Slot::ServiceTemperature,
    Slot::MeltingTemperature,
    Slot::Resistivity,
    Slot::DielectricStrength,
    Slot::LossFactor,
    Slot::Machinability,
];

/// What a part is for: the property over the density, and the slope of the
/// lines on which it weighs the same.
///
/// The free size of a part of given length that must not bend (or break) is
/// put into its mass. A tie: `m = F L / d * L * rho / E`. A beam of a square
/// section, `I = A^2 / 12`: `m ~ rho / E^(1/2)`; broken at `sigma ~ M / A^(3/2)`:
/// `m ~ rho / sigma^(2/3)`. A plate of given width, `I = b t^3 / 12`:
/// `m ~ rho / E^(1/3)`; `sigma ~ M / t^2`: `m ~ rho / sigma^(1/2)`. Equal mass is
/// `E ~ rho^n` with 1 over that power.
const PURPOSES: [(Slot, f64); 6] = [
    (Slot::Young, 1.0),
    (Slot::Young, 2.0),
    (Slot::Young, 3.0),
    (Slot::Yield, 1.0),
    (Slot::Yield, 1.5),
    (Slot::Yield, 2.0),
];
/// In that order, behind "own".
const PURPOSE_KEYS: &[&str] = &[
    "matw_map_own",
    "matw_map_stiff_tie",
    "matw_map_stiff_beam",
    "matw_map_stiff_plate",
    "matw_map_strong_tie",
    "matw_map_strong_beam",
    "matw_map_strong_plate",
];

/// Places on the line of equal merit.
const PLACES: usize = 33;
/// So many materials without a value are named.
const NAMED: usize = 25;

/// What the page shows.
pub(super) struct Map {
    x: usize,
    y: usize,
    logarithmic: [bool; 2],
    slope: f64,
    family: Option<Family>,
}

impl Default for Map {
    /// Stiffness over density, for a light beam.
    fn default() -> Map {
        Map {
            x: 0,
            y: 1,
            logarithmic: [true; 2],
            slope: 2.0,
            family: None,
        }
    }
}

/// A material with both values.
struct Known {
    place: Place,
    family: Family,
    at: [f64; 2],
}

/// The materials with both values, the best first, and the names of those
/// without.
struct Shown {
    known: Vec<Known>,
    missing: Vec<String>,
}

/// The value of `m` in the usual unit; along x of a material with directions.
fn value(m: &Material, slot: Slot, kelvin: f64) -> Option<f64> {
    let along = match slot {
        Slot::Young => Some(Slot::YoungX),
        Slot::Expansion => Some(Slot::ExpansionX),
        Slot::Conductivity => Some(Slot::ConductivityX),
        _ => None,
    };
    let own = m.slot(slot).or_else(|| m.slot(along?))?;
    let v = own.in_unit_at(kelvin, slot.usual_unit()).ok()?;
    v.is_finite().then_some(v)
}

fn titled(slot: Slot) -> String {
    match slot.usual_unit().text() {
        "1" => slot.label().to_owned(),
        text => format!("{} ({text})", slot.label()),
    }
}

/// How good `[x, y]` is: the same all along a line of equal merit.
fn merit([x, y]: [f64; 2], slope: f64) -> f64 {
    y / x.powf(slope)
}

impl Map {
    fn slots(&self) -> [Slot; 2] {
        [SLOTS[self.x], SLOTS[self.y]]
    }

    /// The purpose the settings are those of; 0: none of them.
    fn purpose(&self) -> usize {
        let [x, y] = self.slots();
        let own = |p: &(Slot, f64)| *p == (y, self.slope);
        let at = PURPOSES.iter().position(own).filter(|_| x == Slot::Density);
        at.map_or(0, |i| i + 1)
    }

    fn shown(&self, library: &Library, celsius: f64) -> Shown {
        let kelvin = TemperatureUnit::Celsius.to_kelvin(celsius);
        let mut out = Shown {
            known: Vec::new(),
            missing: Vec::new(),
        };
        let all = library.all();
        for (shelf, m) in all.filter(|(_, m)| self.family.is_none_or(|f| f == m.family)) {
            let [x, y] = self.slots().map(|s| value(m, s, kelvin));
            // Neither a logarithm nor a merit is known at or below 0.
            let fits = |v: f64, is_log: bool| v > 0.0 || !is_log;
            match x.zip(y) {
                Some((x, y)) if fits(x, self.logarithmic[0]) && fits(y, self.logarithmic[1]) => {
                    out.known.push(Known {
                        place: (shelf, m.name.clone()),
                        family: m.family,
                        at: [x, y],
                    });
                }
                _ => out.missing.push(m.name.clone()),
            }
        }
        // What has no merit stands last.
        let of = |k: &Known| Some(merit(k.at, self.slope)).filter(|v| v.is_finite());
        let of = |k: &Known| of(k).unwrap_or(f64::NEG_INFINITY);
        out.known.sort_by(|a, b| of(b).total_cmp(&of(a)));
        out
    }

    /// The merit the line stands for: that of the chosen material, else of the
    /// best one.
    fn line_of(&self, shown: &Shown, chosen: Option<&Place>) -> Option<f64> {
        let own = shown.known.iter().find(|k| Some(&k.place) == chosen);
        let at = own.or(shown.known.first())?.at;
        Some(merit(at, self.slope)).filter(|v| v.is_finite() && *v > 0.0)
    }

    pub fn fields(&self, library: &Library, celsius: f64, chosen: Option<&Place>) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let choice = |key, options, selected| field(key, FieldValue::Choice { options, selected });
        let shown = self.shown(library, celsius);
        let at = shown.known.iter().position(|k| Some(&k.place) == chosen);
        let mut out = vec![
            choice(PURPOSE, PURPOSE_KEYS, self.purpose()),
            choice(UP, PROPERTIES, self.y),
            choice(ACROSS, PROPERTIES, self.x),
            field(SLOPE, FieldValue::Number(self.slope)),
            field(EVEN_Y, FieldValue::Bool(self.logarithmic[1])),
            field(EVEN_X, FieldValue::Bool(self.logarithmic[0])),
            choice(FAMILY, FAMILIES, self.family.map_or(0, |f| f.index() + 1)),
            field(MAP, FieldValue::Chart),
            table(ROWS, shown.known.len(), at),
        ];
        if !shown.missing.is_empty() {
            out.push(field(MISSING, FieldValue::Text));
        }
        out
    }

    /// Takes a setting; false: no row of this page.
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, *value) {
            (PURPOSE, FieldValue::Choice { selected, .. }) => {
                let own = selected.checked_sub(1).and_then(|i| PURPOSES.get(i));
                if let Some((slot, slope)) = own {
                    let y = SLOTS.iter().position(|s| s == slot);
                    (self.x, self.y) = (0, y.unwrap_or(self.y));
                    (self.slope, self.logarithmic) = (*slope, [true; 2]);
                }
            }
            (UP, FieldValue::Choice { selected, .. }) => self.y = selected.min(SLOTS.len() - 1),
            (ACROSS, FieldValue::Choice { selected, .. }) => {
                self.x = selected.min(SLOTS.len() - 1);
            }
            (SLOPE, FieldValue::Number(v)) if v.is_finite() && v.abs() <= 20.0 => self.slope = v,
            (EVEN_X, FieldValue::Bool(on)) => self.logarithmic[0] = on,
            (EVEN_Y, FieldValue::Bool(on)) => self.logarithmic[1] = on,
            (FAMILY, FieldValue::Choice { selected, .. }) => {
                let at = selected.checked_sub(1);
                self.family = at.and_then(|i| Family::ALL.get(i).copied());
            }
            _ => return false,
        }
        true
    }

    /// The families that are there, in their order: each has its colour.
    fn families(shown: &Shown) -> Vec<Family> {
        let is_there = |f: &Family| shown.known.iter().any(|k| k.family == *f);
        Family::ALL.into_iter().filter(is_there).collect()
    }

    /// The axes and the line of equal merit; the materials are its dots.
    pub fn chart(&self, library: &Library, celsius: f64, chosen: Option<&Place>) -> Chart {
        let shown = self.shown(library, celsius);
        let [x, y] = self.slots();
        let axis = |slot, logarithmic| Axis {
            title: titled(slot),
            logarithmic,
        };
        // Only their names and colours.
        let named = |f: Family| Series {
            name: f.label().to_owned(),
            points: Vec::new(),
        };
        let mut series: Vec<Series> = Map::families(&shown).into_iter().map(named).collect();
        if let Some(own) = self.line_of(&shown, chosen) {
            series.push(Series {
                name: "Equal merit".to_owned(),
                points: self.line(&shown, own),
            });
        }
        Chart {
            x: axis(x, self.logarithmic[0]),
            y: axis(y, self.logarithmic[1]),
            series,
        }
    }

    /// The line of `own` merit as far as it runs among the materials.
    fn line(&self, shown: &Shown, own: f64) -> Vec<[f64; 2]> {
        let ends = |a: usize| {
            let all = shown.known.iter().map(|k| k.at[a]);
            let all = all.filter(|v| *v > 0.0);
            all.fold([f64::INFINITY, 0.0f64], |[lo, hi], v| {
                [lo.min(v), hi.max(v)]
            })
        };
        let ([from, to], [low, high]) = (ends(0), ends(1));
        let at = |i: usize| {
            let x = from * (to / from).powf(i as f64 / (PLACES - 1) as f64);
            [x, own * x.powf(self.slope)]
        };
        let near = |p: &[f64; 2]| p[1] >= 0.5 * low && p[1] <= 2.0 * high;
        (0..PLACES).map(at).filter(near).collect()
    }

    pub fn dots(&self, library: &Library, celsius: f64, chosen: Option<&Place>) -> Vec<Dot> {
        let shown = self.shown(library, celsius);
        let families = Map::families(&shown);
        let dot = |k: &Known| Dot {
            name: k.place.1.clone(),
            at: k.at,
            series: families.iter().position(|f| *f == k.family).unwrap_or(0),
            is_chosen: Some(&k.place) == chosen,
        };
        shown.known.iter().map(dot).collect()
    }

    /// The material of a dot or of a row: both stand in one order.
    pub fn place(&self, library: &Library, celsius: f64, at: usize) -> Option<Place> {
        let mut known = self.shown(library, celsius).known;
        (at < known.len()).then(|| known.swap_remove(at).place)
    }

    pub fn sheet(&self, library: &Library, celsius: f64, chosen: Option<&Place>) -> Sheet {
        let shown = self.shown(library, celsius);
        let own = self.line_of(&shown, chosen);
        let row = |k: &Known| {
            let good = own.map(|own| merit(k.at, self.slope) / own);
            let good = good.filter(|v| v.is_finite());
            let good = good.map_or("-".to_owned(), |v| format!("{v:.3}"));
            let [x, y] = k.at.map(number_text);
            SheetRow::of(vec![
                Cell::text(k.place.1.clone()),
                Cell::text(y),
                Cell::text(x),
                Cell::text(good),
            ])
        };
        let [x, y] = self.slots();
        Sheet {
            columns: vec![
                "Material".into(),
                titled(y),
                titled(x),
                "Merit against the line".into(),
            ],
            rows: shown.known.iter().map(row).collect(),
        }
    }

    /// How many materials are not on the chart, and which.
    pub fn missing_text(&self, library: &Library, celsius: f64) -> String {
        let missing = self.shown(library, celsius).missing;
        if missing.is_empty() {
            return String::new();
        }
        let named = missing[..missing.len().min(NAMED)].join(", ");
        let more = match missing.len().saturating_sub(NAMED) {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        format!(
            "{} without one of the values at this temperature: {named}{more}",
            missing.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Shelf;

    /// A cantilever of length `l` with a square section, or a plate `b` wide,
    /// that bends by `d` under `f`: its mass by the bending formula.
    fn mass(is_plate: bool, density: f64, young: f64) -> f64 {
        let (f, l, d, b): (f64, f64, f64, f64) = (100.0, 500.0, 2.0, 50.0);
        let inertia = f * l.powi(3) / (3.0 * young * d);
        let area = match is_plate {
            true => b * (12.0 * inertia / b).cbrt(),
            false => (12.0 * inertia).sqrt(),
        };
        area * l * density
    }

    /// Materials of equal merit make parts of equal mass, and the best one the
    /// lightest.
    #[test]
    fn merit_is_what_the_bending_formula_says() {
        let steel = [7850.0, 210_000.0];
        for (is_plate, slope) in [(false, 2.0), (true, 3.0)] {
            let own = mass(is_plate, steel[0], steel[1]);
            for density in [500.0, 1600.0, 2700.0] {
                let young = merit(steel, slope) * f64::powf(density, slope);
                let other = mass(is_plate, density, young);
                assert!((other / own - 1.0).abs() < 1e-12, "{other} for {own}");
            }
            // Lighter by the root of what the merit is better.
            let wood: [f64; 2] = [600.0, 12_000.0];
            let better = (merit(wood, slope) / merit(steel, slope)).powf(1.0 / slope);
            let lighter = own / mass(is_plate, wood[0], wood[1]);
            assert!((better / lighter - 1.0).abs() < 1e-12 && better > 1.0);
        }
    }

    #[test]
    fn a_purpose_sets_the_axes_and_is_known_again() {
        let mut map = Map::default();
        assert_eq!(map.purpose(), 2, "a light stiff beam");
        for n in 1..PURPOSE_KEYS.len() {
            let to = FieldValue::Choice {
                options: PURPOSE_KEYS,
                selected: n,
            };
            assert!(map.set(PURPOSE, &to));
            assert_eq!(map.purpose(), n);
        }
        assert!(map.set(SLOPE, &FieldValue::Number(2.5)));
        assert_eq!(map.purpose(), 0);
        assert!(!map.set("f_matw_min_yield", &FieldValue::Number(1.0)));
        assert_eq!(PROPERTIES.len(), SLOTS.len());
        assert_eq!(PURPOSE_KEYS.len(), PURPOSES.len() + 1);
    }

    #[test]
    fn every_material_is_a_dot_or_named_as_missing() {
        let library = Library::default();
        let map = Map::default();
        let shown = map.shown(&library, 20.0);
        let all = library.all().count();
        assert_eq!(shown.known.len() + shown.missing.len(), all);
        assert!(shown.known.len() > 20 && !shown.missing.is_empty());
        let text = map.missing_text(&library, 20.0);
        assert!(text.starts_with(&format!("{} without", shown.missing.len())));

        // The line goes through the chosen one, and the table is held against it.
        let steel = (Shelf::Builtin, "Steel".to_owned());
        let dots = map.dots(&library, 20.0, Some(&steel));
        let at = dots.iter().position(|d| d.is_chosen).unwrap();
        assert_eq!(map.place(&library, 20.0, at), Some(steel.clone()));
        let sheet = map.sheet(&library, 20.0, Some(&steel));
        assert_eq!(sheet.rows[at].cells[3].text, "1.000");
        let chart = map.chart(&library, 20.0, Some(&steel));
        let line = &chart.series.last().unwrap().points;
        let own = merit(dots[at].at, 2.0);
        assert!(line.len() > 2);
        assert!(line
            .iter()
            .all(|p| (merit(*p, 2.0) / own - 1.0).abs() < 1e-9));
        let falls = dots
            .windows(2)
            .all(|w| merit(w[0].at, 2.0) >= merit(w[1].at, 2.0));
        assert!(falls, "the best first");
    }
}
