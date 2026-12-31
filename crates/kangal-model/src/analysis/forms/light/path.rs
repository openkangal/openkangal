// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light Path study: what a lens or a mirror does with the light of an object:
//! focal length, sharpness, errors and what errors of making cost.

use super::{choice, count, number, LIGHT_FINISH, LIGHT_GLASS, LIGHT_IN, LIGHT_STOP};
use crate::analysis::forms::{
    ChartForm, FieldForm, FieldId, Moves, Setting, Settings, StudyForm, TableForm, Takes, Watched,
    PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, SOLUTION, TEMPERATURE};
use crate::analysis::kinds::{Basis, Family, Kind, Shows, StudyKind};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "light_path";
const DEGREE: f64 = std::f64::consts::PI / 180.0;

/// How steeply the light on the axis meets the faces.
pub static LIGHT_ANGLE: FieldForm = FieldForm {
    id: "light_angle",
    name: "ana_light_angle",
    quantity: Q::Angle,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

fn has_errors(s: &Settings) -> bool {
    s.is_on("tolerances")
}

const fn error(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, most]: [f64; 2],
) -> Setting {
    Setting {
        when: has_errors,
        ..number(id, key, quantity, [usual, 0.0, most])
    }
}

fn has_laser(s: &Settings) -> bool {
    s.is_on("laser")
}

/// Of the beam of a laser.
const fn laser(id: &'static str, key: &'static str, quantity: Q, range: [f64; 3]) -> Setting {
    Setting {
        when: has_laser,
        ..number(id, key, quantity, range)
    }
}

