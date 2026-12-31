// SPDX-License-Identifier: AGPL-3.0-or-later
//! Signs written in the code of the window and of the commands, not in the
//! tables of texts: the bundled font must have them too. Comments and tests,
//! files of their own or modules inside a file, are not looked at.

use super::tests::{context, missing};
use std::path::{Path, PathBuf};

/// The crates whose strings are drawn in the window.
fn is_drawn(name: &str) -> bool {
    // The model and the kernel word what they refuse.
    let own = ["kangal-app", "kangal-core", "kangal-model", "kangal-kernel"];
    own.contains(&name) || name.starts_with("kangal-cmd-")
}

/// The source files below `dir` without those of tests.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.contains("test") {
            continue;
        }
        if path.is_dir() {
            sources(&path, out);
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

/// `line` with its escapes `\u{...}` as the signs they stand for.
fn unescaped(line: &str) -> String {
    let mut parts = line.split("\\u{");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (code, rest) = part.split_once('}').unwrap_or(("", part));
        let sign = u32::from_str_radix(code, 16).ok().and_then(char::from_u32);
        out.extend(sign);
        out.push_str(rest);
    }
    out
}

/// The lines of `text` with their numbers, without comments and without the
/// test modules written in the file itself (`#[cfg(test)] mod tests { ... }`).
fn code(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let (mut for_tests, mut inside) = (false, false);
    for (n, line) in text.lines().enumerate() {
        if inside {
            // Formatted code closes the module at the margin.
            inside = line != "}";
        } else if for_tests && line.starts_with("mod ") && line.ends_with('{') {
            inside = true;
        } else if !line.trim_start().starts_with("//") {
            out.push((n + 1, line));
        }
        // Other attributes may stand between the two.
        for_tests = line == "#[cfg(test)]" || (for_tests && line.starts_with("#["));
    }
    out
}

#[test]
fn only_test_modules_and_comments_are_left_out() {
    let text = "// a\nlet b;\n#[cfg(test)]\nmod more;\nlet c;\n#[cfg(test)]\n\
                #[path = \"d\"]\nmod tests {\n    e\n    }\n}\nlet f;";
    let lines: Vec<&str> = code(text).into_iter().map(|(_, l)| l).collect();
    let left = lines.iter().filter(|l| !l.starts_with("#[")).copied();
    assert_eq!(
        left.collect::<Vec<_>>(),
        ["let b;", "mod more;", "let c;", "let f;"]
    );
    assert_eq!(code(text).last(), Some(&(12, "let f;")));
}

#[test]
fn the_bundled_font_has_every_sign_written_in_the_code() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(crates).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let own = entry.path().join("src");
        if is_drawn(&name) && own.is_dir() {
            sources(&own, &mut files);
        }
    }
    assert!(files.len() > 100, "only {} files", files.len());
    let ctx = context();
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for (n, line) in code(&text) {
            let line = unescaped(line);
            let signs: String = line.chars().filter(|c| !c.is_ascii()).collect();
            let gone = missing(&ctx, &signs);
            if !gone.is_empty() {
                found.push(format!("{}:{} {gone:?}", file.display(), n));
            }
        }
    }
    assert!(found.is_empty(), "not in the font:\n{}", found.join("\n"));
}
