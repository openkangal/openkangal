// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the kinds about electromagnetic waves ask for and give
//! (docs/design/waves.md): resonances, ports, antennas, a body a wave meets,
//! a pattern that repeats, the matrix of conductors, a pulse through a wall, and cables.

mod antenna;
mod body;
mod cables;
mod conductors;
mod loads;
mod on_body;
mod pattern;
mod ports;
mod pulse;
mod resonator;
mod walls;

pub use antenna::ANTENNA;
pub use body::WAVE_BODY;
pub use cables::CABLES;
pub use conductors::{CONDUCTORS, CONDUCTOR_END, CONDUCTOR_START};
pub use loads::{WAVE_GAP, WAVE_PORT};
pub use on_body::{ANTENNA_ON_BODY, OWN_CURRENT, SKIN_CURRENT, SKIN_CURRENT_NOW, SMALL_ANTENNA};
pub use pattern::WAVE_PATTERN;
pub use ports::WAVE_PORTS;
pub use pulse::WAVE_PULSE;
pub use resonator::RESONATOR;
pub use walls::{WAVE_MATERIAL, WAVE_WALL};

use super::room::{choice, number};
use super::{
    always, FieldForm, FieldId, Setting, Settings, StudyForm, TableForm, Takes, ALTERNATING,
    BATTERY_PACK, CAGE_MOTOR, MACHINE,
};
use crate::analysis::Shown;
use crate::material::Material;
use crate::units::Quantity as Q;
use kangal_matdata::ROOM_TEMPERATURE;

/// GHz.
const HIGHEST: f64 = 1e5;
const LOWEST: f64 = 1e-6;

impl StudyForm {
    /// Do its losses warm the bodies whatever it is set to, so that a study of
    /// heat can take them?
    pub fn gives_heat(&self) -> bool {
        [
            &ALTERNATING,
            &RESONATOR,
            &WAVE_PORTS,
            &ANTENNA,
            &WAVE_BODY,
            &WAVE_PATTERN,
            &MACHINE,
            &CAGE_MOTOR,
            &BATTERY_PACK,
        ]
        .iter()
        .any(|f| f.id == self.id)
    }
}

const fn field(id: &'static str, name: &'static str, quantity: Q, is_directed: bool) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size: true,
        is_directed,
        small_is_bad: false,
    }
}

/// The largest one in a period.
pub static WAVE_ELECTRIC: FieldForm = field(
    "wave_electric",
    "ana_wave_electric",
    Q::ElectricField,
    false,
);
/// At one moment.
pub static WAVE_ELECTRIC_NOW: FieldForm = field(
    "wave_electric_now",
    "ana_wave_electric_now",
    Q::ElectricField,
    true,
);
pub static WAVE_MAGNETIC: FieldForm = field(
    "wave_magnetic",
    "ana_wave_magnetic",
    Q::MagneticField,
    false,
);
pub static WAVE_MAGNETIC_NOW: FieldForm = field(
    "wave_magnetic_now",
    "ana_wave_magnetic_now",
    Q::MagneticField,
    true,
);
pub static WAVE_INTO_METAL: FieldForm =
    field("wave_into_metal", "ana_wave_into_metal", Q::HeatFlux, false);

/// Of all kinds with waves; the resonator has them, the others show them.
const FIELDS: &[&FieldForm] = &[
    &WAVE_ELECTRIC,
    &WAVE_ELECTRIC_NOW,
    &WAVE_MAGNETIC,
    &WAVE_MAGNETIC_NOW,
    &WAVE_INTO_METAL,
];
const SHOWN: &[Shown] = &[
    Shown::Form(FieldId(&WAVE_ELECTRIC)),
    Shown::Form(FieldId(&WAVE_ELECTRIC_NOW)),
    Shown::Form(FieldId(&WAVE_MAGNETIC)),
    Shown::Form(FieldId(&WAVE_MAGNETIC_NOW)),
    Shown::Form(FieldId(&WAVE_INTO_METAL)),
];

/// Is it a conductor, or an insulator whose permittivity is known?
fn has_values(m: &Material) -> bool {
    let data = m.full_data();
    data.conducts_at(ROOM_TEMPERATURE) || data.permittivity_at(ROOM_TEMPERATURE).is_ok()
}

const fn count(
    id: &'static str,
    key: &'static str,
    [usual, least, most]: [u32; 3],
    when: fn(&Settings) -> bool,
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when,
    }
}

