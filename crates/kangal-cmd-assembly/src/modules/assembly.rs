// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `assembly`: Assembly Design (docs/design/assembly.md): the product
//! document, its workbench and the product structure tools (New Component,
//! New Product, New Part, Existing Component), Rename of an instance,
//! File > New Product, the moves (Manipulation, the compass dialog, Reset
//! Compass), Explode, Fix Component and the constraints (Coincidence, Contact,
//! Offset, Angle, Edit Constraint, Deactivate / Activate, Update) and
//! Space Analysis Clash; Replace Component, Reuse Pattern, Fix Together,
//! Quick and Change Constraint, Snap and Smart Move, and the Analyze
//! dialogs (Constraints, Degrees of Freedom, Dependencies).

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{Group, Menu, Place};
use crate::workbench::WorkbenchId::{Assembly as ASM, PartDesign as PD};

pub fn register(r: &mut Registrar) {
    r.settings(crate::settings::ROWS);
    r.strings(crate::settings::TEXTS);
    // The structure commands are run by the workspace (they make and open
    // documents: workspace_assembly.rs); Rename is a dialog.
    r.command(Cmd::new("new_product").without_document());
    r.command(Cmd::new("asm_new_component").on(ASM));
    r.command(Cmd::new("asm_new_product").on(ASM));
    r.command(Cmd::new("asm_new_part").on(ASM));
    r.command(Cmd::new("asm_existing_component").on(ASM));
    r.command(
        Cmd::new("asm_rename")
            .on(ASM)
            .create(|_| Box::new(component::RenameComponent::new())),
    );
    // Moves: the drags are the session's (session_move.rs).
    r.command(
        Cmd::new("asm_manipulation")
            .on(ASM)
            .create(|_| Box::new(manipulation::Manipulation::new())),
    );
    r.command(
        Cmd::new("compass_edit")
            .on(ASM)
            .create(|_| Box::new(manipulation::EditCompass::new())),
    );
    r.command(
        Cmd::new("compass_reset")
            .on(ASM)
            .create(|_| Box::new(manipulation::ResetCompass)),
    );
    // Explode (explode.rs): the preview moves the placements; Cancel puts
    // them back.
    r.command(
        Cmd::new("asm_explode")
            .on(ASM)
            .create(|_| Box::new(explode::Explode::new())),
    );
    r.command(
        Cmd::new("asm_fix")
            .on(ASM)
            .create(|_| Box::new(manipulation::FixComponent::new())),
    );
    // Constraints (asm_constraint.rs): a new one moves nothing until
    // Update.
    r.command(
        Cmd::new("asm_coincidence")
            .on(ASM)
            .create(|_| Box::new(asm_constraints::ConstraintDialog::coincidence())),
    );
    r.command(
        Cmd::new("asm_contact")
            .on(ASM)
            .create(|_| Box::new(asm_constraints::ConstraintDialog::contact())),
    );
    r.command(
        Cmd::new("asm_offset")
            .on(ASM)
            .create(|_| Box::new(asm_constraints::ConstraintDialog::offset())),
    );
    r.command(
        Cmd::new("asm_angle")
            .on(ASM)
            .create(|_| Box::new(asm_constraints::ConstraintDialog::angle())),
    );
    r.command(
        Cmd::new("asm_constraint_edit")
            .on(ASM)
            .create(|_| Box::new(asm_constraints::ConstraintDialog::edit())),
    );
    r.command(
        Cmd::new("asm_constraint_toggle")
            .on(ASM)
            .create(|_| Box::new(asm_constraints::ToggleConstraint::new())),
    );
    r.command(
        Cmd::new("asm_update")
            .on(ASM)
            .create(|_| Box::new(asm_constraints::UpdateProduct)),
    );
    // The Part Number Conflict panel: opened by the workspace when Existing
    // Component meets a part number in use (workspace_part_number.rs).
    r.command(
        Cmd::new("asm_part_number_conflict")
            .on(ASM)
            .create(|_| Box::new(part_number::PartNumberConflict::new())),
    );
    // Space Analysis (clash.rs).
    r.command(
        Cmd::new("asm_clash")
            .on(ASM)
            .create(|_| Box::new(clash::ClashCommand::new())),
    );
    // Replace to Snap register after Check Clash. Snap and Smart Move
    // (asm_snap.rs): the move is at once, Cancel puts it back.
    r.command(
        Cmd::new("asm_snap")
            .on(ASM)
            .create(|_| Box::new(asm_snap::Snap::snap())),
    );
    r.command(
        Cmd::new("asm_smart_move")
            .on(ASM)
            .create(|_| Box::new(asm_snap::Snap::smart_move())),
    );
    // Replace Component and Reuse Pattern (asm_tools.rs): the workspace
    // finishes them (workspace_asm_tools.rs).
    r.command(
        Cmd::new("asm_replace_component")
            .on(ASM)
            .create(|_| Box::new(asm_tools::ReplaceComponent::new())),
    );
    // The workspace runs it (workspace_take_found.rs).
    r.command(Cmd::new("asm_take_found").on(ASM));
    r.command(
        Cmd::new("asm_new_version")
            .on(ASM)
            .create(|_| Box::<crate::commands::asm_new_version::NewVersion>::default()),
    );
    r.command(
        Cmd::new("asm_reuse_pattern")
            .on(ASM)
            .create(|_| Box::new(asm_tools::ReusePattern::new())),
    );
    r.command(
        Cmd::new("asm_symmetry")
            .on(ASM)
            .create(|_| Box::new(asm_symmetry::Symmetry::new())),
    );
    r.command(
        Cmd::new("asm_fix_together")
            .on(ASM)
            .create(|_| Box::new(asm_tools::FixTogether::new())),
    );
    r.command(
        Cmd::new("asm_quick_constraint")
            .on(ASM)
            .create(|_| Box::new(asm_constraints::ConstraintDialog::quick())),
    );
    r.command(
        Cmd::new("asm_change_constraint")
            .on(ASM)
            .create(|_| Box::new(asm_tools::ChangeConstraint::new())),
    );
    // Analyze (asm_tools.rs).
    r.command(
        Cmd::new("asm_analyze_constraints")
            .on(ASM)
            .create(|_| Box::new(asm_tools::AnalyzeConstraints::new())),
    );
    r.command(
        Cmd::new("asm_dof_analysis")
            .on(ASM)
            .create(|_| Box::new(asm_tools::DegreesOfFreedom::new())),
    );
    r.command(
        Cmd::new("asm_dependencies")
            .on(ASM)
            .create(|_| Box::new(asm_tools::Dependencies::new())),
    );
    r.command(
        Cmd::new("asm_sectioning")
            .on(ASM)
            .create(|_| Box::new(asm_section::Sectioning::new())),
    );
    // Numbering, reordering and distances (asm_structure.rs, asm_distance.rs).
    r.command(
        Cmd::new("asm_generate_numbering")
            .on(ASM)
            .create(|_| Box::new(asm_structure::GenerateNumbering::new())),
    );
    r.command(
        Cmd::new("asm_tree_reorder")
            .on(ASM)
            .create(|_| Box::new(asm_structure::TreeReorder::new())),
    );
    r.command(
        Cmd::new("asm_multi_instantiation")
            .on(ASM)
            .create(|_| Box::new(asm_multi::MultiInstantiation::new())),
    );
    r.command(
        Cmd::new("asm_fast_multi_instantiation")
            .on(ASM)
            .create(|_| Box::new(asm_multi::FastMultiInstantiation::new())),
    );
    r.command(
        Cmd::new("asm_distance")
            .on(ASM)
            .create(|_| Box::new(asm_distance::DistanceAnalysis::new())),
    );
    // Flexible/Rigid Sub-Assembly (asm_flexible.rs).
    r.command(
        Cmd::new("asm_flexible")
            .on(ASM)
            .create(|_| Box::new(asm_flexible::FlexibleSubAssembly::new())),
    );
    // Refinements (product-drawing-options.md): the files' components at a
    // place, and the list of what the product is made of.
    r.command(
        Cmd::new("asm_insert_at")
            .on(ASM)
            .create(|_| Box::new(asm_insert::InsertAt::new())),
    );
    r.command(
        Cmd::new("asm_bill")
            .on(ASM)
            .create(|_| Box::new(asm_bill::BillOfMaterial::new())),
    );
    r.command(
        Cmd::new("part_bill")
            .on(PD)
            .create(|_| Box::new(asm_bill::BillOfMaterial::of_part())),
    );
    super::tolerance_chain::register(r);
    super::component_state::register(r);
    super::drill::register(r);
    super::weld::register(r);
    super::versions::register(r);
    super::looks::register(r);
    super::equal_gaps::register(r);
    super::quick_joining::register(r);
    super::product_features::register(r);
    r.item("tb_ab_items", 50, "part_bill");
    r.workbench(ASM, "wb_assembly", None, 30);
    r.group(Group {
        name: "tb_product_structure",
        place: Place::Ribbon(ASM, "tab_assembly"),
        order: 10,
        large: &[
            "asm_new_component",
            "asm_new_product",
            "asm_new_part",
            "asm_existing_component",
        ],
        small: &["asm_rename"],
    });
    r.item("tb_product_structure", 10, "asm_new_component");
    r.item("tb_product_structure", 20, "asm_new_product");
    r.item("tb_product_structure", 30, "asm_new_part");
    r.item("tb_product_structure", 40, "asm_existing_component");
    r.item("tb_product_structure", 45, "asm_insert_at");
    r.item("tb_product_structure", 50, "asm_rename");
    r.item("tb_product_structure", 60, "asm_replace_component");
    r.item("tb_product_structure", 65, "asm_take_found");
    r.item("tb_product_structure", 67, "asm_new_version");
    r.item("tb_product_structure", 70, "asm_reuse_pattern");
    r.item("tb_product_structure", 75, "asm_symmetry");
    r.item("tb_product_structure", 80, "asm_multi_instantiation");
    r.item("tb_product_structure", 90, "asm_fast_multi_instantiation");
    r.item("tb_product_structure", 100, "asm_generate_numbering");
    r.item("tb_product_structure", 110, "asm_tree_reorder");
    r.group(Group {
        name: "tb_move",
        place: Place::Ribbon(ASM, "tab_assembly"),
        order: 20,
        large: &["asm_manipulation", "asm_explode"],
        small: &[
            "compass_edit",
            "compass_reset",
            "asm_snap",
            "asm_smart_move",
        ],
    });
    r.item("tb_move", 10, "asm_manipulation");
    r.item("tb_move", 15, "asm_explode");
    r.item("tb_move", 20, "compass_edit");
    r.item("tb_move", 30, "compass_reset");
    r.item("tb_move", 40, "asm_snap");
    r.item("tb_move", 50, "asm_smart_move");
    r.group(Group {
        name: "tb_constraints",
        place: Place::Ribbon(ASM, "tab_assembly"),
        order: 30,
        large: &["asm_coincidence", "asm_contact", "asm_offset", "asm_angle"],
        small: &["asm_fix", "asm_constraint_toggle", "asm_update"],
    });
    r.item("tb_constraints", 10, "asm_coincidence");
    r.item("tb_constraints", 20, "asm_contact");
    r.item("tb_constraints", 30, "asm_offset");
    r.item("tb_constraints", 40, "asm_angle");
    r.item("tb_constraints", 50, "asm_fix");
    r.item("tb_constraints", 60, "asm_constraint_toggle");
    r.item("tb_constraints", 70, "asm_update");
    r.item("tb_constraints", 80, "asm_fix_together");
    r.item("tb_constraints", 90, "asm_quick_constraint");
    r.item("tb_constraints", 100, "asm_change_constraint");
    r.item("tb_constraints", 110, "asm_flexible");
    r.group(Group {
        name: "tb_space_analysis",
        place: Place::Ribbon(ASM, "tab_assembly"),
        order: 40,
        large: &["asm_clash", "fam_measure"],
        small: &[],
    });
    r.item("tb_space_analysis", 10, "asm_clash");
    // Analyze, in the group's menu.
    r.item("tb_space_analysis", 40, "asm_analyze_constraints");
    r.item("tb_space_analysis", 50, "asm_dof_analysis");
    r.item("tb_space_analysis", 60, "asm_dependencies");
    r.item("tb_space_analysis", 35, "asm_sectioning");
    r.item("tb_space_analysis", 37, "asm_distance");
    r.item("tb_space_analysis", 65, "asm_bill");
    // Measures between parts: the same family
    // as in the other workbenches.
    r.item("tb_space_analysis", 20, "measure_between");
    r.item("tb_space_analysis", 30, "measure_item");
    r.family("tb_space_analysis", crate::commands::choices::MEASURE);
    r.menu(Menu::File, 15, "new_product");
    r.item("tb_no_document", 15, "new_product");
    r.help(crate::help::assembly::ENTRIES);
    super::assembly_text::ALL
        .into_iter()
        .for_each(|t| r.strings(t));
    r.strings(super::assembly_options::TEXT);
}
