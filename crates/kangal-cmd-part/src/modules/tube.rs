// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `tube`: Tube or Bar of Part Design, and the words of the corners and
//! the size of Rib and Slot (docs/design/tubes.md).

use crate::commands::tube::TubeCommand;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("tube")
            .on(PD)
            .create(|_| Box::new(TubeCommand::default()))
            .order(941),
    );
    r.item("tb_sketch_based", 75, "tube");
    r.strings(TEXT);
    r.icons(&[("tube", ICON)]);
    r.help(crate::help::tube::ENTRIES);
}

/// A bent tube with its open end.
const ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.3, 0.92), (0.3, 0.5), (0.5, 0.3), (0.74, 0.3)]),
    Stroke::Line(
        Plain,
        &[(0.06, 0.92), (0.06, 0.42), (0.4, 0.08), (0.74, 0.08)],
    ),
    Stroke::Circle(Accent, (0.78, 0.19), 0.12),
    Stroke::Line(Plain, &[(0.06, 0.92), (0.3, 0.92)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("tube", "Tube or Bar", ""),
    ("tube_title", "Tube or Bar Definition", ""),
    ("prompt_tube", "Select the path: a sketch, a curve or an edge; or type its points", ""),
    ("prompt_sweep_guide", "Select the curve that leads the size; once more takes it out", ""),
    ("f_tube_path", "Path", ""),
    ("f_tube_points", "Points of the Path (x; y; z)", ""),
    ("f_tube_closed", "Back to the First Point", ""),
    ("f_tube_section", "Section", ""),
    ("ts_section_round", "Round", ""),
    ("ts_section_rectangle", "Rectangular", ""),
    ("ts_section_stock", "From Stock", ""),
    ("f_tube_outer", "Outer Diameter", ""),
    ("f_tube_round_wall", "Wall (0: Full)", ""),
    ("f_tube_inner", "Inner Diameter", ""),
    ("f_tube_width", "Width", ""),
    ("f_tube_height", "Height", ""),
    ("f_tube_wall", "Wall (0: Full)", ""),
    ("f_tube_radius", "Corner Radius", ""),
    ("f_tube_family", "Profile", ""),
    ("f_tube_size", "Size", ""),
    ("f_tube_merge_ends", "Carry the Ends On to the Material", ""),
    ("f_tube_hollow", "Hollow at the Body", ""),
    ("hw_closed", "Ends at the Body", ""),
    ("hw_first_wall", "Opens the First Wall", ""),
    ("hw_through", "Opens All Ahead", ""),
    ("f_tube_sum", "Length, Section", ""),
    ("tube_points_left_out", "points left out: twice in one place or on a straight line", ""),
    ("f_tube_state", "Note", ""),
    ("f_tube_turn", "Turned about Its Path", ""),
    ("f_tube_longer1", "Longer at the Start", ""),
    ("f_tube_longer2", "Longer at the End", ""),
    ("f_tube_template", "Save Templates for the Cuts", ""),
    ("err_tube_no_path", "Select the path or type its points", ""),
    ("err_tube_points", "The points make no path: it needs two points, three when it goes back to the first", ""),
    ("err_tube_point_line", "This line is no point: type three numbers, x; y; z. See the line", ""),
    ("err_tube_size", "The sizes of the section must be greater than 0", ""),
    ("err_tube_wall", "The wall leaves no hollow: make it thinner, or 0 for a full bar", ""),
    ("err_tube_radius", "The corner radius is at most half the smaller side", ""),
    ("err_tube_stock", "The standard library has no such size: choose another one", ""),
    ("err_tube_open", "The hollow cannot open this wall alone, for the next one begins before it ends: choose Opens All Ahead, or cut the opening with a Pocket", ""),
    // Rib, Slot, Tube or Bar
    ("f_sweep_corner", "Corners", ""),
    ("sc_corner_refused", "Not Allowed", ""),
    ("sc_mitre", "Cut on the Mitre", ""),
    ("sc_round", "Bent", ""),
    ("sc_segments", "Several Cuts", ""),
    ("f_sweep_radius", "Bend Radius", ""),
    ("f_sweep_cuts", "Cuts at Each Corner", ""),
    ("f_sweep_end_size", "Size at the End (Start = 1)", ""),
    ("f_sweep_guide", "Curve That Leads the Size", ""),
    ("err_rib_short_leg", "A straight piece of the path is shorter than its corners and ends take: use a smaller bend radius or profile, or move its points. Piece", ""),
    ("err_rib_sharp_corner", "The path turns back by more than 150 degrees at a corner: no cut joins the two pieces there. Corner", ""),
    ("err_rib_corner", "This corner cannot be cut on the mitre: it lies beside a curve, or the profile is twisted, changes its size or is held by a direction. Choose Bent, or round the corner in the path. Corner", ""),
    ("err_rib_guide", "The curve that leads the size must meet the plane of every section, and nowhere touch the path: make it as long as the path", ""),
    ("err_rib_closed_size", "On a closed path the profile comes back to its start, so it cannot change its size", ""),
];