/// The permittivity of the hollows and the room.
const AROUND: Setting = number(
    "permittivity",
    "f_ana_wave_around",
    Q::Real,
    [1.0, 1.0, 1000.0],
);
/// Metal outside of everything: 0 loses nothing.
const OUTSIDE: Setting = number("outside", "f_ana_wave_outside", Q::Real, [0.0, 0.0, 1000.0]);
/// The moment of the pictures.
const PHASE: Setting = number(
    "phase",
    "f_ana_wave_phase",
    Q::Angle,
    [0.0, 0.0, std::f64::consts::TAU],
);
const FROM: Setting = number(
    "from",
    "f_ana_wave_from",
    Q::WaveFrequency,
    [1.0, LOWEST, HIGHEST],
);
const TO: Setting = number(
    "to",
    "f_ana_wave_to",
    Q::WaveFrequency,
    [3.0, LOWEST, HIGHEST],
);
const POINTS: Setting = count("points", "f_ana_wave_points", [101, 1, 5001], always);
const SHOWN_AT: Setting = number(
    "shown",
    "f_ana_wave_shown",
    Q::WaveFrequency,
    [2.0, LOWEST, HIGHEST],
);
const POWER: Setting = number("power", "f_ana_wave_power", Q::Power, [1.0, 1e-9, 1e9]);
const ACCURACY: Setting = number(
    "accuracy",
    "f_ana_wave_accuracy",
    Q::Real,
    [1e-3, 1e-7, 0.1],
);
const REFER: Setting = number(
    "refer",
    "f_ana_wave_file_refer",
    Q::Resistance,
    [50.0, 0.001, 1e6],
);

/// Is what bodies such as tissue take in wanted by mass, as a mean over how
/// much?
const TISSUE: Setting = choice(
    "tissue",
    "f_ana_wave_tissue",
    &["none", "one", "ten"],
    &[
        "ana_wave_tissue_none",
        "ana_wave_tissue_one",
        "ana_wave_tissue_ten",
    ],
);
const BY_MASS: TableForm = TableForm {
    id: "wave_tissue",
    name: "f_ana_wave_tissue_table",
    columns: &[
        ("ana_col_wave_tissue_of", Q::Real),
        ("ana_col_wave_tissue_body", Q::Real),
        // W/kg.
        ("ana_col_wave_tissue_peak", Q::Real),
        ("ana_col_wave_tissue_mean", Q::Real),
        ("ana_col_wave_x", Q::Length),
        ("ana_col_wave_y", Q::Length),
        ("ana_col_wave_z", Q::Length),
    ],
    of_steps: false,
};

/// Where the power goes that comes to a port, in parts of it.
const BALANCE: TableForm = TableForm {
    id: "wave_balance",
    name: "f_ana_wave_balance",
    columns: &[
        ("ana_col_wave_port", Q::Real),
        ("ana_col_wave_back", Q::Real),
        ("ana_col_wave_through", Q::Real),
        ("ana_col_wave_bodies", Q::Real),
        ("ana_col_wave_elsewhere", Q::Real),
        ("ana_col_wave_sent", Q::Real),
    ],
    of_steps: true,
};
/// What each mode of a port is at the frequency of the pictures.
const MODES: TableForm = TableForm {
    id: "wave_modes",
    name: "f_ana_wave_modes",
    columns: &[
        ("ana_col_wave_port", Q::Real),
        ("ana_col_wave_cut_off", Q::WaveFrequency),
        ("ana_col_wave_in_guide", Q::Length),
        ("ana_col_wave_impedance", Q::Resistance),
        ("ana_col_wave_input", Q::Resistance),
        ("ana_col_wave_input_part", Q::Resistance),
    ],
    of_steps: false,
};
/// The parameters at the frequency of the pictures.
const PARAMETERS: TableForm = TableForm {
    id: "wave_parameters",
    name: "f_ana_wave_parameters",
    columns: &[
        ("ana_col_wave_out", Q::Real),
        ("ana_col_wave_into", Q::Real),
        ("ana_col_wave_level", Q::Level),
        ("ana_col_wave_phase", Q::Angle),
    ],
    of_steps: false,
};
const LOST: TableForm = TableForm {
    id: "wave_lost",
    name: "f_ana_wave_lost",
    columns: &[("ana_col_body", Q::Real), ("ana_col_wave_lost", Q::Power)],
    of_steps: false,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::builtin;

    #[test]
    fn what_waves_need_of_a_material() {
        for name in ["Copper Cu-ETP", "PTFE", "Air"] {
            assert!(has_values(&builtin(name).unwrap()), "{name}");
        }
        assert!(!has_values(&builtin("Rubber").unwrap()));
    }

    #[test]
    fn only_what_loses_power_gives_heat() {
        assert!(ANTENNA.gives_heat() && WAVE_PATTERN.gives_heat() && !CONDUCTORS.gives_heat());
        assert!(!super::super::ELECTRIC.gives_heat());
    }
}
