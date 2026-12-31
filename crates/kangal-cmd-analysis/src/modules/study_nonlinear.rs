// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nonlinear Static study (docs/design/nonlinear-case.md). A part of module
//! `analysis`.

use crate::analysis::{Loading, StudyKind};
use crate::commands::analysis_studies::StudySetup;
use crate::commands::load_steps::LoadSteps;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

pub(super) fn register(r: &mut Registrar) {
    let id = "ana_case_nonlinear";
    r.command(
        Cmd::new(id)
            .on(ANA)
            .create(|_| Box::new(StudySetup::new(StudyKind::Nonlinear(Loading::USUAL)))),
    );
    r.item("tb_ana_cases", 121, id);
    let steps = "ana_load_steps";
    let create = Cmd::new(steps).on(ANA);
    r.command(create.create(|_| Box::new(LoadSteps::default())));
    r.item("tb_ana_cases", 122, steps);
    r.help(crate::help::study_nonlinear::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; English only for now.
const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_nonlinear", "Nonlinear Static", ""),
    (
        "prompt_ana_case_nonlinear",
        "Say what may happen to the part and how its loads go, then OK",
        "",
    ),
    ("map_ask_nonlinear", "What happens when it yields or bends far?", ""),
    ("ana_tree_nonlinear_solution", "States under Load.{}", ""),
    ("f_ana_yields", "Metals yield", ""),
    ("f_ana_large", "It bends or turns far", ""),
    ("f_ana_way", "Loads", ""),
    ("ana_way_up", "Rise", ""),
    ("ana_way_off", "Rise and come off", ""),
    ("ana_way_cycle", "To and fro, one cycle", ""),
    ("ana_way_steps", "By steps, each on its own", ""),
    (
        "ana_note_load_steps",
        "Load Steps has the table: each load and bolt goes its own way there",
        "",
    ),
    ("f_ana_damped", "Weak damping, to get over a snap", ""),
    ("f_ana_itself", "Bodies touch themselves", ""),
    ("f_ana_itself_friction", "Friction of a body on itself", ""),
    ("f_ana_eased", "Overlaps come little by little", ""),
    ("f_ana_puts_right", "Put elements right that get bad on the way", ""),
    ("ana_load_steps", "Load Steps", ""),
    (
        "prompt_ana_load_steps",
        "Add steps and say what changes in each: loads, bolts, and what comes and goes",
        "",
    ),
    ("err_ana_no_nonlinear", "There is no Nonlinear Static study: add one first", ""),
    ("err_ana_step_name", "The step needs a name", ""),
    ("f_ana_load_steps", "Steps, one after the other", ""),
    ("f_ana_step_name", "Name of the step", ""),
    ("f_ana_step_hours", "It lasts, h", ""),
    ("f_ana_step_kept", "States kept in it", ""),
    ("f_ana_step_items", "In this step", ""),
    ("f_ana_step_changes", "It changes in this step", ""),
    ("f_ana_step_times", "At its end, times its size", ""),
    ("f_ana_step_there", "It is there from here on", ""),
    ("f_ana_step_own_warmth", "Free of stress at a temperature of its own", ""),
    ("f_ana_step_free_at", "Free of stress at, \u{b0}C", ""),
    ("ana_step_comes", "comes", ""),
    ("ana_step_goes", "goes", ""),
    ("f_ana_step_add", "Add a Step", ""),
    ("f_ana_step_remove", "Remove the Step", ""),
    ("f_ana_step_earlier", "Move Up", ""),
    ("ana_note_nothing_to_step", "The study has no load or tightened bolt yet", ""),
    ("ana_axis_step", "Step", ""),
    ("ana_step_changes", "What changes", ""),
    ("ana_step_to", "At its end", ""),
    ("ana_step_same", "as before", ""),
    ("ana_step_given", "From other studies", ""),
    ("ana_step_moved", "Displacements", ""),
    ("f_ana_steps_done", "Steps done", ""),
    ("ana_rep_steps_all", "All {} steps are done; the largest plastic strain is {} %.", ""),
    (
        "ana_rep_steps_ended",
        "It comes no further than {} of {} steps; the largest plastic strain is {} % by then.",
        "",
    ),
    ("f_ana_times", "Largest, times the loads", ""),
    ("f_ana_states_kept", "States kept on each way", ""),
    ("f_ana_creeps", "The largest load stands: creep and relaxation", ""),
    ("f_ana_creep_hours", "It stands for, h", ""),
    ("f_ana_beyond_largest", "Go on beyond the largest load", ""),
    ("f_ana_down_to", "Until the load has fallen to, %", ""),
    ("f_ana_largest_step", "Largest movement in a step (0: automatic)", ""),
    ("f_ana_bent", "Begin a little bent, as it would buckle", ""),
    ("f_ana_bent_shape", "Buckling shape", ""),
    ("f_ana_bent_by", "Bent by at most", ""),
    ("f_ana_drawn_loaded", "Drawn as it is under its loads: find the shape before", ""),
    ("f_ana_drawn_within", "No place misses the drawn one by more than (0: automatic)", ""),
    ("f_ana_drawn_rounds", "Runs at most in each try", ""),
    ("f_ana_free_away", "Off the drawn shape before the load by at most", ""),
    ("f_ana_free_miss", "Under the loads it misses the drawn shape by", ""),
    ("ana_free_shape", "Shape before the load, from the drawn one", ""),
    ("ana_yes", "yes", ""),
    ("ana_no", "no", ""),
    ("ana_state", "State", ""),
    ("ana_path_out", "Way of the place that moves most", ""),
    ("ana_plastic_strain", "Plastic strain", ""),
    ("ana_creep_strain", "Creep strain", ""),
    ("ana_contact_pressure", "Contact pressure", ""),
    ("ana_worn_depth", "Depth worn off both faces", ""),
    ("ana_col_creep", "Creep strain, %", ""),
    ("ana_axis_hours", "Time, h", ""),
    ("f_ana_creep_most", "Largest creep strain", ""),
    ("f_ana_creep_curve", "Creep strain over the time", ""),
    ("f_ana_state_joints", "Connections in this state", ""),
    ("ana_rep_state_joints", "Connections in the last state", ""),
    ("f_ana_bolt_curve", "Tension of the bolts over the load", ""),
    ("ana_load_reached", "Load reached", ""),
    ("f_ana_load_reached", "Reached, times the loads", ""),
    ("f_ana_ended", "No further because", ""),
    ("f_ana_plastic_most", "Largest plastic strain", ""),
    ("f_ana_yielded", "Of the volume has yielded", ""),
    ("f_ana_states", "States", ""),
    ("f_ana_load_curve", "Load over the way", ""),
    ("ana_col_plastic", "Plastic strain, %", ""),
    (
        "ana_rep_carried",
        "The part carries {} times its loads; the largest plastic strain is {} %.",
        "",
    ),
    (
        "ana_rep_gives_way",
        "The part carries no more than {} times its loads; the largest plastic strain is {} % by then.",
        "",
    ),
];
