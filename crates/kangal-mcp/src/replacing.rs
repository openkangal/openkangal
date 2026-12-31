// SPDX-License-Identifier: AGPL-3.0-or-later
//! Writing where a file is already (docs/design/mcp.md, "Files that are
//! there"). At a window the system asks the person; an agent says it with the
//! call, or nothing is written.
//!
//! Decision: the argument has one name in every tool that writes to a path,
//! and is asked for here only. Before the file is touched and not told
//! afterwards: an agent that reads "written over" has lost the file already.
//! A file another version of the program made is refused below this, by the
//! storage, with the argument too.

use crate::Handler;

/// The argument of the tools that write to a path.
pub(crate) const OVERWRITE: &str = "overwrite";

impl Handler {
    /// Whether the running call may write a file at `path`: nothing is there,
    /// it is the document's `own` file, or the call says so.
    pub(crate) fn may_replace(&mut self, path: &str, own: bool) -> Result<(), String> {
        if own || self.overwrite || !self.storage.holds(path) {
            return Ok(());
        }
        Err(format!(
            "{path} was not written: there is a file already; repeat the call with \
             {OVERWRITE}: true to write over it, or give another path"
        ))
    }

    /// [`Handler::may_replace`] for a file whose place a dialog named (copies
    /// sent to a folder, working copies of a vault): over the same document or
    /// a table as ever, over another document only when the call says so.
    pub(crate) fn may_take_place(&mut self, path: &str, text: &str) -> Result<(), String> {
        let id = |text: &str| kangal_core::product::identity_of(text).map(|i| i.0);
        let Some(new) = id(text) else {
            return Ok(());
        };
        let there = self.storage.read(path).ok();
        let same = there.and_then(|t| id(&t)).is_none_or(|old| old == new);
        self.may_replace(path, same)
    }

    /// Writes a file to a path the running call names: a picture, an export.
    pub(crate) fn store(&mut self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.may_replace(path, false)?;
        self.storage.write_bytes(path, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::OVERWRITE;

    /// A new tool that takes a path writes there, or is named here.
    #[test]
    fn every_tool_that_writes_to_a_path_takes_the_argument() {
        const READ: [&str; 3] = ["open_file", "import_file", "replace_component"];
        for tool in crate::tools::definitions() {
            let name = tool["name"].as_str().unwrap();
            let takes = &tool["inputSchema"]["properties"];
            let writes = takes.get("path").is_some() && !READ.contains(&name);
            assert_eq!(writes, takes.get(OVERWRITE).is_some(), "{name}");
        }
    }
}
