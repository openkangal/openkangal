// SPDX-License-Identifier: AGPL-3.0-or-later
//! Saving a block to the library. Several people may share the folder, so it
//! is read again first: what somebody else saved meanwhile is not lost.

use super::{one_way, same_name, About, Library, LibraryBlock};
use crate::artisan::Fragment;
use crate::artisan_block_file::{BlockFile, EXTENSION};
use crate::artisan_cluster::{Definition, DEFINITION};
use crate::command::FileRequest;
use crate::product::free_location;
use crate::session::Session;

/// A block on its way to the library.
#[derive(Clone, Debug, PartialEq)]
pub struct NewBlock {
    pub name: String,
    pub group: String,
    pub note: String,
    /// The type of block whose picture it has; empty: its own.
    pub picture: String,
    pub blocks: Fragment,
    /// The id of the block it is a new version of, and the version its user
    /// saw there.
    pub replaces: Option<(String, u32)>,
}

const MAX_NAME: usize = 80;

/// `name` as a file may be called on any system.
fn file_name(name: &str) -> String {
    let safe = |c: char| match c {
        '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
        c if c.is_control() => '-',
        c => c,
    };
    let name: String = name.trim().chars().map(safe).collect();
    let name = name.trim_matches(['.', ' ']);
    match name.is_empty() {
        true => "Block".into(),
        false => name.to_owned(),
    }
}

/// What is kept of `blocks`: it is itself the block of the library, so it
/// follows none.
fn without_link(mut blocks: Fragment) -> Fragment {
    if let [one] = blocks.nodes.as_mut_slice() {
        if let Some(d) = Definition::of(one).filter(|d| d.link.is_some()) {
            let mut own = (*d).clone();
            own.link = None;
            one.options.insert(DEFINITION.into(), own.written());
        }
    }
    blocks
}

impl NewBlock {
    fn check(&self) -> Result<(), String> {
        let length = self.name.trim().chars().count();
        if length == 0 || length > MAX_NAME {
            return Err(format!("a name has 1 to {MAX_NAME} characters"));
        }
        match self.blocks.is_empty() {
            true => Err("no block is chosen".into()),
            false => Ok(()),
        }
    }

    /// As it stands in `library`, whose folder is `folder`.
    fn placed(self, library: &Library, folder: &str) -> Result<LibraryBlock, String> {
        let name = self.name.trim().to_owned();
        let own = self.replaces.as_ref().map(|r| r.0.as_str());
        let mut others = library.blocks.iter().filter(|b| Some(&*b.about.id) != own);
        if others.any(|b| same_name(&b.about.name, &name)) {
            return Err(format!(
                "'{name}' is in the library: save a new version of it, or choose another name"
            ));
        }
        let (id, version, location) = match &self.replaces {
            Some((id, seen)) => {
                let there = library.get(id);
                let there = there.ok_or_else(|| format!("'{name}' is no longer in the library"))?;
                let now = there.about.version;
                if now != *seen {
                    return Err(format!(
                        "somebody saved version {now} of '{name}' meanwhile: look at it, then save again"
                    ));
                }
                (id.clone(), now + 1, there.location.clone())
            }
            None => {
                let end = if folder.ends_with(['/', '\\']) {
                    ""
                } else {
                    "/"
                };
                let wish = format!("{folder}{end}{}.{EXTENSION}", file_name(&name));
                let taken = |l: &str| library.files.contains(&one_way(l));
                (crate::platform::new_uuid(), 1, free_location(&wish, taken))
            }
        };
        let about = About {
            id,
            version,
            name,
            group: self.group.trim().to_owned(),
            note: self.note.trim().to_owned(),
            picture: self.picture,
        };
        Ok(LibraryBlock::new(
            about,
            without_link(self.blocks),
            location,
        ))
    }
}

impl Session {
    /// Saves `block` to the library: reads the folder, then writes the file.
    pub fn save_to_library(&mut self, block: NewBlock) -> Result<(), String> {
        block.check()?;
        if !crate::platform::file_backup() {
            return Err("a browser has no library folder: use Save to File".into());
        }
        let folder = self.cx.block_library_folder();
        if folder.is_empty() {
            return Err("the library has no folder yet: name one first".into());
        }
        self.artisan_desk.for_library = Some(block);
        self.cx.file_request = Some(FileRequest::BlockLibrary { folder });
        Ok(())
    }

    /// The library was read: writes the block that waited for it.
    pub(super) fn store_waiting_block(&mut self) {
        let Some(block) = self.artisan_desk.for_library.take() else {
            return;
        };
        let library = &self.cx.memory.block_library;
        let folder = library.folder.clone().unwrap_or_default();
        let done = block.placed(library, &folder).and_then(|b| {
            let file = BlockFile::new(Some(b.about.clone()), b.blocks.clone());
            Ok((file.text()?, b))
        });
        self.status_text = Some(match done {
            Ok((text, block)) => {
                let files = vec![(block.location.clone(), text)];
                self.cx.file_request = Some(FileRequest::WriteFiles { files });
                let a = &block.about;
                let said = format!("{} is version {} in the library", a.name, a.version);
                self.cx.memory.block_library.put(block);
                said
            }
            Err(why) => why,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_makes_a_file_on_any_system() {
        assert_eq!(file_name(" Tube 30x2 "), "Tube 30x2");
        assert_eq!(file_name("a/b:c?"), "a-b-c-");
        assert_eq!(file_name("..."), "Block");
    }
}
