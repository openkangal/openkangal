// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `pipes`: Pipe Run and Hose of Part Design (docs/design/pipes.md).

use crate::commands::{HoseCommand, PipeRunCommand};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("pipe_run")
            .on(PD)
            .create(|_| Box::new(PipeRunCommand::new()))
            .order(942),
    );
    r.command(
        Cmd::new("hose")
            .on(PD)
            .create(|_| Box::new(HoseCommand::new()))
            .order(942),
    );
    r.item("tb_sketch_based", 77, "pipe_run");
    r.item("tb_sketch_based", 78, "hose");
    r.feature(FeatureHooks {
        kind: "PipeRun",
        command: Some("pipe_run"),
        tree_icon: "pipe_run",
    });
    r.feature(FeatureHooks {
        kind: "Hose",
        command: Some("hose"),
        tree_icon: "hose",
    });
    r.strings(TEXT);
    r.icons(&[("pipe_run", RUN), ("hose", HOSE)]);
    r.help(crate::help::pipes::ENTRIES);
}

/// An elbow with its two welds, a flange at one end.
const RUN: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.16, 0.18),
            (0.6, 0.18),
            (0.76, 0.24),
            (0.82, 0.4),
            (0.82, 0.94),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.16, 0.42),
            (0.5, 0.42),
            (0.56, 0.44),
            (0.58, 0.5),
            (0.58, 0.94),
        ],
    ),
    Stroke::Line(Plain, &[(0.58, 0.94), (0.82, 0.94)]),
    Stroke::Line(
        Accent,
        &[
            (0.06, 0.06),
            (0.16, 0.06),
            (0.16, 0.54),
            (0.06, 0.54),
            (0.06, 0.06),
        ],
    ),
    Stroke::Line(Accent, &[(0.46, 0.18), (0.46, 0.42)]),
    Stroke::Line(Accent, &[(0.58, 0.56), (0.82, 0.56)]),
];

