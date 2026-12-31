// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fibres in Resin study: a resin with fibres, a cloth in resin or a metal of
//! grains, told as one even material by formula, without a mesh
//! (docs/design/mixtures.md).

use super::cell::WARMTH;
use super::rows::RowsForm;
use super::{always, Line, LoadForm, Moves, Setting, Settings, StudyForm, Symbol};
use super::{TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property};

const ID: &str = "mixture";
const LAYERS: &str = "mixture_layers";

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

const fn choice(
    id: &'static str,
    key: &'static str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Choice {
            ids,
            keys,
            usual: 0,
        },
        when: always,
    }
}

fn is_fibres(s: &Settings) -> bool {
    s.chosen("what") == "fibres"
}

fn is_cloth(s: &Settings) -> bool {
    s.chosen("what") == "cloth"
}

fn is_tests(s: &Settings) -> bool {
    s.chosen("what") == "tests"
}

fn has_fibre(s: &Settings) -> bool {
    is_fibres(s) || is_cloth(s)
}

fn is_typed(s: &Settings) -> bool {
    has_fibre(s) && s.chosen("fibre") == "typed"
}

fn is_table(s: &Settings) -> bool {
    is_fibres(s) && s.chosen("lie") == "table"
}

pub static MIXTURE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Fibres in Resin",
        family: Family::Structure,
        question: "map_ask_mixture",
        command: "ana_case_mixture",
        prompt: "prompt_ana_case_mixture",
        basis: Basis::Own,
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| {
            Some(Needs::reading(&[
                Property::Elasticity,
                Property::Expansion,
                Property::Conductivity,
            ]))
        },
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "young_x")),
            SensorKind::Form(Watched::new(ID, "young_y")),
            SensorKind::Form(Watched::new(ID, "density")),
            SensorKind::Form(Watched::new(ID, "bow_x")),
        ],
        first_sensors: 1,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        choice(
            "what",
            "f_ana_mixture_what",
            &["fibres", "cloth", "grains", "tests"],
            &[
                "ana_mixture_fibres",
                "ana_mixture_cloth",
                "ana_mixture_grains",
                "ana_mixture_tests",
            ],
        ),
        Setting {
            when: has_fibre,
            ..choice(
                "share_by",
                "f_ana_mixture_share_by",
                &["volume", "mass"],
                &["ana_mixture_by_volume", "ana_mixture_by_mass"],
            )
        },
        // Percent.
        Setting {
            when: |s| !matches!(s.chosen("what"), "grains"),
            ..number("share", "f_ana_mixture_share", Q::Real, [20.0, 0.1, 90.0])
        },
        Setting {
            when: is_fibres,
            ..choice(
                "long",
                "f_ana_mixture_long",
                &["short", "endless"],
                &["ana_mixture_short", "ana_mixture_endless"],
            )
        },
        // Length over diameter, after moulding.
        Setting {
            when: |s| is_fibres(s) && s.chosen("long") == "short",
            ..number(
                "slender",
                "f_ana_mixture_slender",
                Q::Real,
                [20.0, 1.0, 1e4],
            )
        },
        Setting {
            when: is_fibres,
            ..choice(
                "lie",
                "f_ana_mixture_lie",
                &["one_way", "every_way", "table"],
                &[
                    "ana_mixture_one_way",
                    "ana_mixture_every_way",
                    "ana_mixture_table",
                ],
            )
        },
        // Percent; the rest lies along Z.
        Setting {
            when: is_table,
            ..number("lie_x", "f_ana_mixture_lie_x", Q::Real, [70.0, 0.0, 100.0])
        },
        Setting {
            when: is_table,
            ..number("lie_y", "f_ana_mixture_lie_y", Q::Real, [20.0, 0.0, 100.0])
        },
        // Percent.
        Setting {
            when: is_cloth,
            ..number(
                "in_bundle",
                "f_ana_mixture_in_bundle",
                Q::Real,
                [70.0, 5.0, 90.0],
            )
        },
        Setting {
            when: is_cloth,
            ..number("warp", "f_ana_mixture_warp", Q::Real, [50.0, 0.0, 100.0])
        },
        // Height over length; 0: straight threads.
        Setting {
            when: is_cloth,
            ..number("wave", "f_ana_mixture_wave", Q::Real, [0.0, 0.0, 0.3])
        },
        Setting {
            when: is_cloth,
            ..number("closed", "f_ana_mixture_closed", Q::Angle, [0.0, 0.0, 1.4])
        },
        Setting {
            when: has_fibre,
            ..choice(
                "fibre",
                "f_ana_mixture_fibre",
                &["glass", "carbon", "typed"],
                &[
                    "ana_mixture_glass",
                    "ana_mixture_carbon",
                    "ana_mixture_typed",
                ],
            )
        },
        Setting {
            when: is_typed,
            ..number(
                "young_1",
                "f_ana_mixture_young_1",
                Q::Pressure,
                [72e3, 1e-3, 1e7],
            )
        },
        Setting {
            when: is_typed,
            ..number(
                "young_2",
                "f_ana_mixture_young_2",
                Q::Pressure,
                [72e3, 1e-3, 1e7],
            )
        },
        Setting {
            when: is_typed,
            ..number(
                "poisson",
                "f_ana_mixture_poisson",
                Q::Real,
                [0.22, -0.9, 0.9],
            )
        },
        Setting {
            when: is_typed,
            ..number(
                "shear_12",
                "f_ana_mixture_shear_12",
                Q::Pressure,
                [29_508.0, 1e-3, 1e7],
            )
        },
        Setting {
            when: is_typed,
            ..number(
                "shear_23",
                "f_ana_mixture_shear_23",
                Q::Pressure,
                [29_508.0, 1e-3, 1e7],
            )
        },
        Setting {
            when: is_typed,
            ..number(
                "density",
                "f_ana_mixture_density",
                Q::Density,
                [2540.0, 1.0, 3e4],
            )
        },
        // 1e-6/K.
        Setting {
            when: is_typed,
            ..number(
                "growth_1",
                "f_ana_mixture_growth_1",
                Q::Real,
                [5.0, -100.0, 1000.0],
            )
        },
        Setting {
            when: is_typed,
            ..number(
                "growth_2",
                "f_ana_mixture_growth_2",
                Q::Real,
                [5.0, -100.0, 1000.0],
            )
        },
        // W/(m K).
        Setting {
            when: is_typed,
            ..number(
                "conductivity_1",
                "f_ana_mixture_conductivity_1",
                Q::Real,
                [1.0, 1e-4, 1e4],
            )
        },
        Setting {
            when: is_typed,
            ..number(
                "conductivity_2",
                "f_ana_mixture_conductivity_2",
                Q::Real,
                [1.0, 1e-4, 1e4],
            )
        },
        // Of the ply.
        Setting {
            when: is_tests,
            ..number(
                "ply_1",
                "f_ana_mixture_ply_1",
                Q::Pressure,
                [139e3, 1e-3, 1e7],
            )
        },
        Setting {
            when: is_tests,
            ..number(
                "ply_2",
                "f_ana_mixture_ply_2",
                Q::Pressure,
                [7900.0, 1e-3, 1e7],
            )
        },
        Setting {
            when: is_tests,
            ..number(
                "ply_poisson",
                "f_ana_mixture_ply_poisson",
                Q::Real,
                [0.25, -0.9, 0.9],
            )
        },
        Setting {
            when: is_tests,
            ..number(
                "ply_12",
                "f_ana_mixture_ply_12",
                Q::Pressure,
                [4200.0, 1e-3, 1e7],
            )
        },
        Setting {
            when: is_tests,
            ..number(
                "ply_23",
                "f_ana_mixture_ply_23",
                Q::Pressure,
                [2800.0, 1e-3, 1e7],
            )
        },
    ],
    list: None,
    joints: false,
    loads: &[&MIXTURE_LAYERS],
    fields: &[],
    tables: &[
        TableForm {
            id: "constants",
            name: "f_ana_mixture_constants",
            columns: &[
                ("ana_col_cell_share", Q::Real),
                ("ana_cell_density", Q::Density),
                ("ana_col_cell_young_x", Q::Pressure),
                ("ana_col_cell_young_y", Q::Pressure),
                ("ana_col_cell_young_z", Q::Pressure),
                ("ana_col_cell_poisson_yz", Q::Real),
                ("ana_col_cell_poisson_xz", Q::Real),
                ("ana_col_cell_poisson_xy", Q::Real),
                ("ana_col_cell_shear_yz", Q::Pressure),
                ("ana_col_cell_shear_xz", Q::Pressure),
                ("ana_col_cell_shear_xy", Q::Pressure),
                ("ana_col_mixture_line", Q::Real),
            ],
            of_steps: false,
        },
        WARMTH,
        TableForm {
            id: "fibre",
            name: "f_ana_mixture_found",
            columns: &[
                ("ana_col_mixture_value", Q::Real),
                ("ana_col_mixture_of_fibre", Q::Real),
                ("ana_col_mixture_moves", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[],
    moves: Moves::Loaded,
    sized: false,
};

/// A wall that was moulded: how the fibres lie in each of its layers.
pub static MIXTURE_LAYERS: LoadForm = LoadForm {
    id: LAYERS,
    base: "Fibre Layers",
    command: "ana_mixture_layers",
    faces: FacesNeeded::None,
    settings: &[
        number("thick", "f_ana_mixture_thick", Q::Length, [2.0, 1e-3, 1e4]),
        number(
            "cooled",
            "f_ana_mixture_cooled",
            Q::TemperatureDifference,
            [100.0, -2000.0, 2000.0],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_mixture",
};

/// The parts along X and Y through the thickness.
fn drawn(rows: &[Vec<f64>]) -> Vec<Line> {
    let line = |column: usize| {
        let mut done = 0.0;
        let ends = rows.iter().flat_map(|r| {
            let start = done;
            done += r[0];
            [[start, r[column]], [done, r[column]]]
        });
        ends.collect()
    };
    vec![
        ("Along X".to_owned(), line(1)),
        ("Along Y".to_owned(), line(2)),
    ]
}

/// From the lower side up: the part of the thickness, and the parts of the
/// fibres that lie along X and along Y, percent.
pub(super) static ROWS: &[RowsForm] = &[RowsForm {
    of: LAYERS,
    key: "f_ana_mixture_layers_rows",
    columns: 3,
    when: always,
    holds: |r| r[0] > 0.0 && r[1] >= 0.0 && r[2] >= 0.0 && r[1] + r[2] <= 100.0 + 1e-9,
    rising: false,
    least: 1,
    axes: ["ana_axis_mixture_through", "ana_axis_mixture_lie"],
    lines: drawn,
}];

static GIVES: Gives = Gives {
    numbers: &[
        told("young_x", "ana_col_cell_young_x", "E along X", Q::Pressure),
        told("young_y", "ana_col_cell_young_y", "E along Y", Q::Pressure),
        told("young_z", "ana_col_cell_young_z", "E along Z", Q::Pressure),
        told("shear_yz", "ana_col_cell_shear_yz", "G in YZ", Q::Pressure),
        told("shear_xz", "ana_col_cell_shear_xz", "G in XZ", Q::Pressure),
        told("shear_xy", "ana_col_cell_shear_xy", "G in XY", Q::Pressure),
        told("density", "ana_cell_density", "Mixture Density", Q::Density),
        // Percent, by volume.
        told("share", "ana_mixture_share", "Share of Fibre", Q::Real),
        // 1e-6/K, then W/(m K).
        told(
            "growth_x",
            "ana_col_cell_growth_x",
            "Growth along X",
            Q::Real,
        ),
        told(
            "growth_y",
            "ana_col_cell_growth_y",
            "Growth along Y",
            Q::Real,
        ),
        told(
            "growth_z",
            "ana_col_cell_growth_z",
            "Growth along Z",
            Q::Real,
        ),
        told(
            "conductivity_x",
            "ana_col_cell_conductivity_x",
            "Conductivity along X",
            Q::Real,
        ),
        told(
            "conductivity_y",
            "ana_col_cell_conductivity_y",
            "Conductivity along Y",
            Q::Real,
        ),
        told(
            "conductivity_z",
            "ana_col_cell_conductivity_z",
            "Conductivity along Z",
            Q::Real,
        ),
        // How high a strip of 100 mm bows after cooling, along X and along Y.
        told("bow_x", "ana_mixture_bow_x", "Bow along X", Q::Length),
        told("bow_y", "ana_mixture_bow_y", "Bow along Y", Q::Length),
        // Percent.
        told(
            "shrinks_x",
            "ana_mixture_shrinks_x",
            "Shrinks along X",
            Q::Real,
        ),
        told(
            "shrinks_y",
            "ana_mixture_shrinks_y",
            "Shrinks along Y",
            Q::Real,
        ),
    ],
    fields: &[],
    step: None,
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;
    use crate::analysis::Load;

    #[test]
    fn a_layer_has_no_more_fibres_than_all() {
        let load = Load::Form(Filled::usual(&MIXTURE_LAYERS));
        let good = [vec![1.0, 80.0, 15.0], vec![2.0, 30.0, 70.0]];
        assert!(load.takes_rows(&good));
        assert!(!load.takes_rows(&[vec![1.0, 80.0, 30.0]]));
        assert!(!load.takes_rows(&[vec![0.0, 80.0, 10.0]]));
        assert_eq!(drawn(&good)[1].1[2], [1.0, 70.0]);
    }

    #[test]
    fn it_asks_for_what_it_needs() {
        let asked = |f: Filled<_>| -> Vec<&str> { f.settings.asked().map(|(s, _)| s.id).collect() };
        let usual = Filled::usual(&MIXTURE);
        assert!(!asked(usual).contains(&"young_1") && asked(usual).contains(&"slender"));
        let typed = usual.with("fibre", 2.0).unwrap();
        assert!(asked(typed).contains(&"growth_2"));
        let grains = typed.with("what", 2.0).unwrap();
        assert_eq!(asked(grains), ["what"]);
    }
}
