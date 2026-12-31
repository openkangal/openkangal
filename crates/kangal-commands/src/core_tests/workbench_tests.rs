// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `workbench` with the built-in modules installed.

use crate::registry::registry;
use crate::workbench::*;

#[test]
fn a_ribbon_can_have_several_tabs_of_groups() {
    // A workbench whose ribbon has two tabs, to exercise the structure
    // that no real workbench needs yet.
    let select = ribbon_end()[0];
    let filter = ribbon_end()[1];
    let modify = workbench(WorkbenchId::Sketcher).groups()[1];
    let first: &'static [Toolbar] = Box::leak(Box::new([select]));
    let second: &'static [Toolbar] = Box::leak(Box::new([filter, modify]));
    let tabs: &'static [Tab] = Box::leak(Box::new([
        Tab {
            name: "tab_tools",
            toolbars: first,
        },
        Tab {
            name: "tab_tools",
            toolbars: second,
        },
    ]));
    let two_tabs = Workbench {
        id: WorkbenchId::Sketcher,
        name: "wb_sketcher",
        tabs,
        finish: None,
    };
    let names: Vec<_> = two_tabs.groups().iter().map(|g| g.name).collect();
    assert_eq!(names, ["tb_select", "tb_selection_filter", "tb_modify"]);
    assert_eq!(two_tabs.tabs[1].toolbars.len(), 2);
    // Part Design has the SOLID and SURFACE tabs, the
    // Sketcher one tab: nothing to show.
    let tabs = |id| {
        workbench(id)
            .tabs
            .iter()
            .map(|t| t.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        tabs(WorkbenchId::PartDesign),
        [
            "tab_solid",
            "tab_composites",
            "tab_surface",
            "tab_sheet_metal",
            "tab_pipes",
            "tab_machines",
            "tab_freeform",
            "tab_gen_texture",
            "tab_artisan",
            "tab_manufacturing",
            "tab_machining",
        ]
    );
    assert_eq!(tabs(WorkbenchId::Sketcher), ["tab_tools"]);
}

#[test]
fn the_start_menu_names_real_workbenches_and_tabs() {
    let mut names = Vec::new();
    for c in START_MENU {
        assert!(registry().text(c.name).is_some(), "no text for {}", c.name);
        // A drawer without rows is announced ("coming soon").
        assert_eq!(c.entries.is_empty(), c.name == "start_electrical");
        for e in c.entries {
            assert!(registry().text(e.name).is_some(), "no text for {}", e.name);
            assert!(!names.contains(&e.name), "{} twice", e.name);
            names.push(e.name);
            if let Some(tab) = e.tab {
                let wb = workbench(e.workbench);
                assert!(wb.tabs.iter().any(|t| t.name == tab), "{}: {tab}", e.name);
            }
        }
    }
    // Every workbench but the Sketcher (entered by a sketch) can be
    // chosen; a workbench's own row has its name.
    for wb in workbenches()
        .iter()
        .filter(|wb| wb.id != WorkbenchId::Sketcher)
    {
        assert!(
            start_entries().any(|e| e.workbench == wb.id && e.name == wb.name),
            "{} has no Start menu row",
            wb.name
        );
    }
    assert_eq!(
        start_entry("wb_generative_shape_design").map(|e| (e.workbench, e.tab)),
        Some((WorkbenchId::PartDesign, Some("tab_surface")))
    );
    assert!(start_entry("wb_sketcher").is_none());
}

#[test]
fn families_cover_each_command_at_most_once_and_stay_in_their_group() {
    // (command, family): a family shared by groups of several workbenches
    // (Measure) is one family.
    let mut seen: Vec<(&str, &str)> = Vec::new();
    for g in every_group() {
        for f in g.families {
            assert!(f.commands.len() >= 2, "{} is no family", f.name);
            for c in f.commands {
                assert!(g.commands.contains(c), "{c} is not in {}", g.name);
                if seen.contains(&(c, f.name)) {
                    continue;
                }
                assert!(!seen.iter().any(|s| s.0 == *c), "{c} is in two families");
                seen.push((c, f.name));
                assert!(command_info(c).is_some(), "unknown command {c}");
            }
            // Members of a family are side by side, so it has one place.
            let at: Vec<_> = f
                .commands
                .iter()
                .map(|c| g.commands.iter().position(|x| x == c).unwrap())
                .collect();
            assert!(at.windows(2).all(|w| w[1] == w[0] + 1), "{}", f.name);
            assert!(!g.commands.contains(&f.name), "family name is an id");
        }
    }
    assert!(seen.len() >= 15);
}

