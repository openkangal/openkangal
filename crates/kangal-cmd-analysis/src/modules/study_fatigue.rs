// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fatigue study (docs/design/study-kinds.md, "Fatigue"). A part of module
//! `analysis`.

use crate::analysis::{Filled, Load, LoadForm, Repeating, StudyKind, JUDGED_FACES, LOAD_EVENT};
use crate::command::Command;
use crate::commands::analysis_studies::StudySetup;
use crate::commands::analysis_supports::OnFaces;
use crate::commands::analysis_values::What;
use crate::registry::{Cmd, Group, Place, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

fn load(form: &'static LoadForm) -> Box<dyn Command> {
    Box::new(OnFaces::new(What::Load(Load::Form(Filled::usual(form)))))
}

pub(super) fn register(r: &mut Registrar, tab: &'static str) {
    r.command(
        Cmd::new("ana_case_fatigue")
            .on(ANA)
            .create(|_| Box::new(StudySetup::new(StudyKind::Fatigue(Repeating::USUAL)))),
    );
    r.command(
        Cmd::new("ana_load_event")
            .on(ANA)
            .create(|_| load(&LOAD_EVENT)),
    );
    r.command(
        Cmd::new("ana_judged_faces")
            .on(ANA)
            .create(|_| load(&JUDGED_FACES)),
    );
    r.item("tb_ana_cases", 130, "ana_case_fatigue");
    r.group(Group {
        name: "tb_ana_fatigue",
        place: Place::Ribbon(ANA, tab),
        order: 57,
        large: &["ana_load_event"],
        small: &["ana_judged_faces"],
    });
    r.item("tb_ana_fatigue", 10, "ana_load_event");
    r.item("tb_ana_fatigue", 20, "ana_judged_faces");
    r.help(crate::help::study_fatigue::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; English only for now.
const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_fatigue", "Fatigue", ""),
    ("prompt_ana_case_fatigue", "Choose the case whose loads come and go, then OK", ""),
    ("ana_tree_fatigue_solution", "Life.{}", ""),
    ("f_ana_feed_stresses", "Stresses from", ""),
    ("ana_missing_stresses", "no static or combined case is chosen whose loads come and go", ""),
    ("f_ana_load_comes", "The loads go", ""),
    ("ana_comes_zero", "From nothing to full and back", ""),
    ("ana_comes_reversed", "To the opposite and back", ""),
    ("ana_comes_ratio", "Between full and a part of it", ""),
    ("ana_comes_levels", "Load spectrum: cycles of many sizes", ""),
    ("ana_comes_history", "Load history from a table", ""),
    ("ana_comes_between", "To a second case and back", ""),
    ("ana_comes_events", "As load events, each so many times", ""),
    ("tb_ana_fatigue", "FATIGUE", ""),
    ("ana_load_event", "Load Event", ""),
    ("f_ana_event_times", "Comes in one repeat, times", ""),
    ("f_ana_event_rows", "Its states one after the other: times the first, the second, the third and the fourth case", ""),
    ("ana_axis_event_state", "State", ""),
    ("err_ana_no_events", "No Fatigue study has loads that come as load events: set one to it first", ""),
    ("ana_judged_faces", "Judged Faces", ""),
    ("f_ana_judged_how", "The verdict goes", ""),
    ("ana_judged_only", "By these faces only", ""),
    ("ana_judged_without", "By all but these faces", ""),
    ("f_ana_judged_around", "Places this near to them too (0: only on them)", ""),
    ("err_ana_no_fatigue", "The analysis has no Fatigue study: make one first", ""),
    ("f_ana_events_meet", "Between events", ""),
    ("ana_meet_worst", "The worst order: the top of one after the bottom of another", ""),
    ("ana_meet_never", "They do not meet: each by itself", ""),
    ("ana_meet_order", "In the order they stand", ""),
    ("f_ana_history_clean", "Leave out turns smaller than, % of its range", ""),
    ("f_ana_notch", "At sharp notches counts", ""),
    ("ana_notch_peak", "The peak at the skin", ""),
    ("ana_notch_line", "The mean over a way below the skin", ""),
    ("ana_notch_point", "The stress at a depth below the skin", ""),
    ("f_ana_notch_length", "Length of the material (0: by its data)", ""),
    ("ana_feed_third", "Third case", ""),
    ("f_ana_feed_third", "Third case", ""),
    ("ana_feed_fourth", "Fourth case", ""),
    ("f_ana_feed_fourth", "Fourth case", ""),
    ("ana_feed_second", "Second case", ""),
    ("f_ana_feed_second", "Second case", ""),
    ("ana_feed_constant", "Always there", ""),
    ("f_ana_feed_constant", "Always there (tightened bolts, weight)", ""),
    ("f_ana_table_levels", "Times the loads and cycles per repeat, in pairs", ""),
    ("f_ana_table_history", "Moment and times the loads, in pairs", ""),
    ("ana_axis_cycles", "Cycles at least so large", ""),
    ("err_ana_table_levels", "Type the size of the cycles and how many there are, in pairs, all above zero: 1 10; 0.5 1000", ""),
    ("f_ana_finish", "Surface", ""),
    ("ana_finish_polished", "Polished, like the test bars", ""),
    ("ana_finish_ground", "Ground", ""),
    ("ana_finish_machined", "Machined or cold drawn", ""),
    ("ana_finish_rolled", "Hot rolled", ""),
    ("ana_finish_forged", "Forged", ""),
    ("ana_finish_rough", "By its roughness Rz", ""),
    ("f_ana_rough_depth", "Roughness Rz, \u{b5}m", ""),
    ("f_ana_bent_size", "Diameter or thickness that bends (0: small)", ""),
    ("f_ana_reached", "Parts that reach the life", ""),
    ("ana_reached_half", "Half of them, the middle of the tests", ""),
    ("ana_reached_90", "90 %", ""),
    ("ana_reached_95", "95 %", ""),
    ("ana_reached_99", "99 %", ""),
    ("ana_reached_999", "99.9 %", ""),
    ("ana_reached_9999", "99.99 %", ""),
    ("f_ana_own_factor", "Own factor on the endurance limit (treatment, corrosion; 1: none)", ""),
    ("f_ana_counts", "Stress that counts", ""),
    ("ana_counts_proposed", "By the material and the loads", ""),
    ("ana_counts_von_mises", "Von Mises with a sign (ductile, fixed directions)", ""),
    ("ana_counts_pull", "Largest principal (brittle, fixed directions)", ""),
    ("ana_counts_direction", "Along a direction", ""),
    ("ana_counts_plane_pull", "Pull on the worst plane (brittle, turning directions)", ""),
    ("ana_counts_plane_shear", "Shear on the worst plane (ductile, turning directions)", ""),
    ("f_ana_counts_x", "Direction, X", ""),
    ("f_ana_counts_y", "Direction, Y", ""),
    ("f_ana_counts_z", "Direction, Z", ""),
    ("f_ana_counts_share", "Share of the pull across the plane", ""),
    ("f_ana_mean_rule", "Mean stress", ""),
    ("f_ana_strain_mean", "Mean stress", ""),
    ("ana_mean_proposed", "By the data of the material", ""),
    ("ana_mean_ignored", "Does not count", ""),
    ("ana_mean_goodman", "Goodman: line to the tensile strength", ""),
    ("ana_mean_soderberg", "Soderberg: line to the yield strength", ""),
    ("ana_mean_gerber", "Gerber: parabola to the tensile strength", ""),
    ("ana_mean_swt", "Smith, Watson and Topper: by the largest stress", ""),
    ("ana_mean_walker", "Walker, with an exponent", ""),
    ("ana_mean_sensitivity", "By a mean stress sensitivity", ""),
    ("ana_mean_morrow", "Morrow: lowers the fatigue strength", ""),
    ("f_ana_mean_number", "Exponent or sensitivity", ""),
    ("f_ana_below_curve", "Below the last point of the curve", ""),
    ("ana_below_curve", "As the curve says", ""),
    ("ana_below_none", "No damage", ""),
    ("ana_below_same", "The last slope goes on", ""),
    ("ana_below_flatter", "A flatter slope goes on (Haibach)", ""),
    ("f_ana_reserve", "Safety factor on", ""),
    ("ana_reserve_loads", "The loads as a whole", ""),
    ("ana_reserve_amplitude", "The amplitude alone", ""),
    ("ana_life_turn", "Turning of the largest pull", ""),
    ("f_ana_life_turns", "The largest pull turns by up to", ""),
    ("f_ana_worst_temperature", "Temperature there", ""),
    ("f_ana_life_over_load", "Life at the worst place over the loads", ""),
    ("f_ana_counted_cycles", "Cycles at the worst place", ""),
    ("ana_col_range", "Stress range", ""),
    ("ana_col_cycle_mean", "Mean stress", ""),
    ("ana_col_per_repeat", "Cycles per repeat", ""),
    ("ana_col_damage_share", "Share of the damage, %", ""),
    ("f_ana_load_ratio", "Lowest over highest load", ""),
    ("f_ana_wanted_life", "Repeats wanted", ""),
    ("f_ana_by_strain", "By local strains (few repeats)", ""),
    ("ana_fatigue_safety", "Fatigue safety factor", ""),
    ("ana_life", "Life, repeats", ""),
    ("ana_damage", "Damage", ""),
    ("ana_life_endless", "endless", ""),
    ("f_ana_worst_at", "Worst place", ""),
    ("f_ana_life_between", "Life with the error of the stresses", ""),
    ("ana_note_life_holds", "The part stands the wanted repeats", ""),
    ("ana_note_life_fails", "The part does not stand the wanted repeats", ""),
    ("ana_note_life_uncertain", "The error of the stresses decides whether the part holds: make the mesh finer at the worst place", ""),
    ("ana_rep_life_holds", "The part stands {} repeats; the loads could be {} times as large.", ""),
    ("ana_rep_life_fails", "The part does not stand {} repeats; it would with {} times the loads.", ""),
    ("ana_rep_life_holds_swing", "The part stands {} repeats; the amplitude of the loads could be {} times as large with the same mean.", ""),
    ("ana_rep_life_fails_swing", "The part does not stand {} repeats; it would with {} times the amplitude and the same mean.", ""),
    ("ana_rep_life_uncertain", "Whether the part stands {} repeats depends on the error of the stresses: make the mesh finer at the worst place. Safety factor: {}.", ""),
];
