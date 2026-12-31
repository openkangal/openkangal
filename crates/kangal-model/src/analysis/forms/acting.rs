// SPDX-License-Identifier: AGPL-3.0-or-later
//! What drives a study, so that one in which nothing acts does not pass for good news
//! (docs/design/nothing-acts.md). A new study or load has its line here; a test asks
//! for it.

use super::{Filled, LoadForm, Settings};
use crate::analysis::kinds::{FlowHeat, StudyKind};
use crate::analysis::{Item, Load, Restraint, Study};

/// What drives a study.
pub enum Driven {
    /// Something without which it is refused, with this sentence.
    When(fn(&Study) -> bool, &'static str),
    /// The result of another study, whose largest value is looked at when it is
    /// computed.
    Fed,
    /// It has an answer or a word of its own without: the reason.
    Anyway(&'static str),
}

type Reasons = &'static [(&'static str, &'static [&'static str])];

/// Loads that do nothing when any one of these settings is 0: they are multiplied.
const MULTIPLIED: Reasons = &[("rubbing_faces", &["friction", "pressing", "speed"])];

/// Loads without a setting that makes them idle, and why.
const NEVER_IDLE: Reasons = &[
    (
        "0 is a level as any other: levels drive by their difference, and the study is asked for \
         that",
        &[
            "voltage",
            "charge",
            "piezo_electrode",
            "free_opening",
            "free_level",
            "wet_faces",
            "grain_warm_wall",
            "timed_coil",
        ],
    ),
    (
        "it says what the part or the room is made of, how it is held or how it is judged, and \
         drives nothing",
        &[
            "no_eddy_currents",
            "skin_rule",
            "metal_coat",
            "bearing_support",
            "bearing_life",
            "wave_damping",
            "board_copper",
            "board_vias",
            "board_body",
            "chosen_wall",
            "kept_place",
            "moisture_values",
            "ceramic_values",
            "drained_faces",
            "wet_ground",
            "crack_place",
            "die_outlets",
            "measured_flow",
            "end_hinge",
            "moving_faces",
            "judged_faces",
            "float_body",
            "float_opening",
            "liquid_body",
            "gate_faces",
            "grain_wall",
            "blown_surface",
            "wall_layers",
            "ground",
            "light_stop",
            "light_glass",
            "light_finish",
            "light_plane",
            "light_eye",
            "thin_layers",
            "sheet_stack",
            "stretch_held",
            "mechanism_contact",
            "mechanism_teeth",
            "mechanism_belt",
            "mixture_layers",
            "mould_gate",
            "mould_runner",
            "particle_outlet",
            "gate",
            "still_body",
            "blade_row",
            "printing_kept",
            "printing_fits",
            "printing_supports",
            "gap_standing",
            "gap_along",
            "coupled_machine",
            "keep_material",
            "room_opening",
            "room_endless",
            "room_absorber",
            "sound_microphone",
            "sounding_faces",
            "free_part",
            "wave_wall",
            "wave_material",
            "weld_toe",
            "sector_cuts",
            "gases_in",
            "current_out",
            "alternating_out",
            "plies_in_body",
            "bars_inside",
            "face_coat",
            "conductor_start",
            "conductor_end",
            "forming_die",
            "forming_mirror",
        ],
    ),
    (
        "without a current of its own it answers the others, or its circuit drives it",
        &["alternating_coil", "circuit", "machine_phase"],
    ),
    (
        "it takes or gives heat by temperatures, by a fluid or by a formula that has no 0",
        &[
            "boiling_wall",
            "cooled_wall",
            "cooling_item",
            "film_by_temperature",
            "turning_surface",
            "ice_heater",
            "shining_wall",
        ],
    ),
    (
        "it is a piece of a network, whose result looks at what flows, turns and warms",
        &[
            "net_displacer",
            "net_expander",
            "net_holes",
            "net_wheel_flow",
            "net_shaft",
            "net_motor",
            "net_controller",
            "net_open_end",
            "net_pipe",
            "net_fitting",
            "net_valve",
            "net_nozzle",
            "net_seal",
            "net_tank",
            "net_source",
            "net_heater",
            "net_exchanger",
            "net_other_fluid",
            "net_metal",
            "net_heat_path",
            "net_pump",
            "net_compressor",
            "net_turbine",
            "net_disc_room",
            "net_face",
            "net_cylinder",
            "net_four_way",
            "net_oil_pump",
            "net_flow_valve",
        ],
    ),
    (
        "it acts by being there, or its numbers begin above 0",
        &[
            "forming_blank",
            "forming_punch",
            "forming_holder",
            "forming_bead",
            "forming_cut",
            "formed_faces",
            "battery_cells",
            "bladed_disc",
            "blowing_wall",
            "board_event",
            "board_part",
            "grain_fill",
            "liquid_fill",
            "closed_room",
            "crack_blocks",
            "load_event",
            "light_in",
            "light_sky",
            "magnet",
            "moved_part",
            "moving_body",
            "moving_wall",
            "spray_nozzle",
            "wave_port",
            "wave_gap",
            "small_antenna",
        ],
    ),
];

