// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `registry` with the built-in modules installed.

use crate::registry::*;
use crate::workbench::Family;

#[test]
fn the_built_in_modules_register_without_problems() {
    let r = registry();
    assert!(r.problems().is_empty(), "{:#?}", r.problems());
    assert_eq!(r.modules().len(), crate::modules::BUILTIN.len());
    assert!(r.commands().len() > 100);
}

/// Every kind of the file format has its hooks, and no hook names a kind
/// the format does not have (`FeatureKind` stays a closed enum, ADR-0007).
#[test]
fn every_feature_kind_of_the_format_has_hooks() {
    let Some(def) = crate::format::type_def("FeatureKind") else {
        panic!("no FeatureKind in the format description");
    };
    let crate::format::Shape::Choice(variants) = &def.shape else {
        panic!("FeatureKind is a choice");
    };
    let r = registry();
    for v in variants.iter() {
        let hooks = r
            .feature(v.name)
            .unwrap_or_else(|| panic!("feature kind {} has no hooks", v.name));
        assert!(!hooks.tree_icon.is_empty(), "{}", v.name);
        if let Some(c) = hooks.command {
            assert!(r.help_entry(c).is_some(), "{}: no help for {c}", v.name);
        }
    }
    for h in r.features() {
        assert!(
            variants.iter().any(|v| v.name == h.kind),
            "{} is no kind of the format",
            h.kind
        );
    }
    assert_eq!(
        crate::doc::FeatureKind::Body.tag(),
        "Body",
        "tags are the format's names"
    );
}

fn broken(r: &mut Registrar) {
    r.command(Cmd::new("dup_one"));
    r.command(Cmd::new("dup_one"));
    r.command(Cmd::new("no_help").shortcut("Ctrl+N"));
    r.group(Group {
        name: "tb_broken",
        place: Place::Selection,
        order: 10,
        large: &["nowhere"],
        small: &["nowhere_small"],
    });
    r.item("tb_broken", 10, "missing_command");
    r.item("tb_nowhere", 10, "dup_one");
    r.family(
        "tb_broken",
        Family {
            name: "fam_broken",
            commands: &["dup_one", "no_help"],
        },
    );
    r.alias("old", "gone");
    r.mode_family("fam_none");
    r.strings(&[("dup_one", "One", "Bir"), ("dup_one", "Again", "")]);
    r.help(&[]);
}

#[test]
fn the_checks_find_each_kind_of_problem() {
    let mut modules = crate::modules::BUILTIN.to_vec();
    modules.push(Module {
        name: "broken",
        register: broken,
    });
    let r = Registrar::build(&modules);
    let all = r.problems().join("\n");
    for expected in [
        "command dup_one is registered twice",
        "command no_help (broken) has no name string",
        "command no_help (broken) has no help entry",
        "group tb_broken (broken) has no name string",
        "group tb_broken lists unknown command missing_command",
        "items are placed in the unknown group tb_nowhere",
        "family fam_broken has a member that is not in group tb_broken",
        "group tb_broken shows unknown item nowhere large",
        "group tb_broken shows unknown item nowhere_small small",
        "alias old runs unknown command gone",
        "mode family fam_none is no family",
        "the string dup_one is defined twice",
        "the shortcut Ctrl+N of no_help is already the shortcut of new",
    ] {
        assert!(all.contains(expected), "missing: {expected}\nin:\n{all}");
    }
    // A module registered twice runs once.
    let twice = Registrar::build(&[modules[0], modules[0]]);
    assert!(twice.problems()[0].contains("registered twice"));
}

/// Each workbench left out alone, and every one but the sketcher and what
/// is always there (docs/DEVELOPING.md, "Small builds"): nothing names a
/// command or a group that is not there.
#[test]
fn a_program_without_a_workbench_has_no_loose_ends() {
    let workbenches: [&[&str]; 6] = [
        &[
            "part_design",
            "part_fillets",
            "bladed_wheel",
            "lens",
            "machine_layout",
            "middle_sizes",
            "found_features",
            "bar_frame",
            "hole_list",
            "part_notes",
            "in_context",
            "move_face",
            "cable_bundle",
            "pipes",
            "tube",
            "standard_part",
            "part_bodies",
            "part_pattern",
            "part_transform",
            "reference",
            "sheet_metal",
        ],
        &[
            "generative_shape_design",
            "gsd_surfaces",
            "gsd_shape_ops",
            "gsd_wire_ops",
            "curve_laws",
            "shaping",
            "surface_options",
            "cutting",
            "freeform",
        ],
        &["assembly", "kinematics", "asm_standard_parts"],
        &["drafting"],
        &["analysis"],
        &["artisan", "generative_texture", "from_mesh"],
    ];
    let all: Vec<&str> = workbenches.concat();
    for out in workbenches.iter().copied().chain([all.as_slice()]) {
        let modules: Vec<Module> = crate::modules::BUILTIN
            .iter()
            .filter(|m| !out.contains(&m.name))
            .copied()
            .collect();
        assert_eq!(modules.len(), crate::modules::BUILTIN.len() - out.len());
        let r = Registrar::build_partial(&modules);
        // Texts of the workbench that is out are not there: such a place
        // shows its key.
        let loose: Vec<_> = r
            .problems()
            .iter()
            .filter(|p| !p.contains("has no name string"))
            .collect();
        assert!(loose.is_empty(), "without {out:?}: {loose:#?}");
    }
}
