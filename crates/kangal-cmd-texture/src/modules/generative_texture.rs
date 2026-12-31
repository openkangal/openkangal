// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `generative_texture`: implicit bodies and their meshes
//! (docs/design/implicit-core.md §11) on the GENERATIVE TEXTURE tab of the
//! Part Design ribbon: TPMS Fill, Lattice Fill, Shell Field, Field Boolean,
//! Implicit Graph and Voronoi Fill (group Fields), Surface Texture and
//! Image Texture (group Surface, docs/design/surface-texture.md), Convert
//! to Mesh and Bake (group Mesh).

use crate::commands::{GenTextureCommand, GtTool, MeshConvertCommand};
use crate::registry::{Cmd, FeatureHooks, Group, Place, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.share_group(PD, "tab_gen_texture", "tb_sketcher", 10);
    r.group(Group {
        name: "tb_gt_fields",
        place: Place::Ribbon(PD, "tab_gen_texture"),
        order: 210,
        // Five generators: Field Boolean as a small button beside the four
        // large ones, so Implicit Graph is one click away too (with only
        // `large` empty the fifth went to the group menu).
        large: &[
            "gt_tpms_fill",
            "gt_lattice_fill",
            "gt_shell_field",
            "gt_graph",
        ],
        small: &["gt_infill", "gt_field_boolean", "gt_voronoi_fill"],
    });
    r.group(Group {
        name: "tb_gt_surface",
        place: Place::Ribbon(PD, "tab_gen_texture"),
        order: 215,
        large: &["gt_surface_texture", "gt_image_texture"],
        small: &[],
    });
    r.group(Group {
        name: "tb_gt_mesh",
        place: Place::Ribbon(PD, "tab_gen_texture"),
        order: 220,
        large: &[],
        small: &[],
    });
    r.help(crate::help::generative_texture::ENTRIES);
    r.strings(TEXT);
    r.command(
        Cmd::new("gt_tpms_fill")
            .on(PD)
            .create(|_| Box::new(GenTextureCommand::new(GtTool::TpmsFill)))
            .order(1289),
    );
    r.item("tb_gt_fields", 10, "gt_tpms_fill");
    r.command(
        Cmd::new("gt_lattice_fill")
            .on(PD)
            .create(|_| Box::new(GenTextureCommand::new(GtTool::LatticeFill)))
            .order(1295),
    );
    r.item("tb_gt_fields", 15, "gt_lattice_fill");
    r.command(
        Cmd::new("gt_shell_field")
            .on(PD)
            .create(|_| Box::new(GenTextureCommand::new(GtTool::ShellField)))
            .order(1290),
    );
    r.item("tb_gt_fields", 20, "gt_shell_field");
    r.command(
        Cmd::new("gt_field_boolean")
            .on(PD)
            .create(|_| Box::new(GenTextureCommand::new(GtTool::FieldBoolean)))
            .order(1291),
    );
    r.item("tb_gt_fields", 30, "gt_field_boolean");
    r.command(
        Cmd::new("gt_graph")
            .on(PD)
            .create(|_| Box::new(GenTextureCommand::new(GtTool::Graph)))
            .order(1292),
    );
    r.item("tb_gt_fields", 40, "gt_graph");
    r.command(
        Cmd::new("gt_voronoi_fill")
            .on(PD)
            .create(|_| Box::new(GenTextureCommand::new(GtTool::VoronoiFill)))
            .order(1297),
    );
    r.item("tb_gt_fields", 50, "gt_voronoi_fill");
    super::infill::register(r);
    r.command(
        Cmd::new("gt_surface_texture")
            .on(PD)
            .create(|_| Box::new(GenTextureCommand::new(GtTool::SurfaceTexture)))
            .order(1298),
    );
    r.item("tb_gt_surface", 10, "gt_surface_texture");
    r.command(
        Cmd::new("gt_image_texture")
            .on(PD)
            .create(|_| Box::new(GenTextureCommand::new(GtTool::ImageTexture)))
            .order(1299),
    );
    r.item("tb_gt_surface", 20, "gt_image_texture");
    // One feature kind for every generator: redefinition opens the
    // generator's dialog (Session::activate).
    r.feature(FeatureHooks {
        kind: "Implicit",
        command: Some("gt_graph"),
        tree_icon: "gt_implicit",
    });
    r.command(
        Cmd::new("gt_voxel_grid")
            .on(PD)
            .create(|_| Box::new(GenTextureCommand::new(GtTool::VoxelGrid)))
            .order(1300),
    );
    r.item("tb_gt_mesh", 5, "gt_voxel_grid");
    r.command(
        Cmd::new("gt_convert_mesh")
            .on(PD)
            .create(|_| Box::new(MeshConvertCommand::new(false)))
            .order(1293),
    );
    r.item("tb_gt_mesh", 10, "gt_convert_mesh");
    r.feature(FeatureHooks {
        kind: "MeshConversion",
        command: Some("gt_convert_mesh"),
        tree_icon: "gt_convert_mesh",
    });
    r.command(
        Cmd::new("gt_bake")
            .on(PD)
            .create(|_| Box::new(MeshConvertCommand::new(true)))
            .order(1294),
    );
    r.item("tb_gt_mesh", 20, "gt_bake");
    // Convert to Solid (made by `cargo xtask new-tool`).
    r.command(
        Cmd::new("gt_convert_solid")
            .on(PD)
            .create(|_| Box::new(crate::commands::SolidConversionCommand::default()))
            .order(1296),
    );
    r.item("tb_gt_mesh", 30, "gt_convert_solid");
    r.feature(crate::registry::FeatureHooks {
        kind: "SolidConversion",
        command: Some("gt_convert_solid"),
        tree_icon: "gt_convert_solid",
    });
}

