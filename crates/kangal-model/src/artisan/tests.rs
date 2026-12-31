// SPDX-License-Identifier: AGPL-3.0-or-later
//! The node types of the part and the running of their graphs.

use super::*;

#[test]
fn the_part_nodes_are_registered_and_well_formed() {
    let r = registry();
    for id in [PARAMETER, EXPRESSION] {
        let d = r.get(id).unwrap();
        assert!(d.summary.ends_with('.'));
    }
    // Every node the part adds to the engine's set is described.
    let standard = Registry::standard();
    assert!(r.defs().count() > standard.defs().count() + 2);
    for d in r.defs().filter(|d| standard.get(&d.id).is_none()) {
        assert!(d.summary.ends_with('.'), "{}", d.id);
    }
}

#[test]
fn number_paths_name_several_values() {
    assert!(number_paths("r", 0).is_empty());
    assert_eq!(number_paths("r", 1), ["r"]);
    assert_eq!(number_paths("r", 3), ["r.1", "r.2", "r.3"]);
}
