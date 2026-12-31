// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `lens`: the Lens Row of Part Design (docs/design/optics.md).

use crate::commands::LensCommand;
use crate::registry::{Cmd, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("lens")
            .on(PD)
            .create(|_| Box::new(LensCommand::default()))
            .order(948),
    );
    r.item("tb_sketch_based", 98, "lens");
    r.feature(FeatureHooks {
        kind: "Lens",
        command: Some("lens"),
        tree_icon: "lens",
    });
    r.strings(TEXT);
    r.help(crate::help::lens::ENTRIES);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("lens", "Lens Row", ""),
    ("lens_title", "Lens Row Definition", ""),
    ("prompt_lens", "Choose a form or type the surfaces; a plane places the lens", ""),
    ("prompt_lens_center", "Select a point the axis passes through", ""),
    ("f_lens_form", "Start from", ""),
    ("lens_own", "as typed", ""),
    ("lens_single", "a single lens", ""),
    ("lens_pair", "a cemented pair", ""),
    ("lens_three", "three lenses", ""),
    ("f_lens_focal", "Focal length", ""),
    ("f_lens_f_number", "F-number", ""),
    ("f_lens_back", "Focal point behind the last surface", ""),
    ("f_lens_rows", "Surfaces", ""),
    ("lens_surface", "Surface", ""),
    ("lens_radius", "Radius", ""),
    ("lens_distance", "To the next", ""),
    ("lens_glass", "Behind it", ""),
    ("lens_index", "Index", ""),
    ("lens_abbe", "Abbe number", ""),
    ("lens_diameter", "Diameter", ""),
    ("lens_conic", "Conic constant", ""),
    ("lens_air", "Air", ""),
    ("lens_by_numbers", "by its numbers", ""),
    ("f_lens_add", "Add Surface", ""),
    ("f_lens_remove", "Remove Surface", ""),
    ("f_lens_stop", "Surface that is the stop", ""),
    ("f_lens_margin", "Glass past the faces", ""),
    ("f_lens_plane", "Plane", ""),
    ("f_lens_center", "Center", ""),
    ("f_lens_reversed", "Light the other way", ""),
    ("f_lens_width", "Diameter of the beam (0: what the stop lets through)", ""),
    ("f_lens_angle", "Angle to the edge of the picture", ""),
    ("f_lens_one", "One colour only", ""),
    ("f_lens_conics", "Faces may leave the sphere", ""),
    ("f_lens_glasses", "Other glasses may be tried", ""),
    ("f_lens_wide", "Search widely (takes longer)", ""),
    ("f_lens_improve", "Improve", ""),
    ("f_lens_fit", "Fit Diameters", ""),
    ("f_lens_said", "Found", ""),
    ("lens_said", "Mean spot radius {after}, before {before}", ""),
    ("f_lens_state", "Note", ""),
    ("err_lens_cell", "This cell cannot be typed into", ""),
    ("err_lens_number", "Type a number", ""),
    ("err_lens_value", "Give every surface a diameter, and no distance below 0; between two faces of glass more than 0", ""),
    ("err_lens_glass", "Choose a glass of the list, or give an index from 1 to 5 and an Abbe number", ""),
    ("err_lens_empty", "There is no glass between two surfaces: choose one in the table", ""),
    ("err_lens_many", "That is more glass than one lens can have", ""),
    ("err_lens_touch", "Two lenses run into each other: make the distance between them larger", ""),
    ("err_lens_rim", "The two faces of a lens meet before its rim: make it thicker or its diameter smaller", ""),
    ("err_lens_deep", "A face is wider than its sphere: make its diameter smaller or its radius larger", ""),
    ("err_lens_piece", "The lens has fewer pieces of glass now: delete this one", ""),
    ("err_lens_of", "The lens this piece belongs to is not there", ""),
    ("err_lens_plane", "Select a plane or a flat face", ""),
    ("err_lens_center", "Select a point", ""),
    ("err_lens_focal", "This focal length cannot be reached by making the lens larger or smaller", ""),
    ("err_lens_no_focus", "The surfaces have no focus together", ""),
    ("err_lens_no_better", "No better lens was found: too few rays come through this one, or nothing may change", ""),
    ("err_lens_stopped", "Stopped; the lens is as it was", ""),
];
