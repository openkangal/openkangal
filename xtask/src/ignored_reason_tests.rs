// SPDX-License-Identifier: AGPL-3.0-or-later
//! An ignored test says why (docs/rules/tests.md, 17).

use std::path::Path;

fn look(dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("a readable directory") {
        let path = entry.expect("a readable entry").path();
        if path.is_dir() {
            look(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).expect("a UTF-8 source file");
            for (n, line) in text.lines().enumerate() {
                let line = line.trim();
                let Some(rest) = line.strip_prefix("#[ignore") else {
                    continue;
                };
                // A long reason stands on the next line.
                let why = rest.trim_start_matches([' ', '=']).trim_end_matches(']');
                if why.len() < 5 && !rest.trim_end().ends_with('=') {
                    out.push(format!("{}:{}: {line}", path.display(), n + 1));
                }
            }
        }
    }
}

#[test]
fn every_ignored_test_says_why() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut bare = Vec::new();
    look(&root.join("crates"), &mut bare);
    look(&root.join("xtask"), &mut bare);
    assert!(bare.is_empty(), "say why:\n{}", bare.join("\n"));
}
