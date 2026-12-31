// SPDX-License-Identifier: AGPL-3.0-or-later
//! The components a fluid runs through without turning anything. Lengths in
//! mm, pressures in MPa against vacuum, temperatures in K.

use super::boiling::{BOTH, QUICK};
use super::heat::body;
use super::oil::{listens, AIR_SHARE};
use super::*;

pub(super) static OPEN_END: LoadForm = component(
    "net_open_end",
    "Open End",
    "ana_net_open_end",
    &[
        POINT,
        number("pressure", "f_ana_net_pressure", Q::Pressure, AIR),
        TEMPERATURE,
        choice(
            "changes",
            "f_ana_net_changes",
            &["nothing", "pressure", "temperature"],
            &["ana_net_nothing", "ana_net_changes_p", "ana_net_changes_t"],
        ),
        number("humidity", "f_ana_net_humidity", Q::Real, [0.0, 0.0, 1.0]),
        choice(
            "told_by",
            "f_ana_net_told_by",
            &["temperature", "boiling"],
            &["ana_net_told_temperature", "ana_net_told_boiling"],
        ),
        only(
            |s| s.chosen("told_by") == "boiling",
            number("vapour", "f_ana_net_vapour", Q::Real, [1.0, 0.0, 1.0]),
        ),
    ],
);

pub(super) static PIPE: LoadForm = component(
    "net_pipe",
    "Pipe",
    "ana_net_pipe",
    &[
        FROM,
        TO,
        number("length", "f_ana_net_length", Q::Length, [1000.0, 0.0, 1e9]),
        DIAMETER,
        count("beside", "f_ana_net_beside", [1, 1, 100_000]),
        number(
            "roughness",
            "f_ana_net_roughness",
            Q::Length,
            [0.0015, 0.0, 100.0],
        ),
        LOSS,
        number("rise", "f_ana_net_rise", Q::Length, [0.0, -1e8, 1e8]),
        count("pieces", "f_ana_net_pieces", [1, 1, 100]),
        switch("wall", "f_ana_net_wall", false),
        only(
            |s| s.is_on("wall"),
            number(
                "transfer",
                "f_ana_net_transfer",
                Q::HeatTransfer,
                [10.0, 0.0, 1e7],
            ),
        ),
        only(
            |s| s.is_on("wall"),
            number("outside", "f_ana_net_outside", Q::Temperature, WARM),
        ),
    ],
);

pub(super) static FITTING: LoadForm = component(
    "net_fitting",
    "Bend or Fitting",
    "ana_net_fitting",
    &[
        FROM,
        TO,
        DIAMETER,
        choice(
            "shape",
            "f_ana_net_shape",
            &["typed", "inlet", "outlet", "widening", "narrowing"],
            &[
                "ana_net_shape_typed",
                "ana_net_shape_inlet",
                "ana_net_shape_outlet",
                "ana_net_shape_widening",
                "ana_net_shape_narrowing",
            ],
        ),
        only(
            |s| s.chosen("shape") == "typed",
            number(
                "coefficient",
                "f_ana_net_coefficient",
                Q::Real,
                [1.0, 0.0, 1e6],
            ),
        ),
        only(
            |s| matches!(s.chosen("shape"), "widening" | "narrowing"),
            number("wide", "f_ana_net_wide", Q::Length, [40.0, 1e-4, 1e6]),
        ),
    ],
);

pub(super) static VALVE: LoadForm = component(
    "net_valve",
    "Valve",
    "ana_net_valve",
    &[
        FROM,
        TO,
        number("kv", "f_ana_net_kv", Q::Real, [5.0, 1e-9, 1e9]),
        choice(
            "acts",
            "f_ana_net_acts",
            &[
                "opened", "one_way", "relief", "reducing", "sequence", "counter",
            ],
            &[
                "ana_net_opened",
                "ana_net_one_way",
                "ana_net_relief",
                "ana_net_reducing",
                "ana_net_sequence",
                "ana_net_holds_load",
            ],
        ),
        only(
            |s| s.chosen("acts") == "relief",
            number(
                "opens_at",
                "f_ana_net_opens_at",
                Q::Pressure,
                [1.0, 0.0, 1e4],
            ),
        ),
        only(
            |s| s.chosen("acts") == "relief",
            number(
                "open_at",
                "f_ana_net_open_at",
                Q::Pressure,
                [1.1, 1e-9, 1e4],
            ),
        ),
        only(
            listens,
            number("set", "f_ana_net_set", Q::Pressure, [5.0, 1e-6, 1e4]),
        ),
        only(
            listens,
            number("range", "f_ana_net_range", Q::Pressure, [0.2, 1e-9, 1e4]),
        ),
        only(
            |s| s.chosen("acts") == "counter",
            count("pilot", "f_ana_net_pilot", [3, 1, MOST]),
        ),
        only(
            |s| s.chosen("acts") == "counter",
            number(
                "counts",
                "f_ana_net_pilot_counts",
                Q::Real,
                [3.0, 0.0, 100.0],
            ),
        ),
        OVER_TIME,
        only(
            |s| !s.is_on("over_time"),
            number("opening", "f_ana_net_opening", Q::Real, [1.0, 0.0, 1.0]),
        ),
        CONTROLLER,
        QUICK,
    ],
);

