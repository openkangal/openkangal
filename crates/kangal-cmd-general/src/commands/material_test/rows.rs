// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the window, by column, and what a changed row does.

use super::table::{
    Measured, STRAINS, STRAIN_KEYS, STRESSES, STRESS_KEYS, TIMES, TIME_KEYS, UNITS, UNIT_KEYS,
};
use super::{Kind, MaterialFromTest, POINTS, TESTS};
use crate::command::{Field, FieldValue};
use crate::material::{Family, FAMILY_KEYS};
use kangal_calibrate::{metal, rubber, Mode};

/// The first rows of the middle and the right column.
pub(super) const MIDDLE: &str = "f_mt_law";
pub(super) const RIGHT: &str = "f_mt_constants";

const METAL_KEYS: &[&str] = &[
    "mt_law_scored",
    "mt_law_swift",
    "mt_law_voce",
    "mt_law_ludwik",
    "mt_law_points",
];
const RUBBER_KEYS: &[&str] = &[
    "mt_law_best",
    "mt_law_neo",
    "mt_law_mooney",
    "mt_law_yeoh",
    "mt_law_ogden1",
    "mt_law_ogden2",
    "mt_law_ogden3",
];
const MODE_KEYS: &[&str] = &[
    "mt_mode_tension",
    "mt_mode_both",
    "mt_mode_wide",
    "mt_mode_shear",
];
const _: () = assert!(METAL_KEYS.len() == metal::Form::ALL.len());
const _: () = assert!(RUBBER_KEYS.len() == rubber::Form::ALL.len());
const _: () = assert!(MODE_KEYS.len() == Mode::ALL.len());

