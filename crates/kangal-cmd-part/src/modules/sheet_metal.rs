// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `sheet_metal`: the first sheet metal tools
//! (docs/design/sheetmetal-core.md) on the SHEET METAL tab of the
//! ribbon: Sheet Metal Parameters, Wall, Wall On Edge and Fold/Unfold.

use crate::registry::{Cmd, FeatureHooks, Group, Place, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.share_group(PD, "tab_sheet_metal", "tb_sketcher", 10);
    r.group(Group {
        name: "tb_sheet_metal",
        place: Place::Ribbon(PD, "tab_sheet_metal"),
        order: 200,
        large: &["sm_parameters", "sm_wall", "sm_wall_on_edge", "sm_flange"],
        small: &[
            "sm_hem",
            "sm_tear_drop",
            "sm_rolled",
            "sm_transition",
            "sm_from_solid",
        ],
    });
    r.help(crate::help::sheet_metal::ENTRIES);
    r.strings(TEXT);
    r.strings(super::sheet_stamps::TEXT);
    r.strings(super::sheet_rolled::TEXT);
    r.command(
        Cmd::new("sm_parameters")
            .on(PD)
            .create(|cx| Box::new(crate::commands::SmParametersCommand::new(&cx.doc)))
            .order(1000),
    );
    r.item("tb_sheet_metal", 10, "sm_parameters");
    r.feature(FeatureHooks {
        kind: "SheetMetalParameters",
        command: Some("sm_parameters"),
        // A tree icon of its own: the row stands for the part's values
        // (thickness, bend radius), not the command.
        tree_icon: "sm_sheet_parameters",
    });
    r.command(
        Cmd::new("sm_wall")
            .on(PD)
            .create(|_| Box::new(crate::commands::SmWallCommand::default()))
            .order(1001),
    );
    r.item("tb_sheet_metal", 20, "sm_wall");
    r.feature(FeatureHooks {
        kind: "SmWall",
        command: Some("sm_wall"),
        tree_icon: "sm_wall",
    });
    r.command(
        Cmd::new("sm_wall_on_edge")
            .on(PD)
            .create(|_| Box::new(crate::commands::SmWallOnEdgeCommand::default()))
            .order(1002),
    );
    r.item("tb_sheet_metal", 30, "sm_wall_on_edge");
    r.feature(FeatureHooks {
        kind: "SmWallOnEdge",
        command: Some("sm_wall_on_edge"),
        tree_icon: "sm_wall_on_edge",
    });
    // Cuts and Bends group.
    r.group(Group {
        name: "tb_sm_cuts",
        place: Place::Ribbon(PD, "tab_sheet_metal"),
        order: 210,
        // Named, not left to the order of the list: a tool added between them
        // would take the button of one that is used in every part.
        large: &[
            "sm_cutout",
            "sm_bend_from_flat",
            "sm_fold_unfold",
            "sm_flat_dxf",
        ],
        small: &[
            "sm_corners",
            "sm_close",
            "sm_outline",
            "sm_stamp",
            "sm_mark",
            "sm_joggle",
        ],
    });
    r.command(
        Cmd::new("sm_flange")
            .on(PD)
            .create(|_| {
                Box::new(crate::commands::SmFlangeCommand::new(
                    crate::doc::SmFlangeShape::Flange,
                ))
            })
            .order(1010),
    );
    r.item("tb_sheet_metal", 32, "sm_flange");
    r.command(
        Cmd::new("sm_hem")
            .on(PD)
            .create(|_| {
                Box::new(crate::commands::SmFlangeCommand::new(
                    crate::doc::SmFlangeShape::Hem,
                ))
            })
            .order(1011),
    );
    r.item("tb_sheet_metal", 34, "sm_hem");
    r.command(
        Cmd::new("sm_tear_drop")
            .on(PD)
            .create(|_| {
                Box::new(crate::commands::SmFlangeCommand::new(
                    crate::doc::SmFlangeShape::TearDrop,
                ))
            })
            .order(1012),
    );
    r.item("tb_sheet_metal", 36, "sm_tear_drop");
    r.feature(FeatureHooks {
        kind: "SmFlange",
        command: Some("sm_flange"),
        tree_icon: "sm_flange",
    });
    r.command(
        Cmd::new("sm_cutout")
            .on(PD)
            .create(|_| Box::new(crate::commands::SmCutoutCommand::default()))
            .order(1013),
    );
    r.item("tb_sm_cuts", 10, "sm_cutout");
    r.feature(FeatureHooks {
        kind: "SmCutout",
        command: Some("sm_cutout"),
        tree_icon: "sm_cutout",
    });
    r.command(
        Cmd::new("sm_corners")
            .on(PD)
            .create(|cx| Box::new(crate::commands::SmCornersCommand::new(&cx.doc)))
            .order(1016),
    );
    r.item("tb_sm_cuts", 12, "sm_corners");
    r.feature(FeatureHooks {
        kind: "SmCorners",
        command: Some("sm_corners"),
        tree_icon: "sm_corners",
    });
    r.command(
        Cmd::new("sm_close")
            .on(PD)
            .create(|cx| Box::new(crate::commands::SmCloseCommand::new(&cx.doc)))
            .order(1018),
    );
    r.item("tb_sm_cuts", 13, "sm_close");
    r.feature(FeatureHooks {
        kind: "SmClose",
        command: Some("sm_close"),
        tree_icon: "sm_close",
    });
    r.command(
        Cmd::new("sm_rolled")
            .on(PD)
            .create(|_| Box::new(crate::commands::SmRolledCommand::default()))
            .order(1024),
    );
    r.item("tb_sheet_metal", 40, "sm_rolled");
    r.feature(FeatureHooks {
        kind: "SmRolled",
        command: Some("sm_rolled"),
        tree_icon: "sm_rolled",
    });
    r.command(
        Cmd::new("sm_transition")
            .on(PD)
            .create(|cx| Box::new(crate::commands::SmTransitionCommand::new(&cx.doc)))
            .order(1025),
    );
    r.item("tb_sheet_metal", 42, "sm_transition");
    r.feature(FeatureHooks {
        kind: "SmTransition",
        command: Some("sm_transition"),
        tree_icon: "sm_transition",
    });
    r.command(
        Cmd::new("sm_from_solid")
            .on(PD)
            .create(|cx| Box::new(crate::commands::SmFromSolidCommand::new(&cx.doc)))
            .order(1026),
    );
    r.item("tb_sheet_metal", 44, "sm_from_solid");
    r.feature(FeatureHooks {
        kind: "SmFromSolid",
        command: Some("sm_from_solid"),
        tree_icon: "sm_from_solid",
    });
    r.command(
        Cmd::new("sm_stamp")
            .on(PD)
            .create(|cx| Box::new(crate::commands::SmStampCommand::new(&cx.doc)))
            .order(1022),
    );
    r.item("tb_sm_cuts", 16, "sm_stamp");
    r.feature(FeatureHooks {
        kind: "SmStamp",
        command: Some("sm_stamp"),
        tree_icon: "sm_stamp",
    });
    r.command(
        Cmd::new("sm_mark")
            .on(PD)
            .create(|_| Box::new(crate::commands::SmMarkCommand::default()))
            .order(1023),
    );
    r.item("tb_sm_cuts", 17, "sm_mark");
    r.feature(FeatureHooks {
        kind: "SmMark",
        command: Some("sm_mark"),
        tree_icon: "sm_mark",
    });
    r.command(
        Cmd::new("sm_joggle")
            .on(PD)
            .create(|cx| Box::new(crate::commands::SmBendFromFlatCommand::joggle(&cx.doc)))
            .order(1019),
    );
    r.item("tb_sm_cuts", 22, "sm_joggle");
    r.command(
        Cmd::new("sm_outline")
            .on(PD)
            .create(|_| Box::new(crate::commands::SmOutlineCommand::default()))
            .order(1017),
    );
    r.item("tb_sm_cuts", 14, "sm_outline");
    r.feature(FeatureHooks {
        kind: "SmOutline",
        command: Some("sm_outline"),
        tree_icon: "sm_outline",
    });
    r.command(
        Cmd::new("sm_bend_from_flat")
            .on(PD)
            .create(|_| Box::new(crate::commands::SmBendFromFlatCommand::default()))
            .order(1014),
    );
    r.item("tb_sm_cuts", 20, "sm_bend_from_flat");
    r.feature(FeatureHooks {
        kind: "SmBendFromFlat",
        command: Some("sm_bend_from_flat"),
        tree_icon: "sm_bend_from_flat",
    });
    // A view state, not a feature: the session toggles it.
    r.command(Cmd::new("sm_fold_unfold").on(PD).order(1003));
    // Beside the bends: WALLS is full with the four
    // tools a part starts with.
    r.item("tb_sm_cuts", 30, "sm_fold_unfold");
    r.command(
        Cmd::new("sm_flat_dxf")
            .on(PD)
            .create(|_| Box::new(crate::commands::SmFlatDxfCommand::default()))
            .order(1015),
    );
    r.item("tb_sm_cuts", 40, "sm_flat_dxf");
}

