// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Save As with another file type (docs/design/save-as-types.md):
//! the Save As dialog lists the document's own type and the
//! exchange formats it can be written in (a part: STEP, IGES, STL; a
//! product: STEP). Choosing one writes a copy in that format: the document
//! keeps its own name, location and unsaved state, and the status bar
//! names the copy.
//!
//! The front end asks [`Workspace::save_types`] for the list, shows it in
//! its save dialog and, when the user picks a place whose extension is one
//! of them, asks [`Workspace::save_as_type`] for the bytes and stores them
//! there (`saved_copy` when done). MCP's `save_file` takes the same path.

use super::Workspace;
use crate::command::{Cx, FieldValue, FileRequest};
use crate::export::{self, Format};
use crate::workspace::DocumentKind;

/// A file type File > Save As offers besides the document's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveType {
    /// The text key of its name in the dialog (`save_type_step`).
    pub name: &'static str,
    /// Its extensions, without the dot; the first is proposed.
    pub extensions: &'static [&'static str],
}

const STEP: SaveType = SaveType {
    name: "save_type_step",
    extensions: &["stp", "step"],
};
const IGES: SaveType = SaveType {
    name: "save_type_iges",
    extensions: &["igs", "iges"],
};
const STL: SaveType = SaveType {
    name: "save_type_stl",
    extensions: &["stl"],
};

/// The types a document of `kind` can be saved as besides its own.
pub fn save_types(kind: DocumentKind) -> &'static [SaveType] {
    match kind {
        DocumentKind::Part => &[STEP, IGES, STL],
        DocumentKind::Product => &[STEP],
        DocumentKind::Drawing | DocumentKind::Analysis | DocumentKind::Graph => &[],
    }
}

/// The exchange format a Save As to `location` writes for a document of
/// `kind`, by the location's extension; `None` for the document's own type
/// (or any other). STEP takes the protocol of the options.
pub fn format_of(kind: DocumentKind, location: &str, ap242: bool) -> Option<Format> {
    let ext = location.rsplit_once('.')?.1.to_ascii_lowercase();
    let t = save_types(kind)
        .iter()
        .find(|t| t.extensions.contains(&ext.as_str()))?;
    Some(match t.name {
        "save_type_step" if ap242 => Format::StepAp242,
        "save_type_step" => Format::Step,
        "save_type_iges" => Format::Iges,
        _ => Format::StlBinary,
    })
}

impl Workspace {
    /// The types the document of the file request (Save As) can be saved
    /// as besides its own.
    pub fn save_types(&mut self) -> &'static [SaveType] {
        save_types(DocumentKind::of(&self.file_session().cx.doc))
    }

    /// Whether a Save As to `location` writes an exchange format (a copy)
    /// rather than the document.
    pub fn is_save_type(&mut self, location: &str) -> bool {
        let s = self.file_session();
        let kind = DocumentKind::of(&s.cx.doc);
        format_of(kind, location, s.cx.options.step_ap242).is_some()
    }

    /// Save As chose `location`, a file of an exchange type: the bytes to
    /// store there, the whole document (every visible body of a part; a
    /// product with every open document below it) at the default
    /// tolerances. The document keeps its own location; a product's save
    /// chain (its new parts) stops, as nothing of it is saved. `None`, with
    /// a notice, when nothing can be written.
    pub fn save_as_type(&mut self, location: &str) -> Option<Vec<u8>> {
        self.assembly.file_stopped();
        self.close_after_save = None;
        self.exiting = None;
        let doc = self
            .file_doc
            .filter(|&id| self.index(id).is_some())
            .or(self.active_document())?;
        let i = self.index(doc)?;
        let s = &self.docs[i].session;
        let kind = DocumentKind::of(&s.cx.doc);
        let format = format_of(kind, location, s.cx.options.step_ap242)?;
        let file = location
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(location)
            .to_owned();
        let written: Result<(Vec<u8>, Option<(&'static str, String)>), &'static str> =
            if kind == DocumentKind::Product {
                let options = export::step::Options {
                    schema: format.step_schema().unwrap_or(export::step::Schema::Ap214),
                    tolerance: crate::export::STEP_FIT,
                    ..export::step::Options::default()
                };
                self.modelled(doc, false)
                    .ok_or("err_export_step")
                    .and_then(|m| {
                        let w = export::step::write(&m.model, &options, &file)
                            .map_err(|_| "err_export_step")?;
                        let s = &self.docs[i].session;
                        let note = super::step_export::left_out_note(s, &w.skipped, &m.hidden);
                        Ok((w.bytes, note))
                    })
            } else {
                let s = &mut self.docs[i].session;
                part_file(&mut s.cx, format)
            };
        let s = &mut self.docs[i].session;
        match written {
            Ok((bytes, note)) => {
                s.cx.note = note.or(Some(("note_saved_as_type", file)));
                s.take_note();
                Some(bytes)
            }
            Err(key) => {
                s.give_notice(key, None);
                None
            }
        }
    }
}

/// The file File > Save As writes for an exchange type: every visible body
/// of the part in `format` at the default tolerances, and the status note
/// the export left (meshes left out of a STEP file).
fn part_file(
    cx: &mut Cx,
    format: Format,
) -> Result<(Vec<u8>, Option<(&'static str, String)>), &'static str> {
    let mut command = crate::command::create("export", cx).ok_or("err_nothing_to_export")?;
    let selected = Format::ALL.iter().position(|f| *f == format).unwrap_or(0);
    let options = &[];
    // The type of the file says the format, at the default tolerances: what
    // Export wrote last neither counts here nor is forgotten.
    let last = cx.memory.export.take();
    let begun = command.begin(cx);
    if let Err(key) = begun {
        cx.memory.export = last;
        return Err(key);
    }
    command.set_field("f_format", FieldValue::Choice { selected, options });
    let before = cx.file_request.take();
    let note = cx.note.take();
    let done = command.ok(cx);
    cx.memory.export = last;
    let made = cx.file_request.take();
    cx.file_request = before;
    let made_note = std::mem::replace(&mut cx.note, note);
    done?;
    match made {
        Some(FileRequest::Export { bytes, .. }) => Ok((bytes, made_note)),
        _ => Err("err_nothing_to_export"),
    }
}
