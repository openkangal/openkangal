// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a table that turns and tilts, and what follows from them for the
//! side that is cut (docs/design/tool-paths-forms.md, "Sides").

use super::words::filled;
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_paths::moves::Move;
use kangal_paths::sides::{Stand, Table};

const ON: &str = "f_tab_on";
const OTHER: &str = "f_tab_other";
/// Middle of the plate; axis of the cradle; the part's origin on the plate.
const PLACES: [&str; 8] = [
    "f_tab_plate_x",
    "f_tab_plate_y",
    "f_tab_tilt_y",
    "f_tab_tilt_z",
    "f_tab_part_x",
    "f_tab_part_y",
    "f_tab_part_z",
    "f_tab_part_turn",
];
const PART_TURN: usize = 7;
const FROM: &str = "f_tab_from";
const TO: &str = "f_tab_to";
pub const KEPT: &[&str] = &[
    ON, OTHER, PLACES[0], PLACES[1], PLACES[2], PLACES[3], PLACES[4], PLACES[5], PLACES[6],
    PLACES[7], FROM, TO,
];

#[derive(Clone, Debug, PartialEq)]
pub struct TurnedTable {
    on: bool,
    /// The other one of the two ways.
    other: bool,
    /// As [`PLACES`]; the last one is an angle.
    places: [f64; 8],
    travel: [f64; 2],
}

impl Default for TurnedTable {
    fn default() -> Self {
        TurnedTable {
            on: false,
            other: false,
            places: [0.0; 8],
            travel: [-120.0, 30.0].map(f64::to_radians),
        }
    }
}

/// How the part stands for the side that is cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    pub stand: Stand,
    /// X of the program, in the axes of the part.
    pub x: DVec3,
}

impl TurnedTable {
    fn table(&self) -> Table {
        let p = &self.places;
        Table {
            turns_at: DVec3::new(p[0], p[1], 0.0),
            tilts_at: DVec3::new(0.0, p[2], p[3]),
            travel: self.travel,
        }
    }

    /// From the part to the plate while the table stands at 0.
    fn on_plate(&self, d: DVec3) -> DVec3 {
        glam::DMat3::from_rotation_z(self.places[PART_TURN]) * d
    }

    /// For the side of the part that looks along `up`; `None`: not on such a
    /// table.
    pub fn side(&self, up: DVec3) -> Result<Option<Side>, &'static str> {
        if !self.on {
            return Ok(None);
        }
        let stand = self.table().stand(self.on_plate(up), 0.0, self.other);
        let stand = stand.ok_or("err_tab_travel")?;
        let back = glam::DMat3::from_rotation_z(-self.places[PART_TURN]);
        Ok(Some(Side {
            stand,
            x: back * (stand.matrix().transpose() * DVec3::X),
        }))
    }

    pub fn turn(&self, side: &Side) -> Move {
        Move::Turn {
            tilt: side.stand.tilt,
            turn: side.stand.turn,
        }
    }

    /// Where the zero of the program is then, and how much room the part needs.
    /// `zero` and `corners` are places of the part.
    pub fn said(
        &self,
        side: &Side,
        zero: DVec3,
        corners: &[DVec3],
        f: &NumberFormat,
        lang: Lang,
    ) -> String {
        let p = &self.places;
        let origin = DVec3::new(p[4], p[5], p[6]);
        let table = self.table();
        let at = table.place(origin + self.on_plate(zero), &side.stand);
        let all: Vec<DVec3> = corners.iter().map(|c| origin + self.on_plate(*c)).collect();
        let length = |v: f64| f.result(Q::Length, v);
        let values = [
            f.result(Q::Angle, side.stand.tilt),
            f.result(Q::Angle, side.stand.turn),
            length(at.x),
            length(at.y),
            length(at.z),
            length(table.room(&all)),
        ];
        filled(tr(lang, "tab_said"), &values)
    }

    pub fn rows(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![row(ON, FieldValue::Bool(self.on))];
        if !self.on {
            return out;
        }
        out.push(row(OTHER, FieldValue::Bool(self.other)));
        for (k, key) in PLACES.into_iter().enumerate() {
            let value = match k {
                PART_TURN => FieldValue::Angle(self.places[k]),
                _ => FieldValue::Length(self.places[k]),
            };
            out.push(row(key, value));
        }
        out.push(row(FROM, FieldValue::Angle(self.travel[0])));
        out.push(row(TO, FieldValue::Angle(self.travel[1])));
        out
    }

    /// Was `key` one of these rows?
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (ON, FieldValue::Bool(on)) => self.on = *on,
            (OTHER, FieldValue::Bool(on)) => self.other = *on,
            (FROM, FieldValue::Angle(v)) if *v <= self.travel[1] => self.travel[0] = *v,
            (TO, FieldValue::Angle(v)) if *v >= self.travel[0] => self.travel[1] = *v,
            (key, FieldValue::Length(v) | FieldValue::Angle(v)) => {
                let Some(k) = PLACES.iter().position(|p| *p == key) else {
                    return KEPT.contains(&key);
                };
                self.places[k] = *v;
            }
            _ => return KEPT.contains(&key),
        }
        true
    }

    pub fn row_help(key: &str) -> Option<&'static str> {
        match key {
            ON => Some("f_tab_on_help"),
            OTHER => Some("f_tab_other_help"),
            key if PLACES[..4].contains(&key) => Some("f_tab_plate_help"),
            key if PLACES.contains(&key) => Some("f_tab_part_help"),
            FROM | TO => Some("f_tab_travel_help"),
            _ => None,
        }
    }
}