#[test]
fn every_sketcher_command_is_in_exactly_one_group() {
    let wb = workbench(WorkbenchId::Sketcher);
    for c in commands().iter().filter(|c| c.workbench == Some(wb.id)) {
        let groups: Vec<_> = wb
            .groups()
            .into_iter()
            .filter(|g| g.commands.contains(&c.id))
            .map(|g| g.name)
            .collect();
        if wb.finish == Some(c.id) {
            assert!(groups.is_empty(), "{}", c.id);
        } else if !tool_options().contains(&c.id) || !groups.is_empty() {
            assert_eq!(groups.len(), 1, "{} is in {groups:?}", c.id);
        }
    }
    // Part Design: the same for the commands its ribbon offers.
    let pd = workbench(WorkbenchId::PartDesign);
    for c in [
        "sketch",
        "pad",
        "pocket",
        "shaft",
        "groove",
        "hole",
        "part_translation",
        "part_rotation",
        "part_symmetry",
    ] {
        let n = pd
            .groups()
            .iter()
            .filter(|g| g.commands.contains(&c))
            .count();
        assert_eq!(n, 1, "{c}");
    }
}

#[test]
fn mode_families_are_families_of_drawing_tools() {
    for name in mode_families() {
        let f = family(name).unwrap_or_else(|| panic!("{name} is no family"));
        assert!(f.commands.len() > 1, "{name}");
    }
    assert_eq!(
        mode_family("circle_3pt").map(|f| f.name),
        Some("fam_circle")
    );
    assert_eq!(mode_family("polygon"), None, "Shapes are not modes");
    assert_eq!(mode_family("line"), None);
    assert!(!commands().iter().any(|c| c.id == "element_axis"));
}

#[test]
fn items_put_a_family_where_its_first_member_is() {
    let create = workbench(WorkbenchId::Sketcher).groups()[0];
    let keys: Vec<_> = create.items().iter().map(Item::key).collect();
    assert_eq!(
        keys,
        [
            "profile",
            "line",
            "line_bitangent",
            "line_normal",
            "line_infinite",
            "line_bisecting",
            "fam_rectangle",
            "parallelogram_centered",
            "fam_circle",
            "circle_coordinates",
            "circle_tritangent",
            "fam_ellipse",
            "spline",
            "sketch_connect",
            "fam_conic",
            "fam_arc",
            "fam_shapes",
            "fam_point",
            "points_on_curve",
            "axis",
            "sketch_text",
            "sketch_insert_file",
            "sketch_table_curve",
            "sketch_formula_curve",
            "sketch_cam"
        ]
    );
    assert_eq!(create.item_of("arc_3pt"), create.item_of("fam_arc"));
    assert_eq!(family_of("chamfer").map(|f| f.name), Some("fam_corner"));
    assert_eq!(family_of("line"), None);
}

/// The entries of `known` are all in `now`, in their order. Others may stand
/// between them: a new command needs no line here.
#[track_caller]
fn keeps_order(now: &[&str], known: &[&str]) {
    let kept: Vec<_> = now.iter().filter(|i| known.contains(i)).copied().collect();
    assert_eq!(kept, known);
}