/// Studies that have an answer without a load, or a word of their own, and why.
const ANYWAY: Reasons = &[
    (
        "what it looks for is there without a load: motions, waves, constants, shapes, a course",
        &[
            "bladed_wheel",
            "mechanism",
            "room_modes",
            "filled_part",
            "judged_sound",
            "flow_noise",
            "sound_on_body",
            "sound_through",
            "resonator",
            "wave_ports",
            "antenna",
            "wave_body",
            "wave_pattern",
            "conductors",
            "wave_pulse",
            "cables",
            "antenna_on_body",
            "cell",
            "mixture",
            "condensed",
            "blocks",
            "floating",
            "free_surface",
            "uneven_shaft",
            "light_path",
            "light_bent",
            "light_layers",
            "light_guide",
            "light_grating",
            "who_warms_whom",
            "battery_safety",
            "cell_ageing",
            "cured_corner",
            "winding",
            "electric_machine",
        ],
    ),
    (
        "without a load, or with one of 0, it is told before it runs",
        &[
            "thin_part",
            "frame",
            "nonlinear_motion",
            "flow_structure",
            "optimise_shape",
            "even_out_stress",
            "improve_shape",
            "optimise_heat_path",
            "room_sound",
            "wheel_response",
            "magnetic",
            "board_pressed",
            "squeal",
            "bulk_flow",
            "splashing",
            "lighting",
            "settling",
            "moisture",
        ],
    ),
    (
        "its result names it when nothing acts, or its good verdict asks for the value it judges",
        &[
            "electric",
            "alternating",
            "moving_field",
            "battery_pack",
            "board",
            "board_shaken",
            "printing",
            "curing",
            "network",
        ],
    ),
    (
        "what drives it begins above 0",
        &[
            "thin_blow",
            "cell_layers",
            "plain_bearing",
            "rolling_bearing",
            "flame",
            "blade_passage",
            "forming",
            "blank_estimate",
            "moulding",
            "gate_search",
            "melting",
            "cage_motor",
            "vehicle",
            "dies",
            "blown_sheet",
            "cylinder",
            "gas_cell",
            "coated",
        ],
    ),
];

/// Studies that judge the result of another one, besides those of old.
const FED: &[&str] = &[
    "crack_growth",
    "crack_case",
    "adjoint",
    "sent_sound",
    "burst",
    "creep_life",
    "weld_fatigue",
    "worst_case",
    "random_life",
    "weigh_changes",
    "load_scatter",
    "fast_warmth",
    "fast_field",
];

/// The studies that are refused when nothing acts at all.
const NEEDS: &[(&str, fn(&Study) -> bool, &str)] = &[
    (
        "wheel_strength",
        |s| speeds(s) || pushed(s),
        "nothing acts on the wheel: type the speed it turns with in its settings, or add a load",
    ),
    (
        "unbalance",
        |s| pushed(s) || s.kind.form().is_some_and(|f| f.settings.is_on("base")),
        "nothing shakes the shaft: the unbalance is 0. Type its amount or its grade",
    ),
    (
        "running_gap",
        |s| pushed(s) || of_form(s, "off"),
        "nothing moves the two sides: type the speed of the Turning Side, choose a study of heat, \
         or add a load",
    ),
    (
        "piezo",
        |s| {
            let steady = s.kind.form();
            let steady = steady.is_some_and(|f| f.settings.chosen("seeks") == "steady");
            !steady || differ(s, electrode) || pushed(s)
        },
        "nothing drives the ceramic: its electrodes all have the same voltage. Give one of them \
         another one, or add a load",
    ),
    ("cavitation", flows, NO_FLOW),
];

const NO_FLOW: &str = "nothing drives the flow: its openings all have the same pressure and \
                       nothing flows in. Give one of them another pressure, or an Inlet its amount";

fn of_form(s: &Study, id: &str) -> bool {
    let form = s.kind.form();
    form.is_some_and(|f| f.settings.asked().any(|(own, v)| own.id == id && v != 0.0))
}

fn speeds(s: &Study) -> bool {
    of_form(s, "speed")
}

