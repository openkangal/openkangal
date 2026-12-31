// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a room needs beside its lamps: daylight, planes light is measured
//! on, and eyes that look at it; and the tables of measured lamps and
//! coloured faces.

use super::{choice, count, number};
use crate::analysis::forms::{Line, LoadForm, RowsForm, Setting, Settings, Symbol};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

const FAR: f64 = 1e7;
const DEGREE: f64 = std::f64::consts::PI / 180.0;

const UP_IDS: &[&str] = &["z", "x", "y", "minus_x", "minus_y", "minus_z"];
const UP_KEYS: &[&str] = &[
    "ana_lighting_axis_z",
    "ana_lighting_axis_x",
    "ana_lighting_axis_y",
    "ana_lighting_axis_minus_x",
    "ana_lighting_axis_minus_y",
    "ana_lighting_axis_minus_z",
];

/// Does it matter where the sun stands?
fn has_sun(s: &Settings) -> bool {
    s.get("sun") > 0.0 || matches!(s.chosen("sky"), "partly" | "clear")
}

const fn of_sun(setting: Setting) -> Setting {
    Setting {
        when: has_sun,
        ..setting
    }
}

/// Daylight that comes in at the faces, such as the panes of a window.
pub static LIGHT_SKY: LoadForm = LoadForm {
    id: "light_sky",
    base: "Daylight",
    command: "ana_light_sky",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "sky",
            "f_ana_sky_kind",
            &["grey", "even", "partly", "clear"],
            &[
                "ana_sky_grey",
                "ana_sky_even",
                "ana_sky_partly",
                "ana_sky_clear",
            ],
        ),
        number(
            "ground",
            "f_ana_sky_ground",
            Q::Illuminance,
            [10_000.0, 0.0, 1e6],
        ),
        number("sun", "f_ana_sky_sun", Q::Illuminance, [0.0, 0.0, 1e6]),
        choice("up", "f_ana_sky_up", UP_IDS, UP_KEYS),
        of_sun(number(
            "turn",
            "f_ana_sky_turn",
            Q::Angle,
            [0.0, -360.0 * DEGREE, 360.0 * DEGREE],
        )),
        of_sun(count("day", "f_ana_sky_day", [80, 1, 366])),
        of_sun(number("hour", "f_ana_sky_hour", Q::Real, [12.0, 0.0, 24.0])),
        of_sun(number(
            "zone",
            "f_ana_sky_zone",
            Q::Real,
            [0.0, -12.0, 15.0],
        )),
        of_sun(number(
            "north",
            "f_ana_sky_north",
            Q::Angle,
            [45.0 * DEGREE, -90.0 * DEGREE, 90.0 * DEGREE],
        )),
        of_sun(number(
            "east",
            "f_ana_sky_east",
            Q::Angle,
            [0.0, -180.0 * DEGREE, 180.0 * DEGREE],
        )),
    ],
    idle_without: &[],
    symbol: Symbol::Into,
    no_study: "err_ana_no_lighting",
};

