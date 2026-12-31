// SPDX-License-Identifier: AGPL-3.0-or-later
//! Alternating Field study: currents at a frequency, those they drive in
//! metal, and the heat of both (docs/design/electro.md).

use super::circuit::{self, CIRCUIT, CIRCUIT_ID, TURNED};
use super::room::{self, choice, number};
use super::{ChartForm, FieldForm, FieldId, LoadForm, Moves, Setting, Settings, StudyForm, Symbol};
use super::{TableForm, Takes, Watched, PLAIN};
use crate::analysis::conditions::Load;
use crate::analysis::gives::{told, Gives};
use crate::analysis::graph::{Feed, FeedChoice, TEMPERATURE};
use crate::analysis::kinds::{gives_temperature, Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::material::Material;
use crate::units::Quantity as Q;
use kangal_matdata::{Family as Of, Needs, StudyKind as Needing, ROOM_TEMPERATURE};

const ID: &str = "alternating";
const COIL_ID: &str = "alternating_coil";
const IN_ID: &str = "alternating_in";
const OUT_ID: &str = "alternating_out";
const STILL_ID: &str = "no_eddy_currents";
const SKIN_ID: &str = "skin_rule";
const COAT_ID: &str = "metal_coat";
/// A.
const HIGHEST: f64 = 1e8;

fn is_wound(s: &Settings) -> bool {
    s.chosen("way") == "wound"
}

fn is_told(s: &Settings) -> bool {
    is_wound(s) && s.chosen("wire") == "round"
}

fn is_core(s: &Settings) -> bool {
    s.chosen("made_of") == "core"
}

fn is_square(s: &Settings) -> bool {
    s.chosen("shape") == "square"
}

fn is_over(s: &Settings) -> bool {
    !is_square(s) && s.is_on("over")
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

/// Degrees by which a current runs ahead.
const AHEAD: Setting = number("ahead", "f_ana_ahead", Q::Real, [0.0, -360.0, 360.0]);

static COIL: LoadForm = LoadForm {
    id: COIL_ID,
    base: "Alternating Coil",
    command: "ana_alternating_coil",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "current",
            "f_ana_coil_effective",
            Q::Current,
            [1.0, 0.0, HIGHEST],
        ),
        AHEAD,
        choice(
            "way",
            "f_ana_coil_way",
            &["wound", "solid"],
            &["ana_coil_wound", "ana_coil_solid"],
        ),
        Setting {
            when: is_wound,
            ..number("turns", "f_ana_coil_turns", Q::Real, [100.0, 1.0, 1e6])
        },
        Setting {
            // Of a wire that is told it follows from the turns.
            when: |s| is_wound(s) && !is_told(s),
            ..number("filled", "f_ana_coil_filled", Q::Real, [0.6, 0.01, 1.0])
        },
        Setting {
            when: is_wound,
            ..choice(
                "wire",
                "f_ana_coil_wire",
                &["thin", "round"],
                &["ana_coil_wire_thin", "ana_coil_wire_round"],
            )
        },
        Setting {
            when: is_told,
            ..number(
                "diameter",
                "f_ana_coil_diameter",
                Q::Length,
                [0.5, 1e-3, 50.0],
            )
        },
        count("strands", "f_ana_coil_strands", [1, 1, 100_000], is_told),
        // With one the alternating currents are small ones on top of it.
        number(
            "steady",
            "f_ana_coil_steady",
            Q::Current,
            [0.0, -HIGHEST, HIGHEST],
        ),
        TURNED,
    ],
    // A solid ring without a current of its own still answers the others.
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_alternating_case",
};

static CURRENT_IN: LoadForm = LoadForm {
    id: IN_ID,
    base: "Alternating Current In",
    command: "ana_alternating_in",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "current",
            "f_ana_current_effective",
            Q::Current,
            [1.0, 0.0, HIGHEST],
        ),
        AHEAD,
    ],
    idle_without: &["current"],
    symbol: Symbol::Into,
    no_study: "err_ana_no_alternating_case",
};

static CURRENT_OUT: LoadForm = LoadForm {
    id: OUT_ID,
    base: "Alternating Current Out",
    command: "ana_alternating_out",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_alternating_case",
};

