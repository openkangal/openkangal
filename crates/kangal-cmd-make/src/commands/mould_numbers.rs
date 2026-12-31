// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Numbers (docs/design/mould-details.md): how evenly a row of cooling
//! holes cools a wall, what pushes a part off its core, and how wide the
//! branches of a runner must be. Numbers in, numbers out; nothing in the part.

use super::kept_rows;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, Unit};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};
use kangal_mould::tool::{balance, Branches, Pins, PowerLaw, Pushed, Row, RowHeat, Sleeve};

const KIND: &str = "f_mn_kind";
const KINDS: &[&str] = &["mn_cooling", "mn_ejection", "mn_runner"];
const COOLING: usize = 0;
const EJECTION: usize = 1;
const RUNNER: usize = 2;

const CLOSED: &str = "f_mn_closed";
const RADII: &str = "f_mn_radii";
const NOTE: &str = "f_mn_state";
/// A pin may carry a third of the force it bends aside at.
const RESERVE: f64 = 3.0;

/// How the number of a row is typed.
#[derive(Clone, Copy, PartialEq)]
enum As {
    Length,
    Angle,
    Number,
    /// From 1 up to 100.
    Whole,
}

/// The rows typed: which of the three they belong to, and where they begin.
/// Lengths in mm; what a shop must know itself begins at 0.
const ROWS: &[(&str, usize, As, f64)] = &[
    ("f_mn_hole", COOLING, As::Length, 8.0),
    ("f_mn_pitch", COOLING, As::Length, 24.0),
    ("f_mn_depth", COOLING, As::Length, 16.0),
    ("f_mn_heat", COOLING, As::Number, 0.0),
    ("f_mn_conductivity", COOLING, As::Number, 0.0),
    ("f_mn_transfer", COOLING, As::Number, 0.0),
    ("f_mn_core", EJECTION, As::Length, 40.0),
    ("f_mn_long", EJECTION, As::Length, 40.0),
    ("f_mn_wall", EJECTION, As::Length, 2.0),
    ("f_mn_draft", EJECTION, As::Angle, 0.017_453_292_519_943_295),
    ("f_mn_shrink", EJECTION, As::Number, 0.0),
    ("f_mn_plastic", EJECTION, As::Number, 0.0),
    ("f_mn_friction", EJECTION, As::Number, 0.0),
    ("f_mn_pins", EJECTION, As::Whole, 4.0),
    ("f_mn_pin", EJECTION, As::Length, 5.0),
    ("f_mn_free", EJECTION, As::Length, 100.0),
    ("f_mn_steel", EJECTION, As::Number, 210_000.0),
    ("f_mn_sideways", EJECTION, As::Number, 0.4),
    ("f_mn_taps", RUNNER, As::Whole, 3.0),
    ("f_mn_flow", RUNNER, As::Number, 5000.0),
    ("f_mn_main", RUNNER, As::Length, 4.0),
    ("f_mn_stretch", RUNNER, As::Length, 50.0),
    ("f_mn_tap", RUNNER, As::Length, 20.0),
    ("f_mn_last", RUNNER, As::Length, 2.0),
    ("f_mn_thickness", RUNNER, As::Number, 0.0),
    ("f_mn_power", RUNNER, As::Number, 0.0),
];

/// Kept for the next time.
const KEPT: &[&str] = &[
    KIND,
    "f_mn_hole",
    "f_mn_pitch",
    "f_mn_depth",
    "f_mn_conductivity",
    "f_mn_transfer",
    "f_mn_friction",
    "f_mn_pin",
    "f_mn_steel",
];

pub struct MouldNumbers {
    kind: usize,
    values: Vec<f64>,
    /// The sleeve has a bottom, or is held along its length.
    closed: bool,
    format: NumberFormat,
}

impl Default for MouldNumbers {
    fn default() -> Self {
        MouldNumbers {
            kind: COOLING,
            values: ROWS.iter().map(|r| r.3).collect(),
            closed: false,
            format: NumberFormat::default(),
        }
    }
}

