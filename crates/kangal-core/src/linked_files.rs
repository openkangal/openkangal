// SPDX-License-Identifier: AGPL-3.0-or-later
//! The files a document follows (docs/design/linked-files.md): those of its
//! design tables, of the tables of a drawing and of curves from tables. One
//! rule for all of them: a document of somebody else names files of their
//! choice, so a file is looked at when the user asks for it, never because
//! the document was opened or shown. Until then the document shows the values
//! it keeps, and says so.

use crate::acting;
use crate::doc::FeatureKind;
use crate::drawing_annot::TableContent;
use crate::session::Session;
use std::collections::BTreeMap;

pub use kangal_base::places::{in_network, on_another_server};

/// Is `file` kept from who acts now? A macro of somebody else does not send the
/// person's name to another computer; an agent has a storage of its own that decides.
pub fn is_kept_from_script(file: &str) -> bool {
    let is_script = acting::is_other_beside_person() && !acting::is_agent_beside_person();
    is_script && in_network(file)
}

/// The text of a table's file, its lines ended as the documents keep them.
pub(crate) fn text_of(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    Some(text.replace("\r\n", "\n").replace('\r', "\n"))
}

impl Session {
    /// The files followed, each with whether what it says is known. A new
    /// kind of link is added here and in [`Session::linked_file`].
    fn linked_files(&self) -> BTreeMap<&str, bool> {
        let known = &self.cx.knowledge;
        let doc = &self.cx.doc;
        let tables = doc.state.parameters.tables.iter();
        let tables =
            tables.filter_map(|t| Some((t.file.as_deref()?, known.files.contains_key(&t.id))));
        let curves = doc.state.features.iter().filter_map(|f| match &f.kind {
            FeatureKind::TableCurve(x) => {
                let file = x.file.as_deref()?;
                Some((file, known.curve_files.contains_key(file)))
            }
            _ => None,
        });
        let sheets = doc.drawing().map(|d| d.sheets.as_slice());
        let of_sheets = sheets.unwrap_or_default().iter().flat_map(|s| &s.tables);
        let of_sheets = of_sheets.filter_map(|t| match &t.content {
            TableContent::Cells { file, .. } => {
                let file = file.as_deref()?;
                Some((file, self.cx.drawing.table_files.contains_key(file)))
            }
            _ => None,
        });
        let mut out = BTreeMap::new();
        for (file, read) in tables.chain(curves).chain(of_sheets) {
            *out.entry(file).or_insert(true) &= read;
        }
        out
    }

    pub(crate) fn has_linked_files(&self) -> bool {
        self.cx.knowledge.parts_elsewhere || !self.linked_files().is_empty()
    }

    /// The files the front end is to read now: those the user asked for, and
    /// with `again` (they came back to the window) those on this computer
    /// that they chose or asked for before. It answers each with
    /// [`Session::linked_file`] or [`Session::linked_file_refused`]. What waits
    /// for the user is told once.
    pub fn linked_files_to_read(&mut self, again: bool) -> Vec<String> {
        let asked = &self.cx.knowledge.asked_files;
        let agents = &self.cx.knowledge.agents_files;
        let is_agent = acting::is_agent_beside_person();
        let mut waiting = None;
        let mut out = Vec::new();
        for (file, read) in self.linked_files() {
            // An agent keeps to its own storage: what it asks for is not read
            // by the window, which reaches every file of the person.
            let own = agents.contains(file) == is_agent;
            let next = asked.contains(file) || (again && read && !in_network(file));
            if own && next {
                out.push(file.to_owned());
            } else if !read {
                waiting = waiting.or_else(|| Some(file.to_owned()));
            }
        }
        if let Some(file) = waiting {
            if self.notice.is_none() && !self.cx.knowledge.told_waiting {
                self.cx.knowledge.told_waiting = true;
                self.tell_of_file("note_links_waiting", &file);
            }
        }
        out
    }

    /// The front end read `file` (`None`: it cannot be read; the document
    /// keeps what it has). One that now differs is told to the user, or
    /// taken over when Update asked for it.
    pub fn linked_file(&mut self, file: &str, bytes: Option<&[u8]>) {
        let of_tables: Vec<_> = {
            let tables = self.cx.doc.state.parameters.tables.iter();
            let of_file = tables.filter(|t| t.file.as_deref() == Some(file));
            of_file.map(|t| t.id).collect()
        };
        if !of_tables.is_empty() {
            let text = bytes.and_then(text_of);
            for id in of_tables {
                self.design_table_file(id, text.as_deref());
            }
        }
        if self.cx.doc.is_drawing() {
            self.drawing_table_file(file, bytes);
        }
        self.curve_file(file, bytes);
        self.cx.knowledge.asked_files.remove(file);
    }

    /// The storage of the agent that asked for `file` does not reach it: what the
    /// document knows of it stays, and nobody reads it until it is asked for
    /// again.
    pub fn linked_file_refused(&mut self, file: &str) {
        self.cx.knowledge.asked_files.remove(file);
    }

    /// Did the user ask for `file` (Update, a button of a dialog)? It is then
    /// read next, wherever it lies.
    pub(crate) fn asked_for(&self, file: &str) -> bool {
        self.cx.knowledge.asked_files.contains(file)
    }

    /// Update: every file is to be read again.
    pub(crate) fn follow_linked_files(&mut self) {
        if self.cx.read_only.is_none() {
            let all = self.linked_files().into_iter();
            let all: Vec<_> = all.map(|(file, read)| (file.to_owned(), read)).collect();
            self.cx.knowledge.asked_files.clear();
            for (file, read) in all {
                if !is_kept_from_script(&file) {
                    self.cx.knowledge.ask(&file, read);
                }
            }
        }
    }

    /// A note with the name of `file`.
    pub(crate) fn tell_of_file(&mut self, key: &'static str, file: &str) {
        let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
        self.give_notice_of(key, name.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_beside_a_person_reaches_no_other_computer() {
        let far = r"\\server\a.csv";
        assert!(!is_kept_from_script(far), "the person themselves");
        let _script = acting::script();
        assert!(is_kept_from_script(far) && !is_kept_from_script("C:/a.csv"));
    }
}
