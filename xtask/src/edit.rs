// SPDX-License-Identifier: AGPL-3.0-or-later
//! Text edits on the repository's files, staged in memory and written all
//! at once, so a task that fails half way leaves the tree as it was.
//!
//! Shared files carry marker lines, `// new-tool: <place>`, where generated
//! code goes: it is inserted just above the marker, at the marker's
//! indentation, so the next tool lands after this one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, String>;

/// The marker line of a place in a shared file.
pub fn marker(place: &str) -> String {
    format!("// new-tool: {place}")
}

/// The repository with the edits made so far.
pub struct Repo {
    pub root: PathBuf,
    /// Changed or new files (path relative to the root) and their text.
    staged: BTreeMap<PathBuf, String>,
    /// Which of them are new.
    created: Vec<PathBuf>,
}

impl Repo {
    pub fn new(root: PathBuf) -> Repo {
        Repo {
            root,
            staged: BTreeMap::new(),
            created: Vec::new(),
        }
    }

    pub fn exists(&self, rel: &str) -> bool {
        self.staged.contains_key(Path::new(rel)) || self.root.join(rel).exists()
    }

    /// The text of a file as edited so far (line ends normalised to `\n`).
    pub fn text(&mut self, rel: &str) -> Result<&mut String> {
        let key = PathBuf::from(rel);
        if !self.staged.contains_key(&key) {
            let text = std::fs::read_to_string(self.root.join(rel))
                .map_err(|e| format!("cannot read {rel}: {e}"))?
                .replace("\r\n", "\n");
            self.staged.insert(key.clone(), text);
        }
        Ok(self.staged.get_mut(&key).expect("just staged"))
    }

    /// A new file; refused when it exists.
    pub fn create(&mut self, rel: &str, text: String) -> Result<()> {
        if self.exists(rel) {
            return Err(format!("{rel} exists already"));
        }
        self.staged.insert(PathBuf::from(rel), text);
        self.created.push(PathBuf::from(rel));
        Ok(())
    }

    /// Writes every staged file. With `dry_run`, only lists them.
    pub fn write(&self, dry_run: bool) -> Result<()> {
        for (rel, text) in &self.staged {
            let what = if self.created.contains(rel) {
                "new    "
            } else {
                "changed"
            };
            println!("  {what} {}", rel.display());
            if dry_run {
                continue;
            }
            let path = self.root.join(rel);
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)
                    .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
            }
            std::fs::write(&path, text)
                .map_err(|e| format!("cannot write {}: {e}", rel.display()))?;
        }
        Ok(())
    }
}

/// The line of `text` that is the marker of `place`: its start and end
/// (after the newline) and its indentation.
fn marker_line(text: &str, place: &str) -> Result<(usize, usize, String)> {
    let wanted = marker(place);
    let mut start = 0;
    let mut found = None;
    for line in text.split_inclusive('\n') {
        if line.trim() == wanted {
            if found.is_some() {
                return Err(format!("the marker `{wanted}` is there twice"));
            }
            let indent: String = line.chars().take_while(|c| *c == ' ').collect();
            found = Some((start, start + line.len(), indent));
        }
        start += line.len();
    }
    found.ok_or_else(|| format!("the marker `{wanted}` is missing"))
}