/// What came out, or what is still missing.
enum Answer {
    Cooling(RowHeat, Option<f64>),
    Ejection(Pushed, Option<f64>, Option<f64>),
    Runner(Vec<f64>, f64),
    Not(&'static str),
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn reading(key: &'static str, value: f64, quantity: Quantity) -> Field {
    let unit = Unit::Of(quantity);
    let approx = false;
    row(
        key,
        FieldValue::Reading {
            value,
            unit,
            approx,
        },
    )
}

impl MouldNumbers {
    fn of(&self, key: &str) -> f64 {
        let at = ROWS.iter().position(|r| r.0 == key);
        at.map_or(f64::NAN, |i| self.values[i])
    }

    /// The rows still at 0 that must be typed.
    fn missing(&self, keys: &[&str]) -> bool {
        keys.iter().any(|k| self.of(k) == 0.0)
    }

    fn cooling(&self) -> Answer {
        if self.missing(&["f_mn_heat", "f_mn_conductivity"]) {
            return Answer::Not("mn_type_cooling");
        }
        let holes = Row {
            diameter: self.of("f_mn_hole"),
            pitch: self.of("f_mn_pitch"),
            depth: self.of("f_mn_depth"),
            heat: self.of("f_mn_heat"),
            conductivity: self.of("f_mn_conductivity"),
        };
        match holes.heat() {
            Some(h) => Answer::Cooling(h, holes.into_water(self.of("f_mn_transfer"))),
            None => Answer::Not("mn_no_cooling"),
        }
    }

    fn ejection(&self) -> Answer {
        if self.missing(&["f_mn_shrink", "f_mn_plastic", "f_mn_friction"]) {
            return Answer::Not("mn_type_ejection");
        }
        let sleeve = Sleeve {
            radius: 0.5 * self.of("f_mn_core"),
            length: self.of("f_mn_long"),
            wall: self.of("f_mn_wall"),
            shrink: self.of("f_mn_shrink") / 100.0,
            stiffness: self.of("f_mn_plastic"),
            held_along: self.closed.then(|| self.of("f_mn_sideways")),
            friction: self.of("f_mn_friction"),
            draft: self.of("f_mn_draft"),
        };
        let Some(pushed) = sleeve.pushed() else {
            return Answer::Not("mn_no_ejection");
        };
        let pins = Pins {
            count: self.of("f_mn_pins") as usize,
            diameter: self.of("f_mn_pin"),
            free: self.of("f_mn_free"),
            stiffness: self.of("f_mn_steel"),
        };
        let bears = pins.buckles_at().map(|f| f / RESERVE);
        Answer::Ejection(pushed, pins.under(pushed.force), bears)
    }

    fn runner(&self) -> Answer {
        if self.missing(&["f_mn_thickness", "f_mn_power"]) {
            return Answer::Not("mn_type_runner");
        }
        let branches = Branches {
            melt: PowerLaw {
                thickness: self.of("f_mn_thickness"),
                power: self.of("f_mn_power"),
            },
            taps: self.of("f_mn_taps") as usize,
            flow: self.of("f_mn_flow"),
            main_radius: self.of("f_mn_main"),
            stretch: self.of("f_mn_stretch"),
            tap_length: self.of("f_mn_tap"),
            last_radius: self.of("f_mn_last"),
        };
        match balance(&branches) {
            Some((radii, pressure)) => Answer::Runner(radii, pressure),
            None => Answer::Not("mn_no_runner"),
        }
    }

    fn answer(&self) -> Answer {
        match self.kind {
            COOLING => self.cooling(),
            EJECTION => self.ejection(),
            _ => self.runner(),
        }
    }

    fn found(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        match self.answer() {
            Answer::Cooling(h, water) => {
                let kelvin = Quantity::TemperatureDifference;
                rows.push(reading("f_mn_uneven", h.uneven, kelvin));
                rows.push(reading("f_mn_mean", h.mean, kelvin));
                rows.extend(water.map(|t| reading("f_mn_water", t, kelvin)));
            }
            Answer::Ejection(p, under, bears) => {
                rows.push(reading("f_mn_pressure", p.pressure, Quantity::Pressure));
                rows.push(reading("f_mn_force", p.force.max(0.0), Quantity::Force));
                rows.push(reading("f_mn_free_from", p.free_from, Quantity::Angle));
                rows.extend(under.map(|v| reading("f_mn_under", v, Quantity::Pressure)));
                rows.extend(bears.map(|v| reading("f_mn_bears", v, Quantity::Force)));
                let each = p.force / self.of("f_mn_pins");
                if p.force <= 0.0 || bears.is_some_and(|b| each > b) {
                    rows.push(row(NOTE, FieldValue::Text));
                }
            }
            Answer::Runner(_, pressure) => {
                rows.push(row(RADII, FieldValue::Text));
                rows.push(reading("f_mn_needs", pressure, Quantity::Pressure));
            }
            Answer::Not(_) => rows.push(row(NOTE, FieldValue::Text)),
        }
        rows
    }
}

impl Command for MouldNumbers {
    fn id(&self) -> &'static str {
        "make_mould_numbers"
    }

    fn prompt(&self) -> &'static str {
        "prompt_make_mould_numbers"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::recall(cx, self, KEPT);
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.format = cx.options.reading_format();
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![row(
            KIND,
            FieldValue::Choice {
                options: KINDS,
                selected: self.kind,
            },
        )];
        for (i, (key, kind, shown, _)) in ROWS.iter().enumerate() {
            let used = *kind == self.kind && (*key != "f_mn_sideways" || self.closed);
            if !used {
                continue;
            }
            let v = self.values[i];
            let value = match shown {
                As::Length => FieldValue::Length(v),
                As::Angle => FieldValue::Angle(v),
                As::Number => FieldValue::Number(v),
                As::Whole => FieldValue::Integer {
                    value: v as i64,
                    min: 1,
                    max: 100,
                },
            };
            rows.push(row(*key, value));
            if *key == "f_mn_steel" {
                rows.push(row(CLOSED, FieldValue::Bool(self.closed)));
            }
        }
        rows.extend(self.found());
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, self.answer()) {
            (NOTE, Answer::Not(why)) => tr(lang, why).to_owned(),
            (NOTE, Answer::Ejection(p, ..)) => {
                let why = match p.force <= 0.0 {
                    true => "mn_falls_off",
                    false => "mn_bends_aside",
                };
                tr(lang, why).to_owned()
            }
            (RADII, Answer::Runner(radii, _)) => {
                let one = |r: &f64| self.format.number(Quantity::Length, *r);
                radii.iter().map(one).collect::<Vec<_>>().join("; ")
            }
            _ => String::new(),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            "f_mn_heat" => "f_mn_heat_help",
            "f_mn_depth" => "f_mn_depth_help",
            "f_mn_transfer" => "f_mn_transfer_help",
            "f_mn_shrink" => "f_mn_shrink_help",
            "f_mn_plastic" => "f_mn_plastic_help",
            CLOSED => "f_mn_closed_help",
            "f_mn_under" => "f_mn_under_help",
            "f_mn_bears" => "f_mn_bears_help",
            "f_mn_thickness" => "f_mn_thickness_help",
            RADII => "f_mn_radii_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) => self.kind = selected.min(RUNNER),
            (CLOSED, FieldValue::Bool(on)) => self.closed = on,
            (key, value) => {
                let Some(i) = ROWS.iter().position(|r| r.0 == key) else {
                    return;
                };
                match (ROWS[i].2, value) {
                    (As::Length, FieldValue::Length(v))
                    | (As::Angle, FieldValue::Angle(v))
                    | (As::Number, FieldValue::Number(v)) => self.values[i] = v,
                    (As::Whole, FieldValue::Integer { value, .. }) => {
                        self.values[i] = value.clamp(1, 100) as f64;
                    }
                    _ => {}
                }
            }
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        Ok(Flow::Finish)
    }
}
