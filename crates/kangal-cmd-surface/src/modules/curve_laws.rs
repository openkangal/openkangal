// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `curve_laws`: curves driven by formulas (docs/design/curve-laws.md):
//! Knowledge Law, Points Repetition and Connect Curve.
//!
//! Law joins Tools beside Formula and, like Points Repetition and Connect
//! Curve, the WIREFRAME group of the SURFACE tab.

use crate::commands::curve_laws::{ConnectCommand, LawCommand, RepetitionCommand};
use crate::registry::{Cmd, FeatureHooks, Menu, Registrar};
use crate::workbench::{Family, WorkbenchId::PartDesign as PD};

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("know_law")
            .on(PD)
            .create(|_| Box::new(LawCommand::new()))
            .order(1247),
    );
    r.command(
        Cmd::new("gsd_repetition")
            .on(PD)
            .create(|_| Box::new(RepetitionCommand::new()))
            .order(1248),
    );
    r.command(
        Cmd::new("gsd_connect")
            .on(PD)
            .create(|_| Box::new(ConnectCommand::new()))
            .order(1249),
    );
    r.menu(Menu::Tools, 41, "know_law");
    r.item("tb_wireframe", 48, "gsd_repetition");
    r.item("tb_wireframe", 29, "gsd_connect");
    r.item("tb_wireframe", 49, "know_law");
    r.family(
        "tb_wireframe",
        Family {
            name: "fam_gsd_points",
            commands: &["gsd_repetition", "know_law"],
        },
    );
    for (kind, command) in [
        ("Law", "know_law"),
        ("PointRepetition", "gsd_repetition"),
        ("ConnectCurve", "gsd_connect"),
    ] {
        r.feature(FeatureHooks {
            kind,
            command: Some(command),
            tree_icon: command,
        });
    }
    r.help(crate::help::curve_laws::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, second language)`: English in both columns until there
/// is a translation.
const TEXT: &[(&str, &str, &str)] = &[
    ("fam_gsd_points", "Repetition and Law", "Repetition and Law"),
    ("know_law", "Law", "Law"),
    ("know_law_title", "Law Editor", "Law Editor"),
    ("gsd_repetition", "Points Repetition", "Points Repetition"),
    (
        "gsd_repetition_title",
        "Points and Planes Repetition",
        "Points and Planes Repetition",
    ),
    ("gsd_connect", "Connect Curve", "Connect Curve"),
    (
        "gsd_connect_title",
        "Connect Curve Definition",
        "Connect Curve Definition",
    ),
    ("f_law_by", "Law from", "Law from"),
    ("opt_law_formula", "Formula", "Formula"),
    ("opt_law_curves", "Two curves", "Two curves"),
    ("f_law_reference", "Reference line", "Reference line"),
    ("f_law_definition", "Definition curve", "Definition curve"),
    ("f_law_scale", "Scaling", "Scaling"),
    (
        "prompt_law_reference",
        "Select the straight line the law runs along",
        "Select the straight line the law runs along",
    ),
    (
        "prompt_law_definition",
        "Select the curve whose distance from the line is the law",
        "Select the curve whose distance from the line is the law",
    ),
    (
        "err_law_reference",
        "The reference of a law must be one straight line",
        "The reference of a law must be one straight line",
    ),
    (
        "err_law_short",
        "The definition curve does not reach along the whole reference line; it is missing at",
        "The definition curve does not reach along the whole reference line; it is missing at",
    ),
    ("f_law_formal", "Parameter t", "Parameter t"),
    ("f_law_output", "Law gives", "Law gives"),
    ("f_law_body", "Formula of t", "Formula of t"),
    ("f_rep_mode", "Repetition type", "Repetition type"),
    ("opt_rep_curve", "On curve", "On curve"),
    ("opt_rep_formula", "Formula point", "Formula point"),
    ("f_rep_count", "Instances", "Instances"),
    ("f_rep_ends", "With end points", "With end points"),
    (
        "f_rep_planes",
        "Create normal planes",
        "Create normal planes",
    ),
    ("f_rep_first", "First t", "First t"),
    ("f_rep_last", "Last t", "Last t"),
    ("f_rep_include_last", "Point at last t", "Point at last t"),
    ("f_rep_x", "X", "X"),
    ("f_rep_y", "Y", "Y"),
    ("f_rep_z", "Z", "Z"),
    ("f_gsd_law", "Law", "Law"),
    ("f_connect_curve1", "First curve", "First curve"),
    ("f_connect_point1", "First point", "First point"),
    ("f_connect_curve2", "Second curve", "Second curve"),
    ("f_connect_point2", "Second point", "Second point"),
    (
        "f_connect_continuity1",
        "First continuity",
        "First continuity",
    ),
    (
        "f_connect_continuity2",
        "Second continuity",
        "Second continuity",
    ),
    ("f_connect_tension1", "First tension", "First tension"),
    ("f_connect_tension2", "Second tension", "Second tension"),
    ("f_connect_reverse1", "Reverse first", "Reverse first"),
    ("f_connect_reverse2", "Reverse second", "Reverse second"),
    (
        "f_connect_base",
        "Base curve (optional)",
        "Base curve (optional)",
    ),
    (
        "prompt_connect_base",
        "Select a curve whose shape the connect takes (optional)",
        "Select a curve whose shape the connect takes (optional)",
    ),
    (
        "err_connect_base_corner",
        "The base curve must be smooth (no corners)",
        "The base curve must be smooth (no corners)",
    ),
    (
        "err_connect_base_short",
        "The base curve runs beside only one of the ends: it must go from one to the other",
        "The base curve runs beside only one of the ends: it must go from one to the other",
    ),
    ("f_connect_trim", "Trim elements", "Trim elements"),
    ("opt_connect_point", "Point", "Point"),
    ("opt_connect_tangency", "Tangency", "Tangency"),
    ("opt_connect_curvature", "Curvature", "Curvature"),
    (
        "prompt_law",
        "Type the formula of t",
        "Type the formula of t",
    ),
    (
        "prompt_rep_formula",
        "Type X, Y and Z as formulas of t",
        "Type X, Y and Z as formulas of t",
    ),
    (
        "prompt_gsd_law",
        "Click a law in the tree (optional)",
        "Click a law in the tree (optional)",
    ),
    (
        "err_law_empty",
        "Type the law's formula",
        "Type the law's formula",
    ),
    (
        "err_law_missing",
        "The law is missing",
        "The law is missing",
    ),
    (
        "err_law_parallel_corner",
        "A law offset needs a smooth curve (no corners)",
        "A law offset needs a smooth curve (no corners)",
    ),
    (
        "err_rep_count",
        "The number of instances is out of range",
        "The number of instances is out of range",
    ),
    (
        "err_rep_formula",
        "Type the formulas of X and Y",
        "Type the formulas of X and Y",
    ),
    (
        "err_connect_tangent",
        "A curve has no tangent at the point",
        "A curve has no tangent at the point",
    ),
    (
        "err_connect_point_off",
        "The point is not on its curve",
        "The point is not on its curve",
    ),
    (
        "err_connect_same",
        "The two curves already meet at these points",
        "The two curves already meet at these points",
    ),
];
