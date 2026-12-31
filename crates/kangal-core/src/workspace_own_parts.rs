// SPDX-License-Identifier: AGPL-3.0-or-later
//! The folder of a user's or firm's own parts (docs/design/standard-parts.md
//! section 8): read through the front end's file access when a dialog that
//! offers them opens (`FileRequest::OwnParts`), and an own part opened as
//! the document of its instances.

use super::assembly::link_of;
use super::Workspace;
use crate::command::{Cx, FileRequest};
use crate::options::table::OWN_PARTS_FOLDER;
use crate::own_parts::{OwnPart, OwnParts};
use crate::product::{Link, LinkKind};
use crate::template::TemplateSource;
use std::sync::Arc;

/// The part files read at most, and how deep below the folder.
const MANY: usize = 500;
const DEEP: usize = 3;

impl Cx {
    /// Asks the front end for what the folder of own parts holds now; the
    /// answer is in `memory.own_parts` and `memory.templates`. Nothing is
    /// asked where there is no such folder.
    pub fn read_own_parts(&mut self) {
        let folder = self.options.text(&OWN_PARTS_FOLDER);
        let none = folder.is_empty() && self.memory.own_parts.is_empty();
        if !none && crate::platform::file_backup() {
            self.file_request = Some(FileRequest::OwnParts { folder });
        }
    }
}

impl Workspace {
    /// Carries out a `FileRequest::OwnParts` with the front end's file
    /// access: `read` gives the text at a location, `list` what a folder
    /// holds (full locations). A file read before and not changed keeps
    /// what was computed of it. Templates among the parts are offered by
    /// Insert Template.
    pub fn read_own_parts(
        &mut self,
        folder: &str,
        mut read: impl FnMut(&str) -> Option<String>,
        list: impl FnMut(&str) -> Vec<String>,
    ) -> usize {
        let known = self.holder().cx.memory.own_parts.clone();
        let part = |location: &String| {
            let text = read(location)?;
            let before = known.iter().find(|p| p.location == *location);
            match before.filter(|p| p.text == text) {
                Some(same) => Some(same.clone()),
                None => OwnPart::read(folder, location, &text).map(Arc::new),
            }
        };
        let ending = format!(".{}", crate::format::EXTENSION);
        let parts: Vec<Arc<OwnPart>> = files(folder, &ending, list)
            .iter()
            .filter_map(part)
            .collect();
        let found = parts.len();
        let templates = parts
            .iter()
            .flat_map(|p| TemplateSource::all_of(p.document()));
        let templates: Vec<TemplateSource> = templates.collect();
        let holder = self.holder_mut();
        let memory = &mut holder.cx.memory;
        memory.templates.retain(|t| !templates.contains(t));
        memory.templates.extend(templates);
        memory.own_parts = OwnParts::new(parts);
        holder.refresh();
        found
    }

    /// The document of the own part: the one open, else its file opened.
    pub(super) fn own_link(&mut self, part: &OwnPart) -> Option<Link> {
        if let Some(open) = self.index_permanent(&part.id) {
            return Some(link_of(&self.docs[open].session, LinkKind::Part));
        }
        let file = (part.text.clone(), Some(part.location.clone()));
        let session = self.open_apart(&[file]).pop()?.ok()?;
        let link = link_of(&session, LinkKind::Part);
        self.insert_inactive(session);
        Some(link)
    }
}

/// The files whose names end in `ending` in and below `folder`, by place.
pub(crate) fn files(
    folder: &str,
    ending: &str,
    mut list: impl FnMut(&str) -> Vec<String>,
) -> Vec<String> {
    if folder.trim().is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut level = vec![folder.trim_end_matches(['/', '\\']).to_owned()];
    for _ in 0..=DEEP {
        let mut inside: Vec<String> = level.iter().flat_map(|f| list(f)).collect();
        inside.sort();
        let name = |l: &String| l.rsplit(['/', '\\']).next().unwrap_or(l).to_lowercase();
        let (parts, others): (Vec<_>, Vec<_>) =
            inside.into_iter().partition(|l| name(l).ends_with(ending));
        found.extend(parts);
        // What has no ending may be a folder; a file lists nothing.
        level = others
            .into_iter()
            .filter(|l| !name(l).contains('.'))
            .collect();
        if level.is_empty() || found.len() >= MANY {
            break;
        }
    }
    found.truncate(MANY);
    found
}