pub(super) static NOZZLE: LoadForm = component(
    "net_nozzle",
    "Hole or Nozzle",
    "ana_net_nozzle",
    &[
        FROM,
        TO,
        DIAMETER,
        count("beside", "f_ana_net_beside", [1, 1, 100_000]),
        number(
            "discharge",
            "f_ana_net_discharge",
            Q::Real,
            [0.62, 1e-6, 1.0],
        ),
        number("jet", "f_ana_net_jet", Q::Real, [0.97, 0.0, 1.0]),
        QUICK,
    ],
);

pub(super) static SEAL: LoadForm = component(
    "net_seal",
    "Seal",
    "ana_net_seal",
    &[
        FROM,
        TO,
        choice(
            "form",
            "f_ana_net_seal_form",
            &["straight", "stepped", "gap"],
            &["ana_net_straight", "ana_net_stepped", "ana_net_gap"],
        ),
        DIAMETER,
        number(
            "clearance",
            "f_ana_net_clearance",
            Q::Length,
            [0.1, 1e-6, 100.0],
        ),
        only(is_toothed, count("teeth", "f_ana_net_teeth", [5, 1, 200])),
        only(
            is_toothed,
            number("pitch", "f_ana_net_pitch", Q::Length, [2.0, 1e-4, 1000.0]),
        ),
        only(
            is_toothed,
            number(
                "discharge",
                "f_ana_net_discharge",
                Q::Real,
                [0.7, 1e-6, 1.0],
            ),
        ),
        only(
            is_toothed,
            choice(
                "law",
                "f_ana_net_law",
                &["martin", "stodola"],
                &["ana_net_martin", "ana_net_stodola"],
            ),
        ),
        only(
            |s| s.chosen("form") == "gap",
            number("length", "f_ana_net_length", Q::Length, [10.0, 0.0, 1e6]),
        ),
        only(is_toothed, switch("follows", "f_ana_net_follows", false)),
        only(follows, body("rotor", "f_ana_net_rotor")),
        only(follows, body("housing", "f_ana_net_housing")),
        // 1e-6/K.
        only(
            follows,
            number(
                "rotor_expands",
                "f_ana_net_rotor_expands",
                Q::Real,
                [12.0, 0.0, 200.0],
            ),
        ),
        only(
            follows,
            number(
                "housing_expands",
                "f_ana_net_housing_expands",
                Q::Real,
                [12.0, 0.0, 200.0],
            ),
        ),
        only(
            follows,
            number("cold", "f_ana_net_cold_at", Q::Temperature, WARM),
        ),
        only(follows, count("shaft", "f_ana_net_on_shaft", [0, 0, MOST])),
        only(
            |s| follows(s) && s.count("shaft") > 0,
            number("grows", "f_ana_net_grows", Q::Length, [0.0, 0.0, 10.0]),
        ),
        only(
            |s| follows(s) && s.count("shaft") > 0,
            number(
                "grows_at",
                "f_ana_net_grows_at",
                Q::AngularVelocity,
                [10_000.0, 1e-3, 1e7],
            ),
        ),
        only(
            follows,
            number("worn", "f_ana_net_worn", Q::Length, [0.02, 1e-6, 10.0]),
        ),
    ],
);

fn follows(s: &Settings) -> bool {
    is_toothed(s) && s.is_on("follows")
}

fn is_toothed(s: &Settings) -> bool {
    s.chosen("form") != "gap"
}

