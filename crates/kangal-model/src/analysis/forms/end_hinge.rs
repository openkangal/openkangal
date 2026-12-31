// SPDX-License-Identifier: AGPL-3.0-or-later
//! End Hinge: how the end of a bar of a Frame study is let go against what joins or
//! holds it (docs/design/frame-case.md, "End hinges"). It stands among the loads, for
//! it is picked on faces like one.

use super::stream_rows::{choice, number};
use super::{FacesNeeded, LoadForm, Setting, Settings, Symbol};
use crate::units::Quantity as Q;

const ID: &str = "end_hinge";

fn slides(s: &Settings) -> bool {
    s.chosen("lets") == "slides"
}

pub static END_HINGE: LoadForm = LoadForm {
    id: ID,
    base: "End Hinge",
    command: "ana_end_hinge",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "lets",
            "f_ana_hinge_lets",
            &["bends", "about", "ball", "slides"],
            &[
                "ana_hinge_bends",
                "ana_hinge_about",
                "ana_hinge_ball",
                "ana_hinge_slides",
            ],
            0,
        ),
        Setting {
            when: |s| s.chosen("lets") == "about",
            ..choice(
                "about",
                "f_ana_hinge_axis",
                &["x", "y", "z"],
                &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
                1,
            )
        },
        // N·m to turn by 1 radian; 0: turns freely.
        Setting {
            when: |s| !slides(s),
            ..number(
                "turn_stiffness",
                "f_ana_hinge_turning",
                Q::Real,
                [0.0, 0.0, 1e12],
            )
        },
        // N to slide by 1 mm.
        Setting {
            when: slides,
            ..number(
                "slide_stiffness",
                "f_ana_hinge_sliding",
                Q::Real,
                [0.0, 0.0, 1e12],
            )
        },
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_frame_case",
};
