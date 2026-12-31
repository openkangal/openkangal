// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `cable_bundle`: Cable Bundle of Part Design
//! (docs/design/cable-bundles.md).

use crate::commands::CableBundleCommand;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("cable_bundle")
            .on(PD)
            .create(|_| Box::new(CableBundleCommand::new()))
            .order(942),
    );
    r.item("tb_sketch_based", 76, "cable_bundle");
    r.feature(FeatureHooks {
        kind: "CableBundle",
        command: Some("cable_bundle"),
        tree_icon: "cable_bundle",
    });
    r.strings(TEXT);
    r.icons(&[("cable_bundle", ICON)]);
    r.help(crate::help::cable_bundle::ENTRIES);
}

/// A bundle that parts into three, a plug at its first end.
const ICON: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.24, 0.42), (0.5, 0.42), (0.64, 0.14), (0.94, 0.14)],
    ),
    Stroke::Line(Plain, &[(0.24, 0.5), (0.94, 0.5)]),
    Stroke::Line(
        Plain,
        &[(0.24, 0.58), (0.5, 0.58), (0.64, 0.86), (0.94, 0.86)],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.06, 0.34),
            (0.24, 0.34),
            (0.24, 0.66),
            (0.06, 0.66),
            (0.06, 0.34),
        ],
    ),
    Stroke::Line(Accent, &[(0.42, 0.34), (0.42, 0.66)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("cable_bundle", "Cable Bundle", ""),
    ("cable_bundle_title", "Cable Bundle Definition", ""),
    ("prompt_cable_bundle", "Select points one after the other; each two get a run between them", ""),
    ("prompt_cable_direction", "Select a face, a line or an axis: the bundle leaves the chosen point along it", ""),
    ("f_cable_points", "Points", ""),
    ("f_cable_remove_point", "Remove This Point", ""),
    ("f_cable_place", "Lies On (none chosen: a new point)", ""),
    ("f_cable_direction", "Direction There", ""),
    ("f_cable_reversed", "Reverse Direction", ""),
    ("f_cable_runs", "Runs", ""),
    ("f_cable_remove_run", "Remove This Run", ""),
    ("f_cable_wires", "Wires", ""),
    ("f_cable_remove_wire", "Remove This Wire", ""),
    ("f_cable_bend", "Least Bend Radius / Thickness", ""),
    ("f_cable_allowance", "Added to a Wire at Each End", ""),
    ("f_cable_step", "Wire Lengths Go Up in Steps of", ""),
    ("f_cable_sum", "All Runs; Tape; Mass and Centre of the Wires", ""),
    ("f_cable_checks", "To Look At", ""),
    ("f_cable_lengths", "Save the Lengths", ""),
    ("f_cable_flat_radius", "Corners When Laid Flat, Radius (0: sharp)", ""),
    ("f_cable_flat", "Save It Laid Flat, True Size", ""),
    ("f_cable_state", "Note", ""),
    ("f_cable_packing", "Looseness of the Bundle (1.25: tight)", ""),
    ("f_cable_down", "Down Is", ""),
    ("f_cable_stiffness", "Stiffness, N mm² (0: of the wires)", ""),
    ("f_cable_tape", "Tape Round All Runs, Width (0: none)", ""),
    ("f_cable_tape_thickness", "Thickness of the Tape", ""),
    ("f_cable_tape_overlap", "Lies on the Turn Before (0.5: half)", ""),
    ("cable_down_mz", "-Z", ""),
    ("cable_down_z", "+Z", ""),
    ("cable_down_my", "-Y", ""),
    ("cable_down_y", "+Y", ""),
    ("cable_down_mx", "-X", ""),
    ("cable_down_x", "+X", ""),
    ("cable_down_none", "No Weight", ""),
    ("warn_cable_bend", "Bent more than its thickness allows", ""),
    ("warn_cable_full", "The wires need more room than the diameter typed for the run", ""),
    ("warn_cable_no_way", "No run leads this wire from its one end to the other", ""),
    ("warn_cable_loose_point", "No run ends at this point", ""),
    ("warn_cable_many", "More than four side arms at one point can hardly be taped", ""),
    ("err_cable_no_run", "Select two points or type a run between them", ""),
    ("err_cable_no_point", "There is no point of this name", ""),
    ("err_cable_same", "The run needs two points that lie apart", ""),
    ("err_cable_name", "Every point needs a name of its own", ""),
    ("err_cable_value", "A size is below zero or no number, or the looseness is below 1", ""),
    ("err_cable_tape", "Tape needs a width above 0 and lies at most 0.9 of its width on the turn before", ""),
    ("err_cable_place", "A point lies on a point or a vertex: select another place for it", ""),
    ("err_cable_direction", "This gives no direction: select a plane, a line or an axis, or type three numbers", ""),
    ("err_cable_straight", "A straight piece needs the direction in which the bundle leaves its point", ""),
    ("err_cable_short", "The run is shorter than the way between its points. Missing", ""),
    ("err_cable_no_thickness", "Type the diameter of the run, or list the wires that go through it", ""),
    ("err_cable_no_rest", "No shape at rest was found for this run: give it a direction at its ends, or another length", ""),
    ("err_cable_folded", "The run is bent so much that it would go into itself: make it longer, thinner or turn its ends", ""),
    ("err_cable_shape", "No solid can be made of this run: move its points a little or change its length", ""),
    ("err_cable_number", "Type a number", ""),
    ("err_cable_direction_text", "Type x, y, z, -x, -y or -z, or three numbers: 0; 0; 1", ""),
    ("err_cable_form", "Type tight, a slack such as 2 %, or a length such as 350 mm", ""),
    ("err_cable_flat_loop", "Runs that close a ring cannot be laid flat with their true lengths: take one run out", ""),
    ("err_cable_flat_parted", "The runs do not hang together: lay each bundle flat from a feature of its own", ""),
    ("err_cable_flat_short", "A run is shorter than its round corner on the board: type a smaller radius for the corners", ""),
    ("err_cable_flat_crossed", "With corners this round, runs would lie across each other on the board: type a smaller radius", ""),
];