pub(super) static TANK: LoadForm = component(
    "net_tank",
    "Tank",
    "ana_net_tank",
    &[
        POINT,
        choice(
            "filled",
            "f_ana_net_filled",
            &["full", "cushion", "open", "both"],
            &[
                "ana_net_full",
                "ana_net_cushion",
                "ana_net_open",
                "ana_net_both_phases",
            ],
        ),
        only(
            |s| s.chosen("filled") != "open",
            number("volume", "f_ana_net_volume", Q::Volume, [1e6, 1e-3, 1e15]),
        ),
        only(
            |s| s.chosen("filled") != "open",
            number("pressure", "f_ana_net_pressure_start", Q::Pressure, AIR),
        ),
        only(
            |s| !has_both(s),
            number(
                "temperature",
                "f_ana_net_temperature_start",
                Q::Temperature,
                WARM,
            ),
        ),
        only(
            has_both,
            number("liquid", "f_ana_net_liquid_part", Q::Real, [0.5, 0.0, 1.0]),
        ),
        only(
            has_both,
            count("vapour_point", "f_ana_net_vapour_point", [2, 1, MOST]),
        ),
        only(has_both, switch("charged", "f_ana_net_charged", false)),
        only(
            |s| has_both(s) && s.is_on("charged"),
            number("charge", "f_ana_net_charge", Q::Mass, [1.0, 1e-9, 1e12]),
        ),
        only(
            |s| s.chosen("filled") == "cushion",
            number("empty_at", "f_ana_net_empty_at", Q::Pressure, AIR),
        ),
        only(
            |s| s.chosen("filled") == "cushion",
            number("exponent", "f_ana_net_exponent", Q::Real, [1.2, 1.0, 1.7]),
        ),
        only(
            |s| s.chosen("filled") == "open",
            number("surface", "f_ana_net_surface", Q::Area, [1e6, 1e-3, 1e15]),
        ),
        only(
            |s| s.chosen("filled") == "open",
            number("level", "f_ana_net_level", Q::Length, [1000.0, 0.0, 1e8]),
        ),
    ],
);

/// Holds liquid and its vapour above it.
fn has_both(s: &Settings) -> bool {
    s.chosen("filled") == "both"
}

pub(super) static SOURCE: LoadForm = component(
    "net_source",
    "Flow Source",
    "ana_net_source",
    &[
        POINT,
        OVER_TIME,
        only(
            |s| !s.is_on("over_time"),
            number("flow", "f_ana_net_flow", Q::Real, [0.1, -1e9, 1e9]),
        ),
        TEMPERATURE,
        choice(
            "brings",
            "f_ana_net_brings",
            &[
                "fluid", "steam", "hydrogen", "methane", "propane", "kerosene",
            ],
            &[
                "ana_net_brings_fluid",
                "ana_net_brings_steam",
                "ana_net_brings_hydrogen",
                "ana_net_brings_methane",
                "ana_net_brings_propane",
                "ana_net_brings_kerosene",
            ],
        ),
    ],
);

pub(super) static HEATER: LoadForm = component(
    "net_heater",
    "Heater or Burner",
    "ana_net_heater",
    &[
        FROM,
        TO,
        DIAMETER,
        LOSS,
        choice(
            "by",
            "f_ana_net_heated_by",
            &["power", "fuel"],
            &["ana_net_by_power", "ana_net_by_fuel"],
        ),
        OVER_TIME,
        only(
            |s| s.chosen("by") == "power" && !s.is_on("over_time"),
            number("power", "f_ana_net_power", Q::Power, [1000.0, -1e12, 1e12]),
        ),
        only(
            |s| s.chosen("by") == "fuel" && !s.is_on("over_time"),
            number("fuel", "f_ana_net_fuel", Q::Real, [0.001, 0.0, 1e6]),
        ),
        only(
            |s| s.chosen("by") == "fuel",
            choice(
                "of",
                "f_ana_net_fuel_kind",
                &["typed", "hydrogen", "methane", "propane", "kerosene"],
                &[
                    "ana_net_fuel_typed",
                    "ana_net_fuel_hydrogen",
                    "ana_net_fuel_methane",
                    "ana_net_fuel_propane",
                    "ana_net_fuel_kerosene",
                ],
            ),
        ),
        only(
            |s| s.chosen("by") == "fuel" && s.chosen("of") == "typed",
            number(
                "heating_value",
                "f_ana_net_heating_value",
                Q::Real,
                [43.0, 1e-3, 1000.0],
            ),
        ),
        only(
            |s| s.chosen("by") == "fuel",
            number("burnt", "f_ana_net_burnt", Q::Real, [0.98, 0.0, 1.0]),
        ),
        CONTROLLER,
    ],
);