/// Indents every non-empty line of `code` by `indent`; ends with a newline.
pub fn indent(code: &str, indent: &str) -> String {
    let mut out = String::new();
    for line in code.lines() {
        if !line.is_empty() {
            out.push_str(indent);
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Inserts `code` (written without the marker's indentation) above the
/// marker of `place`.
pub fn before_marker(text: &mut String, place: &str, code: &str) -> Result<()> {
    let (start, _, ind) = marker_line(text, place)?;
    text.insert_str(start, &indent(code, &ind));
    Ok(())
}

/// Checks that the marker of `place` is in `text` exactly once.
pub fn has_marker(text: &str, place: &str) -> Result<()> {
    marker_line(text, place).map(|_| ())
}

/// Inserts `code` (already indented) above the first line equal to
/// `closing` that follows the first line starting with `opening`.
pub fn before_closing(text: &mut String, opening: &str, closing: &str, code: &str) -> Result<()> {
    let mut start = 0;
    let mut open = false;
    for line in text.split_inclusive('\n') {
        if open && line.trim_end() == closing {
            text.insert_str(start, code);
            return Ok(());
        }
        if !open && line.starts_with(opening) {
            open = true;
        }
        start += line.len();
    }
    Err(if open {
        format!("no line `{closing}` after `{opening}`")
    } else {
        format!("no line starting with `{opening}`")
    })
}

/// The number written right after `prefix` (the only place it is), and its
/// byte range.
fn number_after(text: &str, prefix: &str) -> Result<(u64, usize, usize)> {
    let mut found = text.match_indices(prefix);
    let (at, _) = found
        .next()
        .ok_or_else(|| format!("`{prefix}` is missing"))?;
    if found.next().is_some() {
        return Err(format!("`{prefix}` is there more than once"));
    }
    let from = at + prefix.len();
    let len = text[from..]
        .chars()
        .take_while(char::is_ascii_digit)
        .count();
    let n = text[from..from + len]
        .parse()
        .map_err(|_| format!("no number after `{prefix}`"))?;
    Ok((n, from, from + len))
}

/// Reads the number after `prefix`.
pub fn read_number(text: &str, prefix: &str) -> Result<u64> {
    number_after(text, prefix).map(|(n, _, _)| n)
}

/// Adds one to the number after `prefix`; returns the new number.
pub fn bump_number(text: &mut String, prefix: &str) -> Result<u64> {
    let (n, from, to) = number_after(text, prefix)?;
    text.replace_range(from..to, &(n + 1).to_string());
    Ok(n + 1)
}

/// Sets the number after `prefix` to `n`.
pub fn set_number(text: &mut String, prefix: &str, n: u64) -> Result<()> {
    let (_, from, to) = number_after(text, prefix)?;
    text.replace_range(from..to, &n.to_string());
    Ok(())
}

/// Inserts `line` among the lines starting with `prefix` (a sorted run such
/// as `pub mod ...;`), before the first one that sorts after it; after the
/// statement of the last one otherwise.
pub fn sorted_line(text: &mut String, prefix: &str, line: &str) -> Result<()> {
    let mut start = 0;
    let mut after_last = None;
    let mut in_last = false;
    // Where the attributes above the current line start (`#[cfg(..)]`).
    let mut attrs = None;
    for l in text.split_inclusive('\n') {
        let end = start + l.len();
        if l.starts_with(prefix) {
            if l.trim_end() > line {
                let at = attrs.unwrap_or(start);
                text.insert_str(at, &format!("{line}\n"));
                return Ok(());
            }
            in_last = true;
        }
        if in_last {
            // The statement of the last matching line ends at its `;`.
            if l.trim_end().ends_with(';') {
                after_last = Some(end);
                in_last = false;
            }
        }
        if l.starts_with("#[") {
            attrs.get_or_insert(start);
        } else {
            attrs = None;
        }
        start = end;
    }
    let at = after_last.ok_or_else(|| format!("no line starting with `{prefix}`"))?;
    text.insert_str(at, &format!("{line}\n"));
    Ok(())
}

/// Inserts `row` after the line starting with `prefix`.
pub fn after_line(text: &mut String, prefix: &str, row: &str) -> Result<()> {
    let mut start = 0;
    for l in text.split_inclusive('\n') {
        start += l.len();
        if l.starts_with(prefix) {
            text.insert_str(start, &format!("{row}\n"));
            return Ok(());
        }
    }
    Err(format!("no line starting with `{prefix}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_goes_above_the_marker_at_its_indentation() {
        let mut t = String::from("fn f() {\n    a();\n    // new-tool: calls\n}\n");
        before_marker(&mut t, "calls", "b();\nif x {\n    c();\n}").unwrap();
        assert_eq!(
            t,
            "fn f() {\n    a();\n    b();\n    if x {\n        c();\n    }\n    // new-tool: calls\n}\n"
        );
        assert!(before_marker(&mut t, "other", "x").is_err());
    }

    #[test]
    fn a_count_goes_up_by_one() {
        let mut t = String::from("assert_eq!(ids.len(), 135);\n");
        assert_eq!(bump_number(&mut t, "assert_eq!(ids.len(), ").unwrap(), 136);
        assert_eq!(t, "assert_eq!(ids.len(), 136);\n");
    }

    #[test]
    fn a_module_line_is_sorted_in_and_never_splits_a_statement() {
        let mut t = String::from("pub mod a;\npub mod c;\nfn x() {}\n");
        sorted_line(&mut t, "pub mod ", "pub mod b;").unwrap();
        assert_eq!(t, "pub mod a;\npub mod b;\npub mod c;\nfn x() {}\n");
        let mut t = String::from("pub use a::A;\npub use m::{\n    B,\n};\n\nuse x;\n");
        sorted_line(&mut t, "pub use ", "pub use z::Z;").unwrap();
        assert_eq!(
            t,
            "pub use a::A;\npub use m::{\n    B,\n};\npub use z::Z;\n\nuse x;\n"
        );
    }

    #[test]
    fn code_goes_above_the_closing_line_of_a_block() {
        let mut t =
            String::from("const A: &[u8] = &[\n    1,\n];\nconst T: &[u8] = &[\n    1,\n];\n");
        before_closing(&mut t, "const T", "];", "    2,\n").unwrap();
        assert_eq!(
            t,
            "const A: &[u8] = &[\n    1,\n];\nconst T: &[u8] = &[\n    1,\n    2,\n];\n"
        );
    }
}
