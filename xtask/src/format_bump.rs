// SPDX-License-Identifier: AGPL-3.0-or-later
//! `cargo xtask format-bump`: a new version of the part format
//! (docs/DEVELOPING.md, Change the file format). A program reads the version
//! it writes and no other, so everything that names the version is set at
//! once: the code, the specification, the notes of the release and the parts
//! the tests read.

use crate::edit::{self, Repo, Result};
use crate::{cargo, Args};
use std::path::Path;

pub const DOC_RS: &str = "crates/kangal-model/src/doc/mod.rs";
/// The description of the envelope, which names the version.
pub const FORMAT_RS: &str = "crates/kangal-model/src/format/types/document.rs";
pub const FORMAT_MD: &str = "docs/format/kpart.md";
/// The parts the tests read.
pub const PART_DIRS: [&str; 2] = [
    "crates/kangal-core/tests/samples",
    "crates/kangal-core/tests/fixtures",
];
pub const VERSION_PREFIX: &str = "pub const FORMAT_VERSION: u32 = ";
pub const SPEC_PREFIX: &str = "This specification describes version ";
/// The version of a part file: a member of the whole, so two spaces in.
pub const FILE_PREFIX: &str = "\n  \"version\": ";
/// Places outside the code that name the current part format.
pub const RELEASE_NOTES: [(&str, &str); 1] = [("CHANGELOG.md", "Formats at this point: part ")];

/// What one bump writes in the change log of the format.
pub struct Bump<'a> {
    pub title: &'a str,
    pub change: &'a str,
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let a = Args::parse(args, &["no-run", "dry-run"])?;
    a.only(&["title", "change"])?;
    if let Some(p) = a.positional.first() {
        return Err(format!(
            "format-bump takes no word `{p}`; see `cargo xtask help`"
        ));
    }
    let title = a.one("title").ok_or("--title is required")?;
    let change = a.one("change").ok_or("--change is required")?;
    let mut repo = Repo::new(root.to_path_buf());
    let version = stage(&mut repo, &Bump { title, change })?;
    let dry = a.flag("dry-run");
    println!("Format version {version}:");
    repo.write(dry)?;
    if !dry && !a.flag("no-run") {
        regenerate(root)?;
    }
    print_todo(version);
    Ok(())
}

/// Stages the bump in `repo`; returns the new version.
pub fn stage(repo: &mut Repo, bump: &Bump) -> Result<u64> {
    let new = edit::bump_number(repo.text(DOC_RS)?, VERSION_PREFIX)?;
    let old = new - 1;
    let spec_was = edit::bump_number(repo.text(FORMAT_RS)?, SPEC_PREFIX)?;
    if spec_was != new {
        return Err(format!(
            "format/types/document.rs describes version {}, but FORMAT_VERSION was {old}",
            spec_was - 1
        ));
    }
    for (file, prefix) in RELEASE_NOTES {
        edit::set_number(repo.text(file)?, prefix, new)?;
    }
    for file in part_files(&repo.root)? {
        edit::set_number(repo.text(&file)?, FILE_PREFIX, new)
            .map_err(|e| format!("{file}: {e}"))?;
    }
    let md = repo.text(FORMAT_MD)?;
    // The example of a minimal file.
    edit::set_number(md, FILE_PREFIX, new)?;
    edit::after_line(
        md,
        &format!("| {old} | "),
        &format!("| {new} | {} | {} |", bump.title, bump.change),
    )?;
    Ok(new)
}

/// The part files of [`PART_DIRS`], from the root of the repository.
fn part_files(root: &Path) -> Result<Vec<String>> {
    let mut files = Vec::new();
    for dir in PART_DIRS {
        let read = |e: std::io::Error| format!("cannot read {dir}: {e}");
        for entry in std::fs::read_dir(root.join(dir)).map_err(read)? {
            let name = entry.map_err(read)?.file_name();
            let name = name.to_string_lossy();
            if name.ends_with(".kpart") {
                files.push(format!("{dir}/{name}"));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Regenerates the specification and schema from the description (`format/`).
pub fn regenerate(root: &Path) -> Result<()> {
    cargo(
        root,
        &["test", "-p", "kangal-model", "--lib", "format::"],
        &[("UPDATE_FORMAT_DOC", "1")],
    )
}

pub fn print_todo(version: u64) {
    println!(
        "\nFormat {version}, still to do by hand:\n\
         - The parts in {samples} say version {version} now. Where the change gives\n\
         \x20 something they hold another form, write it in them; add a part that uses the\n\
         \x20 change, with its .expected.json (common::summary::summary of it).\n\
         - Files of version {old} are refused from now on: say so in the notes of the release.\n\
         - The change-log row in {FORMAT_MD} (section 7): say what changed in words.",
        samples = PART_DIRS[0],
        old = version - 1
    );
}

/// Checks the places a bump edits.
pub fn check(repo: &mut Repo) -> Result<()> {
    let v = edit::read_number(repo.text(DOC_RS)?, VERSION_PREFIX)?;
    let names = |file: &str, n: u64| match n == v {
        true => Ok(()),
        false => Err(format!(
            "{file} names part format {n}, FORMAT_VERSION is {v}"
        )),
    };
    names(
        FORMAT_RS,
        edit::read_number(repo.text(FORMAT_RS)?, SPEC_PREFIX)?,
    )?;
    for (file, prefix) in RELEASE_NOTES {
        names(file, edit::read_number(repo.text(file)?, prefix)?)?;
    }
    for file in part_files(&repo.root)? {
        names(&file, edit::read_number(repo.text(&file)?, FILE_PREFIX)?)?;
    }
    let md = repo.text(FORMAT_MD)?;
    names(FORMAT_MD, edit::read_number(md, FILE_PREFIX)?)?;
    if !md.lines().any(|l| l.starts_with(&format!("| {v} | "))) {
        return Err(format!("{FORMAT_MD} has no change-log row for version {v}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bump of the repository as it is, staged and not written, holds
    /// together: every place names the next version.
    #[test]
    fn a_bump_sets_the_version_everywhere() {
        let mut repo = Repo::new(crate::repo_root());
        check(&mut repo).unwrap();
        let was = edit::read_number(repo.text(DOC_RS).unwrap(), VERSION_PREFIX).unwrap();
        let bump = Bump {
            title: "Trial",
            change: "Nothing.",
        };
        assert_eq!(stage(&mut repo, &bump).unwrap(), was + 1);
        check(&mut repo).unwrap();
    }
}
