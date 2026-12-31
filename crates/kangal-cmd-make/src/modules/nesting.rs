// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts and the icon of Nest on Sheets (docs/design/nesting.md):
//! `(key, English, Turkish)`; English only for now.

use crate::registry::icon::{Icon, Ink::*, Stroke};

#[rustfmt::skip]
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("tb_make_sheets", "STOCK", ""),
    ("make_nest", "Nest on Sheets", ""),
    ("prompt_make_nest", "Type how many of each part and the size of the sheets", ""),
    ("f_nest_parts", "Parts", ""),
    ("f_nest_length", "Length of a sheet", ""),
    ("f_nest_width", "Width of a sheet", ""),
    ("f_nest_gap", "Gap between parts", ""),
    ("f_nest_gap_help", "What the cut takes away, and the web that holds the rest together.", ""),
    ("f_nest_border", "Free border", ""),
    ("f_nest_turns", "Parts may be turned", ""),
    ("f_nest_turns_help", "Not at all or by half a turn keeps the direction of rolling; brushed sheets show the other ways.", ""),
    ("nest_as_drawn", "Not at all", ""),
    ("nest_half", "By half a turn", ""),
    ("nest_quarter", "By quarter turns", ""),
    ("nest_eighth", "By eighths of a turn", ""),
    ("f_nest_openings", "Lay parts in openings of others", ""),
    ("f_nest_openings_help", "The part in the opening has to be cut before the one around it.", ""),
    ("f_nest_tries", "Other orders tried", ""),
    ("f_nest_tries_help", "Two parts are exchanged and the sheets laid anew this often. More take longer and use the sheets better; the same number always gives the same layout.", ""),
    ("f_nest_said", "Result", ""),
    ("f_nest_picture", "The sheet chosen", ""),
    ("f_nest_sheets", "Sheets", ""),
    ("f_nest_bends", "Bend lines in the file", ""),
    ("f_nest_save", "Save this sheet as DXF", ""),
    ("f_nest_share", "Take this share into Shop Values", ""),
    ("f_nest_share_help", "The price of a sheet metal part counts the box around its flat pattern and a share of the sheet that is used. This sets that share to the one of this layout, the last sheet cut off behind its last part.", ""),
    ("nest_col_body", "Part", ""),
    ("nest_col_count", "Count", ""),
    ("nest_col_thickness", "Thickness", ""),
    ("nest_col_material", "Material", ""),
    ("nest_col_sheet", "Sheet", ""),
    ("nest_col_pieces", "Pieces", ""),
    ("nest_col_used", "Used %", ""),
    ("nest_result", "{} thick: {} sheets, {} used; {} when the rest of the last one is kept", ""),
    ("nest_least", "Measured: parts {} apart at least, {} from the edge", ""),
    ("nest_left", "Larger than a sheet, not laid: {}", ""),
    ("nest_folded", "Cannot be laid flat: {}", ""),
    ("nest_none", "This part has no sheet metal body", ""),
    ("nest_share_kept", "The share is in Shop Values now", ""),
    ("err_nest_none", "There is no sheet to save", ""),
    ("err_nest_many", "At most 2000 pieces are laid at once", ""),
];

pub(super) const ICONS: &[Icon] = &[("make_nest", NEST)];

/// Two angles lying in each other on a sheet.
const NEST: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.06, 0.12), (0.94, 0.12), (0.94, 0.88), (0.06, 0.88)],
    ),
    Stroke::Closed(
        Accent,
        &[
            (0.16, 0.22),
            (0.3, 0.22),
            (0.3, 0.62),
            (0.62, 0.62),
            (0.62, 0.78),
            (0.16, 0.78),
        ],
    ),
    Stroke::Closed(
        Accent,
        &[
            (0.4, 0.22),
            (0.84, 0.22),
            (0.84, 0.78),
            (0.7, 0.78),
            (0.7, 0.5),
            (0.4, 0.5),
        ],
    ),
];