pub static LIGHT_PATH: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Light Path",
        family: Family::Light,
        question: "map_ask_light_path",
        command: "ana_case_light_path",
        prompt: "prompt_ana_case_light_path",
        basis: Basis::Own,
        loads: Some(|l| {
            let own = [LIGHT_IN.id, LIGHT_STOP.id, LIGHT_GLASS.id, LIGHT_FINISH.id];
            own.iter().any(|id| l.is_form(id))
        }),
        needs_load: Some((|l| l.is_form(LIGHT_IN.id), "ana_missing_light_in")),
        // Whether light goes through a body is seen where it meets it.
        has_values: |_| true,
        feeds: &[
            Feed {
                what: TEMPERATURE,
                name: "ana_feed_temperature",
                row: "f_ana_light_warmed",
                needed: None,
                from: |s| matches!(s.kind, StudyKind::HeatSteady | StudyKind::HeatOverTime(_)),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Moment,
            },
            Feed {
                what: SOLUTION,
                name: "ana_feed_solution",
                row: "f_ana_light_bent",
                needed: None,
                from: |s| s.gives_stress(),
                same_mesh: false,
                adds_up: false,
                choice: FeedChoice::Whole,
            },
        ],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "focal_length")),
            SensorKind::Form(Watched::new(ID, "worst_spot")),
            SensorKind::Form(Watched::new(ID, "peak")),
            SensorKind::Form(Watched::new(ID, "wave_error")),
            SensorKind::Form(Watched::new(ID, "contrast")),
            SensorKind::Form(Watched::new(ID, "image_place")),
            SensorKind::Form(Watched::new(ID, "edge_light")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        // nm.
        number(
            "main",
            "f_ana_light_main",
            Q::Real,
            [587.56, 150.0, 15_000.0],
        ),
        Setting {
            id: "colours",
            key: "f_ana_light_colours",
            takes: Takes::Switch(true),
            when: crate::analysis::forms::always,
        },
        Setting {
            when: |s| s.is_on("colours"),
            ..number(
                "short",
                "f_ana_light_short",
                Q::Real,
                [486.13, 150.0, 15_000.0],
            )
        },
        Setting {
            when: |s| s.is_on("colours"),
            ..number(
                "long",
                "f_ana_light_long",
                Q::Real,
                [656.27, 150.0, 15_000.0],
            )
        },
        // How much each colour counts against the main one.
        Setting {
            when: |s| s.is_on("colours"),
            ..number(
                "weight_short",
                "f_ana_light_weight_short",
                Q::Real,
                [1.0, 0.0, 1000.0],
            )
        },
        Setting {
            when: |s| s.is_on("colours"),
            ..number(
                "weight_long",
                "f_ana_light_weight_long",
                Q::Real,
                [1.0, 0.0, 1000.0],
            )
        },
        choice(
            "plane",
            "f_ana_light_plane",
            &["best", "axis", "given"],
            &[
                "ana_light_plane_best",
                "ana_light_plane_axis",
                "ana_light_plane_given",
            ],
        ),
        Setting {
            when: |s| s.chosen("plane") == "given",
            ..number(
                "behind",
                "f_ana_light_behind",
                Q::Length,
                [100.0, -1e6, 1e6],
            )
        },
        number("lines", "f_ana_light_lines", Q::Real, [50.0, 0.1, 1e5]),
        count("fields", "f_ana_light_fields", [3, 1, 7]),
        choice(
            "rule",
            "f_ana_light_rule",
            &["tangent", "angle", "half_angle", "sine"],
            &[
                "ana_light_rule_tangent",
                "ana_light_rule_angle",
                "ana_light_rule_half_angle",
                "ana_light_rule_sine",
            ],
        ),
        count("rings", "f_ana_light_rings", [12, 4, 60]),
        count("rays", "f_ana_light_rays", [7, 0, 41]),
        Setting {
            id: "tolerances",
            key: "f_ana_light_tolerances",
            takes: Takes::Switch(false),
            when: crate::analysis::forms::always,
        },
        // Percent.
        error("off_radius", "f_ana_light_off_radius", Q::Real, [0.1, 20.0]),
        error(
            "off_distance",
            "f_ana_light_off_distance",
            Q::Length,
            [0.05, 100.0],
        ),
        error(
            "off_shift",
            "f_ana_light_off_shift",
            Q::Length,
            [0.05, 100.0],
        ),
        error(
            "off_tilt",
            "f_ana_light_off_tilt",
            Q::Angle,
            [0.05 * DEGREE, 10.0 * DEGREE],
        ),
        error("off_index", "f_ana_light_off_index", Q::Real, [0.0005, 0.1]),
        // Wavelengths.
        error("off_shape", "f_ana_light_off_shape", Q::Real, [0.25, 100.0]),
        Setting {
            when: has_errors,
            ..count("trials", "f_ana_light_trials", [200, 10, 5000])
        },
        // 0: limits are not looked for.
        error("allowed", "f_ana_light_allowed", Q::Length, [0.0, 1000.0]),
        Setting {
            id: "laser",
            key: "f_ana_light_laser",
            takes: Takes::Switch(false),
            when: crate::analysis::forms::always,
        },
        laser("waist", "f_ana_light_waist", Q::Length, [0.5, 1e-4, 1e4]),
        laser(
            "waist_before",
            "f_ana_light_waist_before",
            Q::Length,
            [100.0, -1e6, 1e6],
        ),
        laser(
            "quality",
            "f_ana_light_quality",
            Q::Real,
            [1.0, 1.0, 1000.0],
        ),
    ],
    list: None,
    joints: false,
    loads: &[&LIGHT_IN, &LIGHT_STOP, &LIGHT_GLASS, &LIGHT_FINISH],
    fields: &[&LIGHT_ANGLE],
    tables: TABLES,
    charts: CHARTS,
    moves: Moves::Loaded,
    sized: false,
};

