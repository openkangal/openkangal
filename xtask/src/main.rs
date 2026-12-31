// SPDX-License-Identifier: AGPL-3.0-or-later
//! Repository chores, run as `cargo xtask <task>` (alias in
//! `.cargo/config.toml`). See `cargo xtask help` and
//! docs/patterns/core.md (Scaffolding a feature tool).

mod edit;
#[cfg(test)]
mod file_size_tests;
mod fmt;
mod format_bump;
#[cfg(test)]
mod ignored_reason_tests;
#[cfg(test)]
mod lost_nan_tests;
mod new_tool;
#[cfg(test)]
mod old_name_tests;

use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "\
cargo xtask <task> [options]

Tasks:
  new-tool <id>    Generate the skeleton of a new Part Design feature tool:
                   feature kind and data, build stub, dialog command, registration,
                   text rows, tool help, icon, parameters, MCP output, a session test,
                   count tests, and a file format bump. The result compiles and its
                   tests pass; the geometry is a TODO that fails with
                   err_<id>_not_built until it is written.
      --name <text>        Name in the ribbon and the tree tooltip (required), e.g. \"Draft Angle\"
      --title <text>       Dialog title (default: \"<name> Definition\")
      --kind <Name>        FeatureKind variant and data struct (default: <id> in CamelCase)
      --file <name>        Source file stem for crates/kangal-model/src/<file>.rs and
                           commands/<file>.rs of the module (default: <id>)
      --module <area>      Module of the registry (default: part_design): modules/<area>.rs,
                           help/<area>.rs and kangal-app icons/<area>.rs
      --group <name>       Ribbon group the button joins (default: tb_dress_up)
      --length <f>=<mm>    A length parameter: data field <f>, default value in mm (repeatable)
      --angle <f>=<deg>    An angle parameter: data field <f>, default in degrees (repeatable)
      --faces <f>          A selection box of faces (Vec<FaceName>) (repeatable)
      --edges <f>          A selection box of edges (Vec<Meet>) (repeatable)
      --element <f>        A selection box of one element: plane, face, edge or sketch
                           element (Option<Reference>) (repeatable)
      --no-format-bump     Do not bump the file format (do it later with format-bump)
      --no-run             Do not run the formatter and the doc generators afterwards
      --dry-run            List the files that would change; write nothing

  format-bump      Bump the .kpart format version: FORMAT_VERSION, the version in
                   the specification, in the notes of the release and in the parts
                   the tests read, the change-log row, and the generated
                   specification and schema. Older files are refused from then on.
      --title <text>       Change-log title (required), e.g. \"Draft Angle\"
      --change <text>      What changed (required)
      --no-run / --dry-run As above

  fmt              Format the whole tree, a few crates at a time: the line of
                   `cargo fmt --all` is too long for Windows with so many crates.
      --check              Change nothing; fail when something is not formatted

  check            Check that every marker the tasks need is in place.
  help             This text.

Example:
  cargo xtask new-tool draft_angle --name \"Draft Angle\" --title \"Draft Definition\" \\
      --angle angle=5 --faces faces --element neutral
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = repo_root();
    let result = match args.first().map(String::as_str) {
        Some("new-tool") => new_tool::run(&root, &args[1..]),
        Some("format-bump") => format_bump::run(&root, &args[1..]),
        Some("fmt") => fmt::run(&root, &args[1..]),
        Some("check") => new_tool::check(&root).map(|()| println!("Every marker is in place.")),
        Some("help" | "--help" | "-h") | None => {
            print!("{HELP}");
            Ok(())
        }
        Some(other) => Err(format!("unknown task `{other}`; see `cargo xtask help`")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The workspace root: the parent of this crate's directory.
fn repo_root() -> PathBuf {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    here.parent().map(PathBuf::from).unwrap_or(here)
}

/// Options of a task: `--key value` pairs, flags and positional words.
pub struct Args {
    pub positional: Vec<String>,
    pub values: Vec<(String, String)>,
    pub flags: Vec<String>,
}

impl Args {
    /// Splits `args`; `flags` are the options that take no value.
    pub fn parse(args: &[String], flags: &[&str]) -> edit::Result<Args> {
        let mut out = Args {
            positional: Vec::new(),
            values: Vec::new(),
            flags: Vec::new(),
        };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if let Some(key) = a.strip_prefix("--") {
                if flags.contains(&key) {
                    out.flags.push(key.to_owned());
                } else {
                    let v = it.next().ok_or_else(|| format!("--{key} needs a value"))?;
                    out.values.push((key.to_owned(), v.clone()));
                }
            } else {
                out.positional.push(a.clone());
            }
        }
        Ok(out)
    }

    pub fn one(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn all(&self, key: &str) -> Vec<&str> {
        self.values
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    pub fn flag(&self, key: &str) -> bool {
        self.flags.iter().any(|f| f == key)
    }

    /// Refuses options the task does not know.
    pub fn only(&self, known: &[&str]) -> edit::Result<()> {
        for (k, _) in &self.values {
            if !known.contains(&k.as_str()) {
                return Err(format!("unknown option --{k}; see `cargo xtask help`"));
            }
        }
        Ok(())
    }
}

/// Runs `cargo <args>` in the repository with extra environment variables.
pub fn cargo(root: &std::path::Path, args: &[&str], env: &[(&str, &str)]) -> edit::Result<()> {
    println!(
        "> {}cargo {}",
        env.iter()
            .map(|(k, v)| format!("{k}={v} "))
            .collect::<String>(),
        args.join(" ")
    );
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = std::process::Command::new(cargo)
        .args(args)
        .envs(env.iter().copied())
        .current_dir(root)
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`cargo {}` failed", args.join(" ")))
    }
}

#[cfg(test)]
mod tests {
    /// The markers and counts the tasks edit are in place, so a change
    /// that moves one fails here and not when the next tool is made.
    #[test]
    fn every_marker_the_tasks_need_is_in_place() {
        assert_eq!(super::new_tool::check(&super::repo_root()), Ok(()));
    }
}
