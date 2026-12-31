// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands on faces in a study of light: where it comes in or is made,
//! the opening that limits it, the glass and the finish.

use super::rooms::is_coloured;
use super::{choice, count, number};
use crate::analysis::forms::{LoadForm, Setting, Settings, Symbol};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

/// mm: farther away nothing is.
const FAR: f64 = 1e9;
const DEGREE: f64 = std::f64::consts::PI / 180.0;

/// The light of an object that a lens looks at. It goes into the face, about
/// whose middle the lens is round.
pub static LIGHT_IN: LoadForm = LoadForm {
    id: "light_in",
    base: "Light In",
    command: "ana_light_in",
    faces: FacesNeeded::Some,
    settings: &[
        // 0: the diameter counts.
        number("f_number", "f_ana_light_f_number", Q::Real, [0.0, 0.0, 1e4]),
        Setting {
            when: |s| s.get("f_number") == 0.0,
            ..number("width", "f_ana_light_width", Q::Length, [0.0, 0.0, 1e5])
        },
        choice(
            "object",
            "f_ana_light_object",
            &["far", "near"],
            &["ana_light_far", "ana_light_near"],
        ),
        Setting {
            when: |s| s.chosen("object") == "near",
            ..number(
                "distance",
                "f_ana_light_distance",
                Q::Length,
                [1000.0, 0.01, FAR],
            )
        },
        number(
            "field",
            "f_ana_light_field",
            Q::Angle,
            [0.0, 0.0, 89.0 * DEGREE],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::Into,
    no_study: "err_ana_no_light_path",
};

/// The rim that decides how much light goes through.
pub static LIGHT_STOP: LoadForm = LoadForm {
    id: "light_stop",
    base: "Aperture Stop",
    command: "ana_light_stop",
    faces: FacesNeeded::Some,
    settings: &[number(
        "diameter",
        "f_ana_light_stop",
        Q::Length,
        [0.0, 0.0, 1e5],
    )],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_light_path",
};

/// The names of `kangal_optics::glass::glasses`, in its order, after the two
/// other ways to say it.
const GLASSES: &[&str] = &[
    "material",
    "numbers",
    "n_bk7",
    "n_sk16",
    "n_lak22",
    "n_baf10",
    "f2",
    "n_f2",
    "n_sf5",
    "sf10",
    "n_sf11",
    "n_sf6",
    "n_lasf9",
    "fused_silica",
    "calcium_fluoride",
    "magnesium_fluoride",
    "sapphire",
    "water",
    "pmma",
    "polycarbonate",
    "polystyrene",
];
const GLASS_KEYS: &[&str] = &[
    "ana_glass_material",
    "ana_glass_numbers",
    "ana_glass_n_bk7",
    "ana_glass_n_sk16",
    "ana_glass_n_lak22",
    "ana_glass_n_baf10",
    "ana_glass_f2",
    "ana_glass_n_f2",
    "ana_glass_n_sf5",
    "ana_glass_sf10",
    "ana_glass_n_sf11",
    "ana_glass_n_sf6",
    "ana_glass_n_lasf9",
    "ana_glass_fused_silica",
    "ana_glass_calcium_fluoride",
    "ana_glass_magnesium_fluoride",
    "ana_glass_sapphire",
    "ana_glass_water",
    "ana_glass_pmma",
    "ana_glass_polycarbonate",
    "ana_glass_polystyrene",
];

fn by_numbers(s: &Settings) -> bool {
    s.chosen("glass") == "numbers"
}

fn is_milky(s: &Settings) -> bool {
    s.chosen("milky") == "yes"
}

/// What bodies are made of, as light meets it.
pub static LIGHT_GLASS: LoadForm = LoadForm {
    id: "light_glass",
    base: "Clear Body",
    command: "ana_light_glass",
    faces: FacesNeeded::Bodies,
    settings: &[
        choice("glass", "f_ana_light_glass", GLASSES, GLASS_KEYS),
        Setting {
            when: by_numbers,
            ..number("index", "f_ana_light_index", Q::Real, [1.5, 1.0, 5.0])
        },
        Setting {
            when: by_numbers,
            ..number("abbe", "f_ana_light_abbe", Q::Real, [60.0, 5.0, 1000.0])
        },
        Setting {
            when: by_numbers,
            ..number("heat", "f_ana_light_heat", Q::Real, [0.0, -1e4, 1e4])
        },
        Setting {
            when: by_numbers,
            // Percent.
            ..number("kept", "f_ana_light_kept", Q::Real, [100.0, 1e-6, 100.0])
        },
        choice(
            "milky",
            "f_ana_light_milky",
            &["no", "yes"],
            &["ana_light_no_milk", "ana_light_milk"],
        ),
        Setting {
            when: is_milky,
            ..number("free", "f_ana_light_free", Q::Length, [1.0, 1e-3, 1e6])
        },
        Setting {
            when: is_milky,
            ..number(
                "forward",
                "f_ana_light_forward",
                Q::Real,
                [0.8, -0.99, 0.99],
            )
        },
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_light_case",
};

fn is(s: &Settings, one_of: &[&str]) -> bool {
    one_of.contains(&s.chosen("does"))
}

fn in_layers(s: &Settings) -> bool {
    is(s, &["layers"])
}

/// Of a layer of a coating: its index, what it swallows, its thickness in nm.
const fn layer(id: &'static str, key: &'static str, range: [f64; 3]) -> Setting {
    Setting {
        when: in_layers,
        ..number(id, key, Q::Real, range)
    }
}

/// What faces do with light. Parts are in percent.
pub static LIGHT_FINISH: LoadForm = LoadForm {
    id: "light_finish",
    base: "Light Finish",
    command: "ana_light_finish",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "does",
            "f_ana_light_does",
            &[
                "mirror", "matt", "mixed", "clear", "coated", "black", "layers",
            ],
            &[
                "ana_light_mirror",
                "ana_light_matt",
                "ana_light_mixed",
                "ana_light_clear",
                "ana_light_coated",
                "ana_light_black",
                "ana_light_layers",
            ],
        ),
        Setting {
            when: |s| is(s, &["mirror", "matt", "mixed"]),
            ..choice(
                "tint",
                "f_ana_light_tint",
                &["no", "rows"],
                &["ana_light_no_tint", "ana_light_tint_rows"],
            )
        },
        Setting {
            when: |s| is(s, &["mirror", "matt", "mixed"]) && !is_coloured(s),
            ..number(
                "reflects",
                "f_ana_light_reflects",
                Q::Real,
                [90.0, 0.0, 100.0],
            )
        },
        Setting {
            when: |s| is(s, &["mixed"]),
            ..number("shine", "f_ana_light_shine", Q::Real, [50.0, 0.0, 100.0])
        },
        Setting {
            when: |s| is(s, &["coated"]),
            ..number("coat", "f_ana_light_coat", Q::Real, [0.5, 0.0, 100.0])
        },
        Setting {
            when: |s| is(s, &["coated"]),
            ..number("absorbs", "f_ana_light_absorbs", Q::Real, [0.0, 0.0, 100.0])
        },
        Setting {
            when: in_layers,
            ..count("pairs", "f_ana_light_pairs", [1, 1, 200])
        },
        // A quarter of 550 nm in magnesium fluoride; the second is not there.
        layer("outer_index", "f_ana_light_outer_index", [1.38, 1.0, 10.0]),
        layer("outer_loss", "f_ana_light_outer_loss", [0.0, 0.0, 20.0]),
        layer("outer_thick", "f_ana_light_outer_thick", [99.6, 0.0, 1e5]),
        layer("inner_index", "f_ana_light_inner_index", [2.35, 1.0, 10.0]),
        layer("inner_loss", "f_ana_light_inner_loss", [0.0, 0.0, 20.0]),
        layer("inner_thick", "f_ana_light_inner_thick", [0.0, 0.0, 1e5]),
        Setting {
            when: |s| is(s, &["mirror", "mixed", "clear", "coated", "layers"]),
            ..number(
                "rough",
                "f_ana_light_rough",
                Q::Angle,
                [0.0, 0.0, 60.0 * DEGREE],
            )
        },
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_light_case",
};

fn has_table(s: &Settings) -> bool {
    s.chosen("pattern") == "table"
}

/// The intensity at an angle of the table, any unit.
const fn at(id: &'static str, key: &'static str, usual: f64) -> Setting {
    Setting {
        when: has_table,
        ..number(id, key, Q::Real, [usual, 0.0, 1e9])
    }
}

/// Faces that shine, or a small lamp in front of them.
pub static LIGHT_SOURCE: LoadForm = LoadForm {
    id: "light_source",
    base: "Light Source",
    command: "ana_light_source",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "lumens",
            "f_ana_light_lumens",
            Q::LuminousFlux,
            [100.0, 0.0, 1e9],
        ),
        choice(
            "place",
            "f_ana_light_place",
            &["faces", "point"],
            &["ana_light_faces", "ana_light_point"],
        ),
        Setting {
            when: |s| s.chosen("place") == "point",
            ..number("before", "f_ana_light_before", Q::Length, [0.1, 1e-6, 1e6])
        },
        choice(
            "pattern",
            "f_ana_light_pattern",
            &["matt", "even", "cone", "table", "file"],
            &[
                "ana_light_pattern_matt",
                "ana_light_pattern_even",
                "ana_light_pattern_cone",
                "ana_light_pattern_table",
                "ana_light_pattern_file",
            ],
        ),
        Setting {
            when: |s| s.chosen("pattern") == "cone",
            ..number(
                "cone",
                "f_ana_light_cone",
                Q::Angle,
                [15.0 * DEGREE, 0.01 * DEGREE, 180.0 * DEGREE],
            )
        },
        at("at_0", "f_ana_light_at_0", 100.0),
        at("at_10", "f_ana_light_at_10", 98.0),
        at("at_20", "f_ana_light_at_20", 94.0),
        at("at_30", "f_ana_light_at_30", 87.0),
        at("at_40", "f_ana_light_at_40", 77.0),
        at("at_50", "f_ana_light_at_50", 64.0),
        at("at_60", "f_ana_light_at_60", 50.0),
        at("at_70", "f_ana_light_at_70", 34.0),
        at("at_80", "f_ana_light_at_80", 17.0),
        at("at_90", "f_ana_light_at_90", 0.0),
        Setting {
            when: |s| s.chosen("pattern") == "file",
            ..number(
                "zero",
                "f_ana_light_zero",
                Q::Angle,
                [0.0, -360.0 * DEGREE, 360.0 * DEGREE],
            )
        },
        choice(
            "colour",
            "f_ana_light_colour",
            &["diode", "glow", "line", "even"],
            &[
                "ana_light_diode",
                "ana_light_glow",
                "ana_light_line",
                "ana_light_even",
            ],
        ),
        Setting {
            when: |s| matches!(s.chosen("colour"), "diode" | "glow"),
            ..number(
                "kelvin",
                "f_ana_light_kelvin",
                Q::Temperature,
                [4000.0, 1000.0, 20_000.0],
            )
        },
        Setting {
            when: |s| s.chosen("colour") == "line",
            // nm.
            ..number("wave", "f_ana_light_wave", Q::Real, [630.0, 380.0, 780.0])
        },
    ],
    idle_without: &["lumens"],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_lighting",
};
