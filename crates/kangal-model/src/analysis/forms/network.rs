// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow Network: a liquid or a gas through pipes, valves, tanks, heat
//! exchangers and machines on shafts, settled or over time
//! (docs/design/network.md). Each component is a load of the study; they
//! meet at points that have numbers, as shafts and controllers have.

mod boiling;
mod cooling;
mod drive;
mod flow;
mod gives;
mod heat;
mod machines;
mod oil;
mod rows;

pub(super) use rows::ROWS;

use super::{always, LoadForm, Moves, Setting, Settings, StudyForm, Symbol, Takes, Watched, PLAIN};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, StudyKind};
use crate::units::Quantity as Q;

pub const NETWORK_ID: &str = "network";

/// Settings the study learned to ask for after files were saved with it.
const LATER: &[&str] = &["air_share", "both"];

/// The same of its components.
pub(super) fn later(load: &str) -> &'static [&'static str] {
    match load {
        "net_open_end" => &["told_by"],
        "net_valve" | "net_nozzle" => &["quick"],
        "net_other_fluid" => &["air_share", "both"],
        _ => &[],
    }
}

/// Points, shafts and controllers have numbers up to this one.
const MOST: u32 = 9999;
/// Pressures, MPa against vacuum: `[usual, least, most]`.
const AIR: [f64; 3] = [0.101_325, 1e-6, 1e4];
/// K.
const WARM: [f64; 3] = [293.15, 100.0, 4000.0];
const WIDE: [f64; 3] = [20.0, 1e-4, 1e6];

/// A number that is always asked for: `[usual, least, most]`.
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

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

const fn switch(id: &'static str, key: &'static str, on: bool) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(on),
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

/// `setting`, asked for only with other settings.
const fn only(when: fn(&Settings) -> bool, setting: Setting) -> Setting {
    Setting { when, ..setting }
}

/// The points a component stands between.
const FROM: Setting = count("from", "f_ana_net_from", [1, 1, MOST]);
const TO: Setting = count("to", "f_ana_net_to", [2, 1, MOST]);
const POINT: Setting = count("point", "f_ana_net_point", [1, 1, MOST]);
/// 0: none.
const CONTROLLER: Setting = count("controller", "f_ana_net_controller", [0, 0, MOST]);
const DIAMETER: Setting = number("diameter", "f_ana_net_diameter", Q::Length, WIDE);
const LOSS: Setting = number("loss", "f_ana_net_loss", Q::Real, [0.0, 0.0, 1e6]);
const TEMPERATURE: Setting = number("temperature", "f_ana_net_temperature", Q::Temperature, WARM);
const OVER_TIME: Setting = switch("over_time", "f_ana_net_over_time", false);

const fn component(
    id: &'static str,
    base: &'static str,
    command: &'static str,
    settings: &'static [Setting],
) -> LoadForm {
    LoadForm {
        id,
        base,
        command,
        faces: FacesNeeded::None,
        settings,
        idle_without: &[],
        symbol: Symbol::None,
        no_study: "err_ana_no_network",
    }
}

pub static NETWORK: StudyForm = StudyForm {
    id: NETWORK_ID,
    kind: Kind {
        base: "Flow Network",
        family: Family::Flow,
        question: "map_ask_network",
        command: "ana_case_network",
        prompt: "prompt_ana_case_network",
        basis: Basis::Numbers,
        needs_load: Some((
            |l| l.is_form("net_open_end") || l.is_form("net_tank") || l.is_form("net_cylinder"),
            "ana_missing_network",
        )),
        has_values: |_| true,
        settings: |k| match k {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        gives: &gives::GIVES,
        shows: Shows::Form(NETWORK_ID),
        sensors: &[
            SensorKind::Form(Watched::new(NETWORK_ID, "largest_pressure")),
            SensorKind::Form(Watched::new(NETWORK_ID, "lowest_pressure")),
            SensorKind::Form(Watched::new(NETWORK_ID, "hottest")),
            SensorKind::Form(Watched::new(NETWORK_ID, "largest_flow")),
            SensorKind::Form(Watched::new(NETWORK_ID, "power_taken")),
            SensorKind::Form(Watched::new(NETWORK_ID, "surge_margin")),
            SensorKind::Form(Watched::new(NETWORK_ID, "axial_thrust")),
            SensorKind::Form(Watched::new(NETWORK_ID, "hottest_metal")),
            SensorKind::Form(Watched::new(NETWORK_ID, "smallest_gap")),
            SensorKind::Form(Watched::new(NETWORK_ID, "fastest_rod")),
        ],
        first_sensors: 0,
        ..PLAIN
    },
    settings: &[
        choice(
            "look",
            "f_ana_net_look",
            &["settled", "slowly", "over_time"],
            &["ana_net_settled", "ana_net_slowly", "ana_net_over_time"],
        ),
        only(
            |s| s.get("look") > 0.0,
            number("time", "f_ana_net_time", Q::Time, [10.0, 1e-6, 1e8]),
        ),
        only(
            |s| s.get("look") > 0.0,
            count("kept", "f_ana_net_kept", [200, 2, 5000]),
        ),
        only(
            is_over_time,
            choice(
                "start",
                "f_ana_net_start",
                &["given", "settled"],
                &["ana_net_start_given", "ana_net_start_settled"],
            ),
        ),
        only(is_over_time, switch("waves", "f_ana_net_waves", false)),
        only(
            is_over_time,
            choice(
                "accuracy",
                "f_ana_net_accuracy",
                &["usual", "quick", "fine"],
                &["ana_net_usual", "ana_net_quick", "ana_net_fine"],
            ),
        ),
        choice(
            "fluid",
            "f_ana_net_fluid",
            &["water", "air", "oil", "steam", "r134a"],
            &[
                "ana_net_water",
                "ana_net_air",
                "ana_net_oil",
                "ana_net_steam",
                "ana_net_r134a",
            ],
        ),
        oil::AIR_SHARE,
        boiling::BOTH,
        number("around", "f_ana_net_around", Q::Pressure, AIR),
    ],
    list: None,
    joints: false,
    loads: &[
        &flow::OPEN_END,
        &flow::PIPE,
        &flow::FITTING,
        &flow::VALVE,
        &flow::NOZZLE,
        &flow::SEAL,
        &flow::TANK,
        &flow::SOURCE,
        &flow::HEATER,
        &flow::EXCHANGER,
        &machines::PUMP,
        &machines::COMPRESSOR,
        &machines::TURBINE,
        &drive::SHAFT,
        &drive::MOTOR,
        &drive::CONTROLLER,
        &machines::DISC_ROOM,
        &machines::FACE,
        &flow::OTHER_FLUID,
        &heat::METAL,
        &heat::HEAT_PATH,
        &cooling::HOLES,
        &cooling::WHEEL_FLOW,
        &boiling::DISPLACER,
        &boiling::EXPANDER,
        &oil::CYLINDER,
        &oil::FOUR_WAY,
        &oil::GEARED,
        &oil::FLOW_VALVE,
    ],
    fields: &[],
    tables: gives::TABLES,
    charts: gives::CHARTS,
    moves: Moves::Loaded,
    sized: false,
};

fn is_over_time(s: &Settings) -> bool {
    s.chosen("look") == "over_time"
}
