// SPDX-License-Identifier: AGPL-3.0-or-later
//! What passes a motion on inside a mechanism beside its joints: the teeth
//! of two wheels, a belt or chain, a cam and its roller
//! (docs/design/motion.md, "Teeth", "Belts", "Cams").

use super::{count, number, LoadForm, Setting, Symbol, Takes, Q};
use crate::analysis::forms::rows::RowsForm;
use crate::analysis::forms::{Line, Settings};
use crate::analysis::FacesNeeded;

const CAM_ID: &str = "mechanism_cam";
const MOST: f64 = 1e12;

const fn when(of: Setting, when: fn(&Settings) -> bool) -> Setting {
    Setting { when, ..of }
}

const fn switch(id: &'static str, key: &'static str) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(false),
        when: super::always,
    }
}

/// Do the flanks give way and have play?
fn gives(s: &Settings) -> bool {
    s.chosen("ratio") == "give"
}

fn stiff_by(s: &Settings, way: &str) -> bool {
    gives(s) && s.chosen("stiff_by") == way
}

/// Two wheels with teeth, by a face of each.
pub static TEETH: LoadForm = LoadForm {
    id: "mechanism_teeth",
    base: "Teeth of Wheels",
    command: "ana_mechanism_teeth",
    faces: FacesNeeded::Some,
    settings: &[
        count("teeth_first", "f_ana_mec_teeth_first", [20, 5, 9999]),
        count("teeth_second", "f_ana_mec_teeth_second", [40, 5, 9999]),
        switch("inner", "f_ana_mec_teeth_inner"),
        number(
            "pressure",
            "f_ana_mec_teeth_pressure",
            Q::Angle,
            [0.349_065_850_398_865_9, 0.1, 0.7],
        ),
        number("helix", "f_ana_mec_teeth_helix", Q::Angle, [0.0, -1.0, 1.0]),
        Setting {
            id: "ratio",
            key: "f_ana_mec_teeth_ratio",
            takes: Takes::Choice {
                ids: &["exact", "give"],
                keys: &["ana_mec_teeth_exact", "ana_mec_teeth_give"],
                usual: 0,
            },
            when: super::always,
        },
        when(
            number("play", "f_ana_mec_teeth_play", Q::Length, [0.1, 0.0, 100.0]),
            gives,
        ),
        when(
            Setting {
                id: "stiff_by",
                key: "f_ana_mec_teeth_stiff_by",
                takes: Takes::Choice {
                    ids: &["width", "shape", "typed"],
                    keys: &[
                        "ana_mec_teeth_by_width",
                        "ana_mec_teeth_by_shape",
                        "ana_mec_teeth_by_number",
                    ],
                    usual: 0,
                },
                when: super::always,
            },
            gives,
        ),
        when(
            number(
                "width",
                "f_ana_mec_teeth_width",
                Q::Length,
                [20.0, 1e-3, 1e5],
            ),
            |s| gives(s) && s.chosen("stiff_by") != "typed",
        ),
        when(
            number(
                "bore_first",
                "f_ana_mec_teeth_bore_first",
                Q::Length,
                [5.0, 1e-3, 1e5],
            ),
            |s| stiff_by(s, "shape"),
        ),
        when(
            number(
                "bore_second",
                "f_ana_mec_teeth_bore_second",
                Q::Length,
                [5.0, 1e-3, 1e5],
            ),
            |s| stiff_by(s, "shape"),
        ),
        when(
            number(
                "stiffness",
                "f_ana_mec_teeth_stiffness",
                Q::Real,
                [2.6e5, 1e-3, MOST],
            ),
            |s| stiff_by(s, "typed"),
        ),
        when(
            number("bounce", "f_ana_mec_teeth_bounce", Q::Real, [0.3, 0.0, 1.0]),
            gives,
        ),
        when(
            number(
                "error",
                "f_ana_mec_teeth_error",
                Q::Length,
                [0.0, 0.0, 10.0],
            ),
            gives,
        ),
        when(
            count("error_times", "f_ana_mec_teeth_error_times", [1, 1, 9999]),
            |s| gives(s) && s.get("error") > 0.0,
        ),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_mechanism_case",
};

/// A belt, rope or chain, by a round face of each of its wheels.
pub static BELT: LoadForm = LoadForm {
    id: "mechanism_belt",
    base: "Belt on Wheels",
    command: "ana_mechanism_belt",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "grip",
            key: "f_ana_mec_belt_grip",
            takes: Takes::Choice {
                ids: &["friction", "teeth", "links"],
                keys: &[
                    "ana_mec_belt_friction",
                    "ana_mec_belt_teeth",
                    "ana_mec_belt_links",
                ],
                usual: 0,
            },
            when: super::always,
        },
        // No table of friction or stiffness is known well enough: 0 asks.
        when(
            number(
                "friction",
                "f_ana_mec_belt_coefficient",
                Q::Real,
                [0.0, 0.0, 10.0],
            ),
            |s| s.chosen("grip") == "friction",
        ),
        when(
            number(
                "groove",
                "f_ana_mec_belt_groove",
                Q::Angle,
                [std::f64::consts::PI, 0.1, 3.2],
            ),
            |s| s.chosen("grip") == "friction",
        ),
        when(
            number("pitch", "f_ana_mec_belt_pitch", Q::Length, [12.7, 0.1, 1e4]),
            |s| s.chosen("grip") == "links",
        ),
        number(
            "stiffness",
            "f_ana_mec_belt_stiffness",
            Q::Force,
            [0.0, 0.0, MOST],
        ),
        number(
            "damping",
            "f_ana_mec_belt_damping",
            Q::Real,
            [0.0, 0.0, MOST],
        ),
        number("pull", "f_ana_mec_belt_pull", Q::Force, [200.0, 0.0, MOST]),
        number("mass", "f_ana_mec_belt_mass", Q::Real, [0.0, 0.0, 1e4]),
        count("outside", "f_ana_mec_belt_outside", [0, 0, 20]),
        switch("crossed", "f_ana_mec_belt_crossed"),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_mechanism_case",
};

