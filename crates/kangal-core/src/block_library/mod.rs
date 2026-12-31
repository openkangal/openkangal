// SPDX-License-Identifier: AGPL-3.0-or-later
//! The library of blocks a user or a firm made (docs/design/artisan-core.md
//! §19): files of blocks in a folder, read when the canvas opens and when
//! asked. A block of it is placed as a copy, or linked: then its cluster
//! knows where it comes from, and says when the library has another.

mod place;
mod save;

pub use place::Linked;
pub use save::NewBlock;

use crate::artisan::Fragment;
use crate::artisan_block_file::{read, EXTENSION};
use crate::artisan_cluster::{Definition, Link};
use crate::command::{Cx, FileRequest};
use crate::options::table::{BLOCKS_FOLDER, OWN_PARTS_FOLDER};
use crate::session::Session;
use crate::workspace::own_parts::files;
use kangal_artisan::Registry;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// What a file of the library says of its block.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    /// Stays the same however the block is named or changed.
    pub id: String,
    /// Counts from 1, one more at each change.
    pub version: u32,
    pub name: String,
    /// Where it stands in the list; may be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The type of block whose picture it has; empty: that of its own block.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub picture: String,
}

/// A block of the library.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryBlock {
    pub about: About,
    pub blocks: Fragment,
    pub location: String,
    /// Its content, when it is one cluster: only that can be linked.
    pub cluster: Option<Arc<Definition>>,
    stamp: String,
}

impl LibraryBlock {
    pub(crate) fn new(about: About, blocks: Fragment, location: String) -> LibraryBlock {
        let cluster = match blocks.nodes.as_slice() {
            [one] => Definition::of(one),
            _ => None,
        };
        LibraryBlock {
            stamp: cluster.as_ref().map(|d| d.stamp()).unwrap_or_default(),
            about,
            blocks,
            location,
            cluster,
        }
    }

    /// Can it stand in a graph with the blocks of `registry`?
    pub fn fits(&self, registry: &Registry) -> bool {
        let is_known = |n: &kangal_artisan::Node| registry.get(&n.ty).is_some();
        self.blocks.nodes.iter().all(is_known)
    }

    /// The type of block whose picture it has.
    pub fn picture(&self) -> &str {
        match self.about.picture.as_str() {
            "" => usual_picture(&self.blocks),
            own => own,
        }
    }

    fn link(&self) -> Link {
        Link {
            id: self.about.id.clone(),
            version: self.about.version,
            stamp: self.stamp.clone(),
        }
    }
}

/// The type of the block that says most of `blocks`: of a cluster the one its
/// first output comes from.
pub fn usual_picture(blocks: &Fragment) -> &str {
    let Some(first) = blocks.nodes.first() else {
        return "";
    };
    let inner = Definition::of(first).and_then(|d| {
        let from = d.outputs.first()?.port.node;
        let ty = d.node(from)?.ty.as_str();
        crate::artisan::registry().get(ty).map(|d| d.id)
    });
    inner.unwrap_or(first.ty.as_str())
}

/// The library as last read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    /// The folder it was read from; none: not read yet.
    folder: Option<String>,
    /// By group and name.
    blocks: Vec<Arc<LibraryBlock>>,
    /// All files of the folder, as [`one_way`] writes their places.
    files: Vec<String>,
    /// The files that are no blocks, and why.
    pub problems: Vec<String>,
    /// Another number whenever it changed.
    revision: u64,
}

impl Library {
    pub fn blocks(&self) -> &[Arc<LibraryBlock>] {
        &self.blocks
    }

    pub fn get(&self, id: &str) -> Option<&Arc<LibraryBlock>> {
        self.blocks.iter().find(|b| b.about.id == id)
    }

    /// The block of this id, or else of this name.
    pub fn find(&self, id_or_name: &str) -> Option<&Arc<LibraryBlock>> {
        let same = |b: &&Arc<LibraryBlock>| same_name(&b.about.name, id_or_name);
        self.get(id_or_name)
            .or_else(|| self.blocks.iter().find(same))
    }

