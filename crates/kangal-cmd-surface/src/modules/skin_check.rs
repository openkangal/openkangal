// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks of finished skins (docs/design/judge-skins.md), in the family of
//! the analyses, and what draws kept checks while no dialog is open.

use crate::commands::skin_check::{standing, SkinCheckCommand};
use crate::doc::FeatureKind;
use crate::registry::{Cmd, Factory, Registrar, StandingHooks};
use crate::surface_check::CheckKind;
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    let checks: [(&'static str, Factory); 5] = [
        ("gsd_distance_analysis", |_| {
            Box::new(SkinCheckCommand::new(CheckKind::Distance))
        }),
        ("gsd_light_lines", |_| {
            Box::new(SkinCheckCommand::new(CheckKind::Light))
        }),
        ("gsd_section_combs", |_| {
            Box::new(SkinCheckCommand::new(CheckKind::Cuts))
        }),
        ("gsd_skin_checklist", |_| {
            Box::new(SkinCheckCommand::new(CheckKind::List))
        }),
        ("gsd_height_lines", |_| {
            Box::new(SkinCheckCommand::new(CheckKind::Heights))
        }),
    ];
    for (k, (id, factory)) in checks.into_iter().enumerate() {
        r.command(Cmd::new(id).on(PD).create(factory).order(1250));
        r.item("tb_gsd_analysis", 40 + 10 * k as u32, id);
    }
    r.standing(StandingHooks {
        kind: "SurfaceCheck",
        shown: |kind| matches!(kind, FeatureKind::SurfaceCheck(x) if x.shown),
        draw: standing,
    });
    r.help(crate::help::skin_check::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, second language)`.
const TEXT: &[(&str, &str, &str)] = &[
    (
        "gsd_distance_analysis",
        "Distance Analysis",
        "Distance Analysis",
    ),
    ("gsd_light_lines", "Light Lines", "Light Lines"),
    ("gsd_section_combs", "Section Combs", "Section Combs"),
    ("gsd_skin_checklist", "Skin Checklist", "Skin Checklist"),
    ("gsd_height_lines", "Height Lines", "Height Lines"),
    (
        "err_sk_too_many_lines",
        "Over 500 lines: type a larger Spacing",
        "Over 500 lines: type a larger Spacing",
    ),
    ("f_sk_against", "Compared with", "Compared with"),
    ("f_sk_way", "Direction", "Direction"),
    ("f_sk_lamp", "Lamp through", "Lamp through"),
    ("f_sk_eye", "Eye", "Eye"),
    (
        "prompt_sk_elements",
        "Select the surfaces or bodies to look at (a second click takes one out)",
        "Select the surfaces or bodies to look at (a second click takes one out)",
    ),
    (
        "prompt_sk_against",
        "Select the surfaces or bodies to measure from (a second click takes one out)",
        "Select the surfaces or bodies to measure from (a second click takes one out)",
    ),
    (
        "prompt_sk_way",
        "Select a plane, a planar face or a line: the light, the lamps, the normal of the cuts or the way up",
        "Select a plane, a planar face or a line: the light, the lamps, the normal of the cuts or the way up",
    ),
    (
        "prompt_sk_lamp",
        "Select a point the middle lamp goes through (above the surfaces when empty)",
        "Select a point the middle lamp goes through (above the surfaces when empty)",
    ),
    (
        "prompt_sk_eye",
        "Select the point it is looked at from (high above the surfaces when empty)",
        "Select the point it is looked at from (high above the surfaces when empty)",
    ),
    (
        "err_sk_against_empty",
        "Select what the surfaces are compared with",
        "Select what the surfaces are compared with",
    ),
    (
        "err_sk_distance",
        "The distance to these elements cannot be measured: they are no sound surface or body",
        "The distance to these elements cannot be measured: they are no sound surface or body",
    ),
    ("f_sk_allowed", "Distance allowed", "Distance allowed"),
    ("f_sk_reach", "Farthest that counts", "Farthest that counts"),
    ("f_sk_both_ways", "From both sides", "From both sides"),
    (
        "f_sk_spikes",
        "Spikes, times the distance (0: none)",
        "Spikes, times the distance (0: none)",
    ),
    ("f_sk_light", "Lines", "Lines"),
    (
        "opt_judge_isophotes",
        "Same angle to the light",
        "Same angle to the light",
    ),
    (
        "opt_judge_highlight",
        "Straight lamps over the surface",
        "Straight lamps over the surface",
    ),
    (
        "opt_judge_reflection",
        "Straight lamps mirrored",
        "Straight lamps mirrored",
    ),
    ("f_sk_step_angle", "Every", "Every"),
    ("f_sk_spacing", "Spacing", "Spacing"),
    ("f_sk_count", "Number", "Number"),
    ("f_sk_offset", "Offset", "Offset"),
    (
        "f_sk_bend_scale",
        "Tooth for a curvature of 1/mm (mm)",
        "Tooth for a curvature of 1/mm (mm)",
    ),
    ("f_sk_refused", "Not read", "Not read"),
    (
        "f_sk_least",
        "Smallest distance, with its side",
        "Smallest distance, with its side",
    ),
    (
        "f_sk_most",
        "Largest distance, with its side",
        "Largest distance, with its side",
    ),
    ("f_sk_largest", "Largest found", "Largest found"),
    ("f_sk_bound", "Nowhere above", "Nowhere above"),
    (
        "f_sk_beyond",
        "Area without a value (%)",
        "Area without a value (%)",
    ),
    ("f_sk_verdict", "Result", "Result"),
    ("sk_passed", "Passed", "Passed"),
    ("sk_failed", "Failed", "Failed"),
    (
        "sk_unread",
        "Not proven everywhere",
        "Not proven everywhere",
    ),
    ("f_sk_light_lines", "Lines seen", "Lines seen"),
    ("f_sk_cuts", "Cuts that meet it", "Cuts that meet it"),
    (
        "f_sk_unread",
        "Places that could not be read",
        "Places that could not be read",
    ),
    ("f_sk_fault", "Fault shown", "Fault shown"),
    ("f_sk_gap", "Gap at joints", "Gap at joints"),
    ("f_sk_gap_limit", "At most", "At most"),
    ("f_sk_gap_worst", "Worst", "Worst"),
    ("f_sk_gap_faults", "Faults", "Faults"),
    ("f_sk_angle", "Angle at joints", "Angle at joints"),
    ("f_sk_angle_limit", "At most", "At most"),
    ("f_sk_angle_worst", "Worst", "Worst"),
    ("f_sk_angle_faults", "Faults", "Faults"),
    (
        "f_sk_jump",
        "Jump of curvature at joints",
        "Jump of curvature at joints",
    ),
    ("f_sk_jump_limit", "At most (%)", "At most (%)"),
    ("f_sk_jump_worst", "Worst (%)", "Worst (%)"),
    ("f_sk_jump_faults", "Faults", "Faults"),
    ("f_sk_open", "Open edges", "Open edges"),
    ("f_sk_open_limit", "At most", "At most"),
    ("f_sk_open_worst", "Worst", "Worst"),
    ("f_sk_open_faults", "Faults", "Faults"),
    ("f_sk_short", "Short edges", "Short edges"),
    ("f_sk_short_limit", "At least", "At least"),
    ("f_sk_short_worst", "Worst", "Worst"),
    ("f_sk_short_faults", "Faults", "Faults"),
    ("f_sk_narrow", "Narrow faces", "Narrow faces"),
    ("f_sk_narrow_limit", "At least", "At least"),
    ("f_sk_narrow_worst", "Worst", "Worst"),
    ("f_sk_narrow_faults", "Faults", "Faults"),
    ("f_sk_radius", "Least radius", "Least radius"),
    ("f_sk_radius_limit", "At least", "At least"),
    ("f_sk_radius_worst", "Worst", "Worst"),
    ("f_sk_radius_faults", "Faults", "Faults"),
    (
        "f_sk_lines",
        "Inner lines of a patch",
        "Inner lines of a patch",
    ),
    ("f_sk_lines_limit", "At most", "At most"),
    ("f_sk_lines_worst", "Worst", "Worst"),
    ("f_sk_lines_faults", "Faults", "Faults"),
    ("f_sk_degree", "Degree of a patch", "Degree of a patch"),
    ("f_sk_degree_limit", "At most", "At most"),
    ("f_sk_degree_worst", "Worst", "Worst"),
    ("f_sk_degree_faults", "Faults", "Faults"),
];
