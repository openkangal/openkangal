// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of heat and their loads (docs/design/heat.md). A part of
//! module `analysis`.

use super::cooling_item_text::TEXT as ITEM_TEXT;
use super::study_heat_load_text::TEXT as LOAD_TEXT;
use super::study_heat_more_text::TEXT as MORE_TEXT;
use super::study_heat_text::TEXT;
use super::study_heat_wall_text::TEXT as WALL_TEXT;
use crate::analysis::{
    Filled, Load, LoadForm, Moving, OverTime, Sees, StudyKind, BLOWN_SURFACE, BOILING_WALL,
    CHANNEL_STREAM, COOLED_WALL, COOLING_ITEM, FILM_BY_TEMPERATURE, PART_BY_RESISTANCES,
    REGULATED_HEAT, RUBBING_FACES, SEEBECK_VALUES, TURNING_SURFACE, WALL_LAYERS,
};
use crate::command::Command;
use crate::commands::analysis_studies::StudySetup;
use crate::commands::analysis_supports::OnFaces;
use crate::commands::analysis_values::What;
use crate::registry::{Cmd, Factory, Group, Place, Registrar};
use crate::workbench::Family;
use crate::workbench::WorkbenchId::Analysis as ANA;

/// Where the air in a room is, °C.
const ROOM: f64 = 20.0;

/// Surfaces that a fluid cools: blown on, turning, walls a coolant passes or a liquid boils on.
const WALLS: &[&str] = &[
    "ana_blown_surface",
    "ana_turning_surface",
    "ana_cooled_wall",
    "ana_boiling_wall",
    "ana_film_by_temperature",
    "ana_channel_stream",
    "ana_wall_layers",
    "ana_cooling_item",
];

/// What heats a part from within or by rubbing, one button.
const SOURCES: &[&str] = &[
    "ana_heat_source",
    "ana_regulated_heat",
    "ana_friction_heat",
    "ana_rubbing_faces",
    "ana_moving_heat",
    "ana_part_by_resistances",
];
/// The loads of an electric current that heats, one button.
const CURRENTS: &[&str] = &["ana_voltage", "ana_electric_current", "ana_seebeck_values"];

fn act(l: Load) -> Box<dyn Command> {
    Box::new(OnFaces::new(What::Load(l)))
}

fn described(form: &'static LoadForm) -> Box<dyn Command> {
    act(Load::Form(Filled::usual(form)))
}

fn study(kind: StudyKind) -> Box<dyn Command> {
    Box::new(StudySetup::new(kind))
}

pub(super) fn register(r: &mut Registrar, tab: &'static str) {
    let made: &[(&'static str, Factory)] = &[
        ("ana_case_heat", |_| study(StudyKind::HeatSteady)),
        ("ana_case_heat_time", |_| {
            study(StudyKind::HeatOverTime(OverTime::USUAL))
        }),
        ("ana_fixed_temperature", |_| {
            act(Load::FixedTemperature(100.0))
        }),
        // Still air on an upright wall.
        ("ana_convection", |_| {
            act(Load::Convection {
                film: 10.0,
                around: ROOM,
                film_over_time: false,
            })
        }),
        ("ana_blown_surface", |_| {
            act(Load::Form(Filled::usual(&BLOWN_SURFACE)))
        }),
        ("ana_turning_surface", |_| {
            act(Load::Form(Filled::usual(&TURNING_SURFACE)))
        }),
        ("ana_cooled_wall", |_| {
            act(Load::Form(Filled::usual(&COOLED_WALL)))
        }),
        ("ana_boiling_wall", |_| described(&BOILING_WALL)),
        ("ana_film_by_temperature", |_| {
            described(&FILM_BY_TEMPERATURE)
        }),
        ("ana_channel_stream", |_| described(&CHANNEL_STREAM)),
        ("ana_wall_layers", |_| described(&WALL_LAYERS)),
        ("ana_cooling_item", |_| described(&COOLING_ITEM)),
        ("ana_part_by_resistances", |_| {
            described(&PART_BY_RESISTANCES)
        }),
        ("ana_regulated_heat", |_| described(&REGULATED_HEAT)),
        ("ana_rubbing_faces", |_| described(&RUBBING_FACES)),
        ("ana_seebeck_values", |_| described(&SEEBECK_VALUES)),
        ("ana_heat_flow", |_| act(Load::HeatFlow(0.0))),
        // Oxidised or painted metal.
        ("ana_radiation", |_| {
            act(Load::Radiation {
                emissivity: 0.8,
                around: ROOM,
                sees: Sees::Surroundings,
            })
        }),
        ("ana_heat_source", |_| act(Load::HeatSource(0.0))),
        ("ana_friction_heat", |_| act(Load::FrictionHeat(0.0))),
        ("ana_heat_symmetry", |_| act(Load::HeatSymmetry)),
        ("ana_moving_heat", |_| act(Load::MovingHeat(Moving::USUAL))),
        ("ana_voltage", |_| act(Load::Voltage(0.0))),
        ("ana_electric_current", |_| {
            act(Load::Current {
                amps: 0.0,
                one_voltage: true,
            })
        }),
    ];
    for (id, create) in made {
        r.command(Cmd::new(id).on(ANA).create(*create));
    }
    for (n, id) in ["ana_case_heat", "ana_case_heat_time"]
        .into_iter()
        .enumerate()
    {
        r.item("tb_ana_cases", 100 + 10 * n as u32, id);
    }
    let large: &[&str] = &["ana_fixed_temperature", "ana_convection"];
    let small: &[&str] = &[
        "ana_heat_flow",
        "ana_radiation",
        "ana_heat_symmetry",
        "fam_heat_walls",
        "fam_heat_sources",
        "fam_currents",
    ];
    r.group(Group {
        name: "tb_ana_heat",
        place: Place::Ribbon(ANA, tab),
        order: 55,
        large,
        small,
    });
    let alone = large.iter().chain(&small[..3]);
    for (i, id) in alone
        .chain(WALLS)
        .chain(SOURCES)
        .chain(CURRENTS)
        .enumerate()
    {
        r.item("tb_ana_heat", 10 * (i as u32 + 1), id);
    }
    for (name, commands) in [
        ("fam_heat_walls", WALLS),
        ("fam_heat_sources", SOURCES),
        ("fam_currents", CURRENTS),
    ] {
        r.family("tb_ana_heat", Family { name, commands });
    }
    r.help(crate::help::study_heat::ENTRIES);
    r.help(crate::help::study_heat_loads::ENTRIES);
    r.help(crate::help::study_heat_walls::ENTRIES);
    r.help(crate::help::study_heat_more::ENTRIES);
    r.help(crate::help::cooling_items::ENTRIES);
    r.strings(TEXT);
    r.strings(LOAD_TEXT);
    r.strings(WALL_TEXT);
    r.strings(MORE_TEXT);
    r.strings(ITEM_TEXT);
}
