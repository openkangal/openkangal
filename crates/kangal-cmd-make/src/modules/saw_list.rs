// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts and the icon of Saw List (docs/design/frame.md):
//! `(key, English, Turkish)`; English only for now.

use crate::registry::icon::{Icon, Ink::*, Stroke};

#[rustfmt::skip]
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("make_saw_list", "Saw List", ""),
    ("prompt_make_saw_list", "Type the lengths of the stock and the width of the saw", ""),
    ("f_saw_bars", "Bars", ""),
    ("f_saw_bars_help", "Length from the longest point to the longest point. The angles are measured from the square cut: 0 is square, 45 a usual mitre. Twist is the angle between the ways the two ends lean: 0 gives a trapeze, 180 two parallel cuts.", ""),
    ("f_saw_plates", "Plates", ""),
    ("f_saw_times", "How many of the part", ""),
    ("f_saw_stock", "Length of the stock", ""),
    ("f_saw_stock2", "Another length", ""),
    ("f_saw_stock3", "And another", ""),
    ("f_saw_stock2_help", "0: there is none.", ""),
    ("f_saw_width", "Width of the saw cut", ""),
    ("f_saw_trim", "Cut off at the start", ""),
    ("f_saw_trim_help", "What is taken off every stock before the first piece.", ""),
    ("f_saw_said", "Result", ""),
    ("f_saw_plan", "Stocks", ""),
    ("f_saw_save_bars", "Save the bars as a table", ""),
    ("f_saw_save_plates", "Save the plates as a table", ""),
    ("f_saw_save_plan", "Save the stocks as a table", ""),
    ("saw_file_bars", "bars", ""),
    ("saw_file_plates", "plates", ""),
    ("saw_file_plan", "stocks", ""),
    ("saw_col_number", "No.", ""),
    ("saw_col_count", "Count", ""),
    ("saw_col_profile", "Profile", ""),
    ("saw_col_plate", "Plate", ""),
    ("saw_col_length", "Length", ""),
    ("saw_col_width", "Width", ""),
    ("saw_col_thickness", "Thickness", ""),
    ("saw_col_begin", "Beginning", ""),
    ("saw_col_end", "End", ""),
    ("saw_col_twist", "Twist", ""),
    ("saw_col_material", "Material", ""),
    ("saw_col_mass", "Mass of one", ""),
    ("saw_col_stock", "Stock", ""),
    ("saw_col_pieces", "Pieces (number of the bar)", ""),
    ("saw_col_rest", "Rest", ""),
    ("saw_shaped", "shaped", ""),
    ("saw_none", "This part has no frame", ""),
    ("saw_result", "{}: {} stocks, {} in all, {} waste; {}", ""),
    ("saw_best", "less is not possible", ""),
    ("saw_not_proven", "less is not proven impossible, but never below {}", ""),
    ("saw_too_long", "Longer than the stock, not laid: {}", ""),
    ("saw_failed", "Could not be read: {}", ""),
    ("err_saw_none", "There is nothing to save", ""),
];

pub(super) const ICONS: &[Icon] = &[("make_saw_list", SAW)];

/// A bar with a mitre cut off it.
const SAW: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.36), (0.5, 0.36), (0.38, 0.6), (0.08, 0.6)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.66, 0.36), (0.92, 0.36), (0.92, 0.6), (0.54, 0.6)],
    ),
    Stroke::Line(Accent, &[(0.66, 0.2), (0.38, 0.76)]),
];
