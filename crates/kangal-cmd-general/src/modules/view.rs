// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `view`: how the model is shown (docs/design/view-display.md):
//! more render styles and the custom one, the camera, named views, several
//! views, appearance, light, smoothness, the live section. The basic view
//! commands are in `general`.

use crate::commands::options::OptionsCommand;
use crate::commands::view::{LookAt, NamedViews, SectionDialog, SettingsDialog, TurnAbout};
use crate::registry::{Cmd, Menu, Registrar};

/// The commands of this module: id, menu, order in the menu, shortcut.
type Entry = (&'static str, Menu, u32, Option<&'static str>);

const PLAIN: &[Entry] = &[
    ("view_shading_sharp", Menu::RenderStyle, 30, None),
    ("view_hidden_removed", Menu::RenderStyle, 40, None),
    ("view_material_edges", Menu::RenderStyle, 50, None),
    ("view_custom", Menu::RenderStyle, 60, None),
    ("view_previous", Menu::Camera, 10, None),
    ("view_next", Menu::Camera, 20, None),
    ("view_zoom_in", Menu::Camera, 50, None),
    ("view_zoom_out", Menu::Camera, 60, None),
    ("view_turn_left", Menu::Camera, 70, Some("Shift+Left")),
    ("view_turn_right", Menu::Camera, 80, Some("Shift+Right")),
    ("view_turn_up", Menu::Camera, 90, Some("Shift+Up")),
    ("view_turn_down", Menu::Camera, 100, Some("Shift+Down")),
    ("view_roll_left", Menu::Camera, 110, None),
    ("view_roll_right", Menu::Camera, 120, None),
    ("view_reverse", Menu::Camera, 130, None),
    ("view_fly", Menu::Camera, 150, None),
    ("view_layout_one", Menu::Camera, 160, None),
    ("view_layout_columns", Menu::Camera, 170, None),
    ("view_layout_rows", Menu::Camera, 180, None),
    ("view_layout_four", Menu::Camera, 190, None),
    ("view_full_screen", Menu::View, 45, Some("F11")),
    ("view_section_on", Menu::View, 60, None),
    ("view_magnifier", Menu::Scene, 90, None),
    ("view_ground", Menu::Scene, 100, None),
    ("view_depth_effect", Menu::Scene, 110, None),
    ("view_frame_time", Menu::Scene, 150, None),
    ("view_smooth_fast", Menu::Scene, 134, None),
    ("view_smooth_automatic", Menu::Scene, 135, None),
    ("view_smooth_fine", Menu::Scene, 136, None),
    ("view_smooth_finest", Menu::Scene, 137, None),
];

