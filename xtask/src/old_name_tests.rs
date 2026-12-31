// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program's old name does not come back: not in a text, not in the name of
//! a file.

use std::path::Path;

/// This file, whose parts of the old words would find themselves.
const HERE: &str = "xtask/src/old_name_tests.rs";

/// How the old name began, alone or with a `-` or `_` after it.
const BEGIN: &str = "oxi";

/// How it went on, and the endings of files that were made from it.
const REST: [&str; 18] = [
    "bench",
    " bench",
    "-bench",
    "_bench",
    "part",
    "product",
    "drawing",
    "draw",
    "analysis",
    "graph",
    "geom",
    "results",
    "reslt",
    "journal",
    "recovery",
    "materials",
    "blocks",
    "shop",
];

/// Is the old name in `line`?
fn is_in(line: &str) -> bool {
    let line = line.to_lowercase();
    line.match_indices(BEGIN).any(|(at, _)| {
        let (before, after) = (&line[..at], &line[at + BEGIN.len()..]);
        // `n` of a line end written in a text is no letter of a word.
        let word =
            before.ends_with(|c: char| c.is_ascii_alphanumeric()) && !before.ends_with("\\n");
        if !word && !after.starts_with(|c: char| c.is_ascii_alphanumeric()) {
            return true;
        }
        REST.iter().any(|rest| {
            let Some(next) = after.strip_prefix(rest) else {
                return false;
            };
            rest.ends_with("bench") || !word && !next.starts_with(|c: char| c.is_ascii_alphabetic())
        })
    })
}

#[test]
fn the_old_name_is_told_from_words_like_it() {
    for rest in REST {
        assert!(is_in(&format!("a .{BEGIN}{rest} b")), "{rest}");
        assert!(is_in(&format!("\"\\n{BEGIN}{rest}\"")), "{rest}");
    }
    assert!(is_in(&format!("{}{}_LOG", BEGIN.to_uppercase(), "BENCH")));
    for rest in ["-kernel", "_geom::brep", "-*", ""] {
        assert!(is_in(&format!("in {BEGIN}{rest}")), "{rest}");
    }
    for word in [
        "oxide",
        "approximate",
        "proximity",
        "oxidised",
        "miniz_oxide",
    ] {
        assert!(!is_in(word), "{word}");
    }
}

/// The files git knows, by their place in the repository. `None` without git.
fn files(root: &Path) -> Option<Vec<String>> {
    let out = std::process::Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    let names = String::from_utf8(out.stdout).ok()?;
    let names = names.split('\0').filter(|n| !n.is_empty());
    Some(names.map(str::to_owned).collect())
}

#[test]
fn the_old_name_does_not_come_back() {
    let root = crate::repo_root();
    let Some(files) = files(&root) else {
        // Sources without their repository: nothing says which files are ours.
        return;
    };
    let mut found = Vec::new();
    for file in files {
        if file == HERE {
            continue;
        }
        if is_in(&file) {
            found.push(format!("{file}: its name"));
        }
        // One that is deleted and not committed is still listed.
        let Ok(bytes) = std::fs::read(root.join(&file)) else {
            continue;
        };
        // A picture has any three letters somewhere.
        if bytes.contains(&0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let lines = text.lines().enumerate().filter(|(_, l)| is_in(l));
        found.extend(lines.map(|(i, _)| format!("{file}:{}", i + 1)));
    }
    assert!(found.is_empty(), "the old name:\n{}", found.join("\n"));
}