/// Could `l` do something? Its size can come from a table or from another study.
fn can_act(s: &Study, l: &Item<Load>) -> bool {
    let sized = !l.rows.is_empty() || !l.over_time.is_empty() || l.varies.is_some();
    sized || s.given_to(l.id).is_some() || !l.what.is_zero()
}

/// Is there a load that does more than say where something is, a support that moves, or
/// something from another study?
fn pushed(s: &Study) -> bool {
    let places = |l: &Load| match l {
        Load::Form(f) => idle_of(f.of).is_err() && f.of.id != "closed_room",
        _ => false,
    };
    let moves = |r: &Restraint| match r {
        Restraint::Directions { values, .. } => values.iter().flatten().any(|v| *v != 0.0),
        _ => false,
    };
    !s.inputs.is_empty()
        || (s.loads.iter()).any(|l| !places(&l.what) && can_act(s, l))
        || s.restraints.iter().any(|r| moves(&r.what))
}

/// Do the levels `of` finds among the loads differ, or can they?
fn differ(s: &Study, of: fn(&Load) -> Option<f64>) -> bool {
    let mut all = s.loads.iter().filter_map(|l| Some((l, of(&l.what)?)));
    let Some((_, first)) = all.next() else {
        return false;
    };
    let sized = |l: &Item<Load>| !l.over_time.is_empty() || !l.rows.is_empty();
    all.any(|(l, v)| v != first || sized(l) || s.given_to(l.id).is_some())
}

fn electrode(l: &Load) -> Option<f64> {
    let Load::Form(f) = l else { return None };
    let driven = f.of.id == "piezo_electrode" && f.settings.chosen("state") == "voltage";
    driven.then(|| f.settings.get("voltage"))
}

/// Does something make the fluid flow: openings of unlike pressure, or any load that is
/// no opening?
fn flows(s: &Study) -> bool {
    let end = |l: &Load| match l {
        Load::OpenEnd { pressure, .. } => Some(*pressure),
        _ => None,
    };
    let other = |l: &&Item<Load>| end(&l.what).is_none() && can_act(s, l);
    !s.inputs.is_empty() || s.loads.iter().any(|l| other(&l)) || differ(s, end)
}

fn reason(all: Reasons, id: &str) -> Option<&'static str> {
    let own = all.iter().find(|(_, ids)| ids.contains(&id));
    own.map(|(why, _)| *why)
}

/// The settings that, all 0, make a load idle, or the reason why there are none; an empty
/// reason: nobody has thought of it.
fn idle_of(of: &LoadForm) -> Result<&'static [&'static str], &'static str> {
    match of.idle_without {
        [] => Err(reason(NEVER_IDLE, of.id).unwrap_or("")),
        some => Ok(some),
    }
}

impl Filled<LoadForm> {
    /// Does it do nothing as it is set? What is not asked for does not count.
    pub(in crate::analysis) fn is_idle(&self) -> bool {
        let of = |s: &Settings, ids: &[&str]| -> Vec<f64> {
            let own = s.asked().filter(|(own, _)| ids.contains(&own.id));
            own.map(|(_, v)| v).collect()
        };
        let own = of(&self.settings, self.of.idle_without);
        let times = MULTIPLIED.iter().filter(|(id, _)| *id == self.of.id);
        let mut times = times.flat_map(|(_, ids)| of(&self.settings, ids));
        !own.is_empty() && own.iter().all(|v| *v == 0.0) || times.any(|v| v == 0.0)
    }
}

impl StudyKind {
    /// What drives a study of this kind; none: nobody has thought of it.
    pub fn driven(self) -> Option<Driven> {
        const TOLD: &str = "without a load, or with one of 0, it is told before it runs";
        const THERE: &str = "motions are there without a load";
        Some(match self {
            StudyKind::Static | StudyKind::Nonlinear(_) => Driven::Anyway(TOLD),
            StudyKind::HeatSteady | StudyKind::HeatOverTime(_) => {
                Driven::Anyway("temperatures around are levels; a load of 0 is told before")
            }
            StudyKind::Frequency { .. } | StudyKind::Rotor(_) => Driven::Anyway(THERE),
            StudyKind::Drop(_) | StudyKind::Impact(_) => {
                Driven::Anyway("what falls or flies has a speed")
            }
            StudyKind::Buckling { .. } => {
                Driven::Anyway("a state without any strain is refused where it is found")
            }
            StudyKind::FlowAround(_) => {
                Driven::Anyway("a stream of 0 is only taken where warm fluid rises")
            }
            StudyKind::FlowThrough(p) if p.flow.heat == FlowHeat::None => {
                Driven::When(flows, NO_FLOW)
            }
            StudyKind::FlowThrough(_) => Driven::Anyway("its heat is a result by itself"),
            StudyKind::Combined | StudyKind::Fatigue(_) => Driven::Fed,
            StudyKind::Harmonic(_)
            | StudyKind::Random(_)
            | StudyKind::Shock(_)
            | StudyKind::MotionOverTime(_) => {
                Driven::Anyway("it lacks its table before it runs, or its result says what shakes")
            }
            StudyKind::Form(f) => {
                let id = f.of.id;
                let needs = NEEDS.iter().find(|n| n.0 == id);
                let fed = FED.contains(&id).then_some(Driven::Fed);
                let when = needs.map(|(_, acts, say)| Driven::When(*acts, *say));
                return when
                    .or(fed)
                    .or_else(|| reason(ANYWAY, id).map(Driven::Anyway));
            }
        })
    }
}