/// `(key, English, Turkish)`: the UI is English only for now, so both
/// columns hold the English text.
const TEXT: &[(&str, &str, &str)] = &[
    ("tab_sheet_metal", "SHEET METAL", "SHEET METAL"),
    ("tb_sheet_metal", "WALLS", "WALLS"),
    ("role_bend", "Bend", "Bend"),
    // Sheet Metal Parameters.
    (
        "sm_parameters",
        "Sheet Metal Parameters",
        "Sheet Metal Parameters",
    ),
    (
        "sm_parameters_title",
        "Sheet Metal Parameters",
        "Sheet Metal Parameters",
    ),
    (
        "prompt_sm_parameters",
        "Set the sheet metal values; then OK",
        "Set the sheet metal values; then OK",
    ),
    ("f_sm_thickness", "Thickness", "Thickness"),
    (
        "f_sm_bend_radius",
        "Default Bend Radius",
        "Default Bend Radius",
    ),
    (
        "f_sm_min_bend_radius",
        "Minimum Bend Radius",
        "Minimum Bend Radius",
    ),
    ("f_sm_k_din", "K Factor by DIN", "K Factor by DIN"),
    ("f_sm_k_factor", "K Factor", "K Factor"),
    ("f_sm_gauge", "Gauge of the Shop", ""),
    ("sm_gauge_none", "None", ""),
    ("f_sm_table", "K Factor by Measured Bends", ""),
    ("f_sm_table_material", "Bends of", ""),
    ("sm_material_any", "Any material", ""),
    ("f_sm_table_held", "Held in the Part", ""),
    ("sm_table_held", "{} measured bends. Shop: {}", ""),
    ("f_sm_table_changed", "Changed in the Shop", ""),
    (
        "sm_table_changed",
        "The shop says something else today. The part keeps its rows until you take the new ones; flat size now and with them:",
        "",
    ),
    ("f_sm_table_take", "Take the New Rows", ""),
    ("f_sm_table_between", "Between Two Rows", ""),
    ("sm_between_evenly", "Evenly", ""),
    ("sm_between_nearest", "The nearest row", ""),
    ("sm_between_refuse", "Refuse the bend", ""),
    ("f_sm_table_outside", "Without a Row", ""),
    ("sm_outside_refuse", "Refuse the bend", ""),
    ("sm_outside_part", "K factor of the part", ""),
    ("f_sm_k_formula", "Own Formula for K of R, T and a", ""),
    ("f_sm_k_formula_note", "Note", ""),
    (
        "err_sm_k_formula",
        "The formula for the K factor cannot be used: it knows R, T and the angle a the sheet turns, and gives a number from 0 to 0.6",
        "",
    ),
    (
        "err_sm_table_row",
        "A measured bend held by the sheet metal parameters cannot be; take the rows of the shop again",
        "",
    ),
    (
        "err_sm_table_sheet",
        "The shop measured no bend in a sheet this thick: add a row in Shop Values, or let the part's K factor count without a row",
        "",
    ),
    (
        "err_sm_table_beyond",
        "This bend lies beyond the bends the shop measured: add a row in Shop Values, or let the part's K factor count without a row",
        "",
    ),
    (
        "err_sm_table_between",
        "The measured bends around this one are not all there: add a row in Shop Values, take the nearest one, or let the part's K factor count without a row",
        "",
    ),
    (
        "warn_sm_bend_length",
        "The bend is pressed shut and nobody knows its length: it adds none to the flat pattern. Measure one and type its length as a row of radius 0 under Measured Bends in Shop Values",
        "",
    ),
    ("f_sm_k_from", "Laid Flat By", ""),
    ("sm_k_by_bend", "typed at the bend", ""),
    ("sm_k_by_table", "from the measured bends of the shop: {}", ""),
    ("sm_k_by_formula", "from the part's own formula", ""),
    ("sm_k_by_part", "typed for the part", ""),
    ("sm_k_by_din", "by the DIN rule", ""),
    (
        "sm_k_by_nobody",
        "length not known: the bend is pressed shut and the shop has no measured bend for it",
        "",
    ),
    ("f_sm_extremity", "Bend Relief", "Bend Relief"),
    ("sm_relief_none", "None", "None"),
    ("sm_relief_square", "Square", "Square"),
    ("sm_relief_round", "Round", "Round"),
    ("f_sm_relief_l1", "Relief L1 (radial)", "Relief L1 (radial)"),
    ("f_sm_relief_l2", "Relief L2 (axial)", "Relief L2 (axial)"),
    ("f_sm_corner_relief", "Corner Relief", "Corner Relief"),
    ("sm_corner_none", "None", "None"),
    ("sm_corner_square", "Square", "Square"),
    ("sm_corner_round", "Round", "Round"),
    ("sm_corner_tear_drop", "Tear Drop", "Tear Drop"),
    (
        "f_sm_corner_default",
        "Corner Radius = Thickness + Radius",
        "Corner Radius = Thickness + Radius",
    ),
    ("f_sm_corner_radius", "Corner Radius", "Corner Radius"),
    (
        "err_sm_parameters_exist",
        "The part already has its sheet metal parameters",
        "The part already has its sheet metal parameters",
    ),
    (
        "err_sm_no_parameters",
        "The part has no sheet metal parameters: define them first",
        "The part has no sheet metal parameters: define them first",
    ),
    (
        "err_sm_thickness",
        "The sheet thickness must be greater than zero",
        "The sheet thickness must be greater than zero",
    ),
    (
        "err_sm_bend_radius",
        "The bend radius must be greater than zero",
        "The bend radius must be greater than zero",
    ),
    (
        "err_sm_radius_below_min",
        "The bend radius is below the minimum bend radius",
        "The bend radius is below the minimum bend radius",
    ),
    (
        "err_sm_k_factor",
        "The K factor must be between 0 and 0.6",
        "The K factor must be between 0 and 0.6",
    ),
    (
        "err_sm_corner_radius",
        "The corner relief radius must be greater than zero",
        "The corner relief radius must be greater than zero",
    ),
    (
        "err_sm_relief",
        "The relief lengths cannot be negative",
        "The relief lengths cannot be negative",
    ),
    // Wall.
    ("sm_wall", "Wall", "Wall"),
    ("sm_wall_title", "Wall Definition", "Wall Definition"),
    (
        "prompt_sm_wall_profile",
        "Select the profile sketch; then OK",
        "Select the profile sketch; then OK",
    ),
    ("f_sm_wall_profile", "Profile", "Profile"),
    ("f_sm_wall_position", "Sketch position", "Sketch position"),
    ("sm_position_extreme", "Extreme", "Extreme"),
    ("sm_position_middle", "Middle", "Middle"),
    (
        "f_sm_wall_invert",
        "Invert Material Side",
        "Invert Material Side",
    ),
    ("f_sm_wall_state", "Note", "Note"),
    ("f_sm_wall_good", "Good Side", ""),
    ("sm_good_none", "Both alike", ""),
    ("sm_good_bottom", "Under side of the thickness", ""),
    ("sm_good_top", "Upper side of the thickness", ""),
    (
        "err_sm_wall_no_sketch",
        "Select the profile sketch",
        "Select the profile sketch",
    ),
    (
        "err_sm_wall_domains",
        "The profile must make exactly one closed area",
        "The profile must make exactly one closed area",
    ),
    (
        "err_sm_wall_not_first",
        "A wall must be the first solid feature of its body",
        "A wall must be the first solid feature of its body",
    ),
    (
        "err_sm_no_body",
        "The sheet metal feature is not in a body",
        "The sheet metal feature is not in a body",
    ),
    (
        "err_sm_kernel",
        "The sheet metal feature cannot be built",
        "The sheet metal feature cannot be built",
    ),
    // Wall On Edge.
    ("sm_wall_on_edge", "Wall On Edge", "Wall On Edge"),
    (
        "sm_wall_on_edge_title",
        "Wall On Edge Definition",
        "Wall On Edge Definition",
    ),
    (
        "prompt_sm_wall_on_edge_edges",
        "Select edges of walls; then OK",
        "Select edges of walls; then OK",
    ),
    ("f_sm_wall_on_edge_height", "Height", "Height"),
    (
        "f_sm_wall_on_edge_height_type",
        "Height type",
        "Height type",
    ),
    ("sm_height_outer", "Outer Mould Line", "Outer Mould Line"),
    ("sm_height_inner", "Inner Mould Line", "Inner Mould Line"),
    (
        "sm_height_straight",
        "Straight (from the bend)",
        "Straight (from the bend)",
    ),
    ("f_sm_wall_on_edge_clearance", "Clearance", "Clearance"),
    ("f_sm_wall_on_edge_angle", "Angle", "Angle"),
    ("f_sm_wall_on_edge_edges", "Edges", "Edges"),
    (
        "f_sm_wall_on_edge_reverse",
        "Reverse Position",
        "Reverse Position",
    ),
    (
        "f_sm_wall_on_edge_invert",
        "Invert Material Side",
        "Invert Material Side",
    ),
    (
        "f_sm_wall_on_edge_own_radius",
        "Own Bend Radius",
        "Own Bend Radius",
    ),
    ("f_sm_wall_on_edge_radius", "Bend Radius", "Bend Radius"),
    ("f_sm_limits", "Part of the Edge", "Part of the Edge"),
    (
        "f_sm_limit_start",
        "Distance from Start",
        "Distance from Start",
    ),
    ("f_sm_limit_end", "Distance from End", "Distance from End"),
    ("f_sm_limit_relief", "Bend Relief", "Bend Relief"),
    ("sm_relief_part", "As the Part", "As the Part"),
    ("f_sm_own_k", "Own K Factor", "Own K Factor"),
    ("f_sm_k_own", "K Factor", "K Factor"),
    ("f_sm_wall_on_edge_state", "Note", "Note"),
    (
        "err_sm_wall_on_edge_no_edges",
        "Select an edge of a wall",
        "Select an edge of a wall",
    ),
    (
        "err_sm_not_wall_edge",
        "The edge is not a straight outer edge of a wall",
        "The edge is not a straight outer edge of a wall",
    ),
    (
        "err_sm_angle",
        "The angle must be between 0 and 180 degrees",
        "The angle must be between 0 and 180 degrees",
    ),
    (
        "err_sm_no_wall",
        "The body has no wall to start from",
        "The body has no wall to start from",
    ),
    (
        "err_sm_pick_folded",
        "This edge of the flat view has no folded edge: fold the part (Fold/Unfold) to pick it",
        "This edge of the flat view has no folded edge: fold the part (Fold/Unfold) to pick it",
    ),
    (
        "err_sm_after_other",
        "A wall on edge cannot follow a feature that is not sheet metal",
        "A wall on edge cannot follow a feature that is not sheet metal",
    ),
    (
        "err_sm_clearance",
        "The clearance cannot be negative",
        "The clearance cannot be negative",
    ),
    (
        "err_sm_edge_twice",
        "The same edge is selected twice",
        "The same edge is selected twice",
    ),
    ("tb_sm_cuts", "CUTS AND BENDS", "CUTS AND BENDS"),
    ("sm_cutout", "Cutout", "Cutout"),
    ("sm_cutout_title", "Cutout Definition", "Cutout Definition"),
    (
        "prompt_sm_cutout_profile",
        "Select the profile sketch; then OK",
        "Select the profile sketch; then OK",
    ),
    ("f_sm_cutout_profile", "Profile", "Profile"),
    ("f_sm_cutout_over", "Over bends", "Over bends"),
    ("f_sm_cutout_state", "Note", "Note"),
    (
        "err_sm_cutout_no_sketch",
        "Select the profile sketch",
        "Select the profile sketch",
    ),
    (
        "sm_corners",
        "Sheet Corners",
        "Sheet Corners",
    ),
    (
        "sm_corners_title",
        "Sheet Corners Definition",
        "Sheet Corners Definition",
    ),
    (
        "prompt_sm_corners_all",
        "Click corners that stay as they are, on their edges through the thickness; then OK",
        "Click corners that stay as they are, on their edges through the thickness; then OK",
    ),
    (
        "prompt_sm_corners_pick",
        "Click corners on their edges through the thickness; then OK",
        "Click corners on their edges through the thickness; then OK",
    ),
    (
        "f_sm_corners_which",
        "Corners",
        "Corners",
    ),
    (
        "sm_corners_all",
        "All free ones",
        "All free ones",
    ),
    (
        "sm_corners_picked",
        "Picked ones",
        "Picked ones",
    ),
    (
        "f_sm_corners_shape",
        "Shape",
        "Shape",
    ),
    (
        "sm_corners_round",
        "Round",
        "Round",
    ),
    (
        "sm_corners_cut",
        "Cut",
        "Cut",
    ),
    (
        "f_sm_corners_size",
        "Radius or length",
        "Radius or length",
    ),
    (
        "f_sm_corners_unequal",
        "Second length of its own",
        "Second length of its own",
    ),
    (
        "f_sm_corners_second",
        "Second length",
        "Second length",
    ),
    (
        "f_sm_corners_picked",
        "Corners picked",
        "Corners picked",
    ),
    (
        "f_sm_corners_except",
        "Except",
        "Except",
    ),
    (
        "f_sm_corners_hollow",
        "Inner corners of the outline too",
        "Inner corners of the outline too",
    ),
    (
        "f_sm_corners_openings",
        "Corners of openings too",
        "Corners of openings too",
    ),
    (
        "f_sm_corners_skip",
        "Skip at edges shorter than",
        "Skip at edges shorter than",
    ),
    (
        "f_sm_corners_fit",
        "Take what fits on short edges",
        "Take what fits on short edges",
    ),
    (
        "f_sm_corners_state",
        "Note",
        "Note",
    ),
    (
        "err_sm_corners_none",
        "Click a corner on its edge through the thickness, or take all free ones",
        "Click a corner on its edge through the thickness, or take all free ones",
    ),
    (
        "err_sm_corners_not_found",
        "The sheet has no free corner of the kind asked for",
        "The sheet has no free corner of the kind asked for",
    ),
    (
        "err_sm_corner_lost",
        "A picked corner is no free corner of the sheet: it needs two straight edges and may not end at a bend or a relief",
        "A picked corner is no free corner of the sheet: it needs two straight edges and may not end at a bend or a relief",
    ),
    (
        "warn_sm_corners_smaller",
        "Corners made smaller to fit their edges",
        "Corners made smaller to fit their edges",
    ),
    (
        "sm_outline",
        "Wall Outline",
        "Wall Outline",
    ),
    (
        "sm_outline_title",
        "Wall Outline Definition",
        "Wall Outline Definition",
    ),
    (
        "prompt_sm_outline_profile",
        "Select the sketch of the outline; then OK",
        "Select the sketch of the outline; then OK",
    ),
    (
        "f_sm_outline_profile",
        "Outline",
        "Outline",
    ),
    (
        "f_sm_outline_state",
        "Note",
        "Note",
    ),
    (
        "err_sm_outline_no_sketch",
        "Select the sketch of the outline",
        "Select the sketch of the outline",
    ),
    (
        "f_sm_cutout_flat",
        "Drawn in the flat",
        "Drawn in the flat",
    ),
    (
        "err_sm_home_lost",
        "The wall or bend this opening was drawn on is gone: pick the sketch again",
        "The wall or bend this opening was drawn on is gone: pick the sketch again",
    ),
    (
        "f_mirror_sheet",
        "As one sheet",
        "As one sheet",
    ),
    (
        "err_sm_pattern_mixed",
        "Cutouts are copied by themselves: take the other features out of the list",
        "Cutouts are copied by themselves: take the other features out of the list",
    ),
    (
        "err_sm_pattern_of_step",
        "A pattern of cutouts or a mirrored sheet cannot be copied again: list the cutouts themselves",
        "A pattern of cutouts or a mirrored sheet cannot be copied again: list the cutouts themselves",
    ),
    (
        "err_sm_pattern_specs",
        "Copies of a cutout keep no specifications: untick Keep specifications",
        "Copies of a cutout keep no specifications: untick Keep specifications",
    ),
    (
        "err_sm_cutout_not_made",
        "A cutout in the list was not made",
        "A cutout in the list was not made",
    ),
    (
        "warn_sm_copies_left",
        "Copies left out because they reach a bend or lie off the sheet",
        "Copies left out because they reach a bend or lie off the sheet",
    ),
    ("sm_flange", "Flange", "Flange"),
    ("sm_flange_title", "Flange Definition", "Flange Definition"),
    ("sm_hem", "Hem", "Hem"),
    ("sm_hem_title", "Hem Definition", "Hem Definition"),
    ("sm_tear_drop", "Tear Drop", "Tear Drop"),
    (
        "sm_tear_drop_title",
        "Tear Drop Definition",
        "Tear Drop Definition",
    ),
    (
        "prompt_sm_flange_edges",
        "Select edges of walls; then OK",
        "Select edges of walls; then OK",
    ),
    ("f_sm_flange_length", "Length", "Length"),
    ("f_sm_flange_length_type", "Length type", "Length type"),
    ("f_sm_flange_angle", "Angle", "Angle"),
    ("f_sm_flange_edges", "Edges", "Edges"),
    (
        "f_sm_flange_reverse",
        "Reverse Direction",
        "Reverse Direction",
    ),
    (
        "f_sm_flange_own_radius",
        "Own Bend Radius",
        "Own Bend Radius",
    ),
    ("f_sm_flange_radius", "Bend Radius", "Bend Radius"),
    ("f_sm_flange_state", "Note", "Note"),
    ("sm_bend_from_flat", "Bend From Flat", "Bend From Flat"),
    (
        "sm_bend_from_flat_title",
        "Bend From Flat Definition",
        "Bend From Flat Definition",
    ),
    (
        "prompt_sm_bend_profile",
        "Select the sketch of the bend lines; then OK",
        "Select the sketch of the bend lines; then OK",
    ),
    ("f_sm_bend_profile", "Bend lines", "Bend lines"),
    ("f_sm_bend_angle", "Angle", "Angle"),
    (
        "f_sm_bend_reverse",
        "Reverse Direction",
        "Reverse Direction",
    ),
    ("f_sm_bend_flip_fixed", "Flip Fixed Side", "Flip Fixed Side"),
    ("f_sm_bend_own_radius", "Own Bend Radius", "Own Bend Radius"),
    ("f_sm_bend_radius_own", "Bend Radius", "Bend Radius"),
    ("f_sm_bend_line", "Line Is At", "Line Is At"),
    ("sm_line_middle", "Middle of the bend", "Middle of the bend"),
    ("sm_line_start", "Start of the bend", "Start of the bend"),
    ("sm_line_end", "End of the bend", "End of the bend"),
    ("f_sm_bend_state", "Note", "Note"),
    (
        "err_sm_bend_no_sketch",
        "Select the sketch of the bend lines",
        "Select the sketch of the bend lines",
    ),
    (
        "err_sm_bend_not_line",
        "A bend line sketch holds lines only",
        "A bend line sketch holds lines only",
    ),
    (
        "err_sm_bend_no_wall_under",
        "A bend line does not lie on a wall",
        "A bend line does not lie on a wall",
    ),
    // Walls told by their neighbours, hems by their gap, closed corners.
    ("f_sm_wall_length", "Length", ""),
    ("f_sm_wall_back", "Length on the Other Side", ""),
    ("f_sm_wall_stays", "Wall That Stays Flat", ""),
    ("f_sm_wall_own_radius", "Own Bend Radius", ""),
    ("f_sm_wall_radius", "Bend Radius", ""),
    ("err_sm_wall_line_curve", "The open line of a wall holds lines and arcs only", ""),
    ("err_sm_wall_line_second", "An open line starts a sheet: add walls to this one with closed profiles or on its edges", ""),
    ("err_sm_wall_length", "The walls of an open line need a length greater than zero", ""),
    ("f_sm_wall_on_edge_place", "Bend Place", ""),
    ("sm_place_inside", "Material inside the edge", ""),
    ("sm_place_outside", "Material outside the edge", ""),
    ("sm_place_bend", "Bend outside the edge", ""),
    ("sm_place_outermost", "Outermost point at the edge", ""),
    ("f_sm_up_to", "Up to a Face", ""),
    ("f_sm_up_to_face", "Face or Plane", ""),
    ("f_sm_up_to_offset", "Stop Before It", ""),
    ("prompt_sm_up_to_face", "Select the flat face or plane the wall goes up to; then OK", ""),
    ("f_sm_angle_by", "Angle by a Face", ""),
    ("f_sm_angle_by_face", "Face or Plane", ""),
    ("f_sm_angle_by_way", "The Wall Stands", ""),
    ("sm_angle_parallel", "Parallel to it", ""),
    ("sm_angle_square", "Square to it", ""),
    ("prompt_sm_angle_face", "Select the flat face or plane that gives the angle; then OK", ""),
    ("err_sm_no_face", "Select the flat face or plane", ""),
    ("f_sm_ends", "Leaning Ends", ""),
    ("f_sm_end_start", "Lean at the Start", ""),
    ("f_sm_end_end", "Lean at the End", ""),
    ("f_sm_limit_way", "Told By", ""),
    ("sm_way_distances", "Distances from both ends", ""),
    ("sm_way_centred", "Width and middle", ""),
    ("sm_way_start", "Distance from the start and width", ""),
    ("sm_way_end", "Distance from the end and width", ""),
    ("f_sm_limit_width", "Width", ""),
    ("f_sm_limit_centre", "Middle as a Share of the Edge", ""),
    ("f_sm_limit_relief_own", "Own Relief Size", ""),
    ("f_sm_limit_relief_depth", "Relief Depth", ""),
    ("f_sm_limit_relief_width", "Relief Width", ""),
    ("err_sm_limit_width", "The wall does not fit on its edge at this place and width. The edge is this long", ""),
    ("f_sm_hem_form", "Form", ""),
    ("sm_hem_radius", "By its bend radius", ""),
    ("sm_hem_open", "Open, by the gap", ""),
    ("sm_hem_closed", "Pressed shut", ""),
    ("sm_hem_rolled", "Rolled round a wire", ""),
    ("f_sm_hem_gap", "Gap or Wire Diameter", ""),
    ("f_sm_hem_roll", "Rolled By", ""),
    ("f_sm_hem_measured", "Measured Flat Length", ""),
    ("f_sm_hem_flat", "Flat Length of the Bend", ""),
    ("err_sm_hem_gap", "The gap of a hem, or the wire in it, must be greater than zero", ""),
    ("err_sm_hem_roll", "The rolled edge runs into its own sheet, or turns by less than 180 degrees: shorten its straight end or roll it less", ""),
    ("err_sm_hem_flat", "No place of the neutral layer gives this flat length. It can lie between", ""),
    ("sm_close", "Close Corner", ""),
    ("sm_close_title", "Close Corner Definition", ""),
    ("prompt_sm_close_all", "Click the end of a wall whose corner stays open; then OK", ""),
    ("prompt_sm_close_pick", "Click the end of a wall at each corner to close; then OK", ""),
    ("f_sm_close_which", "Corners", ""),
    ("f_sm_close_picked", "Ends of Walls", ""),
    ("f_sm_close_except", "Except", ""),
    ("f_sm_close_form", "The Walls Meet", ""),
    ("sm_close_edges", "Edge to edge", ""),
    ("sm_close_over", "One over the other", ""),
    ("f_sm_close_swap", "The Other Wall Goes Over", ""),
    ("f_sm_close_cover", "Share Covered", ""),
    ("f_sm_close_gap", "Gap", ""),
    ("f_sm_close_state", "Note", ""),
    ("err_sm_close_none", "Click the end of a wall, or take all corners", ""),
    ("err_sm_close_no_corner", "The sheet has no corner between two walls that stand beside each other", ""),
    ("err_sm_close_lost", "A picked edge is not the end of a wall that has another wall beside it", ""),
    ("err_sm_close_twice", "The same corner is picked twice", ""),
    ("sm_joggle", "Joggle", ""),
    ("sm_joggle_title", "Joggle Definition", ""),
    ("f_sm_joggle_height", "Height of the Step", ""),
    ("err_sm_joggle_angle", "A joggle turns the sheet by at most 90 degrees: its angle is 90 degrees or more", ""),
    ("f_sm_bend_which", "Line", ""),
    ("f_sm_bend_own_angle", "Own Angle for This Line", ""),
    ("f_sm_bend_line_angle", "Its Angle", ""),
    ("sm_line_outer", "Outer corner after bending", ""),
    // Fold/Unfold.
    ("sm_fold_unfold", "Fold/Unfold", "Fold/Unfold"),
    ("sm_flat_dxf", "Flat Pattern as DXF", "Flat Pattern as DXF"),
    (
        "prompt_sm_flat_dxf",
        "Select the sheet metal body to write flat",
        "Select the sheet metal body to write flat",
    ),
    ("f_sm_dxf_body", "Body", "Body"),
    ("f_sm_dxf_size", "Flat Size", "Flat Size"),
    ("f_sm_dxf_note", "Note", "Note"),
    ("f_sm_dxf_bends", "Bend Lines", "Bend Lines"),
    ("f_sm_dxf_notes", "Bend Notes", "Bend Notes"),
    ("f_sm_dxf_stamps", "Outlines of Stamps", ""),
    ("f_sm_dxf_marks", "Marks", ""),
    ("f_sm_dxf_good", "Good Side Lies", ""),
    ("sm_good_up", "Up", ""),
    ("sm_good_down", "Down", ""),
    ("f_sm_dxf_factors", "Bends Laid Flat By", ""),
    (
        "f_sm_dxf_turned",
        "Seen From the Other Side",
        "Seen From the Other Side",
    ),
    (
        "sm_dxf_missing",
        "Not in the flat pattern, made after the last sheet metal feature",
        "Not in the flat pattern, made after the last sheet metal feature",
    ),
    (
        "err_sm_dxf_no_body",
        "Select a sheet metal body",
        "Select a sheet metal body",
    ),
    (
        "err_sm_dxf_no_sheet",
        "A DXF of a part is its sheet metal laid flat, and this body has no sheet metal wall. For the outline of one flat face use Outline as DXF; for views of the part make a drawing of it and export that",
        "",
    ),
    (
        "err_sm_dxf_no_pattern",
        "The walls of this body overlap when they are laid flat",
        "The walls of this body overlap when they are laid flat",
    ),
];