/// A hose that hangs between two couplings.
const HOSE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.12, 0.3),
            (0.13, 0.56),
            (0.2, 0.76),
            (0.34, 0.88),
            (0.5, 0.92),
            (0.66, 0.88),
            (0.8, 0.76),
            (0.87, 0.56),
            (0.88, 0.3),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.3, 0.3),
            (0.31, 0.52),
            (0.36, 0.66),
            (0.5, 0.74),
            (0.64, 0.66),
            (0.69, 0.52),
            (0.7, 0.3),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.08, 0.08),
            (0.34, 0.08),
            (0.34, 0.3),
            (0.08, 0.3),
            (0.08, 0.08),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.66, 0.08),
            (0.92, 0.08),
            (0.92, 0.3),
            (0.66, 0.3),
            (0.66, 0.08),
        ],
    ),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("pipe_run", "Pipe Run", ""),
    ("pipe_run_title", "Pipe Run Definition", ""),
    ("prompt_pipe_run", "Select the ends and corners of the run one after the other", ""),
    ("f_pipe_points", "Points", ""),
    ("f_pipe_remove_point", "Remove This Point", ""),
    ("f_pipe_place", "Lies On (none chosen: a new point)", ""),
    ("f_pipe_class", "Sizes of the Class (the chosen one is taken)", ""),
    ("f_pipe_remove_size", "Remove This Size", ""),
    ("f_pipe_corners", "Corners", ""),
    ("f_pipe_radius", "Radius of the Bends", ""),
    ("pipe_corner_long", "Long Elbows", ""),
    ("pipe_corner_short", "Short Elbows", ""),
    ("pipe_corner_bent", "Pipe Bent", ""),
    ("f_pipe_flange_first", "Flange at the First Point", ""),
    ("f_pipe_flange_last", "Flange at the Last Point", ""),
    ("f_pipe_items", "Valves, Flanges and Welds in the Run", ""),
    ("f_pipe_remove_item", "Remove This One", ""),
    ("f_pipe_fall", "Fall over the Level Length (0.01: 1 %)", ""),
    ("f_pipe_sum", "Along Its Middle", ""),
    ("f_pipe_checks", "To Look At", ""),
    ("f_pipe_parts", "Save the List of Parts", ""),
    ("f_pipe_state", "Note", ""),
    ("f_pipe_down", "Down Is", ""),
    ("f_pipe_give", "An Elbow Gives Way by", ""),
    ("f_pipe_cover", "Layer Round the Pipe", ""),
    ("f_pipe_saw", "Saw Cut", ""),
    ("warn_pipe_elbow", "No elbow turns so far: cut one, or bend the pipe. Point, its turn, the nearest elbow", ""),
    ("warn_pipe_short", "This piece can hardly be welded. Leg", ""),
    ("warn_pipe_long", "The bent pipe is longer than the longest piece", ""),
    ("warn_pipe_fall", "With its fall the run misses the point it was picked on. Point", ""),
    ("err_pipe_points", "Select or type at least two points", ""),
    ("err_pipe_no_class", "Type a size of your pipe class: at least its name, outer diameter and wall", ""),
    ("err_pipe_size", "The class has no such size: choose a row of it", ""),
    ("err_pipe_place", "A point lies on a point or a vertex: select another place for it", ""),
    ("err_pipe_value", "A size is below zero, is missing or is no number, or two points lie together", ""),
    ("err_pipe_wall", "The wall is as thick as half the pipe", ""),
    ("err_pipe_flange_size", "The flange is not larger than the pipe, or thicker than it is long", ""),
    ("err_pipe_fall", "The fall lies between 0 and 1: 0.01 is 1 %", ""),
    ("err_pipe_name", "Every size needs a name of its own", ""),
    ("f_pipe_holders", "Holders at Most Apart (0: none)", ""),
    ("warn_pipe_open", "The tray does not lie with its open side up here. Leg", ""),
    ("warn_pipe_skew", "This elbow turns neither about the width nor about the height: such a one is made to order. Point", ""),
    ("warn_pipe_holders", "No room for a holder within the spacing. Leg, distance", ""),
    ("err_pipe_holders", "The spacing of the holders is far too small for this run", ""),
    ("err_pipe_open", "Only a size with a height can be open above: type its height", ""),
    ("err_pipe_above", "Type open or closed", ""),
    ("err_pipe_shape", "No solid can be made of this duct or tray: look at its corners and sizes", ""),
    ("err_pipe_joint", "Type flanges or weld", ""),
    ("err_pipe_item_value", "Legs count from 1; lengths are not below zero", ""),
    ("err_pipe_no_elbow", "The class has no such elbow for this size: type its radius, take the other one or bend the pipe", ""),
    ("err_pipe_no_flange", "The class has no flange for this size: type its length", ""),
    ("err_pipe_radius", "The corner is as narrow as the pipe with its layer is thick", ""),
    ("err_pipe_back", "The run turns back on itself. Point", ""),
    ("err_pipe_leg", "What stands on this leg does not fit: it is too short. Leg, missing", ""),
    ("err_pipe_item", "This part does not fit where it stands. Part, leg, missing", ""),
    ("hose", "Hose", ""),
    ("hose_title", "Hose Definition", ""),
    ("prompt_hose", "Select the point of a coupling", ""),
    ("prompt_hose_direction", "Select a face, a line or an axis: the hose leaves the coupling along it", ""),
    ("f_hose_ends", "Couplings", ""),
    ("f_hose_place", "Lies On", ""),
    ("f_hose_direction", "Direction There", ""),
    ("f_hose_reversed", "Reverse Direction", ""),
    ("f_hose_length", "Length", ""),
    ("f_hose_outer", "Outer Diameter", ""),
    ("f_hose_inner", "Inner Diameter", ""),
    ("f_hose_least", "Least Bend Radius (0: not told)", ""),
    ("f_hose_twist", "Most Twist from Place to Place (0: not told)", ""),
    ("f_hose_places", "Places of the Second Coupling (the chosen one is made)", ""),
    ("f_hose_remove_place", "Remove This Place", ""),
    ("f_hose_checks", "To Look At", ""),
    ("f_hose_state", "Note", ""),
    ("f_hose_straight", "Straight On at a Coupling", ""),
    ("f_hose_change", "Longer under Pressure by (0.02: 2 %)", ""),
    ("f_hose_mass", "Mass of a Metre, Filled, g", ""),
    ("f_hose_stiffness", "Stiffness against Bending, N mm²", ""),
    ("f_hose_down", "Down Is", ""),
    ("warn_hose_bend", "Bent more than it may be", ""),
    ("warn_hose_twist", "Twisted more than it may be", ""),
    ("warn_hose_tight", "Nearly pulled straight, distance over length", ""),
    ("err_hose_ends", "Select the points of the two couplings", ""),
    ("err_hose_same", "The two couplings need places that lie apart", ""),
    ("err_hose_place", "A coupling lies on a point or a vertex: select another place for it", ""),
    ("err_hose_direction", "This gives no direction: select a plane, a line or an axis, or type three numbers", ""),
    ("err_hose_value", "A size is below zero or is no number", ""),
    ("err_hose_wall", "The inner diameter must be below the outer one", ""),
    ("err_hose_stiffness", "With a mass the hose needs its stiffness against bending: ask its maker, or leave the mass out", ""),
    ("err_hose_shown", "There is no such place", ""),
    ("err_hose_short", "The hose is too short. Missing", ""),
    ("err_hose_no_rest", "No shape at rest was found: give the couplings a direction, or change the length", ""),
    ("err_hose_mark", "The mark of a coupling must lie across the hose, not along it", ""),
    ("err_hose_folded", "The hose is bent so much that it would go into itself: make it longer or turn its couplings", ""),
    ("err_hose_shape", "No solid can be made of this hose: move its couplings a little or change its length", ""),
];
