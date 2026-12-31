// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts of a piece that breaks off a turning body and of what holds it
//! (docs/design/impact-cases.md, "A piece that breaks off"). A part of
//! `study_impact.rs`.

/// `(key, English, Turkish)`; English only for now.
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_containment", "Containment", ""),
    (
        "prompt_ana_piece",
        "Click where the piece breaks off, or the faces of the piece, then type how fast it turned",
        "",
    ),
    ("f_ana_breaking", "A piece breaks off", ""),
    ("f_ana_piece", "What flies", ""),
    ("ana_piece_whole", "All of the body", ""),
    ("ana_piece_plane", "What lies beyond a plane", ""),
    ("ana_piece_faces", "The piece with these faces", ""),
    (
        "f_ana_piece_on",
        "Breaks along: flat face, or edge square to it",
        "",
    ),
    (
        "f_ana_piece_faces",
        "Faces of the piece, not where it hangs on",
        "",
    ),
    ("f_ana_piece_datum", "Breaks along: a plane of the part", ""),
    ("ana_piece_square_to", "{}, square to {}", ""),
    ("ana_piece_typed", "As typed below", ""),
    ("f_ana_piece_toward", "The piece lies toward", ""),
    ("f_ana_piece_along_x", "Piece along X", ""),
    ("f_ana_piece_along_y", "Piece along Y", ""),
    ("f_ana_piece_along_z", "Piece along Z", ""),
    ("f_ana_piece_x", "Breaks at X", ""),
    ("f_ana_piece_y", "Breaks at Y", ""),
    ("f_ana_piece_z", "Breaks at Z", ""),
    ("f_ana_piece_turn_round", "The other side breaks off", ""),
    (
        "err_ana_piece_unheld",
        "Say under Should Hold It which body is around the piece",
        "",
    ),
    (
        "err_ana_piece_faces",
        "Click the faces of the piece, all but those where it hangs on the rest",
        "",
    ),
    (
        "err_ana_piece_no_break",
        "Type the plastic strain the material breaks at: without it nothing can go through",
        "",
    ),
    ("f_ana_shield_hole", "Largest hole in it", ""),
    ("ana_shield_hole_of", "{} across, {}", ""),
    ("ana_shield_closed", "None", ""),
    ("f_ana_shield_taken", "Energy its lasting strain took", ""),
    ("f_ana_shield_strain", "Its largest plastic strain", ""),
    ("ana_col_shield_hole", "Hole across", ""),
    ("ana_col_shield_taken", "Energy taken", ""),
    (
        "ana_shield_strain",
        "Largest plastic strain of a shield",
        "",
    ),
    ("ana_shield_hole", "Largest hole in a shield", ""),
    ("ana_shield_taken", "Energy the shields took", ""),
    ("ana_pull_left", "Pull of the unbalance left behind", ""),
    ("f_ana_pushed_bearings", "Shaft bearings", ""),
    ("ana_col_pushed_bearing", "Bearing", ""),
    ("ana_col_pushed_with", "Pushed with at most", ""),
];