    /// Another number whenever what it holds may have changed.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_read(&self) -> bool {
        self.folder.is_some()
    }

    /// Puts `block` in, in the place of the one with its id.
    fn put(&mut self, block: LibraryBlock) {
        self.blocks.retain(|b| b.about.id != block.about.id);
        self.blocks.push(Arc::new(block));
        self.sort();
    }

    /// In order again after a change.
    fn sort(&mut self) {
        let key = |b: &Arc<LibraryBlock>| {
            let a = &b.about;
            (a.group.to_lowercase(), a.name.to_lowercase(), a.id.clone())
        };
        self.blocks.sort_by_cached_key(key);
        static CHANGES: AtomicU64 = AtomicU64::new(1);
        self.revision = CHANGES.fetch_add(1, Ordering::Relaxed);
    }

    /// Reads the files of `folder`. A copy of a file has the id of its
    /// original: the later version stands, and the other is said.
    fn read_from(
        folder: &str,
        mut text: impl FnMut(&str) -> Option<String>,
        list: impl FnMut(&str) -> Vec<String>,
    ) -> Library {
        let mut out = Library {
            folder: Some(folder.to_owned()),
            ..Library::default()
        };
        for location in files(folder, &format!(".{EXTENSION}"), list) {
            out.files.push(one_way(&location));
            let found = text(&location).ok_or_else(|| "it cannot be read".to_owned());
            let found = found.and_then(|t| read(t.as_bytes()));
            match found {
                Ok(file) => out.take(file.about, file.blocks, location),
                Err(why) => out.problems.push(format!("{location}: {why}")),
            }
        }
        out.sort();
        out
    }

    fn take(&mut self, about: Option<About>, blocks: Fragment, location: String) {
        // A file saved with Save to File says nothing of itself.
        let about = about.unwrap_or_else(|| About {
            id: location.clone(),
            version: 1,
            name: stem(&location).to_owned(),
            ..About::default()
        });
        let block = LibraryBlock::new(about, blocks, location);
        if let Some(own) = self.get(&block.about.id) {
            let (older, later) = match own.about.version < block.about.version {
                true => (own.location.clone(), block),
                false => (block.location.clone(), (**own).clone()),
            };
            let name = &later.about.name;
            let said = format!("{older}: a copy of '{name}' in {}", later.location);
            self.problems.push(said);
            return self.put(later);
        }
        self.blocks.push(Arc::new(block));
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// A place in a folder, whichever way it is written.
fn one_way(location: &str) -> String {
    location.replace('\\', "/").to_lowercase()
}

/// The name of a file without its folder and ending.
fn stem(location: &str) -> &str {
    let name = location.rsplit(['/', '\\']).next().unwrap_or(location);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

impl Cx {
    /// Where the library is; empty: nowhere yet.
    pub fn block_library_folder(&self) -> String {
        let own = self.options.text(&BLOCKS_FOLDER);
        match own.trim().is_empty() {
            true => self.options.text(&OWN_PARTS_FOLDER).trim().to_owned(),
            false => own.trim().to_owned(),
        }
    }
}

impl Session {
    pub fn block_library(&self) -> &Library {
        &self.cx.memory.block_library
    }

    /// Asks for the library if it was not read, or its folder is another now;
    /// `again`: in any case, for others save to it too.
    pub fn want_block_library(&mut self, again: bool) {
        let folder = self.cx.block_library_folder();
        let is_same = self.block_library().folder.as_ref() == Some(&folder);
        if (is_same && !again) || self.cx.file_request.is_some() {
            return;
        }
        if folder.is_empty() || !crate::platform::file_backup() {
            self.cx.memory.block_library = Library {
                folder: Some(folder),
                ..Library::default()
            };
            return;
        }
        self.cx.file_request = Some(FileRequest::BlockLibrary { folder });
    }

    /// Carries out a `FileRequest::BlockLibrary` with the front end's file
    /// access, as `Workspace::read_own_parts` does. Gives how many blocks
    /// there are.
    pub fn read_block_library(
        &mut self,
        folder: &str,
        read: impl FnMut(&str) -> Option<String>,
        list: impl FnMut(&str) -> Vec<String>,
    ) -> usize {
        self.cx.memory.block_library = Library::read_from(folder, read, list);
        self.store_waiting_block();
        self.block_library().blocks.len()
    }
}