const TABLES: &[TableForm] = &[
    TableForm {
        id: "surfaces",
        name: "f_ana_light_surfaces",
        columns: &[
            ("ana_col_surface", Q::Real),
            ("ana_col_radius", Q::Length),
            ("ana_col_to_next", Q::Length),
            ("ana_col_glass_behind", Q::Real),
            ("ana_col_index", Q::Real),
            ("ana_col_clear", Q::Length),
            ("ana_col_conic", Q::Real),
            ("ana_col_fit", Q::Length),
        ],
        of_steps: false,
    },
    TableForm {
        id: "spots",
        name: "f_ana_light_spots",
        columns: &[
            ("ana_col_light_angle", Q::Angle),
            ("ana_col_image_height", Q::Length),
            ("ana_col_spot", Q::Length),
            ("ana_col_farthest", Q::Length),
            // Percent.
            ("ana_col_through", Q::Real),
            ("ana_col_wave_error", Q::Real),
            ("ana_col_point_peak", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "field",
        name: "f_ana_light_field_table",
        columns: &[
            ("ana_col_light_angle", Q::Angle),
            ("ana_col_image_height", Q::Length),
            // Percent.
            ("ana_col_off_place", Q::Real),
            ("ana_col_focus_level", Q::Length),
            ("ana_col_focus_upright", Q::Length),
            ("ana_col_light_there", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "stopped",
        name: "f_ana_light_stopped",
        columns: &[
            ("ana_col_light_angle", Q::Angle),
            ("ana_col_stopped_by", Q::Real),
            // Percent.
            ("ana_col_part_stopped", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "sums",
        name: "f_ana_light_sums",
        columns: &[
            ("ana_col_surface", Q::Real),
            ("ana_col_spherical", Q::Real),
            ("ana_col_coma", Q::Real),
            ("ana_col_astigmatism", Q::Real),
            ("ana_col_curved", Q::Real),
            ("ana_col_distorted", Q::Real),
            ("ana_col_colour_along", Q::Real),
            ("ana_col_colour_across", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "parts",
        name: "f_ana_light_parts",
        columns: &[
            ("ana_col_part", Q::Real),
            ("ana_col_on_axis", Q::Real),
            ("ana_col_at_edge", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "effects",
        name: "f_ana_light_effects",
        columns: &[
            ("ana_col_surface", Q::Real),
            ("ana_col_what_off", Q::Real),
            ("ana_col_spot_less", Q::Length),
            ("ana_col_spot_more", Q::Length),
        ],
        of_steps: false,
    },
    TableForm {
        id: "limits",
        name: "f_ana_light_limits",
        columns: &[
            ("ana_col_surface", Q::Real),
            ("ana_col_what_off", Q::Real),
            ("ana_col_may_be_off", Q::Real),
        ],
        of_steps: false,
    },
    TableForm {
        id: "laser",
        name: "f_ana_light_laser_table",
        columns: &[
            ("ana_col_surface", Q::Real),
            ("ana_col_beam_radius", Q::Length),
            ("ana_col_clear", Q::Length),
        ],
        of_steps: false,
    },
];

const CHARTS: &[ChartForm] = &[
    ChartForm {
        id: "contrast",
        name: "f_ana_light_contrast_chart",
        x: ("ana_axis_lines", Q::Real),
        y: ("ana_axis_contrast", Q::Real),
        logarithmic: [false; 2],
    },
    ChartForm {
        id: "upright",
        name: "f_ana_light_upright_chart",
        x: ("ana_axis_pupil", Q::Real),
        y: ("ana_axis_ray_error", Q::Length),
        logarithmic: [false; 2],
    },
    ChartForm {
        id: "level",
        name: "f_ana_light_level_chart",
        x: ("ana_axis_pupil", Q::Real),
        y: ("ana_axis_ray_error", Q::Length),
        logarithmic: [false; 2],
    },
    ChartForm {
        id: "gathered",
        name: "f_ana_light_gathered_chart",
        x: ("ana_axis_from_middle", Q::Length),
        y: ("ana_axis_light_within", Q::Real),
        logarithmic: [false; 2],
    },
    ChartForm {
        id: "point",
        name: "f_ana_light_point_chart",
        x: ("ana_axis_from_middle", Q::Length),
        y: ("ana_axis_light_within", Q::Real),
        logarithmic: [false; 2],
    },
    ChartForm {
        id: "focus",
        name: "f_ana_light_focus_chart",
        x: ("ana_axis_plane_moved", Q::Length),
        y: ("ana_axis_peak", Q::Real),
        logarithmic: [false; 2],
    },
    ChartForm {
        id: "curved",
        name: "f_ana_light_curved_chart",
        x: ("ana_axis_field", Q::Angle),
        y: ("ana_axis_focus_moved", Q::Length),
        logarithmic: [false; 2],
    },
    ChartForm {
        id: "placed",
        name: "f_ana_light_placed_chart",
        x: ("ana_axis_field", Q::Angle),
        y: ("ana_axis_off_place", Q::Real),
        logarithmic: [false; 2],
    },
    ChartForm {
        id: "bright",
        name: "f_ana_light_bright_chart",
        x: ("ana_axis_field", Q::Angle),
        y: ("ana_axis_light_there", Q::Real),
        logarithmic: [false; 2],
    },
    ChartForm {
        id: "trials",
        name: "f_ana_light_trials_chart",
        x: ("ana_axis_trial_spot", Q::Length),
        y: ("ana_axis_part_of_lenses", Q::Real),
        logarithmic: [false; 2],
    },
];

static GIVES: Gives = Gives {
    numbers: &[
        told("focal_length", "ana_light_focal", "Focal Length", Q::Length),
        told(
            "image_place",
            "ana_light_image_place",
            "Image Place",
            Q::Length,
        ),
        told(
            "back_focus",
            "ana_light_back_focus",
            "Back Focus",
            Q::Length,
        ),
        told(
            "front_principal",
            "ana_light_front_principal",
            "Front Principal Plane",
            Q::Length,
        ),
        told(
            "back_principal",
            "ana_light_back_principal",
            "Back Principal Plane",
            Q::Length,
        ),
        told("f_number", "ana_light_f_number", "F-number", Q::Real),
        told("pupil", "ana_light_pupil", "Entrance Pupil", Q::Length),
        told("axis_spot", "ana_light_axis_spot", "Axis Spot", Q::Length),
        told(
            "worst_spot",
            "ana_light_worst_spot",
            "Largest Spot",
            Q::Length,
        ),
        told(
            "point_limit",
            "ana_light_point_limit",
            "Smallest Possible Spot",
            Q::Length,
        ),
        told("wave_error", "ana_light_wave_error", "Wave Error", Q::Real),
        told("peak", "ana_light_peak", "Peak of a Point", Q::Real),
        told("contrast", "ana_light_contrast", "Contrast", Q::Real),
        told("distortion", "ana_light_distortion", "Distortion", Q::Real),
        told("passes", "ana_light_passes", "Light Through", Q::Real),
        told(
            "edge_light",
            "ana_light_edge_light",
            "Light at the Edge",
            Q::Real,
        ),
        told(
            "focus_depth",
            "ana_light_focus_depth",
            "Depth of Focus",
            Q::Length,
        ),
        told(
            "expected_spot",
            "ana_light_expected_spot",
            "Expected Spot",
            Q::Length,
        ),
        told(
            "ninety_spot",
            "ana_light_ninety_spot",
            "Spot of 90 % of the Lenses",
            Q::Length,
        ),
        told(
            "limited_spot",
            "ana_light_limited_spot",
            "Spot of 90 % within the Limits",
            Q::Length,
        ),
        told(
            "laser_waist",
            "ana_light_laser_waist",
            "Laser Waist",
            Q::Length,
        ),
        told(
            "laser_place",
            "ana_light_laser_place",
            "Laser Waist Place",
            Q::Length,
        ),
        told(
            "laser_spread",
            "ana_light_laser_spread",
            "Laser Spread",
            Q::Angle,
        ),
        told(
            "laser_through",
            "ana_light_laser_through",
            "Laser Light Through",
            Q::Real,
        ),
    ],
    fields: &[Shown::Form(FieldId(&LIGHT_ANGLE))],
    step: None,
};

#[cfg(test)]
mod tests {
    use super::super::super::Filled;
    use super::*;

    #[test]
    fn errors_are_asked_for_only_when_they_are_looked_at() {
        let usual = Filled::usual(&LIGHT_PATH);
        let asked = |f: &Filled<StudyForm>| f.settings.asked().count();
        let with = usual.with("tolerances", 1.0).unwrap();
        assert_eq!(asked(&with), asked(&usual) + 8);
        let laser = usual.with("laser", 1.0).unwrap();
        assert_eq!(asked(&laser), asked(&usual) + 3);
        let one = usual.with("colours", 0.0).unwrap();
        assert_eq!(asked(&one), asked(&usual) - 4);
        assert_eq!(usual.settings.chosen("plane"), "best");
    }
}
