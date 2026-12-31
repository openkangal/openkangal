// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `part_notes`: sizes, tolerances and texts on the faces of the part
//! (docs/design/part-notes.md).

use crate::commands::part_notes::PartNoteCommand;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("part_note")
            .on(PD)
            .create(|cx| Box::new(PartNoteCommand::new(cx)))
            .order(951),
    );
    r.item("tb_dress_up", 101, "part_note");
    r.strings(TEXT);
    r.icons(&[("part_note", ICON)]);
    r.help(crate::help::part_notes::ENTRIES);
}

/// A frame of two boxes on a leader from a face.
const ICON: &[Stroke] = &[
    Stroke::Line(Accent, &[(0.12, 0.88), (0.3, 0.32), (0.4, 0.32)]),
    Stroke::Line(
        Plain,
        &[
            (0.4, 0.14),
            (0.94, 0.14),
            (0.94, 0.5),
            (0.4, 0.5),
            (0.4, 0.14),
        ],
    ),
    Stroke::Line(Plain, &[(0.64, 0.14), (0.64, 0.5)]),
    Stroke::Line(Plain, &[(0.06, 0.92), (0.7, 0.92)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("part_note", "Note on Faces", ""),
    ("part_note_title", "Note on Faces", ""),
    ("prompt_part_note", "Select the faces the note is about; one selected again is taken out", ""),
    ("f_note_list", "Notes of the Part", ""),
    ("f_note_new", "New Note", ""),
    ("f_note_delete", "Delete Note", ""),
    ("f_note_kind", "Kind", ""),
    ("note_kind_size", "Size", ""),
    ("note_kind_frame", "Tolerance Frame", ""),
    ("note_kind_datum", "Datum", ""),
    ("note_kind_roughness", "Surface Texture", ""),
    ("note_kind_text", "Text", ""),
    ("f_note_faces", "Faces", ""),
    ("f_note_tolerance", "Tolerance", ""),
    ("f_note_upper", "Upper Deviation", ""),
    ("f_note_lower", "Lower Deviation", ""),
    ("f_note_class", "Class (H7, g6)", ""),
    ("f_note_characteristic", "Characteristic", ""),
    ("f_note_value", "Tolerance Value", ""),
    ("f_note_round", "Zone Is a Cylinder (\u{d8})", ""),
    ("f_note_modifier", "Material Modifier", ""),
    ("note_modifier_none", "None", ""),
    ("note_modifier_max", "Maximum Material (M)", ""),
    ("note_modifier_least", "Least Material (L)", ""),
    ("f_note_datums", "Datums (A B, A-B, A(M))", ""),
    ("f_note_letter", "Letter", ""),
    ("f_note_roughness", "Ra, \u{b5}m", ""),
    ("f_note_text", "Text", ""),
    ("f_note_says", "Says", ""),
    ("f_note_state", "Note", ""),
    ("f_note_plane", "Written In", ""),
    ("note_plane_seen", "Plane facing the view", ""),
    ("note_plane_xy", "xy plane", ""),
    ("note_plane_yz", "yz plane", ""),
    ("note_plane_zx", "zx plane", ""),
    ("note_plane_face", "Plane of the face", ""),
    ("note_plane_kept", "As it was", ""),
    ("f_note_along", "Letters Off, Along", ""),
    ("f_note_up", "Letters Off, Up", ""),
    ("f_note_on_screen", "Same Height on the Screen", ""),
    ("f_note_height", "Height of the Letters", ""),
    ("f_note_hidden", "Hidden", ""),
    ("f_note_stays", "Stays in the Part (Not for Drawings)", ""),
    ("f_note_facing", "Show Only Notes That Face the View", ""),
    ("note_from_hole", "The tolerance is the one of the hole", ""),
    ("note_row_wrong", "check the frame", ""),
    ("note_row_hidden", "hidden", ""),
    ("note_face_gone", "the face is gone", ""),
    ("err_note_part", "Notes are put on faces of a part: open the part", ""),
    ("err_note_face", "A note is about faces", ""),
    ("err_note_faces", "Select the faces the note is about", ""),
    ("err_note_size", "A size needs one round face, or two faces that are flat or round", ""),
    ("err_note_level", "These two faces are not parallel or lie on each other: they have no distance", ""),
    ("err_note_class", "This is no tolerance class of ISO 286 for this size (H7, g6)", ""),
    ("err_note_both", "Give the upper and the lower deviation", ""),
    ("err_note_roughness", "The roughness must be above 0", ""),
    ("err_note_text", "Type the text of the note", ""),
    ("err_note_letters", "The text has a letter the program cannot draw", ""),
];