pub(super) static STILL: LoadForm = LoadForm {
    id: STILL_ID,
    base: "No Eddy Currents",
    command: "ana_no_eddy",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "made_of",
            "f_ana_still_made_of",
            &["sheets", "nothing", "core"],
            &["ana_still_sheets", "ana_still_nothing", "ana_still_core"],
        ),
        Setting {
            when: |s| s.chosen("made_of") == "sheets",
            ..number(
                "thickness",
                "f_ana_still_thickness",
                Q::Length,
                [0.35, 1e-3, 10.0],
            )
        },
        Setting {
            when: is_core,
            ..number(
                "core_loss",
                "f_ana_core_loss",
                Q::HeatDensity,
                [0.4, 0.0, 1e4],
            )
        },
        Setting {
            when: is_core,
            ..number(
                "of_frequency",
                "f_ana_core_of_frequency",
                Q::Real,
                [1.5, 0.5, 3.0],
            )
        },
        Setting {
            when: is_core,
            ..number("of_flux", "f_ana_core_of_flux", Q::Real, [2.5, 1.0, 4.0])
        },
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_alternating_case",
};

static SKIN_RULE: LoadForm = LoadForm {
    id: SKIN_ID,
    base: "Metal by Its Skin",
    command: "ana_skin_rule",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_alternating_case",
};

static COAT: LoadForm = LoadForm {
    id: COAT_ID,
    base: "Thin Metal Coat",
    command: "ana_metal_coat",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "thickness",
            "f_ana_coat_thickness",
            Q::Length,
            [0.035, 1e-6, 10.0],
        ),
        // MS/m, that of copper.
        number(
            "conductivity",
            "f_ana_coat_conductivity",
            Q::Real,
            [58.0, 1e-3, 100.0],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_alternating_case",
};

const fn directed(id: &'static str, name: &'static str, quantity: Q) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size: true,
        is_directed: true,
        small_is_bad: false,
    }
}

static FLUX: FieldForm = directed("swinging_flux", "ana_field_flux", Q::FluxDensity);
static CURRENT: FieldForm = directed("swinging_current", "ana_field_current", Q::CurrentDensity);
static HEAT: FieldForm = FieldForm {
    is_directed: false,
    ..directed("eddy_heat", "ana_field_eddy_heat", Q::HeatDensity)
};

/// A metal could be iron, and it conducts: it has to say how much of both.
fn has_values(m: &Material) -> bool {
    let data = m.full_data();
    data.family != Of::Metal
        || (data.magnetization_at(ROOM_TEMPERATURE).is_ok()
            || data.permeability_at(ROOM_TEMPERATURE).is_ok())
            && data.resistivity_at(ROOM_TEMPERATURE).is_ok()
}

fn is_own(l: &Load) -> bool {
    let own = [
        COIL_ID, IN_ID, OUT_ID, STILL_ID, CIRCUIT_ID, SKIN_ID, COAT_ID,
    ];
    own.iter().any(|id| l.is_form(id))
}

