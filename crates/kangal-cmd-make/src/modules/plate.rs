// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts and the icon of Print Plate (docs/design/additive.md):
//! `(key, English, Turkish)`; English only for now.

use crate::registry::icon::{Icon, Ink::*, Stroke};

#[rustfmt::skip]
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("make_plate", "Print Plate", ""),
    ("prompt_make_plate", "Type how many of each part; the plates are laid at once", ""),
    ("f_plate_parts", "Parts", ""),
    ("f_plate_parts_help", "Type the count and the way up: an axis such as +Z or -X, or three numbers. A part with supports stands as they were made. Lean: how far it can be leant before it tips, at the worst height while it grows.", ""),
    ("f_plate_best", "Stand on the best side", ""),
    ("f_plate_best_help", "Stands every part without supports the way 3D Printing puts first in its list.", ""),
    ("f_plate_way_help", "The room, the speed and the time a layer takes are those of this printer in the values of the shop.", ""),
    ("f_plate_gap_help", "Between the outlines of two parts seen from above, supports and what lies under them included.", ""),
    ("f_plate_foot", "Under the parts", ""),
    ("plate_foot_none", "Nothing", ""),
    ("plate_foot_brim", "Brim", ""),
    ("plate_foot_raft", "Raft", ""),
    ("f_plate_foot_help", "A brim is one layer round what stands on the plate and keeps it from tipping and lifting. A raft is whole layers under it.", ""),
    ("f_plate_brim", "Width of the brim", ""),
    ("f_plate_raft_out", "Stands out by", ""),
    ("f_plate_raft_layers", "Layers of the raft", ""),
    ("f_plate_raft_gap", "Gap to the part", ""),
    ("f_plate_raft_gap_help", "Free between the raft and the part, so that it comes off. The part is lifted by the raft and this gap.", ""),
    ("f_plate_said", "Result", ""),
    ("f_plate_picture", "Plate from above", ""),
    ("f_plate_plates", "Plates", ""),
    ("f_plate_save", "Save plate as 3MF", ""),
    ("f_plate_save_help", "The plate chosen in the list. Copies share one object, and supports are marked as such.", ""),
    ("f_plate_save_stl", "Save plate as STL", ""),
    ("f_plate_shrink", "Shrinks along the plate, %", ""),
    ("f_plate_shrink_up", "Shrinks upwards, %", ""),
    ("f_plate_shrink_help", "How much of its size the material loses while it cools. The part is made larger, so that it comes out as drawn.", ""),
    ("f_plate_inwards", "Outlines moved inwards by", ""),
    ("f_plate_inwards_help", "Every outline of the part goes into the material by this: holes grow, outer sizes lessen. Below 0 the other way. For printers that lay their lines too wide.", ""),
    ("plate_no_turn", "Not at all", ""),
    ("plate_col_plate", "Plate", ""),
    ("plate_col_supports", "Supports", ""),
    ("plate_col_lean", "Lean", ""),
    ("plate_col_material", "Material", ""),
    ("plate_old", "{} (older than the part)", ""),
    ("plate_falls", "falls", ""),
    ("plate_result", "{} pieces on {} plates, about {} in all", ""),
    ("plate_none", "There is nothing to print in this part", ""),
    ("plate_left", "Larger than the plate, not laid: {}", ""),
    ("plate_high", "Higher than the printer, not laid: {}", ""),
    ("plate_no_shadow", "Cannot be laid: {}", ""),
    ("plate_supports_old", "The supports of {} are older than the part: open them and press OK", ""),
    ("plate_stand_falls", "{} falls over while it is printed, at a height of {}; a brim of {} would hold it", ""),
    ("plate_stand_tips", "{} tips when it is leant by {}; a brim of {} would hold it", ""),
    ("err_plate_many", "At most 1000 pieces are laid at once", ""),
    ("err_plate_held", "This part has supports: change the way up there", ""),
    ("err_plate_up", "A way up is an axis such as +Z or three numbers", ""),
    ("err_plate_none", "There is no plate to save", ""),
];

pub(super) const ICONS: &[Icon] = &[("make_plate", PLATE)];

/// Three parts side by side on a plate seen from above.
const PLATE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.08), (0.92, 0.08), (0.92, 0.92), (0.08, 0.92)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.18, 0.18), (0.46, 0.18), (0.46, 0.52), (0.18, 0.52)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.56, 0.18), (0.82, 0.18), (0.82, 0.52), (0.56, 0.52)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.18, 0.62), (0.7, 0.62), (0.7, 0.82), (0.18, 0.82)],
    ),
];