fn by_films(s: &Settings) -> bool {
    s.chosen("passes") == "films"
}

/// A row of an exchanger whose heat follows its flows.
const fn film(id: &'static str, key: &'static str, range: [f64; 3]) -> Setting {
    only(by_films, number(id, key, Q::Real, range))
}

pub(super) static EXCHANGER: LoadForm = component(
    "net_exchanger",
    "Heat Exchanger",
    "ana_net_exchanger",
    &[
        FROM,
        TO,
        DIAMETER,
        LOSS,
        count("second_from", "f_ana_net_second_from", [3, 1, MOST]),
        count("second_to", "f_ana_net_second_to", [4, 1, MOST]),
        number(
            "second_diameter",
            "f_ana_net_second_diameter",
            Q::Length,
            WIDE,
        ),
        number(
            "second_loss",
            "f_ana_net_second_loss",
            Q::Real,
            [0.0, 0.0, 1e6],
        ),
        choice(
            "passes",
            "f_ana_net_passes",
            &["number", "films"],
            &["ana_net_passes_number", "ana_net_passes_films"],
        ),
        only(
            |s| !by_films(s),
            number(
                "conductance",
                "f_ana_net_conductance",
                Q::Real,
                [500.0, 0.0, 1e12],
            ),
        ),
        film("film", "f_ana_net_side_film", [1000.0, 1e-9, 1e12]),
        film("film_flow", "f_ana_net_film_flow", [0.1, 1e-9, 1e6]),
        film("film_power", "f_ana_net_film_power", [0.8, 0.0, 1.0]),
        film("second_film", "f_ana_net_second_film", [1000.0, 1e-9, 1e12]),
        film(
            "second_film_flow",
            "f_ana_net_second_film_flow",
            [0.1, 1e-9, 1e6],
        ),
        film(
            "second_film_power",
            "f_ana_net_second_film_power",
            [0.8, 0.0, 1.0],
        ),
        film("between", "f_ana_net_between", [0.0, 0.0, 1e6]),
        choice(
            "arrangement",
            "f_ana_net_arrangement",
            &[
                "counter",
                "parallel",
                "cross",
                "first_mixed",
                "second_mixed",
                "shell",
            ],
            &[
                "ana_net_counter",
                "ana_net_parallel",
                "ana_net_cross",
                "ana_net_first_mixed",
                "ana_net_second_mixed",
                "ana_net_shell",
            ],
        ),
        body("metal", "f_ana_net_plates"),
    ],
);

/// The fluid of the circuit a point belongs to, when it is not that of the
/// study.
pub(super) static OTHER_FLUID: LoadForm = component(
    "net_other_fluid",
    "Other Fluid",
    "ana_net_other_fluid",
    &[
        POINT,
        choice(
            "fluid",
            "f_ana_net_fluid",
            &["water", "air", "oil", "gas", "liquid", "steam", "r134a"],
            &[
                "ana_net_water",
                "ana_net_air",
                "ana_net_oil",
                "ana_net_gas",
                "ana_net_liquid",
                "ana_net_steam",
                "ana_net_r134a",
            ],
        ),
        only(
            |s| s.chosen("fluid") == "gas",
            number(
                "molar_mass",
                "f_ana_net_molar_mass",
                Q::Real,
                [44.01, 1.0, 1000.0],
            ),
        ),
        only(
            |s| s.chosen("fluid") == "liquid",
            number(
                "density",
                "f_ana_net_density",
                Q::Density,
                [1000.0, 1.0, 30_000.0],
            ),
        ),
        only(
            is_own,
            number("cp", "f_ana_net_cp", Q::Real, [1000.0, 10.0, 50_000.0]),
        ),
        only(
            is_own,
            number(
                "viscosity",
                "f_ana_net_viscosity",
                Q::Real,
                [0.02, 1e-6, 1e9],
            ),
        ),
        only(
            |s| s.chosen("fluid") == "liquid",
            number(
                "bulk_modulus",
                "f_ana_net_bulk_modulus",
                Q::Pressure,
                [2000.0, 1.0, 1e6],
            ),
        ),
        AIR_SHARE,
        BOTH,
    ],
);

fn is_own(s: &Settings) -> bool {
    matches!(s.chosen("fluid"), "gas" | "liquid")
}