fn field(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn choice(key: &'static str, options: &'static [&'static str], selected: usize) -> Field {
    field(key, FieldValue::Choice { options, selected })
}

fn button(key: &'static str, enabled: bool) -> Field {
    field(key, FieldValue::Button { enabled })
}

fn number(key: &'static str, v: f64) -> Field {
    field(key, FieldValue::Number(v))
}

fn at<T: PartialEq>(all: &[T], one: &T) -> usize {
    all.iter().position(|x| x == one).unwrap_or(0)
}

impl MaterialFromTest {
    pub(super) fn all_rows(&self) -> Vec<Field> {
        let mut out = self.test_rows();
        out.extend(self.law_rows());
        out.extend(self.material_rows());
        out
    }

    fn test_rows(&self) -> Vec<Field> {
        let t = self.test();
        let mut out = vec![choice("f_mt_kind", Kind::KEYS, at(&Kind::ALL, &self.kind))];
        if self.kind.takes_several() {
            let (rows, selected) = (self.tests.len(), Some(self.chosen));
            out.push(field(TESTS, FieldValue::List { rows, selected }));
            out.push(button("f_mt_add", true));
            out.push(button("f_mt_drop", rows > 1));
        }
        out.push(field("f_mt_test_name", FieldValue::Edit));
        out.extend(self.measure_rows(t));
        out.push(field(
            POINTS,
            FieldValue::Table {
                rows: t.points.len(),
                selected: self.row,
            },
        ));
        out.push(button("f_mt_open", true));
        out.push(button("f_mt_row_add", true));
        out.push(button("f_mt_row_drop", self.row.is_some()));
        out
    }

    /// What the columns of the table hold and how the test was done.
    fn measure_rows(&self, t: &Measured) -> Vec<Field> {
        let strain = |some| {
            choice(
                "f_mt_strain",
                &STRAIN_KEYS[..some],
                at(&STRAINS[..some], &t.how.strain),
            )
        };
        let unit = choice("f_mt_unit", UNIT_KEYS, at(&UNITS, &t.how.unit));
        let time = choice("f_mt_time", TIME_KEYS, at(&TIMES, &t.time));
        let stress = choice("f_mt_stress", STRESS_KEYS, at(&STRESSES, &t.how.stress));
        let celsius = number("f_mt_celsius", t.celsius);
        match self.kind {
            Kind::Metal => vec![strain(STRAIN_KEYS.len()), stress, unit, celsius],
            Kind::Rubber => {
                let mode = choice("f_mt_mode", MODE_KEYS, at(&Mode::ALL, &t.how.mode));
                vec![mode, strain(STRAIN_KEYS.len()), stress, unit]
            }
            Kind::Relaxation => vec![time, unit, celsius],
            Kind::Creep => vec![time, strain(2), number("f_mt_level", t.level), celsius],
            Kind::Cycles => vec![strain(2), unit],
        }
    }

    fn law_rows(&self) -> Vec<Field> {
        let w = &self.wishes;
        let mut out = match self.kind {
            Kind::Metal => vec![
                choice(MIDDLE, METAL_KEYS, w.metal),
                number("f_mt_young", w.young),
                number("f_mt_up_to", w.up_to),
            ],
            Kind::Rubber => vec![
                choice(MIDDLE, RUBBER_KEYS, w.rubber),
                number("f_mt_bulk", w.bulk),
            ],
            Kind::Relaxation => vec![choice(MIDDLE, &["mt_law_prony"], 0)],
            Kind::Creep => vec![
                choice(MIDDLE, &["mt_law_norton"], 0),
                number("f_mt_activation", w.activation),
            ],
            Kind::Cycles => vec![choice(MIDDLE, &["mt_law_drifting"], 0)],
        };
        if self.fitted.law.is_some() {
            out.push(field("f_mt_chart", FieldValue::Chart));
            out.push(field("f_mt_off", FieldValue::Text));
        }
        if !self.fitted.notes.is_empty() {
            out.push(field("f_mt_notes", FieldValue::Text));
        }
        out
    }

    fn material_rows(&self) -> Vec<Field> {
        let rows = self.fitted.law.as_ref().map_or(0, |l| l.sheet().rows.len());
        let mut out = vec![
            field(
                RIGHT,
                FieldValue::Table {
                    rows,
                    selected: None,
                },
            ),
            field("f_mt_source", FieldValue::Edit),
            field(
                "f_mt_into",
                FieldValue::List {
                    rows: self.places.len() + 1,
                    selected: Some(self.into),
                },
            ),
        ];
        if self.into == 0 {
            out.push(field("f_mt_name", FieldValue::Edit));
            let family = at(&Family::ALL, &self.family);
            out.push(choice("f_mat_family", FAMILY_KEYS, family));
        }
        out
    }

    pub(super) fn change_row(&mut self, key: &str, value: FieldValue) {
        match value {
            FieldValue::Choice { selected, .. } => self.choose(key, selected),
            FieldValue::Number(v) if v.is_finite() => self.type_number(key, v),
            _ => {}
        }
    }

    fn choose(&mut self, key: &str, selected: usize) {
        fn one<T: Copy>(all: &[T], k: usize) -> T {
            all[k.min(all.len() - 1)]
        }
        match key {
            "f_mt_kind" => self.set_kind(one(&Kind::ALL, selected)),
            "f_mt_strain" => self.change(|t| t.how.strain = one(&STRAINS, selected)),
            "f_mt_stress" => self.change(|t| t.how.stress = one(&STRESSES, selected)),
            "f_mt_unit" => self.change(|t| t.how.unit = one(&UNITS, selected)),
            "f_mt_time" => self.change(|t| t.time = one(&TIMES, selected)),
            "f_mt_mode" => self.change(|t| t.how.mode = one(&Mode::ALL, selected)),
            "f_mat_family" => self.family = one(&Family::ALL, selected),
            MIDDLE => {
                match self.kind {
                    Kind::Metal => self.wishes.metal = selected,
                    Kind::Rubber => self.wishes.rubber = selected,
                    Kind::Relaxation | Kind::Creep | Kind::Cycles => {}
                }
                self.refit();
            }
            _ => {}
        }
    }

    fn type_number(&mut self, key: &str, v: f64) {
        match key {
            "f_mt_celsius" => return self.change(|t| t.celsius = v.max(-273.0)),
            "f_mt_level" => return self.change(|t| t.level = v.max(0.0)),
            "f_mt_young" => self.wishes.young = v.max(0.0),
            "f_mt_up_to" => self.wishes.up_to = v.clamp(0.0, 5.0),
            "f_mt_bulk" => self.wishes.bulk = v.max(0.0),
            "f_mt_activation" => self.wishes.activation = v.max(0.0),
            _ => return,
        }
        self.refit();
    }
}
