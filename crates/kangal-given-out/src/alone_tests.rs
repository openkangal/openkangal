// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional permission under section 7 of the GNU AGPL, version 3:
// If you convey this file, unmodified and in source or compiled form, as
// part of a model exported by OpenKangal, the rest of that exported model
// (its data, equations, parameters and any code of your own) is not covered
// by the GNU AGPL because of this file, and you may convey the whole under
// terms of your choice. Keep this notice and the address of the source of
// this file with it. Modified versions of this file remain under the AGPL.
// This permission holds for files that carry this notice only.
//! The permission reaches only files that carry the notice. So this crate may
//! draw in another one of ours only when all files of that carry it too, and
//! one from elsewhere only when its terms are free and stand beside it in
//! `notices/<crate>.txt`, the first line naming them.

use crate::NOTICE;
use std::path::{Path, PathBuf};

const OWN: &str = env!("CARGO_PKG_NAME");
/// How the file of a foreign crate may begin.
const FREE: [&str; 5] = [
    "Licence: MIT",
    "Licence: Apache-2.0",
    "Licence: BSD-2-Clause",
    "Licence: BSD-3-Clause",
    "Licence: ISC",
];

fn crates() -> PathBuf {
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    own.parent().expect("the folder of all crates").to_owned()
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a readable folder") {
        let path = entry.expect("a readable entry").path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Everything `name` draws in by the lock file, itself first.
fn drawn_in(lock: &str) -> Vec<String> {
    let field = |package: &str, key: &str| {
        let own = package.lines().find_map(|l| l.strip_prefix(key));
        own.map(|v| v.trim_matches('"').to_owned())
    };
    let needs = |of: &str| -> Vec<String> {
        let mut all = lock.split("[[package]]");
        let own = all.find(|p| field(p, "name = ").as_deref() == Some(of));
        let own = own.unwrap_or_else(|| panic!("{of} is not in the lock file"));
        let list = own.split_once("dependencies = [").map_or("", |l| l.1);
        let list = list.split(']').next().unwrap_or("");
        // `"name"`, or with its version when there are several.
        let name = |l: &str| {
            Some(
                l.trim()
                    .trim_matches([',', '"'])
                    .split(' ')
                    .next()?
                    .to_owned(),
            )
        };
        list.lines()
            .filter_map(name)
            .filter(|n| !n.is_empty())
            .collect()
    };
    let mut out = vec![OWN.to_owned()];
    let mut at = 0;
    while at < out.len() {
        for n in needs(&out[at]) {
            if !out.contains(&n) {
                out.push(n);
            }
        }
        at += 1;
    }
    out
}

#[test]
fn nothing_goes_out_without_its_notice() {
    let lock = std::fs::read_to_string(crates().join("../Cargo.lock")).expect("the lock file");
    let lock = lock.replace("\r\n", "\n");
    let head: String = NOTICE.lines().map(|l| format!("// {l}\n")).collect();
    for name in drawn_in(&lock) {
        let folder = crates().join(&name);
        if folder.is_dir() {
            let mut files = Vec::new();
            sources(&folder, &mut files);
            assert!(!files.is_empty(), "{name}");
            for file in files {
                let text = std::fs::read_to_string(&file).expect("a text");
                let text = text.replace("\r\n", "\n");
                assert!(
                    text.starts_with(&head),
                    "{} lacks the notice",
                    file.display()
                );
            }
            continue;
        }
        let beside = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("notices/{name}.txt"));
        let terms = std::fs::read_to_string(&beside).unwrap_or_default();
        assert!(
            FREE.iter().any(|f| terms.starts_with(f)),
            "{name} goes out with every model: its terms are to stand in {}",
            beside.display()
        );
    }
}
