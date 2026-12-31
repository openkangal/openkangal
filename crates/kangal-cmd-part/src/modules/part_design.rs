// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `part_design`: The Part Design workbench and its sketch-based and dress-up features.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{FeatureHooks, Group, Place};
use crate::workbench::TreeMenuEntry;
use crate::workbench::WorkbenchId::PartDesign as PD;
use crate::workbench::WorkbenchId::Sketcher as SK;

mod dress_up_words;
mod effect_words;
mod face_words;
mod hole_words;

pub fn register(r: &mut Registrar) {
    r.settings(crate::settings::ROWS);
    r.strings(crate::settings::TEXTS);
    r.command(
        Cmd::new("sketch")
            .on(PD)
            .create(|cx| Box::new(sketch::SketchCommand::remembered(&cx.memory)))
            .order(350),
    );
    r.command(
        Cmd::new("pad")
            .on(PD)
            .create(|cx| Box::new(PadCommand::default().with_options(&cx.options)))
            .order(360),
    );
    r.command(
        Cmd::new("pocket")
            .on(PD)
            .create(|cx| Box::new(PadCommand::pocket().with_options(&cx.options)))
            .order(370),
    );
    r.command(
        Cmd::new("pad_drafted_filleted")
            .on(PD)
            .create(|_| Box::new(DraftedPadCommand::new(crate::extrude::Kind::Pad)))
            .order(361),
    );
    r.command(
        Cmd::new("multi_pad")
            .on(PD)
            .create(|_| Box::new(MultiPadCommand::new(crate::extrude::Kind::Pad)))
            .order(362),
    );
    r.command(
        Cmd::new("multi_pocket")
            .on(PD)
            .create(|_| Box::new(MultiPadCommand::pocket()))
            .order(372),
    );
    r.command(
        Cmd::new("pocket_drafted_filleted")
            .on(PD)
            .create(|_| Box::new(DraftedPadCommand::pocket()))
            .order(371),
    );
    r.command(
        Cmd::new("shaft")
            .on(PD)
            .create(|_| Box::new(ShaftCommand::new(RevKind::Shaft)))
            .order(380),
    );
    r.command(
        Cmd::new("groove")
            .on(PD)
            .create(|_| Box::new(ShaftCommand::new(RevKind::Groove)))
            .order(390),
    );
    r.command(Cmd::new("exit_sketch").on(SK).order(480));
    r.command(
        Cmd::new("edge_chamfer")
            .on(PD)
            .create(|cx| Box::new(ChamferCommand::default().with_options(&cx.options)))
            .order(880),
    );
    r.command(
        Cmd::new("hole")
            .on(PD)
            .create(|cx| Box::new(HoleCommand::from_memory(cx)))
            .order(890),
    );
    r.command(
        Cmd::new("edge_fillet")
            .on(PD)
            .create(|cx| Box::new(FilletCommand::default().with_options(&cx.options)))
            .order(930),
    );
    r.command(
        Cmd::new("variable_fillet")
            .on(PD)
            .create(|_| Box::new(VariableFilletCommand::default()))
            .order(931),
    );
    r.command(
        Cmd::new("tritangent_fillet")
            .on(PD)
            .create(|_| Box::new(crate::commands::TritangentFilletCommand::default()))
            .order(932),
    );
    r.command(
        Cmd::new("shell")
            .on(PD)
            .create(|cx| Box::new(ShellCommand::default().with_options(&cx.options)))
            .order(935),
    );
    r.command(
        Cmd::new("thickness")
            .on(PD)
            .create(|cx| Box::new(ThicknessCommand::default().with_options(&cx.options)))
            .order(937),
    );
    r.workbench(PD, "wb_part_design", None, 10);
    r.group(Group {
        name: "tb_sketcher",
        place: Place::Ribbon(PD, "tab_solid"),
        order: 10,
        large: &[],
        small: &[],
    });
    r.item("tb_sketcher", 10, "sketch");
    r.item("tb_sketcher", 20, "positioned_sketch");
    // Hole is large by default; Groove and the newer sketch-based features are
    // small buttons beside them, so every command of the group is one click
    // away, in the Sketch-Based Features group.
    r.group(Group {
        name: "tb_sketch_based",
        place: Place::Ribbon(PD, "tab_solid"),
        order: 30,
        large: &["fam_pad", "fam_pocket", "shaft", "hole"],
        small: &[
            "groove",
            "stiffener",
            "rib",
            "slot",
            "multi_sections",
            "removed_multi_sections",
        ],
    });
    r.item("tb_sketch_based", 10, "pad");
    r.item("tb_sketch_based", 15, "pad_drafted_filleted");
    r.item("tb_sketch_based", 17, "multi_pad");
    r.item("tb_sketch_based", 20, "pocket");
    r.item("tb_sketch_based", 25, "pocket_drafted_filleted");
    r.item("tb_sketch_based", 27, "multi_pocket");
    // The Pads and Pockets families: Drafted Filleted Pad behind Pad,
    // Drafted Filleted Pocket behind Pocket.
    r.family(
        "tb_sketch_based",
        crate::workbench::Family {
            name: "fam_pad",
            commands: &["pad", "pad_drafted_filleted", "multi_pad"],
        },
    );
    r.family(
        "tb_sketch_based",
        crate::workbench::Family {
            name: "fam_pocket",
            commands: &["pocket", "pocket_drafted_filleted", "multi_pocket"],
        },
    );
    r.item("tb_sketch_based", 30, "shaft");
    r.item("tb_sketch_based", 40, "groove");
    r.item("tb_sketch_based", 50, "hole");
    r.group(Group {
        name: "tb_dress_up",
        place: Place::Ribbon(PD, "tab_solid"),
        order: 40,
        large: &["edge_fillet", "edge_chamfer", "shell"],
        // Variable Radius Fillet, Tritangent Fillet, Thickness, Draft Angle
        // and Thread/Tap
        // (registered below) as small buttons, so the solid tab fits at
        // 1300 px.
        small: &["fam_fillet_more", "thickness", "draft_angle", "thread_tap"],
    });
    // The Fillets family: Tritangent Fillet behind Variable Radius
    // Fillet, one small button, so the MODIFY group keeps its width.
    r.family(
        "tb_dress_up",
        crate::workbench::Family {
            name: "fam_fillet_more",
            commands: &["variable_fillet", "face_fillet", "tritangent_fillet"],
        },
    );
    r.item("tb_dress_up", 10, "edge_fillet");
    r.item("tb_dress_up", 15, "variable_fillet");
    r.item("tb_dress_up", 17, "tritangent_fillet");
    r.feature(FeatureHooks {
        kind: "TritangentFillet",
        command: Some("tritangent_fillet"),
        tree_icon: "tritangent_fillet",
    });
    r.item("tb_dress_up", 20, "edge_chamfer");
    r.item("tb_dress_up", 30, "shell");
    r.item("tb_dress_up", 40, "thickness");
    super::weld_edge::register(r);
    r.feature(FeatureHooks {
        kind: "Plane",
        command: None,
        tree_icon: "tree_plane",
    });
    r.feature(FeatureHooks {
        kind: "Sketch",
        command: Some("sketch"),
        tree_icon: "sketch",
    });
    r.feature(FeatureHooks {
        kind: "Pad",
        command: Some("pad"),
        tree_icon: "pad",
    });
    r.feature(FeatureHooks {
        kind: "Pocket",
        command: Some("pocket"),
        tree_icon: "pocket",
    });
    r.feature(FeatureHooks {
        kind: "Shaft",
        command: Some("shaft"),
        tree_icon: "shaft",
    });
    r.feature(FeatureHooks {
        kind: "Groove",
        command: Some("groove"),
        tree_icon: "groove",
    });
    r.feature(FeatureHooks {
        kind: "Chamfer",
        command: Some("edge_chamfer"),
        tree_icon: "edge_chamfer",
    });
    r.feature(FeatureHooks {
        kind: "Hole",
        command: Some("hole"),
        tree_icon: "hole",
    });
    r.feature(FeatureHooks {
        kind: "EdgeFillet",
        command: Some("edge_fillet"),
        tree_icon: "edge_fillet",
    });
    r.feature(FeatureHooks {
        kind: "Shell",
        command: Some("shell"),
        tree_icon: "shell",
    });
    r.feature(FeatureHooks {
        kind: "Thickness",
        command: Some("thickness"),
        tree_icon: "thickness",
    });
    // Change Sketch Support: the sketch's contextual menu, after Definition,
    // and tool search.
    r.command(
        Cmd::new("change_sketch_support")
            .on(PD)
            .create(|_| Box::new(sketch_support::ChangeSketchSupport::new()))
            .order(355),
    );
    r.tree_menu(45, TreeMenuEntry::Command("change_sketch_support"));
    r.command(
        Cmd::new("positioned_sketch")
            .on(PD)
            .create(|_| Box::new(sketch_support::ChangeSketchSupport::positioned_sketch()))
            .order(351),
    );
    r.help(crate::help::part_design::ENTRIES);
    r.strings(TEXT);
    r.strings(dress_up_words::TEXT);
    r.strings(effect_words::TEXT);
    r.strings(face_words::TEXT);
    r.strings(hole_words::TEXT);
    r.strings(super::part_options::TEXT);
    // Draft Angle: a dress-up, after Thickness.
    r.command(
        Cmd::new("draft_angle")
            .on(PD)
            .create(|cx| {
                Box::new(crate::commands::DraftAngleCommand::default().with_options(&cx.options))
            })
            .order(938),
    );
    r.item("tb_dress_up", 50, "draft_angle");
    r.feature(crate::registry::FeatureHooks {
        kind: "DraftAngle",
        command: Some("draft_angle"),
        tree_icon: "draft_angle",
    });
    // Stiffener: a sketch-based feature, after Draft Angle in the order.
    r.command(
        Cmd::new("stiffener")
            .on(PD)
            .create(|_| Box::new(crate::commands::StiffenerCommand::default()))
            .order(939),
    );
    r.item("tb_sketch_based", 60, "stiffener");
    r.feature(crate::registry::FeatureHooks {
        kind: "Stiffener",
        command: Some("stiffener"),
        tree_icon: "stiffener",
    });
    // Thread/Tap (made by `cargo xtask new-tool`).
    r.command(
        Cmd::new("thread_tap")
            .on(PD)
            .create(|_| Box::new(crate::commands::ThreadTapCommand::default()))
            .order(940),
    );
    r.item("tb_dress_up", 60, "thread_tap");
    r.feature(crate::registry::FeatureHooks {
        kind: "ThreadTap",
        command: Some("thread_tap"),
        tree_icon: "thread_tap",
    });
    // Rib and Slot: one dialog, adding or removing material.
    r.command(
        Cmd::new("rib")
            .on(PD)
            .create(|_| Box::new(crate::commands::RibCommand::default()))
            .order(941),
    );
    r.item("tb_sketch_based", 70, "rib");
    r.feature(crate::registry::FeatureHooks {
        kind: "Rib",
        command: Some("rib"),
        tree_icon: "rib",
    });
    r.command(
        Cmd::new("slot")
            .on(PD)
            .create(|_| Box::new(crate::commands::RibCommand::new(true)))
            .order(942),
    );
    r.item("tb_sketch_based", 80, "slot");
    r.feature(crate::registry::FeatureHooks {
        kind: "Slot",
        command: Some("slot"),
        tree_icon: "slot",
    });
    // Multi-sections Solid (made by `cargo xtask new-tool`).
    r.command(
        Cmd::new("multi_sections")
            .on(PD)
            .create(|_| Box::new(crate::commands::MultiSectionsCommand::default()))
            .order(943),
    );
    r.item("tb_sketch_based", 90, "multi_sections");
    r.feature(crate::registry::FeatureHooks {
        kind: "MultiSections",
        command: Some("multi_sections"),
        tree_icon: "multi_sections",
    });
    // Removed Multi-sections Solid (made by `cargo xtask new-tool`).
    r.command(
        Cmd::new("removed_multi_sections")
            .on(PD)
            .create(|_| Box::new(crate::commands::MultiSectionsCommand::new(true)))
            .order(944),
    );
    r.item("tb_sketch_based", 100, "removed_multi_sections");
    r.feature(crate::registry::FeatureHooks {
        kind: "RemovedMultiSections",
        command: Some("removed_multi_sections"),
        tree_icon: "removed_multi_sections",
    });
    // Remove Face.
    r.command(
        Cmd::new("remove_face")
            .on(PD)
            .create(|_| Box::new(crate::commands::RemoveFaceCommand::default()))
            .order(945),
    );
    // Remove Face, Replace Face and Solid Combine live in the SURFACE-BASED
    // group's menu, not as buttons: CREATE and MODIFY must keep every button
    // at about 1300 points.
    r.item("tb_surface_based", 40, "remove_face");
    // Small Detail makes Remove Face features.
    r.command(
        Cmd::new("small_detail")
            .on(PD)
            .create(|cx| Box::new(crate::commands::SmallDetailCommand::new(cx)))
            .order(949),
    );
    r.item("tb_surface_based", 45, "small_detail");
    r.help(crate::help::small_detail::ENTRIES);
    r.feature(crate::registry::FeatureHooks {
        kind: "RemoveFace",
        command: Some("remove_face"),
        tree_icon: "remove_face",
    });
    // Replace Face.
    r.command(
        Cmd::new("replace_face")
            .on(PD)
            .create(|_| Box::new(crate::commands::ReplaceFaceCommand::default()))
            .order(946),
    );
    r.item("tb_surface_based", 50, "replace_face");
    r.feature(crate::registry::FeatureHooks {
        kind: "ReplaceFace",
        command: Some("replace_face"),
        tree_icon: "replace_face",
    });
    // Remove Lump.
    r.command(
        Cmd::new("remove_lump")
            .on(PD)
            .create(|_| Box::new(crate::commands::RemoveLumpCommand::default()))
            .order(947),
    );
    // Remove Lump sits in the Boolean family (with the Boolean
    // operations), part_bodies.rs.
    r.item("tb_bodies", 60, "remove_lump");
    r.feature(crate::registry::FeatureHooks {
        kind: "RemoveLump",
        command: Some("remove_lump"),
        tree_icon: "remove_lump",
    });
    // Solid Combine.
    r.command(
        Cmd::new("solid_combine")
            .on(PD)
            .create(|_| Box::<crate::commands::SolidCombineCommand>::default())
            .order(948),
    );
    r.item("tb_surface_based", 60, "solid_combine");
    r.feature(crate::registry::FeatureHooks {
        kind: "SolidCombine",
        command: Some("solid_combine"),
        tree_icon: "solid_combine",
    });
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // Workbenches and toolbars
    ("wb_part_design", "Part Design", "Part Design"),
    ("tb_sketcher", "SKETCH", "SKETCH"),
    ("tb_sketch_based", "CREATE", "OLUŞTUR"),
    ("sketch", "Sketch", "Sketch"),
    ("pad", "Pad", "Pad"),
    ("exit_sketch", "Finish Sketch", "Sketch'i Bitir"),
    // Dialogs
    ("pad_title", "Pad Definition", "Pad Tanımı"),
    // Pocket and the limits of Pad / Pocket
    ("pocket", "Pocket", ""),
    ("pocket_title", "Pocket Definition", ""),
    // Drafted Filleted Pad / Pocket
    ("fam_fillet_more", "More Fillets", "More Fillets"),
    ("fam_pad", "Pads", "Pads"),
    ("fam_pocket", "Pockets", "Pockets"),
    ("pad_drafted_filleted", "Drafted Filleted Pad", "Drafted Filleted Pad"),
    (
        "pad_drafted_filleted_title",
        "Drafted Filleted Pad Definition",
        "Drafted Filleted Pad Definition",
    ),
    (
        "pocket_drafted_filleted",
        "Drafted Filleted Pocket",
        "Drafted Filleted Pocket",
    ),
    (
        "pocket_drafted_filleted_title",
        "Drafted Filleted Pocket Definition",
        "Drafted Filleted Pocket Definition",
    ),
    (
        "prompt_dfp_second",
        "Select the second limit: a plane or a planar face (empty: the sketch plane)",
        "Select the second limit: a plane or a planar face (empty: the sketch plane)",
    ),
    (
        "prompt_dfp_define",
        "Set the length, draft and radii, then click OK",
        "Set the length, draft and radii, then click OK",
    ),
    ("f_dfp_second", "Second Limit", "Second Limit"),
    ("f_dfp_angle", "Draft angle", "Draft angle"),
    ("f_dfp_neutral", "Neutral element", "Neutral element"),
    ("dfp_neutral_first", "First limit", "First limit"),
    ("dfp_neutral_second", "Second limit", "Second limit"),
    ("f_dfp_lateral", "Lateral radius", "Lateral radius"),
    ("f_dfp_first_radius", "First limit radius", "First limit radius"),
    ("f_dfp_second_radius", "Second limit radius", "Second limit radius"),
    ("f_dfp_state", "Note", "Note"),
    // Multi-Pad / Multi-Pocket
    ("multi_pad", "Multi-Pad", "Multi-Pad"),
    ("multi_pad_title", "Multi-Pad Definition", "Multi-Pad Definition"),
    ("multi_pocket", "Multi-Pocket", "Multi-Pocket"),
    ("multi_pocket_title", "Multi-Pocket Definition", "Multi-Pocket Definition"),
    (
        "prompt_mp_define",
        "Pick a domain in the list and set its lengths, then click OK",
        "Pick a domain in the list and set its lengths, then click OK",
    ),
    ("f_mp_count", "Domains", "Domains"),
    ("f_mp_domain", "Domain", "Domain"),
    ("f_mp_state", "Note", "Note"),
    ("mp_domain_1", "Extrusion domain.1", "Extrusion domain.1"),
    ("mp_domain_2", "Extrusion domain.2", "Extrusion domain.2"),
    ("mp_domain_3", "Extrusion domain.3", "Extrusion domain.3"),
    ("mp_domain_4", "Extrusion domain.4", "Extrusion domain.4"),
    ("mp_domain_5", "Extrusion domain.5", "Extrusion domain.5"),
    ("mp_domain_6", "Extrusion domain.6", "Extrusion domain.6"),
    ("mp_domain_7", "Extrusion domain.7", "Extrusion domain.7"),
    ("mp_domain_8", "Extrusion domain.8", "Extrusion domain.8"),
    ("mp_domain_9", "Extrusion domain.9", "Extrusion domain.9"),
    ("mp_domain_10", "Extrusion domain.10", "Extrusion domain.10"),
    ("mp_domain_11", "Extrusion domain.11", "Extrusion domain.11"),
    ("mp_domain_12", "Extrusion domain.12", ""),
    ("mp_domain_13", "Extrusion domain.13", ""),
    ("mp_domain_14", "Extrusion domain.14", ""),
    ("mp_domain_15", "Extrusion domain.15", ""),
    ("mp_domain_16", "Extrusion domain.16", ""),
    ("mp_domain_17", "Extrusion domain.17", ""),
    ("mp_domain_18", "Extrusion domain.18", ""),
    ("mp_domain_19", "Extrusion domain.19", ""),
    ("mp_domain_20", "Extrusion domain.20", ""),
    ("mp_domain_21", "Extrusion domain.21", ""),
    ("mp_domain_22", "Extrusion domain.22", ""),
    ("mp_domain_23", "Extrusion domain.23", ""),
    ("mp_domain_24", "Extrusion domain.24", ""),
    ("mp_domain_25", "Extrusion domain.25", ""),
    ("mp_domain_26", "Extrusion domain.26", ""),
    ("mp_domain_27", "Extrusion domain.27", ""),
    ("mp_domain_28", "Extrusion domain.28", ""),
    ("mp_domain_29", "Extrusion domain.29", ""),
    ("mp_domain_30", "Extrusion domain.30", ""),
    ("mp_domain_31", "Extrusion domain.31", ""),
    ("mp_domain_32", "Extrusion domain.32", ""),
    ("mp_domain_33", "Extrusion domain.33", ""),
    ("mp_domain_34", "Extrusion domain.34", ""),
    ("mp_domain_35", "Extrusion domain.35", ""),
    ("mp_domain_36", "Extrusion domain.36", ""),
    ("mp_domain_37", "Extrusion domain.37", ""),
    ("mp_domain_38", "Extrusion domain.38", ""),
    ("mp_domain_39", "Extrusion domain.39", ""),
    ("mp_domain_40", "Extrusion domain.40", ""),
    (
        "err_mp_too_many",
        "The profile has more than 40 domains",
        "The profile has more than 40 domains",
    ),
    (
        "err_multi_dimension_only",
        "A Multi-Pad or Multi-Pocket takes Dimension lengths along the sketch normal only",
        "A Multi-Pad or Multi-Pocket takes Dimension lengths along the sketch normal only",
    ),
    (
        "err_dfp_radius",
        "A radius cannot be negative (0 makes no fillet)",
        "A radius cannot be negative (0 makes no fillet)",
    ),
    (
        "err_dfp_face_neutral",
        "On a face or a curve the walls keep their size on the profile itself: choose Second limit as the Neutral element and leave the Second Limit empty, or use a sketch",
        "",
    ),
    (
        "err_dfp_angle",
        "The draft angle must be below 90 degrees",
        "The draft angle must be below 90 degrees",
    ),
    (
        "err_dfp_no_end_face",
        "The extrusion has no end face to use as the neutral element",
        "The extrusion has no end face to use as the neutral element",
    ),
    (
        "prompt_pocket_profile",
        "Select a sketch as the profile",
        "",
    ),
    (
        "prompt_pocket_define",
        "Define the pocket, then click OK",
        "",
    ),
    (
        "prompt_limit",
        "Select a plane or a planar face as the limit",
        "",
    ),
    (
        "prompt_limit_surface",
        "Select the limiting surface: a plane, a planar face, or a cylindrical, conical, spherical or toroidal face",
        "Sınırlayan yüzeyi seçin: düzlem, düzlemsel yüz ya da silindirik, konik, küresel veya simit yüz",
    ),
    ("f_type", "Type", ""),
    ("f_limit", "Limit", ""),
    ("f_offset", "Offset", ""),
    ("f_type2", "Second limit: Type", ""),
    ("f_length2", "Second limit: Length", ""),
    ("f_limit2", "Second limit: Limit", ""),
    ("f_offset2", "Second limit: Offset", ""),
    ("lt_dimension", "Dimension", ""),
    ("lt_up_to_next", "Up to next", ""),
    ("lt_up_to_last", "Up to last", ""),
    ("lt_up_to_plane", "Up to plane", ""),
    ("lt_up_to_surface", "Up to surface", ""),
    ("face_element", "element", ""),
    (
        "err_limit_missing",
        "Select the plane or face that limits the extrusion",
        "",
    ),
    (
        "err_limit_no_body",
        "There is no material yet to extrude up to",
        "",
    ),
    (
        "err_limit_unreachable",
        "The extrusion does not reach a face of the body in that direction",
        "",
    ),
    (
        "err_limit_behind",
        "The limit lies behind the profile or crosses it",
        "",
    ),
    (
        "err_limit_parallel",
        "The limit is parallel to the extrusion direction",
        "",
    ),
    (
        "err_limit_surface_kind",
        "This surface cannot limit an extrusion yet: choose a plane, a planar face, or a cylindrical, conical, spherical or toroidal face",
        "Bu yüzey henüz bir uzatmayı sınırlayamaz: düzlem, düzlemsel yüz ya da silindirik, konik, küresel veya simit yüz seçin",
    ),
    (
        "err_limit_not_covered",
        "The limiting surface does not cover the whole profile: part of the profile would never meet it; choose another limit or make the profile smaller",
        "Sınırlayan yüzey profilin tamamını kapsamıyor: profilin bir kısmı ona hiç ulaşmaz; başka bir sınır seçin ya da profili küçültün",
    ),
    (
        "err_limit_plane_kind",
        "Up to plane takes a plane or a planar face; for a cylindrical, conical, spherical or toroidal face choose Up to surface",
        "Up to plane bir düzlem ya da düzlemsel yüz alır; silindirik, konik, küresel veya simit yüz için Up to surface seçin",
    ),
    (
        "err_limit_partial",
        "The limiting face covers only part of the profile: some of the profile would pass beside it and end on its extension; choose a face that stops the whole profile, Up to plane, or make the profile smaller",
        "Sınırlayan yüz profilin yalnızca bir kısmını kapsıyor: profilin bir kısmı yanından geçip uzantısında biterdi; profilin tamamını durduran bir yüz ya da Up to plane seçin veya profili küçültün",
    ),
    (
        "err_limit_several",
        "No single face stops the whole profile: each of these faces stops only part of it. Several faces can end an Up to next when together they stop the whole profile; here part of the profile passes beside them or under an overhang. Choose Up to plane, Up to surface or a length, or change the profile",
        "No single face stops the whole profile: each of these faces stops only part of it. Several faces can end an Up to next when together they stop the whole profile; here part of the profile passes beside them or under an overhang. Choose Up to plane, Up to surface or a length, or change the profile",
    ),
    ("f_direction", "Direction", "Direction"),
    (
        "prompt_extrude_direction",
        "Select the direction: a line, a straight edge or a plane (empty: normal to the profile)",
        "Select the direction: a line, a straight edge or a plane (empty: normal to the profile)",
    ),
    (
        "err_direction_in_plane",
        "The direction lies in the sketch plane: the profile would not leave its plane; choose a direction that crosses it",
        "The direction lies in the sketch plane: the profile would not leave its plane; choose a direction that crosses it",
    ),
    (
        "err_pocket_no_body",
        "There is no material to remove: pad something first",
        "",
    ),
    (
        "err_open_profile_no_material",
        "The profile is open and there is no material to close it: close the profile, or pad it across existing material",
        "Profil açık ve onu kapatacak malzeme yok: profili kapatın ya da mevcut malzemeye dayanacak şekilde çizin",
    ),
    (
        "err_open_profile_side",
        "The open profile and the material do not close a region on this side: its ends must run out of the material, or try Reverse Side",
        "Açık profil ve malzeme bu tarafta bir bölge kapatmıyor: uçları malzemeye ulaşmalı ya da Tarafı çevir deneyin",
    ),
    (
        "err_revolve_open_off_axis",
        "The profile is open and nothing closes it: end it on the axis or on existing material, or close it",
        "",
    ),
    (
        "err_negative_no_body",
        "This body holds removed material, and the feature that began it failed: there is nothing for this feature to cut",
        "Bu gövde çıkarılmış malzeme tutuyor ve onu başlatan özellik başarısız oldu: bu özelliğin kesecek bir şeyi yok",
    ),
    (
        "err_pocket_empty",
        "The pocket removes all the material of the body",
        "",
    ),
    (
        "err_bool_unsupported",
        "These faces meet along a curve the kernel cannot represent yet",
        "",
    ),
    (
        "err_bool_undecided",
        "Where these faces meet could not be decided reliably",
        "",
    ),
    ("err_bool_face", "This face could not be cut or placed", ""),
    (
        "err_bool_touch",
        "These faces would touch along a line or curve, leaving a wall of no thickness: move the feature off the contact or into the face",
        "",
    ),
    (
        "w_bool_undecided",
        "where the faces meet could not be decided reliably",
        "",
    ),
    (
        "w_bool_unsupported",
        "the faces meet along a curve that cannot be represented yet",
        "",
    ),
    (
        "w_bool_missed",
        "where the faces meet was not found completely",
        "",
    ),
    (
        "w_bool_touch",
        "faces would touch with no wall between them",
        "",
    ),
    ("w_bool_input", "the body is not a valid solid", ""),
    ("w_bool_result", "the result would not be a valid solid", ""),
    ("err_bool_input", "The body's solid is not valid", ""),
    (
        "err_bool_result",
        "The result would not be a valid solid",
        "",
    ),
    // Shaft and Groove
    ("shaft", "Shaft", ""),
    ("shaft_title", "Shaft Definition", ""),
    ("groove", "Groove", ""),
    ("groove_title", "Groove Definition", ""),
    ("name_axis", "Axis", ""),
    (
        "prompt_revolve_profile",
        "Select a sketch as the profile",
        "",
    ),
    (
        "prompt_revolve_axis",
        "Select the axis: a line of the profile's sketch, a reference line, a straight edge or a cylindrical face",
        "Ekseni seçin: profil eskizinin bir çizgisi, bir referans doğrusu, düz bir kenar ya da silindirik bir yüz",
    ),
    ("prompt_shaft_define", "Define the shaft, then click OK", ""),
    (
        "prompt_groove_define",
        "Define the groove, then click OK",
        "",
    ),
    ("f_first_angle", "First angle", ""),
    ("f_second_angle", "Second angle", ""),
    ("f_turn_type1", "First limit", ""),
    ("f_turn_limit1", "First limit: plane or face", ""),
    ("f_turn_type2", "Second limit", ""),
    ("f_turn_limit2", "Second limit: plane or face", ""),
    ("tt_angle", "Angle", ""),
    ("tt_up_to_face", "Up to plane or face", ""),
    (
        "err_turn_limit_missing",
        "Select the plane or face the profile turns up to",
        "",
    ),
    (
        "err_turn_next_body",
        "There is no material in this body to turn up to",
        "",
    ),
    (
        "err_turn_merge",
        "Merge ends needs both sides given by angles",
        "",
    ),
    (
        "err_turn_starts_on",
        "The profile starts on the limit or on both sides of it",
        "",
    ),
    (
        "err_turn_not_met",
        "A part of the profile does not meet the limit on its way round",
        "",
    ),
    (
        "err_turn_met_twice",
        "A part of the profile meets the limit again before all of the profile has been stopped",
        "",
    ),
    ("f_revolve_axis", "Axis", ""),
    ("f_revolve_state", "Note", ""),
    ("err_no_axis", "Select a line of the sketch as the axis", ""),
    (
        "err_axis_missing",
        "The axis line no longer exists in the sketch",
        "",
    ),
    (
        "err_axis_not_line",
        "The axis must be a line of the sketch",
        "",
    ),
    (
        "err_revolve_angle",
        "The two angles must add up to more than 0° and at most 360°",
        "",
    ),
    (
        "err_revolve_crosses_axis",
        "The profile crosses the axis: it must lie on one side of it",
        "",
    ),
    (
        "err_revolve_spindle",
        "An arc or circle of the profile touches the axis without ending there, or ends on it running along it: the body would be pinched to a point. Keep the arc clear of the axis, or let it end on the axis at an angle",
        "Profildeki bir yay veya çember eksene uçları dışında bir yerde değiyor ya da eksende ona teğet bitiyor: gövde orada bir noktaya sıkışırdı. Yayı eksenden uzak tutun veya eksende açıyla bitirin",
    ),
    (
        "err_groove_no_body",
        "There is no material to remove: pad or shaft something first",
        "",
    ),
    (
        "err_groove_empty",
        "The groove removes all the material of the body",
        "",
    ),
    // Thin Shaft / Thin Groove and the axis from an edge
    ("f_revolve_thick", "Thick Profile", "Kalın profil"),
    ("f_revolve_thickness1", "Thickness1", "Kalınlık1"),
    ("f_revolve_thickness2", "Thickness2", "Kalınlık2"),
    ("f_revolve_neutral", "Neutral Fiber", "Nötr fiber"),
    ("f_revolve_merge_ends", "Merge ends", "Uçları birleştir"),
    (
        "err_revolve_axis_ref",
        "The axis edge must be straight, or the face cylindrical or conical",
        "Eksen kenarı düz, yüz ise silindirik ya da konik olmalı",
    ),
    (
        "err_revolve_no_curves",
        "The profile sketch has no curves to thicken",
        "Profil eskizinde kalınlaştırılacak eğri yok",
    ),
    // Pad / Pocket: projected elements closing a loop around another one.
    ("f_profile_hint", "Hint", "İpucu"),
    (
        "hint_projected_loops",
        "Projected elements close a loop around another one, so the ring between them is used. To use only the inner loop, make the projected elements construction.",
        "İzdüşürülen elemanlar başka bir döngüyü çevreleyen bir döngü kapatıyor; aradaki halka kullanılır. Yalnız içteki döngü için izdüşürülen elemanları yapı elemanı yapın.",
    ),
    // Positioned Sketch and the positioning rows.
    ("positioned_sketch", "Positioned Sketch", "Positioned Sketch"),
    ("positioned_sketch_title", "Sketch Positioning", "Sketch Positioning"),
    ("f_pos_type", "Type", "Type"),
    ("pos_sliding", "Sliding", "Sliding"),
    ("pos_positioned", "Positioned", "Positioned"),
    ("f_pos_origin", "Origin", "Origin"),
    ("f_pos_origin_kind", "Origin is", ""),
    ("pos_origin_point", "The point, centre or piercing line", ""),
    ("pos_origin_middle", "The middle of the edge or line", ""),
    ("pos_origin_cross", "Where two lines cross", ""),
    ("pos_origin_centre", "The centre of area of the face", ""),
    ("pos_isolated", "Isolated: stays where it is", ""),
    ("f_pos_along_normal", "Normal of the face, not its axis", ""),
    ("f_css_keep", "Leave the geometry where it is in the part", ""),
    ("err_pos_face", "This needs a face", ""),
    ("f_pos_origin_cross", "Second line", ""),
    ("f_pos_along_trace", "Along the plane, not its normal", ""),
    ("f_pos_along", "Orientation", "Orientation"),
    ("err_pos_middle", "The middle needs an edge, a line or an arc", ""),
    ("err_pos_crossing", "The two lines must cross when seen square to the support", ""),
    ("sk_plane_from", "Plane from", ""),
    ("sk_plane_one", "A plane or face", ""),
    ("sk_plane_two_lines", "Two lines", ""),
    ("sk_plane_point_line", "A point and a line", ""),
    ("sk_plane_three_points", "Three points", ""),
    ("sk_plane_curve_normal", "Square to a curve", ""),
    ("sk_turn_view", "Turn the view to the sketch", ""),
    ("prompt_sketch_line1", "Select the first line or edge", ""),
    ("prompt_sketch_line2", "Select the line or edge", ""),
    ("prompt_sketch_point", "Select a point or vertex", ""),
    ("prompt_sketch_curve", "Select the curve; the plane stands square to it at its middle", ""),
    ("f_pos_along_v", "Reference gives V", "Reference gives V"),
    ("f_pos_swap", "Swap H and V", "Swap H and V"),
    ("f_pos_reverse_h", "Reverse H", "Reverse H"),
    ("f_pos_reverse_v", "Reverse V", "Reverse V"),
    ("err_pos_origin", "The origin takes a point or a line", "The origin takes a point or a line"),
    (
        "err_pos_direction",
        "The orientation takes a line, axis or plane that is not square to the support",
        "The orientation takes a line, axis or plane that is not square to the support",
    ),
    (
        "err_pos_parallel",
        "The origin line runs parallel to the support and does not pierce it",
        "The origin line runs parallel to the support and does not pierce it",
    ),
    // Change Sketch Support
    (
        "change_sketch_support",
        "Change Sketch Support...",
        "Sketch Desteğini Değiştir...",
    ),
    (
        "change_sketch_support_title",
        "Sketch Positioning",
        "Sketch Konumlandırma",
    ),
    ("f_css_sketch", "Sketch", "Sketch"),
    ("f_css_reference", "Reference", "Referans"),
    ("f_css_state", "Note", "Not"),
    (
        "prompt_css_sketch",
        "Select the sketch to move",
        "Taşınacak sketch'i seçin",
    ),
    (
        "prompt_css_reference",
        "Select the new support: a plane or a planar face",
        "Yeni desteği seçin: bir düzlem ya da düzlemsel yüz",
    ),
    (
        "prompt_css_ok",
        "Click OK to move the sketch, or select another support",
        "Sketch'i taşımak için Tamam'a tıklayın ya da başka bir destek seçin",
    ),
    (
        "err_css_no_sketch",
        "Select the sketch to move",
        "Taşınacak sketch'i seçin",
    ),
    (
        "err_css_no_reference",
        "Select the new support: a plane or a planar face",
        "Yeni desteği seçin: bir düzlem ya da düzlemsel yüz",
    ),
    (
        "err_css_cycle",
        "This support is built from the sketch itself: the sketch cannot lie on it (a cycle)",
        "Bu destek sketch'in kendisinden üretilmiş: sketch onun üzerinde olamaz (döngü)",
    ),
    (
        "err_css_after",
        "This support comes after the sketch in its body: choose one above the sketch, or reorder the sketch below it first",
        "Bu destek gövdesinde sketch'ten sonra geliyor: sketch'in üstündeki bir destek seçin ya da önce sketch'i onun altına taşıyın",
    ),
    // Stiffener (docs/design/stiffener.md).
    ("stiffener", "Stiffener", "Nervür"),
    ("stiffener_title", "Stiffener Definition", "Nervür Tanımı"),
    ("prompt_stiffener_profile", "Select the sketch of the stiffener's profile", "Nervür profilinin eskizini seçin"),
    ("prompt_stiffener", "Set the mode and thickness; then OK", "Modu ve kalınlığı ayarlayın; sonra Tamam"),
    ("f_stiffener_mode", "Mode", "Mod"),
    ("stiffener_from_side", "From Side", "Yandan"),
    ("stiffener_from_top", "From Top", "Üstten"),
    ("f_stiffener_thickness1", "Thickness1", "Kalınlık1"),
    ("f_stiffener_thickness2", "Thickness2", "Kalınlık2"),
    ("f_stiffener_neutral", "Neutral Fiber", "Nötr fiber"),
    ("f_stiffener_reverse_thickness", "Reverse direction (thickness)", "Yönü ters çevir (kalınlık)"),
    ("f_stiffener_reverse_depth", "Reverse direction (depth)", "Yönü ters çevir (derinlik)"),
    ("f_stiffener_lean", "Lean of the sides", ""),
    ("f_stiffener_held", "Thickness held", ""),
    ("stiffener_held_top", "At the top", ""),
    ("stiffener_held_foot", "At the foot", ""),
    ("f_stiffener_foot", "Radius at the foot", ""),
    ("f_stiffener_around", "Round towards walls and other ribs too", ""),
    ("f_stiffener_top", "Radius at the top", ""),
    ("f_stiffener_told", "Result", ""),
    ("stiffener_told", "{} high, {} thick at the top, {} at the foot", ""),
    ("stiffener_heap", "The largest ball under the rib is {} % of the {} thick floor: much more than 100 % can show as a sink mark on the far side", ""),
    ("err_stiffener_lean", "The sides may lean by 0 to less than 45 degrees", ""),
    ("err_stiffener_lean_side", "Only a rib From Top can lean: From Side has no direction it leaves the mould in", ""),
    ("err_stiffener_lean_thin", "Leaning so far the rib has no thickness left at its top: make it thicker, lower or less leaning", ""),
    ("err_stiffener_lean_fit", "The sides of this profile cannot lean so far: a bend of it would vanish", ""),
    ("err_stiffener_round", "The radii of a rib must be 0 or more", ""),
    ("err_stiffener_no_foot", "The rib meets the part at no edge that can be rounded", ""),
    ("err_stiffener_no_top", "The top of the rib has no edges of its own to round", ""),
    ("err_stiffener_round_negative", "A rib in a body of removed material cannot have rounds", ""),
    ("f_stiffener_state", "Note", "Not"),
    ("err_stiffener_no_body", "There is no solid to apply the stiffener to: pad or shaft something first", "Nervürün ekleneceği katı yok: önce bir Pad ya da Shaft yapın"),
    ("err_stiffener_no_profile", "Select the sketch of the stiffener's profile", "Nervür profilinin eskizini seçin"),
    ("err_stiffener_empty", "The sketch has no lines or arcs to make a stiffener from", "Eskizde nervür yapılacak çizgi ya da yay yok"),
    ("err_stiffener_profile", "The stiffener's profile must be lines and arcs joined end to end, without branches", "Nervür profili uç uca bağlı, dalsız çizgi ve yaylardan oluşmalı"),
    ("err_stiffener_thickness", "The stiffener's thickness must be greater than 0", "Nervür kalınlığı 0'dan büyük olmalı"),
    ("err_stiffener_self", "The thickened profile crosses itself: use a smaller thickness", "Kalınlaştırılan profil kendini kesiyor: daha küçük bir kalınlık kullanın"),
    ("err_stiffener_side", "The profile cannot be swept sideways: it crosses itself on that side", "Profil yana doğru süpürülemiyor: o tarafta kendini kesiyor"),
    ("err_stiffener_no_material", "The stiffener meets no material: check the profile and the depth direction", "Nervür hiçbir malzemeye ulaşmıyor: profili ve derinlik yönünü kontrol edin"),
    ("err_stiffener_in_material", "The profile lies in the material: From Top extrudes from the sketch plane until it meets the material, so sketch the stiffener where its top is, in the air (for example on a plane at the rim)", "Profil malzemenin içinde: Üstten modu taslak düzleminden malzemeye ulaşana kadar uzatır; nervürü tepesinin olduğu yerde, boşlukta çizin (örneğin kenar hizasındaki bir düzlemde)"),
    ("err_stiffener_in_material_side", "The profile lies in the material: From Side fills from the profile to the material, so draw the profile in the air, from face to face across the corner it stiffens", "Profil malzemenin içinde: Yandan modu profilden malzemeye kadar doldurur; profili boşlukta, desteklediği köşenin bir yüzünden ötekine çizin"),
    ("err_stiffener_through", "Part of the stiffener meets no material: the profile runs past the part", "Nervürün bir kısmı malzemeye ulaşmıyor: profil parçanın dışına taşıyor"),
    // Rib and Slot (docs/design/rib_slot.md): one dialog; the messages
    // with `rib` in their key serve both tools.
    ("rib", "Rib", "Kaburga"),
    ("rib_title", "Rib Definition", "Kaburga Tanımı"),
    ("slot", "Slot", "Yiv"),
    ("slot_title", "Slot Definition", "Yiv Tanımı"),
    ("prompt_rib_profile", "Select the rib's profile: a sketch, a planar face or a planar curve", "Kaburga profilinin eskizini seçin"),
    ("prompt_rib_center", "Select the center curve: a sketch or an edge", "Merkez eğrisini seçin: bir eskiz ya da bir kenar"),
    ("prompt_rib_reference", "Select the pulling direction or the reference surface", "Çekme yönünü ya da referans yüzeyi seçin"),
    ("prompt_slot_profile", "Select the slot's profile: a sketch, a planar face or a planar curve", "Yiv profilinin eskizini seçin"),
    ("prompt_slot_center", "Select the center curve: a sketch or an edge", "Merkez eğrisini seçin: bir eskiz ya da bir kenar"),
    ("prompt_slot_reference", "Select the pulling direction or the reference surface", "Çekme yönünü ya da referans yüzeyi seçin"),
    ("f_rib_profile", "Profile", "Profil"),
    ("f_rib_thick", "Thick Profile", "Kalın profil"),
    ("f_rib_thickness1", "Thickness1", "Kalınlık1"),
    ("f_rib_thickness2", "Thickness2", "Kalınlık2"),
    ("f_rib_neutral", "Neutral Fiber", "Nötr fiber"),
    ("f_rib_merge_ends", "Merge ends", "Uçları birleştir"),
    ("f_rib_center", "Center curve", "Merkez eğrisi"),
    ("f_rib_control", "Profile control", "Profil kontrolü"),
    ("f_rib_reference", "Selection", "Seçim"),
    ("f_rib_move_profile", "Move profile to path", "Profili yola taşı"),
    ("f_rib_state", "Note", "Not"),
    ("f_slot_profile", "Profile", "Profil"),
    ("f_slot_thick", "Thick Profile", "Kalın profil"),
    ("f_slot_thickness1", "Thickness1", "Kalınlık1"),
    ("f_slot_thickness2", "Thickness2", "Kalınlık2"),
    ("f_slot_neutral", "Neutral Fiber", "Nötr fiber"),
    ("f_slot_merge_ends", "Merge ends", "Uçları birleştir"),
    ("f_slot_center", "Center curve", "Merkez eğrisi"),
    ("f_slot_control", "Profile control", "Profil kontrolü"),
    ("f_slot_reference", "Selection", "Seçim"),
    ("f_slot_move_profile", "Move profile to path", "Profili yola taşı"),
    ("f_slot_state", "Note", "Not"),
    ("rib_keep_angle", "Keep angle", "Açıyı koru"),
    ("rib_pulling_direction", "Pulling direction", "Çekme yönü"),
    ("rib_reference_surface", "Reference surface", "Referans yüzey"),
    ("err_rib_no_profile", "Select the profile: a sketch, a planar face or a planar curve", "Profilin eskizini seçin"),
    ("err_rib_no_center", "Select the center curve", "Merkez eğrisini seçin"),
    ("err_rib_no_reference", "Select the pulling direction or the reference surface", "Çekme yönünü ya da referans yüzeyi seçin"),
    ("err_rib_empty", "The profile sketch has no closed region to sweep", "Profil eskizinde süpürülecek kapalı bölge yok"),
    ("err_rib_open_profile", "The profile is not closed: close it or check Thick Profile", "Profil kapalı değil: kapatın ya da Kalın profil seçeneğini işaretleyin"),
    ("err_rib_thickness", "The thickness of the thick profile must be greater than 0", "Kalın profilin kalınlığı 0'dan büyük olmalı"),
    ("err_rib_thick_self", "The thickened profile crosses itself: use a smaller thickness", "Kalınlaştırılan profil kendini kesiyor: daha küçük bir kalınlık kullanın"),
    ("err_rib_thick_kind", "A thick profile must be lines and arcs joined end to end, or circles", "Kalın profil uç uca bağlı çizgi ve yaylardan ya da çemberlerden oluşmalı"),
    ("err_rib_center_kind", "The center curve must be a sketch, a sketch curve or an edge", "Merkez eğrisi bir eskiz, bir eskiz eğrisi ya da bir kenar olmalı"),
    ("err_rib_center_chain", "The center sketch must hold one chain of curves joined end to end", "Merkez eskizi uç uca bağlı tek bir eğri zinciri içermeli"),
    ("err_rib_center_broken", "The center curve is broken: its pieces do not meet", "Merkez eğrisi kopuk: parçaları birleşmiyor"),
    ("err_rib_center_tangent", "The center curve is not tangent continuous", "Merkez eğrisi teğet sürekli değil"),
    ("err_rib_parallel", "The pulling direction runs along the center curve", "Çekme yönü merkez eğrisi boyunca uzanıyor"),
    ("err_rib_off_path", "The profile does not reach the center curve: move its plane across the curve, or choose Pulling direction and check Move profile to path", "Profil merkez eğrisine ulaşmıyor: düzlemini eğriyi kesecek şekilde taşıyın ya da Çekme yönü seçip Profili yola taşı seçeneğini işaretleyin"),
    ("err_rib_self", "The sweep crosses itself: the center curve bends too tightly for the profile", "Süpürme kendini kesiyor: merkez eğrisi profil için fazla keskin bükülüyor"),
    ("err_rib_twisted", "The profile turns over along the center curve: change the profile control", "Profil merkez eğrisi boyunca ters dönüyor: profil kontrolünü değiştirin"),
    ("err_rib_merge_no_material", "Merge ends: an end meets no material ahead", "Uçları birleştir: bir uç ilerisinde malzemeye ulaşmıyor"),
    ("err_rib_failed", "The sweep cannot be made from this profile and center curve", "Bu profil ve merkez eğrisiyle süpürme yapılamıyor"),
    ("err_rib_reference_direction", "The pulling direction must be a line, an edge, an axis or a plane", "Çekme yönü bir çizgi, kenar, eksen ya da düzlem olmalı"),
    ("err_rib_reference_surface", "The reference surface must be a face or a plane", "Referans yüzey bir yüz ya da düzlem olmalı"),
    ("err_slot_no_body", "There is no solid to cut the slot from: pad or shaft something first", "Yivin açılacağı katı yok: önce bir Pad ya da Shaft yapın"),
    ("err_slot_empty", "The slot removes the whole solid", "Yiv katının tamamını kaldırıyor"),
    // Multi-sections Solid and Removed Multi-sections Solid (one dialog)
    ("multi_sections", "Multi-sections Solid", "Çok Kesitli Katı"),
    ("multi_sections_title", "Multi-sections Solid Definition", "Çok Kesitli Katı Tanımı"),
    ("removed_multi_sections", "Removed Multi-sections Solid", "Çıkarılan Çok Kesitli Katı"),
    ("removed_multi_sections_title", "Removed Multi-sections Solid Definition", "Çıkarılan Çok Kesitli Katı Tanımı"),
    ("prompt_ms_section", "Select the sections in order (sketches or planar faces); a listed one again removes it", "Kesitleri sırayla seçin (eskizler ya da düzlemsel yüzler); listedeki birini yeniden seçmek onu çıkarır"),
    ("prompt_ms_section_after", "Select the section to add after the selected one", "Seçili kesitten sonra eklenecek kesiti seçin"),
    ("prompt_ms_section_before", "Select the section to add before the selected one", "Seçili kesitten önce eklenecek kesiti seçin"),
    ("prompt_ms_section_replace", "Select the section that replaces the selected one", "Seçili kesitin yerine geçecek kesiti seçin"),
    ("prompt_ms_tangent", "Select the face the solid stays tangent to at this section", "Katının bu kesitte teğet kalacağı yüzü seçin"),
    ("prompt_ms_guides", "Select the guide curves", "Kılavuz eğrilerini seçin"),
    ("prompt_ms_spine", "Select the spine", "Omurgayı seçin"),
    ("f_ms_h_sections", "Sections", "Kesitler"),
    ("f_ms_sections", "Sections", "Kesitler"),
    ("f_ms_add", "Add", "Ekle"),
    ("f_ms_add_after", "Add after", "Sonrasına ekle"),
    ("f_ms_add_before", "Add before", "Öncesine ekle"),
    ("f_ms_replace", "Replace", "Değiştir"),
    ("f_ms_remove", "Remove", "Kaldır"),
    ("f_ms_reverse", "Reverse", "Ters çevir"),
    ("f_ms_closing", "Closing point (0 = automatic)", "Kapanış noktası (0 = otomatik)"),
    ("f_ms_closing_used", "Closing point used", "Kullanılan kapanış noktası"),
    ("f_ms_tangent", "Tangent surface", "Teğet yüzey"),
    ("f_ms_h_coupling", "Coupling", "Eşleme"),
    ("f_ms_coupling", "Section coupling", "Kesit eşleme"),
    ("f_ms_h_guides", "Guides and spine", "Kılavuzlar ve omurga"),
    ("f_ms_guides", "Guides", "Kılavuzlar"),
    ("f_ms_spine", "Spine", "Omurga"),
    ("f_ms_h_relimitation", "Relimitation", "Sınırlama"),
    ("f_ms_relimit_start", "Relimited on start section", "Başlangıç kesitinde sınırlı"),
    ("f_ms_relimit_end", "Relimited on end section", "Bitiş kesitinde sınırlı"),
    ("f_ms_h_smooth", "Smooth parameters", "Yumuşatma parametreleri"),
    ("f_ms_smooth_angular", "Angular correction", "Açısal düzeltme"),
    ("f_ms_angular_correction", "Angular correction value", "Açısal düzeltme değeri"),
    ("f_ms_smooth_deviation", "Deviation", "Sapma"),
    ("f_ms_deviation", "Deviation value", "Sapma değeri"),
    ("f_ms_state", "Note", "Not"),
    ("ms_ratio", "Ratio", "Oran"),
    ("ms_tangency", "Tangency", "Teğetlik"),
    ("ms_tangency_curvature", "Tangency then curvature", "Teğetlik, sonra eğrilik"),
    ("ms_vertices", "Vertices", "Köşeler"),
    ("ms_row", "Section", "Kesit"),
    ("ms_row_reversed", "Section (reversed)", "Kesit (ters)"),
    ("ms_vertex", "Vertex", "Köşe"),
    ("ms_inside_curve", "A point inside a curve (smooth section)", "Bir eğrinin içindeki nokta (yumuşak kesit)"),
    ("ms_section", "section", "kesit"),
    ("err_ms_no_sections", "Select the sections", "Kesitleri seçin"),
    ("err_ms_few_sections", "A multi-sections solid needs at least two sections", "Çok kesitli katı en az iki kesit ister"),
    ("err_ms_select_section", "Select a section in the list first", "Önce listeden bir kesit seçin"),
    ("err_ms_closing", "The closing point is not a vertex of the section", "Kapanış noktası kesitin bir köşesi değil"),
    ("err_ms_not_closed", "The section is not closed", "Kesit kapalı değil"),
    ("err_ms_not_planar", "The section is not planar", "Kesit düzlemsel değil"),
    ("err_ms_same_place", "The section lies where the one before it lies", "Kesit bir öncekiyle aynı yerde"),
    ("err_ms_out_of_order", "The sections before and after this one lie on the same side of it: put the sections in the order the solid passes them", "Bu kesitten önceki ve sonraki kesitler onun aynı tarafında: kesitleri katının geçtiği sıraya koyun"),
    ("err_ms_orientation", "The section runs the other way round: reverse it or all the others", "Kesit ters yönde dönüyor: onu ya da diğerlerinin hepsini ters çevirin"),
    ("err_ms_coupling", "The sections cannot be coupled: they have different vertex counts", "Kesitler eşlenemiyor: köşe sayıları farklı"),
    ("err_ms_tangent", "The solid cannot leave the section tangent to that face", "Katı kesitten o yüze teğet çıkamaz"),
    ("err_ms_tangent_kind", "The tangent surface must be a planar, cylindrical or extruded face of the body", "Teğet yüzey gövdenin düzlemsel, silindirik ya da ekstrüzyon bir yüzü olmalı"),
    ("err_ms_twisted", "The solid twists through itself: change a closing point or reverse a section", "Katı kendi içinden bükülüyor: bir kapanış noktasını değiştirin ya da bir kesiti ters çevirin"),
    ("err_ms_failed", "The multi-sections solid cannot be built", "Çok kesitli katı oluşturulamıyor"),
    ("err_ms_one_profile", "A section must be one closed profile without holes", "Bir kesit deliksiz tek bir kapalı profil olmalı"),
    ("err_ms_section_kind", "A section must be a sketch, a closed planar curve or a planar face of the body", "Bir kesit bir eskiz, kapalı düzlemsel bir eğri ya da gövdenin düzlemsel bir yüzü olmalı"),
    ("err_ms_no_body", "There is no solid to remove the multi-sections solid from: pad or shaft something first", "Çok kesitli katının çıkarılacağı katı yok: önce bir Pad ya da Shaft yapın"),
    ("err_ms_empty", "The removed multi-sections solid removes the whole solid", "Çıkarılan çok kesitli katı, katının tamamını kaldırıyor"),
];