/// The tables the modules build keep the order of the ones listed here; the
/// others may stand anywhere.
#[test]
fn the_registered_tables_keep_their_old_order() {
    let ids: Vec<_> = commands().iter().map(|c| c.id).collect();
    assert_eq!(
        &ids[..7],
        ["new", "open", "save", "save_as", "save_all", "exit", "undo"]
    );
    // Assembly Design registers without order keys, after the part
    // workbenches; only Drafting, Structural Analysis (4f) and design graphs
    // come after it.
    let end = ids.iter().position(|i| *i == "asm_clash").unwrap() + 1;
    // The second and third Assembly Design blocks come after Check Clash.
    keeps_order(
        &ids[end..],
        &[
            "asm_snap",
            "asm_smart_move",
            "asm_replace_component",
            "asm_reuse_pattern",
            "asm_symmetry",
            "asm_fix_together",
            "asm_quick_constraint",
            "asm_change_constraint",
            "asm_analyze_constraints",
            "asm_dof_analysis",
            "asm_dependencies",
            "asm_sectioning",
            "asm_generate_numbering",
            "asm_tree_reorder",
            "asm_multi_instantiation",
            "asm_fast_multi_instantiation",
            "asm_distance",
            "asm_flexible",
            "asm_insert_at",
            "asm_bill",
            "asm_tolerance_chain",
            "asm_component_state",
            "asm_loading",
            "asm_stand_in",
            "asm_move_into",
            "asm_new_part_at",
            "asm_drill",
            "asm_weld",
            "asm_weld_list",
            "asm_component_size",
            "asm_versions",
            "asm_taking_apart",
        ],
    );
    let after = ids.iter().position(|i| *i == "asm_bill").unwrap() + 1;
    assert!(
        ids[after..].iter().all(|i| i.starts_with("drw_")
            || i.starts_with("ana_")
            || i.starts_with("graph_")
            || matches!(
                *i,
                "new_drawing"
                    | "new_analysis"
                    | "new_design_graph"
                    | "part_bill"
                    | "asm_tolerance_chain"
                    | "asm_component_state"
                    | "asm_loading"
                    | "asm_stand_in"
                    | "asm_move_into"
                    | "asm_new_part_at"
                    | "asm_drill"
                    | "asm_weld"
                    | "asm_weld_list"
                    | "asm_component_size"
                    | "asm_versions"
                    | "asm_taking_apart"
                    | "asm_middle"
                    | "asm_equal_gaps"
                    | "asm_frame"
                    | "asm_copy_constraints"
                    | "asm_row_edit"
                    | "asm_set_free"
            )),
        "{:?}",
        &ids[after..]
    );
    // Generative Texture (Lattice Fill, Convert to Solid, surface textures and
    // Voronoi) registers without order keys too, before the vault and Assembly
    // Design.
    let known = [
        "new_from",
        "gt_tpms_fill",
        "gt_shell_field",
        "gt_field_boolean",
        "gt_graph",
        "gt_convert_mesh",
        "gt_bake",
        "gt_lattice_fill",
        "gt_convert_solid",
        "gt_voronoi_fill",
        "gt_surface_texture",
        "gt_image_texture",
        "vault_new",
        "vault_open",
        "gt_infill",
        "vault_save",
        "vault_open_item",
        "vault_check_out",
        "vault_check_in",
        "vault_undo_check_out",
        "vault_promote",
        "vault_demote",
        "vault_revise",
        "vault_where_used",
        "vault_impact",
        "vault_history",
        "vault_compare",
        "vault_search",
        "vault_baselines",
        "vault_changes",
        "vault_verify",
        "compare_shapes",
        "new_product",
        "asm_new_component",
        "asm_new_product",
        "asm_new_part",
        "asm_existing_component",
        "asm_rename",
        "asm_manipulation",
        "compass_edit",
        "compass_reset",
        "asm_explode",
        "asm_fix",
        "asm_coincidence",
        "asm_contact",
        "asm_offset",
        "asm_angle",
        "asm_constraint_edit",
        "asm_constraint_toggle",
        "asm_update",
        "asm_part_number_conflict",
        "asm_clash",
    ];
    keeps_order(&ids[..end], &known);
    keeps_order(
        file_commands(),
        &[
            "new",
            "new_from",
            "new_product",
            "new_drawing",
            "new_analysis",
            "open",
            "close",
            "save",
            "save_as",
            "save_as_new",
            "save_all",
            "import",
            "open_parts",
            "save_management",
            "send_to_directory",
            "export",
            "drawing_print",
            "drawing_export_pdf",
            "drawing_export_dxf",
            "drawing_export_svg",
            "view_picture",
            "export_drawings",
            "properties",
            "desk",
            "exit",
        ],
    );
    keeps_order(
        tools_menu_commands(),
        &[
            "options",
            "shortcuts",
            "customize",
            "command_list",
            "standard_layout",
            "update_diagnosis",
            "formula",
            "know_law",
            "know_design_table",
            "know_rule",
            "know_check",
            "know_equal",
            "know_inspector",
            "know_sizes",
            "artisan_create",
            "macro_record",
            "journal_save",
            "journal_run",
        ],
    );
    keeps_order(
        edit_commands(),
        &[
            "undo",
            "redo",
            "repeat_last",
            "delete",
            "object_properties",
            "cut",
            "links",
            "copy",
            "paste",
            "paste_special",
            "update",
            "compute_again",
        ],
    );
    keeps_order(
        view_menu_commands(),
        &[
            "view_specifications",
            "view_origin_axes",
            "view_zebra",
            "view_curvature_comb",
            "center_graph",
            "reframe_on",
            "zoom_area",
            "view_full_screen",
            "view_section",
            "view_section_on",
        ],
    );
    keeps_order(
        scene_menu_commands(),
        &[
            "view_magnifier",
            "view_ground",
            "view_depth_effect",
            "view_appearance",
            "view_lighting",
            "view_smooth_fast",
            "view_smooth_automatic",
            "view_smooth_fine",
            "view_smooth_finest",
            "view_accuracy",
            "view_frame_time",
        ],
    );
    keeps_order(
        theme_menu_commands(),
        &[
            "theme_background",
            "theme_dark",
            "theme_light",
            "theme_high_contrast",
            "background_dark",
            "background_light",
            "view_background",
        ],
    );
    keeps_order(
        tree_menu_commands(),
        &[
            "tree_filter",
            "tree_collapse_all",
            "tree_expand_first",
            "tree_expand_second",
            "tree_expand_all",
            "tree_check_names",
        ],
    );
    keeps_order(
        window_menu_commands(),
        &[
            "window_next",
            "window_previous",
            "window_tile_horizontal",
            "window_tile_vertical",
            "window_cascade",
        ],
    );
    keeps_order(
        render_style(),
        &[
            "view_perspective",
            "view_parallel",
            "view_shading_sharp",
            "view_hidden_removed",
            "view_material_edges",
            "view_custom",
            "view_custom_style",
        ],
    );
    assert_eq!(
        quick_access().commands,
        ["new", "open", "save", "undo", "redo", "update"]
    );
    keeps_order(
        no_document().commands,
        &[
            "new",
            "new_product",
            "new_drawing",
            "new_analysis",
            "open",
            "options",
            "shortcuts",
        ],
    );
    let names = |gs: &[Toolbar]| gs.iter().map(|g| g.name).collect::<Vec<_>>();
    keeps_order(
        &names(common_toolbars()),
        &[
            "tb_standard",
            "tb_view",
            "tb_view_mode",
            "tb_select",
            "tb_selection_filter",
            "tb_data",
        ],
    );
    keeps_order(
        &names(&workbench(WorkbenchId::PartDesign).groups()),
        &[
            "tb_sketcher",
            "tb_reference",
            "tb_sketch_based",
            "tb_dress_up",
            "tb_surface_based",
            "tb_transform",
            "tb_bodies",
            "tb_inspect",
            "tb_wireframe",
            "tb_surfaces",
            "tb_gsd_operations",
            "tb_gsd_analysis",
            "tb_sheet_metal",
            "tb_sm_cuts",
            "tb_ff_surfaces",
            "tb_ff_control",
            "tb_gt_fields",
            "tb_gt_surface",
            "tb_gt_mesh",
            "tb_gt_from_mesh",
            "tb_ab_graph",
            "tb_ab_inputs",
            "tb_ab_items",
            "tb_ab_math",
            "tb_ab_lists",
            "tb_ab_points",
            "tb_ab_curves",
            "tb_ab_surfaces",
            "tb_ab_bodies",
            "tb_ab_transform",
            "tb_ab_fields",
            "tb_ab_output",
        ],
    );
    keeps_order(
        &names(&workbench(WorkbenchId::Sketcher).groups()),
        &[
            "tb_profile",
            "tb_modify",
            "tb_constraint",
            "tb_sketch_tools",
            "tb_tools_2d",
        ],
    );
    let sk = workbench(WorkbenchId::Sketcher).groups();
    keeps_order(
        sk[1].commands,
        &[
            "corner",
            "chamfer",
            "trim",
            "quick_trim",
            "break",
            "close_arc",
            "complement",
            "mirror",
            "symmetry",
            "translate",
            "rotate",
            "scale",
            "offset",
            "sketch_pattern",
            "project_3d",
            "intersect_3d",
        ],
    );
    keeps_order(
        sk[3].palette,
        &[
            "element_toggle",
            "snap_to_point",
            "grid_display",
            "geometrical_constraints",
            "dimensional_constraints",
            "snap_3d",
        ],
    );
    let tree: Vec<_> = tree_menu()
        .iter()
        .map(|e| match e {
            TreeMenuEntry::Command(id) => id,
            TreeMenuEntry::Separator => "-",
            TreeMenuEntry::Definition => "def",
        })
        .collect();
    keeps_order(
        &tree,
        &[
            "center_graph",
            "reframe_on",
            "-",
            "def",
            "change_sketch_support",
            "hide_show",
            "delete",
            "object_properties",
            "replace_solid",
            "-",
            "define_in_work_object",
            "reorder",
            "parents_children",
            "deactivate",
            "activate",
            "-",
            "cut",
            "copy",
            "paste",
            "paste_special",
            "rename",
        ],
    );
    // Only membership matters for the mode families.
    let mut modes = mode_families().to_vec();
    modes.sort_unstable();
    keeps_order(
        &modes,
        &[
            "fam_3d_geometry",
            "fam_arc",
            "fam_circle",
            "fam_measure",
            "fam_point",
            "fam_rectangle",
        ],
    );
    assert_eq!(view_bar().palette, view_bar().commands);
}