/// A plane over a face, in the open, on which light is measured.
pub static LIGHT_PLANE: LoadForm = LoadForm {
    id: "light_plane",
    base: "Work Plane",
    command: "ana_light_plane",
    faces: FacesNeeded::Some,
    settings: &[
        number("over", "f_ana_plane_over", Q::Length, [750.0, 0.0, FAR]),
        number("border", "f_ana_plane_border", Q::Length, [500.0, 0.0, FAR]),
        // 0: by the size of the plane.
        number("cell", "f_ana_plane_cell", Q::Length, [0.0, 0.0, FAR]),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_lighting",
};

/// An eye that looks at the middle of the faces.
pub static LIGHT_EYE: LoadForm = LoadForm {
    id: "light_eye",
    base: "Eye",
    command: "ana_light_eye",
    faces: FacesNeeded::Some,
    settings: &[
        number("x", "f_ana_eye_x", Q::Length, [0.0, -FAR, FAR]),
        number("y", "f_ana_eye_y", Q::Length, [0.0, -FAR, FAR]),
        number("z", "f_ana_eye_z", Q::Length, [1200.0, -FAR, FAR]),
        choice("up", "f_ana_eye_up", UP_IDS, UP_KEYS),
        number(
            "wide",
            "f_ana_eye_wide",
            Q::Angle,
            [60.0 * DEGREE, 0.1 * DEGREE, 150.0 * DEGREE],
        ),
        count("pixels", "f_ana_eye_pixels", [480, 16, 1920]),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_lighting",
};

/// The first and the last half plane of a lamp.
fn planes(rows: &[Vec<f64>]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut last = f64::NAN;
    for r in rows {
        if r[0] != last {
            last = r[0];
            out.push((format!("{}\u{b0}", r[0]), Vec::new()));
        }
        if let Some((_, points)) = out.last_mut() {
            points.push([r[1], r[2]]);
        }
    }
    if out.len() > 2 {
        out.drain(1..out.len() - 1);
    }
    out
}

fn colours(rows: &[Vec<f64>]) -> Vec<Line> {
    let points = rows.iter().map(|r| [r[0], r[1]]).collect();
    vec![(String::new(), points)]
}

/// What the loads of light learned to ask for later.
pub(in crate::analysis::forms) fn later(load: &str) -> &'static [&'static str] {
    match load {
        "light_glass" => &["milky"],
        "light_finish" => &["tint"],
        _ => &[],
    }
}

/// Finishes that reflect by a table of colours.
pub(super) fn is_coloured(s: &Settings) -> bool {
    matches!(s.chosen("does"), "mirror" | "matt" | "mixed") && s.chosen("tint") == "rows"
}

pub(in crate::analysis::forms) static ROWS: &[RowsForm] = &[
    RowsForm {
        of: "light_source",
        key: "f_ana_lamp_rows",
        columns: 3,
        when: |s| s.chosen("pattern") == "file",
        // The half plane and the angle, degrees, and the strength, cd.
        holds: |r| (0.0..=360.0).contains(&r[0]) && (0.0..=180.0).contains(&r[1]) && r[2] >= 0.0,
        rising: true,
        least: 2,
        axes: ["ana_axis_from_axis_degrees", "ana_axis_candela"],
        lines: planes,
    },
    RowsForm {
        of: "light_finish",
        key: "f_ana_tint_rows",
        columns: 2,
        when: is_coloured,
        // nm and percent.
        holds: |r| r[0] > 0.0 && (0.0..=100.0).contains(&r[1]),
        rising: true,
        least: 1,
        axes: ["ana_axis_nm", "ana_axis_reflected"],
        lines: colours,
    },
];

#[cfg(test)]
mod tests {
    use super::super::{LIGHT_FINISH, LIGHT_SOURCE};
    use super::*;
    use crate::analysis::{Filled, Load};

    #[test]
    fn tables_are_asked_for_by_what_is_chosen() {
        let lamp = Filled::usual(&LIGHT_SOURCE);
        assert!(Load::Form(lamp).rows_form().is_none());
        let lamp = Load::Form(lamp.with("pattern", 4.0).unwrap());
        let rows = [
            [0.0, 0.0, 9.0],
            [0.0, 90.0, 0.0],
            [90.0, 0.0, 9.0],
            [90.0, 90.0, 1.0],
        ];
        let rows: Vec<Vec<f64>> = rows.iter().map(|r| r.to_vec()).collect();
        assert!(lamp.takes_rows(&rows));
        assert!(!lamp.takes_rows(&[vec![0.0, 200.0, 1.0], vec![0.0, 201.0, 1.0]]));
        assert_eq!(planes(&rows).len(), 2);
        let paint = Filled::usual(&LIGHT_FINISH).with("tint", 1.0).unwrap();
        assert!(Load::Form(paint).takes_rows(&[vec![450.0, 5.0], vec![650.0, 70.0]]));
        // Glass has no colour of its face.
        let clear = Load::Form(paint.with("does", 3.0).unwrap());
        assert!(clear.rows_form().is_none());
    }

    #[test]
    fn a_finish_of_an_older_file_keeps_its_results() {
        let paint = Filled::usual(&LIGHT_FINISH).with("does", 1.0).unwrap();
        assert!(!format!("{paint:?}").contains("tint"));
        let coloured = paint.with("tint", 1.0).unwrap();
        assert!(format!("{coloured:?}").contains("tint"));
    }

    #[test]
    fn a_grey_sky_does_not_ask_for_the_hour() {
        let sky = Filled::usual(&LIGHT_SKY);
        let asks = |f: &Filled<LoadForm>| f.settings.asked().any(|(s, _)| s.id == "hour");
        assert!(!asks(&sky));
        assert!(asks(&sky.with("sky", 3.0).unwrap()));
        assert!(asks(&sky.with("sun", 5e4).unwrap()));
    }
}
