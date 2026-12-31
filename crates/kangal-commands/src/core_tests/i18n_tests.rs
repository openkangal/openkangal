// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `i18n` with the built-in modules installed.

use crate::i18n::*;
use crate::registry::registry;

#[test]
fn every_key_has_english_and_a_missing_translation_falls_back_to_it() {
    let r = registry();
    for key in r.string_keys() {
        assert!(
            !r.text(key).unwrap().0.is_empty(),
            "the key {key} has no English text"
        );
    }
    // The fallback (keys added English only), and Turkish where it exists.
    let english_only = r
        .string_keys()
        .iter()
        .find(|k| r.text(k).unwrap().1.is_empty());
    if let Some(key) = english_only {
        assert_eq!(tr(Lang::Tr, key), r.text(key).unwrap().0);
    }
    assert_eq!(tr(Lang::Tr, "menu_file"), "Dosya");
    assert_eq!(tr(Lang::En, "menu_file"), "File");
}

/// The Explode window was titled with its bare key. A dialog title is the
/// command's `_title` text, else its name.
#[test]
fn a_dialog_title_is_never_a_bare_key() {
    assert_eq!(dialog_title(Lang::En, "asm_explode"), "Explode");
    assert_eq!(dialog_title(Lang::En, "asm_clash"), "Check Clash");
    for c in crate::workbench::commands() {
        let title = dialog_title(Lang::En, c.id);
        assert!(!title.ends_with("_title"), "{}: {title}", c.id);
    }
}

/// A second entry for a key would never be read: the Shaft dialog once
/// showed Mirror's "Mirror line" for its Axis box. The registry reports
/// it as a problem.
#[test]
fn no_key_is_defined_twice() {
    let r = registry();
    assert!(
        !r.problems().iter().any(|p| p.contains("defined twice")),
        "{:?}",
        r.problems()
    );
    let mut keys = r.string_keys().to_vec();
    keys.sort_unstable();
    for pair in keys.windows(2) {
        assert_ne!(pair[0], pair[1], "the key {} is defined twice", pair[0]);
    }
}

#[test]
fn every_command_and_toolbar_has_text() {
    use crate::workbench::*;
    let r = registry();
    for c in commands() {
        assert_ne!(
            tr(Lang::En, c.id),
            c.id,
            "missing text for command {}",
            c.id
        );
    }
    let wbs = [
        workbench(WorkbenchId::PartDesign),
        workbench(WorkbenchId::Sketcher),
    ];
    for tb in common_toolbars().iter().chain(
        wbs.iter()
            .flat_map(|w| w.groups())
            .collect::<Vec<_>>()
            .iter(),
    ) {
        assert!(
            r.text(tb.name).is_some(),
            "missing text for toolbar {}",
            tb.name
        );
        for c in tb.commands {
            assert!(
                command_info(c).is_some(),
                "toolbar {} lists unknown command {c}",
                tb.name
            );
        }
    }
}