pub fn register(r: &mut Registrar) {
    r.settings(crate::view_settings::settings());
    for (i, (id, menu, at, keys)) in PLAIN.iter().enumerate() {
        let mut c = Cmd::new(id).order(1400 + i as u32);
        if let Some(keys) = keys {
            c = c.shortcut(keys);
        }
        r.command(c);
        r.menu(*menu, *at, id);
    }
    r.command(
        Cmd::new("view_look_at")
            .create(|_| Box::new(LookAt))
            .order(1440),
    );
    r.menu(Menu::Camera, 30, "view_look_at");
    r.command(
        Cmd::new("view_turn_about")
            .create(|cx| Box::new(TurnAbout::new(cx)))
            .order(1441),
    );
    r.menu(Menu::Camera, 140, "view_turn_about");
    r.command(
        Cmd::new("view_named")
            .create(|cx| Box::new(NamedViews::new(cx)))
            .order(1442),
    );
    r.menu(Menu::Camera, 150, "view_named");
    r.command(
        Cmd::new("view_section")
            .create(|cx| Box::new(SectionDialog::new(cx)))
            .order(1443),
    );
    r.menu(Menu::View, 50, "view_section");
    r.command(
        Cmd::new("view_custom_style")
            .create(|cx| Box::new(SettingsDialog::new("view_custom_style", cx)))
            .order(1444),
    );
    r.menu(Menu::RenderStyle, 70, "view_custom_style");
    r.command(
        Cmd::new("view_camera")
            .create(|cx| Box::new(SettingsDialog::new("view_camera", cx)))
            .order(1445),
    );
    r.menu(Menu::Camera, 200, "view_camera");
    r.command(
        Cmd::new("view_appearance")
            .create(|cx| Box::new(SettingsDialog::new("view_appearance", cx)))
            .order(1446),
    );
    r.menu(Menu::Scene, 120, "view_appearance");
    r.command(
        Cmd::new("view_lighting")
            .create(|cx| Box::new(SettingsDialog::new("view_lighting", cx)))
            .order(1447),
    );
    r.menu(Menu::Scene, 130, "view_lighting");
    r.command(
        Cmd::new("view_accuracy")
            .create(|cx| Box::new(SettingsDialog::new("view_accuracy", cx)))
            .order(1448),
    );
    r.menu(Menu::Scene, 140, "view_accuracy");
    r.command(
        Cmd::new("view_background")
            .create(|cx| {
                let page = &crate::options::table::APPEARANCE;
                Box::new(OptionsCommand::at("view_background", page, cx))
            })
            .without_document()
            .order(1449),
    );
    r.menu(Menu::Theme, 80, "view_background");
    r.help(crate::help::view::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("menu_camera", "Camera", ""),
    ("menu_scene", "Scene", ""),
    ("view_background", "Theme and Background...", ""),
    // Styles.
    ("view_shading_sharp", "Shading, No Smooth Edges", ""),
    ("view_hidden_removed", "Hidden Lines Removed", ""),
    ("view_material_edges", "Material with Edges", ""),
    ("view_custom", "Custom Style", ""),
    ("view_custom_style", "Customize Style...", ""),
    // Camera.
    ("view_previous", "Previous View", ""),
    ("view_next", "Next View", ""),
    ("view_zoom_in", "Zoom In", ""),
    ("view_zoom_out", "Zoom Out", ""),
    ("view_turn_left", "Turn Left", ""),
    ("view_turn_right", "Turn Right", ""),
    ("view_turn_up", "Turn Up", ""),
    ("view_turn_down", "Turn Down", ""),
    ("view_roll_left", "Roll Left", ""),
    ("view_roll_right", "Roll Right", ""),
    ("view_reverse", "Look from Behind", ""),
    ("view_fly", "Fly", ""),
    ("view_look_at", "Look At", ""),
    ("view_turn_about", "Turn About Axis...", ""),
    ("view_named", "Named Views...", ""),
    ("view_layout_one", "One View", ""),
    ("view_layout_columns", "Two Views, Side by Side", ""),
    ("view_layout_rows", "Two Views, Stacked", ""),
    ("view_layout_four", "Four Views", ""),
    ("view_camera", "Camera Settings...", ""),
    ("view_full_screen", "Full Screen", ""),
    // The rest of the view.
    ("view_section", "Section...", ""),
    ("view_section_on", "Section On", ""),
    ("view_magnifier", "Magnifier", ""),
    ("view_ground", "Ground", ""),
    ("view_depth_effect", "Depth Effect", ""),
    ("view_frame_time", "Frame Time", ""),
    ("view_appearance", "Appearance...", ""),
    ("view_lighting", "Lighting...", ""),
    ("view_accuracy", "Display Accuracy...", ""),
    ("view_smooth_fast", "Smoothness: Fast", ""),
    ("view_smooth_automatic", "Smoothness: Automatic", ""),
    ("view_smooth_fine", "Smoothness: Fine", ""),
    ("view_smooth_finest", "Smoothness: Finest", ""),
    // Prompts and refusals.
    (
        "prompt_view_settings",
        "The view follows every change; OK keeps it, Cancel puts it back",
        "",
    ),
    (
        "prompt_view_look_at",
        "Click the point to bring to the middle of the view",
        "",
    ),
    (
        "prompt_view_turn_about",
        "Choose an axis or pick a line or round face, then turn",
        "",
    ),
    (
        "prompt_view_named",
        "Click a view to take it; Add keeps the view as it is now",
        "",
    ),
    (
        "prompt_view_section",
        "Drag the ring to move the cut, or pick a plane or flat face",
        "",
    ),
    ("err_view_no_axis", "Pick a line or a round face first", ""),
    (
        "err_view_no_camera",
        "There is no view on a screen to keep",
        "",
    ),
    ("err_view_name_empty", "A view needs a name", ""),
    ("err_view_name_taken", "Another view has this name", ""),
    // Turn About Axis.
    ("vt_which", "Axis", ""),
    ("vt_x", "X, through the middle", ""),
    ("vt_y", "Y, through the middle", ""),
    ("vt_z", "Z, through the middle", ""),
    ("vt_picked", "The picked one", ""),
    ("vt_axis", "Picked axis", ""),
    ("vt_angle", "Angle", ""),
    ("vt_back", "Turn back", ""),
    ("vt_on", "Turn", ""),
    // Named Views.
    ("nv_list", "Views", ""),
    ("nv_name", "Name", ""),
    ("nv_add", "Add this view", ""),
    ("nv_places", "Keep where the components are", ""),
    ("nv_brings", "Brings back", ""),
    ("nv_all", "All it has", ""),
    ("nv_view", "Only the camera", ""),
    ("nv_cut", "Only the section", ""),
    ("nv_places_only", "Only the places of the components", ""),
    ("nv_update", "Update to this view", ""),
    ("nv_delete", "Delete", ""),
    ("nv_note", "Note", ""),
    (
        "nv_not_stored",
        "Views of this kind of document last until it is closed",
        "",
    ),
    // Section.
    ("sec_place", "Cut across", ""),
    ("sec_across_x", "X", ""),
    ("sec_across_y", "Y", ""),
    ("sec_across_z", "Z", ""),
    ("sec_across_view", "The view", ""),
    ("sec_across_picked", "The picked plane", ""),
    ("sec_picked", "Picked plane", ""),
    ("sec_offset", "Offset", ""),
    ("sec_flip", "Other side", ""),
    ("sec_caps", "Fill the cut", ""),
    ("sec_cut_1", "First plane", ""),
    ("sec_cut_2", "Second plane", ""),
    ("sec_cut_3", "Third plane", ""),
    ("sec_edited", "Set above", ""),
    ("sec_keep", "Planes together", ""),
    ("sec_keep_common", "Leave what all keep", ""),
    ("sec_keep_any", "Cut the corner out", ""),
    ("sec_colour", "Colour of the cut", ""),
    ("sec_hatch", "Hatch", ""),
    ("sec_outline", "Outline", ""),
    // The settings (view_settings::ROWS).
    ("v_reset", "Reset these", ""),
    ("vg_faces", "Faces", ""),
    ("v_faces", "Faces", ""),
    ("v_faces_shaded", "Shaded", ""),
    ("v_faces_hiding", "Only hide what is behind", ""),
    ("v_faces_none", "Not drawn", ""),
    ("v_material", "Colours of the materials", ""),
    ("v_transparency", "See through, %", ""),
    ("vg_edges", "Edges and points", ""),
    ("v_edges", "Edges", ""),
    ("v_smooth_edges", "Smooth edges", ""),
    ("v_hidden_edges", "Edges behind faces", ""),
    ("v_points", "Vertices", ""),
    ("v_isos", "Curves on round faces", ""),
    ("vg_projection", "Perspective", ""),
    ("v_view_angle", "View angle", ""),
    ("vg_moving", "Moving the view", ""),
    ("v_animate", "Glide to a new view", ""),
    ("v_turn_step", "Step of Turn", ""),
    ("vg_magnifier", "Magnifier", ""),
    ("v_magnifier_zoom", "Enlarges, times", ""),
    ("vg_colours", "Colours", ""),
    ("v_selected", "Selected", ""),
    ("v_preselected", "Under the cursor", ""),
    ("v_hidden", "Edges behind faces", ""),
    ("vg_lines", "Lines and points", ""),
    ("v_edge_width", "Width of edges", ""),
    ("v_point_size", "Size of vertices", ""),
    ("v_smooth_lines", "Smooth steps in lines", ""),
    ("vg_light", "Light", ""),
    ("v_lights", "Lamps", ""),
    ("v_lights_none", "Even light", ""),
    ("v_lights_one", "One lamp", ""),
    ("v_lights_two", "Two lamps", ""),
    ("v_lights_sky", "Lamp and sky", ""),
    ("v_light_side", "Lamp to the right", ""),
    ("v_light_height", "Lamp above", ""),
    ("v_light_strength", "Lamp, %", ""),
    ("v_ambient", "Even light, %", ""),
    ("v_shine", "Shine, %", ""),
    ("vg_space", "Space", ""),
    ("v_depth", "Fade with distance", ""),
    ("v_depth_strength", "Fade, %", ""),
    ("v_ground", "Ground under the model", ""),
    ("vg_stripes", "Stripes of Zebra", ""),
    ("v_stripe_dark", "Dark part of a stripe, %", ""),
    ("v_stripe_lamps", "Lamps of the stripes", ""),
    ("v_lamps_viewer", "Go with the viewer", ""),
    ("v_lamps_space", "Stand in space", ""),
    ("vg_accuracy", "Accuracy", ""),
    ("v_accuracy", "Smoothness", ""),
    ("v_acc_standard", "Fast", ""),
    ("v_acc_automatic", "Automatic", ""),
    ("v_acc_fine", "Fine", ""),
    ("v_acc_finest", "Finest", ""),
    ("v_acc_by_size", "Facets per circle", ""),
    ("v_acc_fixed", "Largest distance", ""),
    ("v_facets", "Facets", ""),
    ("v_sag", "Distance from the shape", ""),
    ("vg_speed", "Speed", ""),
    ("v_moving", "While the view moves", ""),
    ("v_moving_all", "Draw everything", ""),
    ("v_moving_faces", "Leave edges out", ""),
    ("v_moving_no_small", "Leave out small bodies", ""),
    ("v_frame_time", "Show the frame time", ""),
];