const fn over_frequency(id: &'static str, name: &'static str, y: (&'static str, Q)) -> ChartForm {
    ChartForm {
        id,
        name,
        x: ("ana_col_frequency", Q::Frequency),
        y,
        logarithmic: [true, false],
    }
}

pub static ALTERNATING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Alternating Field",
        family: Family::Electric,
        question: "map_ask_alternating",
        command: "ana_case_alternating",
        prompt: "prompt_ana_case_alternating",
        basis: Basis::Own,
        loads: Some(is_own),
        needs_load: Some((
            |l| l.is_form(COIL_ID) || l.is_form(IN_ID),
            "ana_missing_alternating",
        )),
        has_values,
        needing: |_| Some(Needs::of(Needing::Alternating)),
        feeds: &[Feed {
            what: TEMPERATURE,
            name: "ana_feed_warm_bodies",
            row: "f_ana_feed_warm_bodies",
            needed: None,
            from: |s| gives_temperature(s.kind),
            same_mesh: false,
            adds_up: false,
            choice: FeedChoice::Moment,
        }],
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "loss")),
            SensorKind::Form(Watched::new(ID, "strongest")),
            SensorKind::Form(Watched::new(ID, "resistance")),
            SensorKind::Form(Watched::new(ID, "inductance")),
            SensorKind::Form(Watched::new(ID, "pull")),
            SensorKind::Form(Watched::new(ID, "skin_ratio")),
        ],
        first_sensors: 2,
        refines: true,
        ..PLAIN
    },
    settings: &[
        number(
            "frequency",
            "f_ana_alternating_frequency",
            Q::Frequency,
            [50.0, 1e-3, 1e9],
        ),
        choice(
            "shape",
            "f_ana_alternating_shape",
            &["sine", "square"],
            &["ana_shape_sine", "ana_shape_square"],
        ),
        Setting {
            when: is_square,
            ..number("edge", "f_ana_alternating_edge", Q::Real, [0.02, 1e-3, 0.5])
        },
        Setting {
            id: "over",
            key: "f_ana_alternating_over",
            takes: Takes::Switch(false),
            when: |s| !is_square(s),
        },
        Setting {
            when: is_over,
            ..number(
                "from",
                "f_ana_alternating_from",
                Q::Frequency,
                [50.0, 1e-3, 1e9],
            )
        },
        Setting {
            when: is_over,
            ..number(
                "to",
                "f_ana_alternating_to",
                Q::Frequency,
                [100_000.0, 1e-3, 1e9],
            )
        },
        count("points", "f_ana_alternating_points", [12, 2, 200], is_over),
        number(
            "permeability",
            "f_ana_room_permeability",
            Q::Real,
            [1.0, 1.0, 1e6],
        ),
        room::SIZE,
        room::CUT_X,
        room::CUT_Y,
        room::CUT_Z,
        room::flat(&["ana_flux_along", "ana_flux_across"]),
        room::outside(&["ana_field_open", "ana_room_shielded", "ana_room_iron"]),
    ],
    list: None,
    joints: false,
    loads: &[
        &COIL,
        &CURRENT_IN,
        &CURRENT_OUT,
        &STILL,
        &CIRCUIT,
        &SKIN_RULE,
        &COAT,
    ],
    fields: &[&FLUX, &CURRENT, &HEAT],
    tables: &[
        TableForm {
            id: "windings",
            name: "f_ana_winding_table",
            columns: &[
                ("ana_col_winding", Q::Real),
                ("ana_col_effective", Q::Current),
                ("ana_col_ahead", Q::Real),
                ("ana_col_resistance", Q::Resistance),
                ("ana_col_steady_resistance", Q::Resistance),
                ("ana_col_inductance", Q::Inductance),
            ],
            of_steps: false,
        },
        circuit::TABLE,
        TableForm {
            id: "waves",
            name: "f_ana_waves_table",
            columns: &[
                ("ana_col_wave_from", Q::Frequency),
                ("ana_col_wave_to", Q::Frequency),
                ("ana_col_loss", Q::Power),
                ("ana_col_skin_ratio", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "over_frequency",
            name: "f_ana_over_frequency_table",
            columns: &[
                ("ana_col_frequency", Q::Frequency),
                ("ana_col_winding", Q::Real),
                ("ana_col_resistance", Q::Resistance),
                ("ana_col_inductance", Q::Inductance),
                ("ana_col_loss_of_all", Q::Power),
                ("ana_col_skin_ratio", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "impedances",
            name: "f_ana_impedance_table",
            columns: &[
                ("ana_col_from", Q::Real),
                ("ana_col_to", Q::Real),
                ("ana_col_resistance", Q::Resistance),
                ("ana_col_reactance", Q::Resistance),
            ],
            of_steps: false,
        },
        TableForm {
            id: "impedances_over",
            name: "f_ana_impedance_over_table",
            columns: &[
                ("ana_col_frequency", Q::Frequency),
                ("ana_col_from", Q::Real),
                ("ana_col_to", Q::Real),
                ("ana_col_resistance", Q::Resistance),
                ("ana_col_reactance", Q::Resistance),
            ],
            of_steps: false,
        },
        TableForm {
            id: "heat_in_bodies",
            name: "f_ana_eddy_table",
            columns: &[
                ("ana_col_body", Q::Real),
                ("ana_col_peak_flux", Q::FluxDensity),
                ("ana_col_loss", Q::Power),
                ("ana_col_skin", Q::Length),
                ("ana_col_skin_elements", Q::Length),
                ("ana_col_skin_ratio", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "forces",
            name: "f_ana_mean_force_table",
            columns: &[
                ("ana_col_body", Q::Real),
                ("ana_col_force_x", Q::Force),
                ("ana_col_force_y", Q::Force),
                ("ana_col_force_z", Q::Force),
                ("ana_col_torque_x", Q::Moment),
                ("ana_col_torque_y", Q::Moment),
                ("ana_col_torque_z", Q::Moment),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        over_frequency(
            "resistance_over",
            "f_ana_resistance_chart",
            ("ana_col_resistance", Q::Resistance),
        ),
        over_frequency(
            "inductance_over",
            "f_ana_inductance_chart",
            ("ana_col_inductance", Q::Inductance),
        ),
        over_frequency(
            "heat_over",
            "f_ana_eddy_heat_chart",
            ("ana_col_loss", Q::Power),
        ),
    ],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "loss",
            "ana_alternating_loss",
            "Heat of the Field",
            Q::Power,
        ),
        told(
            "strongest",
            "ana_alternating_strongest",
            "Peak Flux Density",
            Q::FluxDensity,
        ),
        told(
            "resistance",
            "ana_alternating_resistance",
            "Resistance",
            Q::Resistance,
        ),
        told(
            "resistance_ratio",
            "ana_alternating_ratio",
            "Resistance over the Steady One",
            Q::Real,
        ),
        told(
            "inductance",
            "ana_magnetic_inductance",
            "Inductance",
            Q::Inductance,
        ),
        told(
            "pull",
            "ana_alternating_pull",
            "Largest Mean Pull",
            Q::Force,
        ),
        told(
            "skin_ratio",
            "ana_alternating_skin_ratio",
            "Elements over the Skin",
            Q::Real,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&FLUX)),
        Shown::Form(FieldId(&CURRENT)),
        Shown::Form(FieldId(&HEAT)),
    ],
    step: Some(("ana_alternating_angle", Q::Real)),
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;
    use crate::material::builtin;

    #[test]
    fn a_metal_says_how_it_conducts_too() {
        for name in ["Copper Cu-ETP", "Electrical steel M270-35A", "PTFE"] {
            assert!(has_values(&builtin(name).unwrap()), "{name}");
        }
        assert!(!has_values(&builtin("Steel C45").unwrap()));
    }

    #[test]
    fn chopped_currents_have_edges_and_no_curves() {
        let asks = |f: &Filled<StudyForm>, id: &str| f.settings.asked().any(|(s, _)| s.id == id);
        let usual = Filled::usual(&ALTERNATING);
        assert!(asks(&usual, "over") && !asks(&usual, "edge"));
        let over = usual.with("over", 1.0).unwrap();
        assert!(asks(&over, "points"));
        let square = over.with("shape", 1.0).unwrap();
        assert!(asks(&square, "edge") && !asks(&square, "over") && !asks(&square, "points"));
    }

    #[test]
    fn a_solid_ring_has_no_turns() {
        let usual = Filled::usual(&COIL);
        let turns = COIL.settings.iter().find(|s| s.id == "turns").unwrap();
        assert!((turns.when)(&usual.settings));
        assert!(!(turns.when)(&usual.with("way", 1.0).unwrap().settings));
    }

    #[test]
    fn a_wire_that_is_told_says_how_much_of_the_coil_is_metal() {
        let asks = |f: &Filled<LoadForm>, id: &str| f.settings.asked().any(|(s, _)| s.id == id);
        let usual = Filled::usual(&COIL);
        assert!(asks(&usual, "filled") && !asks(&usual, "diameter"));
        let round = usual.with("wire", 1.0).unwrap();
        assert!(!asks(&round, "filled") && asks(&round, "strands"));
        let ring = round.with("way", 1.0).unwrap();
        assert!(!asks(&ring, "wire") && !asks(&ring, "diameter"));
    }
}