impl Study {
    /// What to do about it when nothing at all acts in this study; none: something does,
    /// or it has an answer without.
    pub fn nothing_drives(&self) -> Option<&'static str> {
        match self.kind.driven()? {
            Driven::When(acts, say) => (!acts(self)).then_some(say),
            _ => None,
        }
    }

    /// Can nothing drive a current though voltages are given: are they all the same?
    pub fn has_one_voltage(&self) -> bool {
        let level = |l: &Load| match l {
            Load::Voltage(v) => Some(*v),
            _ => None,
        };
        let mut all = self.loads.iter();
        let current = |l: &Item<Load>| {
            matches!(l.what, Load::Current { .. }) || l.what.is_form("seebeck_values")
        };
        let some = self.loads.iter().any(|l| level(&l.what).is_some());
        some && !all.any(current) && !differ(self, level)
    }
}

#[cfg(test)]
mod tests {
    use super::super::load_forms;
    use super::*;
    use std::collections::BTreeSet;

    /// The walk over all studies: each says what drives it, or why it needs nothing.
    #[test]
    fn every_study_says_what_drives_it() {
        let lost: Vec<&str> = StudyKind::all_new()
            .filter(|k| k.driven().is_none())
            .map(|k| k.form().map_or("", |f| f.of.id))
            .collect();
        assert!(lost.is_empty(), "add a line in acting.rs for {lost:?}");
        let known: BTreeSet<&str> = StudyKind::all_new()
            .filter_map(|k| Some(k.form()?.of.id))
            .collect();
        let named = (ANYWAY.iter().flat_map(|r| r.1)).chain(FED);
        let named: Vec<&str> = named.copied().chain(NEEDS.iter().map(|n| n.0)).collect();
        for id in &named {
            assert!(known.contains(id), "there is no study {id}");
        }
        let once: BTreeSet<&&str> = named.iter().collect();
        assert_eq!(once.len(), named.len(), "a study has two lines");
    }

    /// The walk over all loads: each names what makes it idle, or why nothing does.
    #[test]
    fn every_load_says_what_makes_it_idle() {
        let lost: BTreeSet<&str> = load_forms()
            .filter(|l| idle_of(l) == Err(""))
            .map(|l| l.id)
            .collect();
        assert!(lost.is_empty(), "add a line in acting.rs for {lost:?}");
        for (_, ids) in NEVER_IDLE {
            for id in *ids {
                let own = load_forms().find(|l| l.id == *id);
                let own = own.unwrap_or_else(|| panic!("there is no load {id}"));
                assert!(own.idle_without.is_empty(), "{id} has two answers");
            }
        }
        for (id, settings) in MULTIPLIED {
            let own = load_forms().find(|l| l.id == *id).unwrap();
            let has = |s: &&str| own.settings.iter().any(|o| o.id == *s);
            assert!(settings.iter().all(has));
        }
    }

    #[test]
    fn a_load_is_idle_by_what_it_is_asked_for() {
        let of = |id: &str| Filled::usual(load_forms().find(|l| l.id == id).unwrap());
        let rubbing = of("rubbing_faces");
        assert!(!rubbing.is_idle());
        assert!(rubbing.with("pressing", 0.0).unwrap().is_idle());
        assert!(rubbing.with("speed", 0.0).unwrap().is_idle());
        // The grade is not asked for while an amount is given.
        let mass = of("unbalance_mass");
        assert!(!mass.is_idle() && mass.with("amount", 0.0).unwrap().is_idle());
        let graded = mass
            .with("amount", 0.0)
            .unwrap()
            .with("given", 1.0)
            .unwrap();
        assert!(!graded.is_idle() && graded.with("grade", 0.0).unwrap().is_idle());
    }
}