fn pushes(s: &Settings) -> bool {
    s.chosen("held") == "pushed"
}

/// A cam and the roller on it, by a face of each.
pub static CAM: LoadForm = LoadForm {
    id: CAM_ID,
    base: "Cam and Roller",
    command: "ana_mechanism_cam",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "stands",
            "f_ana_mec_cam_stands",
            Q::Angle,
            [0.0, -100.0, 100.0],
        ),
        switch("back", "f_ana_mec_cam_back"),
        number("times", "f_ana_mec_cam_times", Q::Real, [1.0, -1e3, 1e3]),
        Setting {
            id: "held",
            key: "f_ana_mec_cam_held",
            takes: Takes::Choice {
                ids: &["both", "pushed"],
                keys: &["ana_mec_cam_both", "ana_mec_cam_pushed"],
                usual: 0,
            },
            when: super::always,
        },
        when(
            number(
                "stiffness",
                "f_ana_mec_cam_stiffness",
                Q::Real,
                [1e4, 1e-3, MOST],
            ),
            pushes,
        ),
        when(
            number("bounce", "f_ana_mec_cam_bounce", Q::Real, [0.3, 0.0, 1.0]),
            pushes,
        ),
    ],
    idle_without: &["times"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_mechanism_case",
};

fn drawn(rows: &[Vec<f64>]) -> Vec<Line> {
    vec![(String::new(), rows.iter().map(|r| [r[0], r[1]]).collect())]
}

/// Degrees of the cam, and how far the roller is lifted there, mm.
pub static ROWS: &[RowsForm] = &[RowsForm {
    of: CAM_ID,
    key: "f_ana_mec_cam_rows",
    columns: 2,
    when: super::always,
    holds: |_| true,
    rising: true,
    least: 4,
    axes: ["ana_mec_axis_cam_angle", "ana_mec_axis_way"],
    lines: drawn,
}];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::forms::Filled;
    use crate::analysis::Load;

    fn asks(f: &Filled<LoadForm>, id: &str) -> bool {
        f.settings.asked().any(|(s, _)| s.id == id)
    }

    #[test]
    fn teeth_ask_for_a_stiffness_only_when_they_give() {
        let usual = Filled::usual(&TEETH);
        assert!(!asks(&usual, "play") && !asks(&usual, "width"));
        let give = usual.with("ratio", 1.0).unwrap();
        assert!(asks(&give, "play") && asks(&give, "width") && !asks(&give, "bore_first"));
        assert!(!asks(&give, "error_times"));
        let shape = give.with("stiff_by", 1.0).unwrap();
        assert!(asks(&shape, "bore_second") && !asks(&shape, "stiffness"));
    }

    #[test]
    fn a_belt_asks_for_what_grips() {
        let usual = Filled::usual(&BELT);
        assert!(asks(&usual, "friction") && !asks(&usual, "pitch"));
        let chain = usual.with("grip", 2.0).unwrap();
        assert!(!asks(&chain, "groove") && asks(&chain, "pitch"));
    }

    #[test]
    fn a_cam_takes_a_table_of_lifts() {
        let load = Load::Form(Filled::usual(&CAM));
        let rows = [[0.0, 0.0], [120.0, 10.0], [240.0, 0.0], [360.0, 0.0]];
        let rows: Vec<Vec<f64>> = rows.iter().map(|r| r.to_vec()).collect();
        assert!(load.takes_rows(&rows) && !load.takes_rows(&rows[..3]));
    }
}
