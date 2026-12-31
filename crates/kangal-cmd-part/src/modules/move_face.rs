// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `move_face`: Move Face of Part Design (docs/design/move-face.md).

use crate::commands::move_face::MoveFaceCommand;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("move_face")
            .on(PD)
            .create(|_| Box::new(MoveFaceCommand::default()))
            .order(944),
    );
    r.item("tb_surface_based", 35, "move_face");
    r.feature(crate::registry::FeatureHooks {
        kind: "MoveFace",
        command: Some("move_face"),
        tree_icon: "move_face",
    });
    r.strings(TEXT);
    r.icons(&[("move_face", ICON)]);
    r.help(crate::help::move_face::ENTRIES);
}

/// A block whose end goes out along an arrow.
const ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.52, 0.3), (0.08, 0.3), (0.08, 0.8), (0.52, 0.8)]),
    Stroke::Line(Plain, &[(0.52, 0.3), (0.52, 0.8)]),
    Stroke::Line(Accent, &[(0.78, 0.3), (0.78, 0.8)]),
    Stroke::Line(Accent, &[(0.52, 0.55), (0.96, 0.55)]),
    Stroke::Line(Accent, &[(0.86, 0.46), (0.96, 0.55), (0.86, 0.64)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("move_face", "Move Face", ""),
    ("move_face_title", "Move Face Definition", ""),
    ("prompt_move_face_faces", "Select the faces to move, or bores, pins and rounds to resize; then OK", ""),
    ("prompt_move_face_direction", "Select the direction: a line, an edge, an axis or a plane; then OK", ""),
    ("prompt_move_face_axis", "Select the axis to turn about: a line, an edge or an axis; then OK", ""),
    ("f_move_face_faces", "Faces", ""),
    ("f_move_face_alike", "Add the Faces of the Same Size", ""),
    ("f_move_face_same", "Others of the Same Size", ""),
    ("f_move_face_way", "Change", ""),
    ("mf_shift", "Move", ""),
    ("mf_turn", "Turn", ""),
    ("mf_size", "Resize", ""),
    ("f_move_face_distance", "Distance", ""),
    ("f_move_face_direction", "Direction (Empty: Square to the Face)", ""),
    ("f_move_face_angle", "Angle", ""),
    ("f_move_face_axis", "Axis (Empty: Middle of the Face)", ""),
    ("f_move_face_radius", "New Radius", ""),
    ("f_move_face_now", "Radius Now", ""),
    ("f_move_face_with_smooth", "Take Smooth Neighbours Along", ""),
    ("f_move_face_state", "Note", ""),
    ("err_move_face_no_faces", "Select the faces to move", ""),
    ("err_move_face_no_body", "There is no solid whose faces could move: pad or shaft something first", ""),
    ("err_move_face_value", "Give a distance or an angle that is not 0 (an angle below 180 degrees), or a radius greater than 0", ""),
    ("err_move_face_nothing", "The direction runs along these faces, so nothing would change: choose another direction or more faces", ""),
    ("err_move_face_not_round", "Only bores, pins and rounds take another radius. This face is none", ""),
    ("err_move_face_smooth", "This face runs smoothly on from a moved one and would be left with a step: select it too, or turn on Take Smooth Neighbours Along", ""),
    ("err_move_face_round", "This round cannot be laid anew between its two faces: take it out with Remove Face, move, and round the edge again", ""),
    ("err_move_face_unsupported", "The neighbours of the moved faces cannot be run on to meet them", ""),
    ("err_move_face_reach", "This is as far as it goes; beyond it a face would cross another one or vanish. Up to", ""),
    ("err_move_face_fit", "The faces cannot move this way: they would cross their neighbours at once", ""),
    ("err_move_face_used_up", "The moved face is used up on the way, for its neighbours meet there. At", ""),
    ("err_move_face_apart", "The body would fall into pieces on the way. At", ""),
    ("err_move_face_direction", "This element has no direction: select a line, an edge, an axis or a plane", ""),
    ("err_move_face_needs_direction", "The first face is curved: select a direction to move along", ""),
    ("err_move_face_axis", "This element is no axis: select a straight line or edge, or a round face with an axis", ""),
    ("err_move_face_needs_axis", "The first face is curved: select an axis to turn about", ""),
];
