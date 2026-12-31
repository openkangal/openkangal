// SPDX-License-Identifier: AGPL-3.0-or-later
//! Form Finding beside Fill in the SURFACES group
//! (docs/design/form-finding.md); a part of module `gsd_surfaces`.

use crate::commands::gsd_surface::{SurfaceCommand, SurfaceTool};
use crate::registry::{Cmd, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

const ID: &str = "gsd_form_finding";

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(ID)
            .on(PD)
            .create(|_| Box::new(SurfaceCommand::new(SurfaceTool::FormFinding)))
            .order(1244),
    );
    r.item("tb_surfaces", 62, ID);
    r.feature(FeatureHooks {
        kind: "FormFinding",
        command: Some(ID),
        tree_icon: ID,
    });
    r.help(crate::help::form_finding::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, second language)`: English in both columns until there
/// is a translation.
const TEXT: &[(&str, &str, &str)] = &[
    (ID, "Form Finding", "Form Finding"),
    (
        "gsd_form_finding_title",
        "Form Finding Definition",
        "Form Finding Definition",
    ),
    ("f_form_kind", "Shape from", "Shape from"),
    ("opt_form_film", "Even tension", "Even tension"),
    (
        "opt_form_membrane",
        "Tension along and across",
        "Tension along and across",
    ),
    ("opt_form_hanging", "Hanging weight", "Hanging weight"),
    ("opt_form_standing", "Standing shell", "Standing shell"),
    ("f_form_boundary", "Boundary", "Boundary"),
    ("f_form_second", "Opposite curve", "Opposite curve"),
    ("f_form_direction", "Direction", "Direction"),
    (
        "f_form_corners_only",
        "Held at the four corners only",
        "Held at the four corners only",
    ),
    ("f_form_tension", "Tension (N/mm)", "Tension (N/mm)"),
    (
        "f_form_across",
        "Tension across (N/mm)",
        "Tension across (N/mm)",
    ),
    (
        "f_form_pressure",
        "Pressure on one side (MPa)",
        "Pressure on one side (MPa)",
    ),
    (
        "f_form_cable",
        "Force in the free edges (N)",
        "Force in the free edges (N)",
    ),
    ("f_form_rise", "Rise", "Rise"),
    ("f_form_cells", "Net steps", "Net steps"),
    (
        "prompt_form_boundary",
        "Select the curves of one closed boundary, or the first of two curves",
        "Select the curves of one closed boundary, or the first of two curves",
    ),
    (
        "prompt_form_second",
        "Select the curve opposite the first",
        "Select the curve opposite the first",
    ),
    (
        "prompt_form_direction",
        "Select a line, an edge or a plane for the direction",
        "Select a line, an edge or a plane for the direction",
    ),
    (
        "err_form_open",
        "The boundary is not closed: close it, or select the opposite curve too",
        "The boundary is not closed: close it, or select the opposite curve too",
    ),
    (
        "err_form_four_corners",
        "The boundary needs four corners to be held at them",
        "The boundary needs four corners to be held at them",
    ),
    (
        "err_form_corners",
        "Opposite curves have different numbers of corners: give both as many, or one of them none",
        "Opposite curves have different numbers of corners: give both as many, or one of them none",
    ),
    (
        "err_form_direction",
        "Select the direction of the tension",
        "Select the direction of the tension",
    ),
    ("err_form_cells", "The net steps are out of range", "The net steps are out of range"),
    ("err_form_value", "A value is out of range", "A value is out of range"),
    (
        "err_form_collapses",
        "The film draws together to nothing: bring the curves nearer to each other",
        "The film draws together to nothing: bring the curves nearer to each other",
    ),
    (
        "err_form_no_balance",
        "No balance: raise the tension or the force in the free edges, lower the pressure, or bring the curves nearer to each other",
        "No balance: raise the tension or the force in the free edges, lower the pressure, or bring the curves nearer to each other",
    ),
    (
        "err_form_no_hang",
        "No balance: change the rise, or choose a direction that leaves the plane of the curves",
        "No balance: change the rise, or choose a direction that leaves the plane of the curves",
    ),
];
