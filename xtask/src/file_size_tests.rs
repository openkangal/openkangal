// SPDX-License-Identifier: AGPL-3.0-or-later
//! Source files stay small (docs/AGENT_BRIEF.md, File layout): the files over
//! [`LARGE`] lines are listed here with their length, they may not grow, and
//! no new one may join them.

use std::path::Path;

/// Where the source files are.
const SOURCES: [&str; 2] = ["crates", "xtask"];

/// From this many lines on a file must be in [`KNOWN`].
const LARGE: usize = 1500;
/// How many lines a file of [`KNOWN`] may grow (fixes, not features).
const SLACK: usize = 50;

/// The large files under [`SOURCES`] and their length. Lower or remove an entry
/// when its file is split; do not raise one to make room for a feature.
const KNOWN: &[(&str, usize)] = &[
    (
        "crates/kangal-app/src/app_harness_vice_product_tests.rs",
        1551,
    ),
    ("crates/kangal-app/src/app_harness_bicycle_tests.rs", 1598),
    ("crates/kangal-app/src/app_harness_gearbox_tests.rs", 2207),
    ("crates/kangal-app/src/app_harness_hairdryer_tests.rs", 2116),
    ("crates/kangal-app/src/app_harness_lamp_tests.rs", 1868),
    (
        "crates/kangal-cmd-sketch/src/commands/sketch_shapes.rs",
        1604,
    ),
    ("crates/kangal-sketch/src/geom2.rs", 1534),
    (
        "crates/kangal-commands/tests/part/session_hole_tests.rs",
        1689,
    ),
    (
        "crates/kangal-commands/tests/sketch/session_modify_tests.rs",
        1837,
    ),
    (
        "crates/kangal-commands/tests/part/session_reference_tests.rs",
        2220,
    ),
    ("crates/kangal-commands/tests/workflows.rs", 2301),
    ("crates/kangal-commands/tests/complex_parts.rs", 1605),
    ("crates/kangal-geom/src/bspline/shape.rs", 1503),
    ("crates/kangal-kernel/src/chamfer/tests.rs", 1532),
    ("crates/kangal-kernel/src/fillet/mod.rs", 1830),
    ("crates/kangal-geom/src/profile.rs", 1610),
];

/// Every `.rs` file under `dir`, as its path from `root` and its length.
fn lengths(root: &Path, dir: &Path, out: &mut Vec<(String, usize)>) {
    for entry in std::fs::read_dir(dir).expect("a readable directory") {
        let path = entry.expect("a readable entry").path();
        if path.is_dir() {
            lengths(root, &path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).expect("a UTF-8 source file");
            let rel = path.strip_prefix(root).expect("a path under the root");
            let rel = rel.to_string_lossy().replace('\\', "/");
            out.push((rel, text.lines().count()));
        }
    }
}

/// What is wrong with a file of `lines` lines, if anything.
fn problem(path: &str, lines: usize) -> Option<String> {
    let known = KNOWN.iter().find(|(p, _)| *p == path).map(|(_, n)| *n);
    match known {
        Some(was) if lines > was + SLACK => Some(format!("{path}: {lines} lines, was {was}")),
        None if lines > LARGE => Some(format!("{path}: {lines} lines, over {LARGE}")),
        _ => None,
    }
}

#[test]
fn no_source_file_grows_past_its_limit() {
    let root = crate::repo_root();
    let mut files = Vec::new();
    for dir in SOURCES {
        let before = files.len();
        lengths(&root, &root.join(dir), &mut files);
        assert!(files.len() > before, "no source file found under {dir}/");
    }
    let mut problems: Vec<String> = files.iter().filter_map(|(p, n)| problem(p, *n)).collect();
    problems.sort();
    assert!(
        problems.is_empty(),
        "split these files into a folder with one file per responsibility \
         (docs/AGENT_BRIEF.md, File layout):\n{}",
        problems.join("\n")
    );
}

/// An entry of a file that was split would let it grow again.
#[test]
fn the_list_holds_only_files_that_are_large() {
    let root = crate::repo_root();
    for (path, was) in KNOWN {
        let text = std::fs::read_to_string(root.join(path));
        let lines = text.map_or(0, |t| t.lines().count());
        assert!(lines > LARGE, "{path}: {lines} lines, take it off the list");
        assert!(
            lines + 2 * SLACK > *was,
            "{path}: {lines} lines, lower {was}"
        );
    }
}

#[test]
fn a_new_large_file_and_a_growing_one_are_refused() {
    assert_eq!(problem("crates/new.rs", LARGE), None);
    assert!(problem("crates/new.rs", LARGE + 1).is_some());
    if let Some((path, was)) = KNOWN.first() {
        assert_eq!(problem(path, was + SLACK), None);
        assert!(problem(path, was + SLACK + 1).is_some());
    }
}
