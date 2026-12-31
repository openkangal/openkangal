// SPDX-License-Identifier: AGPL-3.0-or-later
//! `cargo xtask fmt`: what `cargo fmt --all` does, a few crates at a time. That one hands
//! every target of the workspace to one call of rustfmt, and with so many crates the line
//! is longer than Windows takes.

use crate::edit::Result;
use crate::{cargo, Args};
use std::path::Path;

/// Crates of one call: the longest line stays far below the 32 767 characters of Windows.
const AT_ONCE: usize = 8;

/// Formats the whole tree; with `--check` it only looks, at all of it, and fails when
/// something is not formatted.
pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let a = Args::parse(args, &["check"])?;
    a.only(&[])?;
    if let Some(p) = a.positional.first() {
        return Err(format!("fmt takes no word `{p}`; see `cargo xtask help`"));
    }
    let check = a.flag("check");
    let mut failed = Vec::new();
    for part in members(root)?.chunks(AT_ONCE) {
        let mut line = vec!["fmt"];
        line.extend(part.iter().flat_map(|name| ["-p", name.as_str()]));
        if check {
            line.push("--check");
        }
        if let Err(e) = cargo(root, &line, &[]) {
            // A check tells of every crate; an error of the tool itself would come again.
            if !check {
                return Err(e);
            }
            failed.extend_from_slice(part);
        }
    }
    match failed.is_empty() {
        true => Ok(()),
        false => Err(format!(
            "not formatted, among: {}; run `cargo xtask fmt`",
            failed.join(", ")
        )),
    }
}

/// The names of all packages of the workspace, in the order of its manifest.
fn members(root: &Path) -> Result<Vec<String>> {
    let read = |path: &Path| {
        let file = path.join("Cargo.toml");
        std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))
    };
    let folders = member_folders(&read(root)?)?;
    let name = |folder: &String| {
        let text = read(&root.join(folder))?;
        package_name(&text).ok_or_else(|| format!("{folder}/Cargo.toml names no package"))
    };
    folders.iter().map(name).collect()
}

/// The folders in `members = [...]` of the manifest of the workspace.
fn member_folders(manifest: &str) -> Result<Vec<String>> {
    let list = manifest
        .split_once("\nmembers = [")
        .and_then(|(_, rest)| rest.split_once(']'))
        .ok_or("Cargo.toml has no list `members = [...]`")?;
    let folders = list.0.split(',').map(|m| m.trim().trim_matches('"'));
    Ok(folders
        .filter(|m| !m.is_empty())
        .map(String::from)
        .collect())
}

/// The name in the manifest of a package.
fn package_name(manifest: &str) -> Option<String> {
    let (_, package) = manifest.split_once("[package]")?;
    let line = package
        .lines()
        .take_while(|l| !l.starts_with('['))
        .find_map(|l| l.strip_prefix("name = "))?;
    Some(line.trim().trim_matches('"').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_members_are_read_on_one_line_or_many() {
        let one = "[workspace]\nmembers = [\"crates/a\", \"b\"]\nresolver = \"2\"\n";
        let many = "[workspace]\nmembers = [\n    \"crates/a\",\n    \"b\",\n]\n";
        for text in [one, many] {
            assert_eq!(member_folders(text).unwrap(), ["crates/a", "b"]);
        }
        assert!(member_folders("[package]\n").is_err());
        let package = "[package]\nname = \"a\"\n\n[[bin]]\nname = \"other\"\n";
        assert_eq!(package_name(package).as_deref(), Some("a"));
    }

    /// No crate is left out, or it would never be formatted.
    #[test]
    fn every_crate_of_the_tree_is_a_member() {
        let root = crate::repo_root();
        let all = members(&root).unwrap();
        assert!(all.iter().any(|m| m == "xtask"));
        for found in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
            let manifest = found.path().join("Cargo.toml");
            let Ok(text) = std::fs::read_to_string(&manifest) else {
                continue;
            };
            let name = package_name(&text).unwrap();
            assert!(all.contains(&name), "{name} is no member");
        }
    }
}
