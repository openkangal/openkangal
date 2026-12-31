// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks in a file of their own (docs/design/artisan-core.md §19): chosen
//! blocks, a cluster above all, saved from one graph and put into another,
//! of this part or of any other. A file of the library
//! ([`crate::block_library`]) says too what it is.

use crate::artisan::Fragment;
use crate::block_library::About;
use crate::command::FileRequest;
use crate::session::Session;
use serde::{Deserialize, Serialize};

/// The extension of a file of blocks.
pub const EXTENSION: &str = crate::name::ending::BLOCKS;
/// The version of the file written; a later one is refused.
pub(crate) const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
pub(crate) struct BlockFile {
    version: u32,
    /// Of a block of the library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) about: Option<About>,
    pub(crate) blocks: Fragment,
}

impl BlockFile {
    pub(crate) fn new(about: Option<About>, blocks: Fragment) -> BlockFile {
        BlockFile {
            version: VERSION,
            about,
            blocks,
        }
    }

    pub(crate) fn text(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }
}

/// The blocks in the bytes of a file, or why there are none.
pub(crate) fn read(bytes: &[u8]) -> Result<BlockFile, String> {
    let file: BlockFile =
        serde_json::from_slice(bytes).map_err(|_| "this is not a file of blocks".to_owned())?;
    if file.version > VERSION {
        return Err("the file was written by a later version of the program".into());
    }
    if file.blocks.is_empty() {
        return Err("the file holds no blocks".into());
    }
    Ok(file)
}

impl Session {
    /// Asks the front end to store `blocks` in a file named `name`.
    pub fn save_blocks(&mut self, name: &str, blocks: Fragment) -> Result<(), String> {
        let bytes = BlockFile::new(None, blocks).text()?.into_bytes();
        self.cx.file_request = Some(FileRequest::Export {
            name: name.to_owned(),
            extension: EXTENSION,
            bytes,
        });
        Ok(())
    }

    /// Whether `name` is a file of blocks, which goes into the open graph.
    pub(crate) fn is_block_file(name: &str) -> bool {
        let end = name.rsplit('.').next().unwrap_or_default();
        end.eq_ignore_ascii_case(EXTENSION)
    }

    /// Puts the blocks of a file into the graph being edited (or a new
    /// one). False, with the reason, when it cannot.
    pub(crate) fn insert_block_file(&mut self, bytes: &[u8]) -> bool {
        let done = read(bytes).and_then(|file| self.place_blocks(file.blocks));
        self.status_text = None;
        if let Err(why) = &done {
            self.tell_refusal(why.clone());
        }
        done.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_file_is_refused_in_words() {
        let why = |bytes: &[u8]| read(bytes).err().expect("refused");
        assert!(why(b"solid cube").contains("not a file"));
        let later = br#"{"version": 99, "blocks": {"nodes": []}}"#;
        assert!(why(later).contains("later version"));
        let empty = br#"{"version": 1, "blocks": {"nodes": []}}"#;
        assert!(why(empty).contains("no blocks"));
    }
}
