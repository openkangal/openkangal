// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts the code names are there. A key without a text is shown as it
//! is written; a test that opens dialogs does not reach every message.

use crate::registry::registry;
use std::path::{Path, PathBuf};

/// What the keys of messages, rows, choices, prompts and notes begin with.
const BEGIN: [&str; 6] = ["err_", "f_", "opt_", "prompt_", "note_", "msg_"];

/// Names written like keys that are not shown: requests for a file, a result
/// of a form, a member of an answer to a program, and the rows of plugins, whose texts come with the plugins.
const NOT_SHOWN: [&str; 14] = [
    "err_plugin_by_hand",
    "f_dt_file",
    "f_layup_file",
    "f_make_shop_file",
    "f_make_table_file",
    "f_matw_files_now",
    "f_number",
    "f_plugin_replace",
    "f_tc_file_text",
    "f_tpa_kept_away",
    "f_tpa_kept_turns",
    "f_tpa_left_out",
    "f_tpa_opened",
    "note_of_part",
];

fn sources(folder: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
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

/// The keys in the code of a file, without its comments and tests.
fn keys(code: &str) -> Vec<&str> {
    let end = code.find("#[cfg(test)]\nmod tests {");
    let lines = code[..end.unwrap_or(code.len())].lines();
    let lines = lines.filter(|l| !l.trim_start().starts_with("//"));
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    lines
        .flat_map(|l| l.split('"').skip(1).step_by(2))
        .filter(|t| BEGIN.iter().any(|b| t.starts_with(b)))
        .filter(|t| t.chars().all(plain) && !t.ends_with('_'))
        .collect()
}

#[test]
fn every_text_the_code_names_is_there() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(crates).expect("the crates").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let shows = name.starts_with("kangal-cmd-")
            || [
                "kangal-core",
                "kangal-model",
                "kangal-sketch",
                "kangal-app",
                "kangal-mcp",
            ]
            .contains(&name.as_str());
        if shows {
            sources(&entry.path().join("src"), &mut files);
        }
    }
    assert!(files.len() > 500, "{} files", files.len());
    let registry = registry();
    let mut missing = Vec::new();
    for file in files {
        let code = std::fs::read_to_string(&file).expect("a source");
        // Line ends of the working copy.
        let code = code.replace("\r\n", "\n");
        for key in keys(&code) {
            if registry.text(key).is_none() && !NOT_SHOWN.contains(&key) {
                missing.push(format!("{key} in {}", file.display()));
            }
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}
