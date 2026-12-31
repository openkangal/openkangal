// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cage Skin beside Network Surface in the SURFACES group
//! (docs/design/cage.md); a part of module `shaping`.

use crate::commands::cage::CageCommand;
use crate::registry::{Cmd, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

const ID: &str = "gsd_cage";

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(ID)
            .on(PD)
            .create(|_| Box::new(CageCommand::default()))
            .order(1251),
    );
    r.item("tb_surfaces", 76, ID);
    r.feature(FeatureHooks {
        kind: "CageSkin",
        command: Some(ID),
        tree_icon: ID,
    });
    r.help(crate::help::cage::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, second language)`: English in both columns until there
/// is a translation.
const TEXT: &[(&str, &str, &str)] = &[
    (
        "gsd_cage",
        "Cage Skin",
        "Cage Skin",
    ),
    (
        "gsd_cage_title",
        "Cage Skin Definition",
        "Cage Skin Definition",
    ),
    (
        "f_cage_from",
        "Begin with",
        "Begin with",
    ),
    (
        "opt_cage_box",
        "Box",
        "Box",
    ),
    (
        "opt_cage_ball",
        "Ball",
        "Ball",
    ),
    (
        "opt_cage_tube",
        "Tube",
        "Tube",
    ),
    (
        "opt_cage_outline",
        "Drawn outline",
        "Drawn outline",
    ),
    (
        "opt_cage_shape",
        "Scan or body",
        "Scan or body",
    ),
    (
        "f_cage_shape",
        "Scan or body",
        "Scan or body",
    ),
    (
        "f_cage_face",
        "Size of a face (0: by itself)",
        "Size of a face (0: by itself)",
    ),
    (
        "f_cage_within",
        "Within (0: as it comes)",
        "Within (0: as it comes)",
    ),
    (
        "f_cage_lay",
        "Lay the cage round it",
        "Lay the cage round it",
    ),
    (
        "f_cage_laid_faces",
        "Faces of the cage",
        "Faces of the cage",
    ),
    (
        "f_cage_laid_size",
        "Size of a face used",
        "Size of a face used",
    ),
    (
        "f_cage_laid_mean",
        "Off on the whole",
        "Off on the whole",
    ),
    (
        "f_cage_laid_worst",
        "Off at the worst place",
        "Off at the worst place",
    ),
    (
        "f_cage_laid_wall",
        "Thinnest wall found",
        "Thinnest wall found",
    ),
    (
        "f_cage_size_x",
        "Size along X",
        "Size along X",
    ),
    (
        "f_cage_size_y",
        "Size along Y",
        "Size along Y",
    ),
    (
        "f_cage_size_z",
        "Size along Z",
        "Size along Z",
    ),
    (
        "f_cage_parts_x",
        "Faces along X",
        "Faces along X",
    ),
    (
        "f_cage_parts_y",
        "Faces along Y",
        "Faces along Y",
    ),
    (
        "f_cage_parts_z",
        "Faces along Z",
        "Faces along Z",
    ),
    (
        "f_cage_radius",
        "Radius",
        "Radius",
    ),
    (
        "f_cage_height",
        "Height",
        "Height",
    ),
    (
        "f_cage_around",
        "Faces around",
        "Faces around",
    ),
    (
        "f_cage_along",
        "Faces along",
        "Faces along",
    ),
    (
        "f_cage_outline",
        "Outline",
        "Outline",
    ),
    (
        "f_cage_anew",
        "Begin anew",
        "Begin anew",
    ),
    (
        "f_cage_what",
        "Pick",
        "Pick",
    ),
    (
        "opt_cage_points",
        "Points",
        "Points",
    ),
    (
        "opt_cage_edges",
        "Edges",
        "Edges",
    ),
    (
        "opt_cage_faces",
        "Faces",
        "Faces",
    ),
    (
        "f_cage_picked",
        "Picked (numbers)",
        "Picked (numbers)",
    ),
    (
        "f_cage_all",
        "Pick all",
        "Pick all",
    ),
    (
        "f_cage_none",
        "Pick none",
        "Pick none",
    ),
    (
        "f_cage_act",
        "Do",
        "Do",
    ),
    (
        "opt_cage_move",
        "Move",
        "Move",
    ),
    (
        "opt_cage_push",
        "Push out",
        "Push out",
    ),
    (
        "opt_cage_cut",
        "Cut a loop",
        "Cut a loop",
    ),
    (
        "opt_cage_sharpen",
        "Sharpen",
        "Sharpen",
    ),
    (
        "opt_cage_corner",
        "Corner on or off",
        "Corner on or off",
    ),
    (
        "opt_cage_bridge",
        "Bridge",
        "Bridge",
    ),
    (
        "opt_cage_fill",
        "Close a hole",
        "Close a hole",
    ),
    (
        "opt_cage_weld",
        "Join into one point",
        "Join into one point",
    ),
    (
        "opt_cage_delete",
        "Delete",
        "Delete",
    ),
    (
        "f_cage_by_x",
        "By X",
        "By X",
    ),
    (
        "f_cage_by_y",
        "By Y",
        "By Y",
    ),
    (
        "f_cage_by_z",
        "By Z",
        "By Z",
    ),
    (
        "f_cage_distance",
        "Distance",
        "Distance",
    ),
    (
        "f_cage_share",
        "At this share of the edge",
        "At this share of the edge",
    ),
    (
        "f_cage_sharp",
        "Sharpness (5: a sharp line)",
        "Sharpness (5: a sharp line)",
    ),
    (
        "f_cage_apply",
        "Apply",
        "Apply",
    ),
    (
        "f_cage_back",
        "One step back",
        "One step back",
    ),
    (
        "f_cage_reach",
        "Points near go along within",
        "Points near go along within",
    ),
    (
        "f_cage_through",
        "Surface through the points",
        "Surface through the points",
    ),
    (
        "f_cage_at_skin",
        "Handles on the surface",
        "Handles on the surface",
    ),
    (
        "f_cage_mirror",
        "Mirror plane (optional)",
        "Mirror plane (optional)",
    ),
    (
        "f_cage_sharp_middle",
        "Sharp at the mirror plane",
        "Sharp at the mirror plane",
    ),
    (
        "f_cage_rounds",
        "Finer patches round odd corners",
        "Finer patches round odd corners",
    ),
    (
        "f_cage_odd",
        "Odd corners",
        "Odd corners",
    ),
    (
        "f_cage_show_odd",
        "Show odd corners",
        "Show odd corners",
    ),
    (
        "f_cage_angle",
        "Largest angle between patches",
        "Largest angle between patches",
    ),
    (
        "prompt_cage",
        "Drag or click the points, edges or faces of the cage; click a plane to mirror it",
        "Drag or click the points, edges or faces of the cage; click a plane to mirror it",
    ),
    (
        "prompt_cage_shape",
        "Select a closed scan or a solid body, then press Lay the cage round it",
        "Select a closed scan or a solid body, then press Lay the cage round it",
    ),
    (
        "prompt_cage_outline",
        "Select a closed outline of straight lines",
        "Select a closed outline of straight lines",
    ),
    (
        "err_cage_round_pick",
        "Select a closed scan or a solid body",
        "Select a closed scan or a solid body",
    ),
    (
        "err_cage_round_press",
        "Press Lay the cage round it to make the cage",
        "Press Lay the cage round it to make the cage",
    ),
    (
        "err_cage_round_open",
        "The scan is not closed: close its holes first",
        "The scan is not closed: close its holes first",
    ),
    (
        "err_cage_round_none",
        "The shape has no inside a cage could go round",
        "The shape has no inside a cage could go round",
    ),
    (
        "err_cage_round_wall",
        "The faces are too large for the thinnest wall; the largest size that sees it is",
        "The faces are too large for the thinnest wall; the largest size that sees it is",
    ),
    (
        "err_cage_round_fine",
        "The cage would need too many faces: larger faces, or a part of the shape only",
        "The cage would need too many faces: larger faces, or a part of the shape only",
    ),
    (
        "err_cage_round_apart",
        "No cage in one piece was found, also not with smaller faces: the shape may be in several pieces, or have a very thin place",
        "No cage in one piece was found, also not with smaller faces: the shape may be in several pieces, or have a very thin place",
    ),
    (
        "err_cage_outline",
        "Select a closed outline of straight lines",
        "Select a closed outline of straight lines",
    ),
    (
        "err_cage_empty",
        "The cage has no faces left",
        "The cage has no faces left",
    ),
    (
        "err_cage_value",
        "A value is out of its range",
        "A value is out of its range",
    ),
    (
        "err_cage_face",
        "A face of the cage would lose its shape",
        "A face of the cage would lose its shape",
    ),
    (
        "err_cage_edge",
        "More than two faces would meet at an edge of the cage, or two that face opposite ways",
        "More than two faces would meet at an edge of the cage, or two that face opposite ways",
    ),
    (
        "err_cage_point",
        "Faces of the cage would touch at one point only",
        "Faces of the cage would touch at one point only",
    ),
    (
        "err_cage_no_way",
        "The faces have no common direction to go to, or are all of a closed cage",
        "The faces have no common direction to go to, or are all of a closed cage",
    ),
    (
        "err_cage_loop",
        "This cannot be done to what is picked: a loop is cut at one edge, a hole is closed at one edge of it, and a bridge takes two faces, or an edge of each of two holes, with equal numbers of corners and none in common",
        "This cannot be done to what is picked: a loop is cut at one edge, a hole is closed at one edge of it, and a bridge takes two faces, or an edge of each of two holes, with equal numbers of corners and none in common",
    ),
    (
        "err_cage_crossing",
        "The loop would cross itself",
        "The loop would cross itself",
    ),
    (
        "err_cage_across",
        "The cage lies on both sides of the mirror plane: delete the faces on one side first",
        "The cage lies on both sides of the mirror plane: delete the faces on one side first",
    ),
    (
        "err_cage_fine",
        "The surface would need too many patches: fewer faces, or edges that are fully sharp or smooth",
        "The surface would need too many patches: fewer faces, or edges that are fully sharp or smooth",
    ),
    (
        "err_cage_through",
        "No surface of this cage goes through these points: cut a loop so it has more points, or turn the option off",
        "No surface of this cage goes through these points: cut a loop so it has more points, or turn the option off",
    ),
    (
        "err_cage_pick",
        "Pick what this is done to first",
        "Pick what this is done to first",
    ),
    (
        "err_cage_no_step",
        "No step to go back",
        "No step to go back",
    ),
    (
        "err_cage_numbers",
        "Type the numbers shown at the things, with commas between them",
        "Type the numbers shown at the things, with commas between them",
    ),
];