/// `(key, English, Turkish)`: the UI is English only for now, so both
/// columns hold the English text.
const TEXT: &[(&str, &str, &str)] = &[
    (
        "tab_gen_texture",
        "GENERATIVE TEXTURE",
        "GENERATIVE TEXTURE",
    ),
    ("tb_gt_fields", "FIELDS", "FIELDS"),
    ("tb_gt_mesh", "MESH", "MESH"),
    ("tb_gt_surface", "SURFACE", "SURFACE"),
    ("gt_surface_texture", "Surface Texture", "Surface Texture"),
    (
        "gt_surface_texture_title",
        "Surface Texture Definition",
        "Surface Texture Definition",
    ),
    ("gt_image_texture", "Image Texture", "Image Texture"),
    (
        "gt_image_texture_title",
        "Image Texture Definition",
        "Image Texture Definition",
    ),
    ("gt_voronoi_fill", "Voronoi Fill", "Voronoi Fill"),
    ("gt_voxel_grid", "Voxel Grid", "Voxel Grid"),
    (
        "gt_voxel_grid_title",
        "Voxel Grid Definition",
        "Voxel Grid Definition",
    ),
    ("f_gt_voxel", "Voxel size", "Voxel size"),
    ("f_gt_band", "Band", "Band"),
    ("f_gt_smooth", "Smooth", "Smooth"),
    ("f_gt_holes", "Close holes up to (0: all)", "Close holes up to (0: all)"),
    (
        "f_gt_pieces",
        "Leave out pieces under, % of the largest",
        "Leave out pieces under, % of the largest",
    ),
    ("f_gt_holes_closed", "Holes closed", "Holes closed"),
    ("f_gt_largest_hole", "Largest hole", "Largest hole"),
    ("f_gt_pieces_gone", "Pieces left out", "Pieces left out"),
    (
        "err_gt_holes",
        "Larger holes are left open: raise Close holes up to, or set it to 0 for all",
        "Larger holes are left open: raise Close holes up to, or set it to 0 for all",
    ),
    (
        "err_gt_mesh_empty",
        "The mesh encloses nothing",
        "The mesh encloses nothing",
    ),
    (
        "err_gt_smooth",
        "Smooth reaches at most three voxels: lower it or take a larger voxel",
        "Smooth reaches at most three voxels: lower it or take a larger voxel",
    ),
    ("f_gt_keep_grid", "Keep in the part", "Keep in the part"),
    ("f_gt_kept_size", "Kept, kB", "Kept, kB"),
    ("f_gt_wall_most", "Wall at most", "Wall at most"),
    ("f_gt_radius_most", "Radius at most", "Radius at most"),
    ("gt_grade_stored", "From the kept field", "From the kept field"),
    (
        "err_gt_voxel",
        "The voxel size must be over 0.001 mm",
        "The voxel size must be over 0.001 mm",
    ),
    (
        "err_gt_grid",
        "The voxel grid kept in the part cannot be read",
        "The voxel grid kept in the part cannot be read",
    ),
    (
        "err_gt_grid_fine",
        "The voxel grid cannot be made",
        "The voxel grid cannot be made",
    ),
    (
        "err_gt_band",
        "A wall or an offset goes past the band of a voxel grid: raise its Band",
        "A wall or an offset goes past the band of a voxel grid: raise its Band",
    ),
    (
        "gt_voronoi_fill_title",
        "Voronoi Fill Definition",
        "Voronoi Fill Definition",
    ),
    (
        "prompt_gt_texture_faces",
        "Select the faces to texture (none: the whole body); then OK",
        "Select the faces to texture (none: the whole body); then OK",
    ),
    ("f_gt_depth", "Depth", "Depth"),
    ("f_gt_size", "Size ratio", "Size ratio"),
    ("f_gt_falloff", "Border falloff", "Border falloff"),
    ("f_gt_seed", "Seed", "Seed"),
    ("f_gt_mapping", "Mapping", "Mapping"),
    ("f_gt_texture_heading", "Texture", "Texture"),
    ("f_gt_image_width", "Image width", "Image width"),
    ("f_gt_image", "Image", "Image"),
    ("f_gt_image_load", "Load Image...", "Load Image..."),
    ("gt_tex_knurl_diamond", "Diamond knurl", "Diamond knurl"),
    ("gt_tex_knurl_straight", "Straight knurl", "Straight knurl"),
    ("gt_tex_dimples", "Dimples", "Dimples"),
    ("gt_tex_bumps", "Bumps", "Bumps"),
    ("gt_tex_grooves", "Grooves", "Grooves"),
    ("gt_tex_ribs", "Ribs", "Ribs"),
    ("gt_tex_voronoi", "Voronoi cells", "Voronoi cells"),
    ("gt_map_face_uv", "Face UV", "Face UV"),
    ("gt_map_planar", "Planar", "Planar"),
    ("gt_map_cylindrical", "Cylindrical", "Cylindrical"),
    (
        "err_gt_texture_uv",
        "Face UV mapping needs a planar, cylindrical or conical face first: pick one, or choose Planar or Cylindrical",
        "Face UV mapping needs a planar, cylindrical or conical face first: pick one, or choose Planar or Cylindrical",
    ),
    (
        "err_gt_texture_depth",
        "The depth must be over 0",
        "The depth must be over 0",
    ),
    (
        "err_gt_texture_cell",
        "The cell size must be over 0",
        "The cell size must be over 0",
    ),
    (
        "err_gt_texture_faces",
        "Faces can be chosen on a part body only: a texture over an implicit body covers all of it",
        "Faces can be chosen on a part body only: a texture over an implicit body covers all of it",
    ),
    (
        "err_gt_image_missing",
        "Load an image (Load Image...)",
        "Load an image (Load Image...)",
    ),
    ("err_gt_image", "The image cannot be read", "The image cannot be read"),
    (
        "err_gt_voronoi_values",
        "The cell and the wall must be over 0, the wall thinner than the cell",
        "The cell and the wall must be over 0, the wall thinner than the cell",
    ),
    // A fill by a rule.
    ("f_gt_wall_by", "Set by", ""),
    ("gt_wall_size", "Its size", ""),
    ("gt_wall_share", "Share of solid", ""),
    ("f_gt_share_goal", "Solid under the skin, %", ""),
    ("f_gt_wall_used", "Wall thickness", ""),
    ("f_gt_radius_used", "Strut radius", ""),
    ("f_gt_open", "Faces without a skin", ""),
    ("f_gt_one_side", "Fill one side of the wall", ""),
    ("f_gt_run", "Cells run", ""),
    ("gt_run_straight", "Straight", ""),
    ("gt_run_round", "Round an axis", ""),
    ("gt_run_round_even", "Round an axis, growing outwards", ""),
    ("f_gt_round", "Cells in a turn", ""),
    ("f_gt_true_radius", "True size at radius", ""),
    ("f_gt_ends", "Loose ends", ""),
    ("gt_ends_stay", "As the border cuts them", ""),
    ("gt_ends_drop", "Leave out", ""),
    ("gt_ends_net", "Join by a net", ""),
    ("f_gt_flat", "Leave out struts flatter than", ""),
    ("f_gt_bridge", "Unless shorter than", ""),
    ("f_gt_struts", "Whole struts", ""),
    ("f_gt_struts_out", "Struts left out", ""),
    ("f_gt_struts_net", "Struts of the net", ""),
    (
        "prompt_gt_axis",
        "Select an axis, a line or a plane: the cells run round it, or it is the build direction (none: Z)",
        "",
    ),
    (
        "prompt_gt_open",
        "Select faces of the body that get no skin: the fill shows there",
        "",
    ),
    (
        "err_gt_open_faces",
        "Faces without a skin are chosen of a part body",
        "",
    ),
    (
        "err_gt_rule_values",
        "Sizes must be over 0, the share between 0 and 100 %, the angle under 90 degrees",
        "",
    ),
    ("err_gt_round", "A turn needs 3 cells or more", ""),
    (
        "err_gt_net",
        "Only cubic cells have sides a net can run round: choose Cubic, or leave the loose ends out",
        "",
    ),
    (
        "err_gt_no_struts",
        "No strut is left: make the cells smaller, or keep the loose ends or the flat struts",
        "",
    ),
    (
        "err_gt_share",
        "This share cannot be had with these cells",
        "",
    ),
    (
        "err_gt_share_stored",
        "A thickness read from a field cannot follow a share: choose another thickness",
        "",
    ),
    (
        "err_gt_share_room",
        "Under the skins there is no room to fill",
        "",
    ),
    ("f_gt_once", "Once only", ""),
    ("f_gt_middle_u", "Middle, first way", ""),
    ("f_gt_middle_v", "Middle, second way", ""),
    ("f_gt_inverted", "Black stands out", ""),
    // The commands and their dialogs.
    ("gt_tpms_fill", "TPMS Fill", "TPMS Fill"),
    (
        "gt_tpms_fill_title",
        "TPMS Fill Definition",
        "TPMS Fill Definition",
    ),
    ("gt_lattice_fill", "Lattice Fill", "Lattice Fill"),
    (
        "gt_lattice_fill_title",
        "Lattice Fill Definition",
        "Lattice Fill Definition",
    ),
    ("gt_shell_field", "Shell Field", "Shell Field"),
    (
        "gt_shell_field_title",
        "Shell Field Definition",
        "Shell Field Definition",
    ),
    ("gt_field_boolean", "Field Boolean", "Field Boolean"),
    (
        "gt_field_boolean_title",
        "Field Boolean Definition",
        "Field Boolean Definition",
    ),
    ("gt_graph", "Implicit Graph", "Implicit Graph"),
    (
        "gt_graph_title",
        "Implicit Graph Definition",
        "Implicit Graph Definition",
    ),
    ("gt_implicit", "Implicit Body", "Implicit Body"),
    ("gt_convert_mesh", "Convert to Mesh", "Convert to Mesh"),
    (
        "gt_convert_mesh_title",
        "Convert to Mesh Definition",
        "Convert to Mesh Definition",
    ),
    ("gt_bake", "Bake", "Bake"),
    ("gt_bake_title", "Bake", "Bake"),
    // Prompts.
    (
        "prompt_gt_input",
        "Select a body or an implicit body; then OK",
        "Select a body or an implicit body; then OK",
    ),
    (
        "prompt_gt_input2",
        "Select the second body or implicit body; then OK",
        "Select the second body or implicit body; then OK",
    ),
    (
        "prompt_gt_direction",
        "Select a plane, a line or an axis for the grading direction (none: Z)",
        "Select a plane, a line or an axis for the grading direction (none: Z)",
    ),
    (
        "prompt_gt_faces",
        "Select faces of the body: the value is the first one near them",
        "Select faces of the body: the value is the first one near them",
    ),
    (
        "prompt_gt_keep_out",
        "Select faces of the body or other bodies to keep solid",
        "Select faces of the body or other bodies to keep solid",
    ),
    (
        "prompt_gt_source",
        "Select an implicit body; then OK",
        "Select an implicit body; then OK",
    ),
    // Fields.
    ("f_gt_input", "Body", "Body"),
    ("f_gt_input2", "Second", "Second"),
    ("f_gt_type", "Type", "Type"),
    ("f_gt_thickness", "Thickness", "Thickness"),
    ("f_gt_offset", "Offset", "Offset"),
    ("f_gt_cell", "Cell size", "Cell size"),
    ("f_gt_wall", "Wall thickness", "Wall thickness"),
    ("f_gt_skin", "Skin", "Skin"),
    ("f_gt_blend", "Blend", "Blend"),
    ("f_gt_preview_cell", "Preview cell", "Preview cell"),
    ("f_gt_radius", "Strut radius", "Strut radius"),
    ("f_gt_grading", "Grading", "Grading"),
    ("f_gt_grade", "Thickness", "Thickness"),
    ("f_gt_cell_grade", "Cell size", "Cell size"),
    ("f_gt_direction", "Direction", "Direction"),
    ("f_gt_faces", "Faces", "Faces"),
    ("f_gt_wall_end", "Wall at end", "Wall at end"),
    ("f_gt_wall_far", "Wall away", "Wall away"),
    ("f_gt_radius_end", "Radius at end", "Radius at end"),
    ("f_gt_radius_far", "Radius away", "Radius away"),
    ("f_gt_range", "Over", "Over"),
    ("f_gt_cell_end", "Cell at end", "Cell at end"),
    ("f_gt_keep_heading", "Keep solid", "Keep solid"),
    ("f_gt_keep_out", "Keep out", "Keep out"),
    ("f_gt_sleeve", "Sleeve", "Sleeve"),
    ("f_gt_param", "Parameter", "Parameter"),
    ("f_gt_graph", "Expression", "Expression"),
    ("f_gt_source", "Source", "Source"),
    ("f_gt_tolerance", "Tolerance", "Tolerance"),
    ("f_gt_method", "Method", "Method"),
    ("f_gt_triangles", "Triangles", "Triangles"),
    ("f_gt_volume", "Volume", "Volume"),
    ("f_gt_closed", "Closed", "Closed"),
    ("f_gt_state", "Note", "Note"),
    // Options.
    ("gt_type_shell", "Shell", "Shell"),
    ("gt_type_offset", "Offset", "Offset"),
    ("gt_tpms_gyroid", "Gyroid", "Gyroid"),
    ("gt_tpms_schwarz_p", "Schwarz P", "Schwarz P"),
    ("gt_tpms_diamond", "Diamond", "Diamond"),
    ("gt_tpms_iwp", "I-WP", "I-WP"),
    ("gt_tpms_neovius", "Neovius", "Neovius"),
    ("gt_tpms_frd", "F-RD", "F-RD"),
    ("f_gt_turn_x", "Turn cells about X", "Turn cells about X"),
    ("f_gt_turn_y", "Turn cells about Y", "Turn cells about Y"),
    ("f_gt_turn_z", "Turn cells about Z", "Turn cells about Z"),
    ("f_gt_shift_x", "Move cells along X", "Move cells along X"),
    ("f_gt_shift_y", "Move cells along Y", "Move cells along Y"),
    ("f_gt_shift_z", "Move cells along Z", "Move cells along Z"),
    ("gt_lattice_cubic", "Cubic", "Cubic"),
    ("gt_lattice_bcc", "Body-centred cubic", "Body-centred cubic"),
    ("gt_lattice_fcc", "Face-centred cubic", "Face-centred cubic"),
    ("gt_lattice_octet", "Octet truss", "Octet truss"),
    ("gt_lattice_kelvin", "Kelvin cell", "Kelvin cell"),
    ("gt_grade_constant", "Constant", "Constant"),
    (
        "gt_grade_linear",
        "Linear along a direction",
        "Linear along a direction",
    ),
    (
        "gt_grade_faces",
        "By distance from faces",
        "By distance from faces",
    ),
    ("gt_op_union", "Union", "Union"),
    ("gt_op_subtract", "Subtract", "Subtract"),
    ("gt_op_intersect", "Intersect", "Intersect"),
    (
        "gt_method_dual_contouring",
        "Dual contouring",
        "Dual contouring",
    ),
    ("gt_method_surface_nets", "Surface Nets", "Surface Nets"),
    (
        "gt_closed_yes",
        "Yes: a closed 2-manifold",
        "Yes: a closed 2-manifold",
    ),
    (
        "gt_closed_no",
        "No: open or non-manifold",
        "No: open or non-manifold",
    ),
    (
        "gt_closed_on_ok",
        "Checked on OK (quick preview)",
        "Checked on OK (quick preview)",
    ),
    // Errors and warnings.
    ("err_gt_missing", "Select the inputs", "Select the inputs"),
    (
        "err_gt_not_solid",
        "Select a solid body or an implicit body",
        "Select a solid body or an implicit body",
    ),
    (
        "err_gt_mesh_input",
        "A mesh has no field: make a Voxel Grid of it and select that",
        "A mesh has no field: make a Voxel Grid of it and select that",
    ),
    (
        "err_gt_unbound",
        "This texture came with the file without its expression: update the part first",
        "",
    ),
    (
        "err_gt_not_implicit",
        "Select an implicit body",
        "Select an implicit body",
    ),
    (
        "err_gt_graph",
        "The expression cannot be read",
        "The expression cannot be read",
    ),
    (
        "err_gt_unbounded",
        "The shape reaches to infinity: intersect it with a body",
        "The shape reaches to infinity: intersect it with a body",
    ),
    ("err_gt_empty", "The shape is empty", "The shape is empty"),
    (
        "err_gt_mesh",
        "The shape cannot be meshed",
        "The shape cannot be meshed",
    ),
    (
        "err_gt_too_fine",
        "Too fine for the limits: use a larger tolerance or cell",
        "Too fine for the limits: use a larger tolerance or cell",
    ),
    (
        "err_gt_direction",
        "Select a plane, a line or an axis: it gives no direction",
        "Select a plane, a line or an axis: it gives no direction",
    ),
    (
        "err_gt_face",
        "Select a face of the filled body",
        "Select a face of the filled body",
    ),
    (
        "err_gt_keep_input",
        "The filled body itself cannot be kept solid: select its faces or another body",
        "The filled body itself cannot be kept solid: select its faces or another body",
    ),
    (
        "err_gt_keep",
        "Select a face of the filled body or a solid body to keep solid",
        "Select a face of the filled body or a solid body to keep solid",
    ),
    (
        "err_tex_target",
        "Nothing to act on: put the feature in a geometrical set after a texture result",
        "Nothing to act on: put the feature in a geometrical set after a texture result",
    ),
    (
        "err_tex_tool",
        "The tool cannot be taken into the field",
        "The tool cannot be taken into the field",
    ),
    (
        "err_tex_mesh_boolean",
        "The mesh boolean with the tool failed",
        "The mesh boolean with the tool failed",
    ),
    (
        "err_tex_pattern_whole",
        "On a texture result, select the features to repeat: the whole result is not copied",
        "On a texture result, select the features to repeat: the whole result is not copied",
    ),
    (
        "err_tex_keep_specs",
        "On a texture result, the specifications are not kept: clear Keep specifications",
        "On a texture result, the specifications are not kept: clear Keep specifications",
    ),
    (
        "err_tex_pattern_object",
        "Select a Pad, Pocket, Shaft, Groove, Hole or a pattern of them made on the same texture result",
        "Select a Pad, Pocket, Shaft, Groove, Hole or a pattern of them made on the same texture result",
    ),
    (
        "err_gt_tolerance",
        "The tolerance must be more than 0",
        "The tolerance must be more than 0",
    ),
    (
        "warn_gt_coarse",
        "The preview was made coarser to fit the limits",
        "The preview was made coarser to fit the limits",
    ),
    (
        "warn_gt_coarse_walls",
        "Preview coarser than the walls: thin walls may break or vanish; Convert to Mesh for the part",
        "Preview coarser than the walls: thin walls may break or vanish; Convert to Mesh for the part",
    ),
    (
        "warn_gt_draft",
        "Quick preview on a coarser cell: the readings are approximate; the full mesh is made on OK",
        "Quick preview on a coarser cell: the readings are approximate; the full mesh is made on OK",
    ),
    (
        "warn_gt_tolerance",
        "The mesh strays further than the tolerance",
        "The mesh strays further than the tolerance",
    ),
    (
        "warn_gt_not_manifold",
        "The mesh is not a closed 2-manifold",
        "The mesh is not a closed 2-manifold",
    ),
    // Convert to Solid.
    ("gt_convert_solid", "Convert to Solid", "Convert to Solid"),
    (
        "gt_convert_solid_title",
        "Convert to Solid Definition",
        "Convert to Solid Definition",
    ),
    (
        "prompt_gt_convert_solid_source",
        "Select the Generative Texture result to convert; then OK",
        "Select the Generative Texture result to convert; then OK",
    ),
    ("f_gt_convert_solid_source", "Source", "Source"),
    ("f_gt_convert_solid_tolerance", "Tolerance", "Tolerance"),
    ("f_gt_convert_solid_budget", "Face budget", "Face budget"),
    ("f_gt_convert_solid_exact", "Exact faces", "Exact faces"),
    ("f_gt_convert_solid_state", "Note", "Note"),
    ("f_gt_solid_exact_faces", "Exact faces", "Exact faces"),
    ("f_gt_solid_planar_faces", "Facets", "Facets"),
    ("f_gt_solid_deviation", "Deviation", "Deviation"),
    ("f_gt_solid_state", "Faces", "Faces"),
    (
        "gt_solid_on_ok",
        "The solid is made on OK",
        "The solid is made on OK",
    ),
    ("gt_solid_budget_held", "Within the budget", "Within the budget"),
    (
        "gt_solid_budget_over",
        "Over the budget: the tolerance needs more faces",
        "Over the budget: the tolerance needs more faces",
    ),
    ("role_facet", "Facet", "Facet"),
    (
        "err_gt_convert_solid_no_source",
        "Select the Generative Texture result to convert",
        "Select the Generative Texture result to convert",
    ),
    (
        "err_gt_convert_solid_mesh",
        "This is an imported mesh. Convert to Solid takes a Generative Texture result: a fill, a field or a feature made on one",
        "",
    ),
    (
        "err_gt_convert_solid_source",
        "Select a Generative Texture result: a fill, a field or a feature made on one",
        "Select a Generative Texture result: a fill, a field or a feature made on one",
    ),
    (
        "err_gt_convert_solid_budget",
        "The face budget must be at least 1",
        "The face budget must be at least 1",
    ),
    (
        "err_gt_convert_solid_open",
        "The texture's mesh is not closed: it cannot bound a solid",
        "The texture's mesh is not closed: it cannot bound a solid",
    ),
    (
        "err_gt_convert_solid_failed",
        "The solid could not be built from the texture's mesh",
        "The solid could not be built from the texture's mesh",
    ),
    (
        "warn_gt_solid_budget",
        "More faces than the budget: the tolerance needs them",
        "More faces than the budget: the tolerance needs them",
    ),
];
