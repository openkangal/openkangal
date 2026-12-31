// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Export in a product (docs/design/hand-over.md): the whole as one
//! STEP, glTF, 3MF, STL or OBJ file or as a page that turns in a browser, or a
//! mesh file for each part with a list of how many there are.

use super::step_export::{left_out_note, light_note, Modelled};
use super::{DocumentId, Workspace};
use crate::command::{AssemblyExport, FileRequest};
use crate::export::assembly::{self, Assembly};
use crate::export::gltf::{self, GltfError};
use crate::export::page::{self, About};
use crate::export::{step, Format, STEP_FIT};
use crate::i18n::{tr, Lang};
use crate::session::Session;
use kangal_base::csv;

/// A finished file or several, and what the status bar says of them.
type Made = Result<(FileRequest, Option<(&'static str, String)>), &'static str>;

/// Why a product gives no file.
pub fn refusal(e: GltfError) -> &'static str {
    match e {
        GltfError::Empty => "err_nothing_to_export",
        _ => "err_export_glb",
    }
}

/// What the head of a page says of the document of `s`, with `hidden` things
/// left out.
pub fn about(s: &crate::command::Cx, hidden: usize) -> About {
    let doc = &s.doc;
    let (revision, state) = match s.vault.status.as_ref().filter(|_| s.vault.open) {
        Some(at) => {
            let letter = kangal_vault::revision::split(&at.label).map(|l| l.0.to_owned());
            let state = tr(Lang::En, &format!("vault_state_{}", at.state.key())).to_owned();
            (letter.unwrap_or_default(), state)
        }
        None => {
            let own = doc.state.properties.revision.clone();
            (own.unwrap_or_default(), String::new())
        }
    };
    let now = crate::platform::now_utc().unwrap_or_default();
    About {
        title: doc.state.name.clone(),
        revision,
        state,
        date: now.chars().take(10).collect(),
        hidden,
    }
}

/// `note` of a page of `size` bytes: one that opens slowly is told.
pub fn page_note(
    note: Option<(&'static str, String)>,
    size: usize,
) -> Option<(&'static str, String)> {
    if size <= page::LARGE {
        return note;
    }
    let mb = (size / 1_000_000).to_string();
    match note {
        None => Some(("note_export_page_large", mb)),
        Some((key, text)) => {
            let large = tr(Lang::En, "note_export_page_large").replacen("{}", &mb, 1);
            Some((key, format!("{text}. {large}")))
        }
    }
}

/// The list beside the files of the parts.
fn list_of(files: &[assembly::PartFile]) -> String {
    let mut out = csv::line(&["Part number", "File", "Count"], ',');
    for f in files {
        let count = f.count.to_string();
        out += &csv::line(&[&f.part_number, &f.name, &count], ',');
    }
    out
}

fn written(s: &Session, of: &Modelled, how: &AssemblyExport) -> Made {
    let (set, name) = (&how.settings, s.cx.doc.state.name.clone());
    let one = |bytes| FileRequest::Export {
        name: name.clone(),
        extension: set.format.extension(),
        bytes,
    };
    if let Some(schema) = set.format.step_schema() {
        let options = step::Options {
            schema,
            tolerance: set.tolerance.linear.min(STEP_FIT),
            ..step::Options::default()
        };
        let w = step::write(&of.model, &options, &format!("{name}.stp"))
            .map_err(|_| "err_export_step")?;
        return Ok((one(w.bytes), left_out_note(s, &w.skipped, &of.hidden)));
    }
    if set.format.is_brep() {
        return Err("err_export_iges_product");
    }
    if set.format.is_light() {
        let page = set.format == Format::Page;
        let w = match page {
            true => page::write(&of.model, set.tolerance, &about(&s.cx, of.hidden.len())),
            false => gltf::write(&of.model, set.tolerance),
        };
        let w = w.map_err(refusal)?;
        let mut note = light_note(s, &of.hidden, &w.skipped, &w.coarser);
        if page {
            note = page_note(note, w.bytes.len());
        }
        return Ok((one(w.bytes), note));
    }
    let whole = Assembly::of(&of.model, set.tolerance).map_err(refusal)?;
    let note = light_note(s, &of.hidden, &whole.skipped, &whole.coarser);
    if !how.each {
        let bytes = assembly::encode(&whole, set).map_err(refusal)?;
        return Ok((one(bytes), note));
    }
    let parts = assembly::part_files(&whole, set).map_err(refusal)?;
    let list = list_of(&parts);
    let mut files: Vec<_> = parts.into_iter().map(|f| (f.name, f.bytes)).collect();
    let named = crate::export::names::safe(&name);
    files.push((format!("{named} parts.csv"), list.into_bytes()));
    Ok((FileRequest::ExportFiles { files }, note))
}

impl Workspace {
    /// The file or files of the product whose dialog asked for them
    /// (`Cx::assembly_export`), handed to the front end as an export.
    pub(super) fn take_assembly_export(&mut self) -> Option<FileRequest> {
        let i = self
            .docs
            .iter()
            .position(|e| e.session.cx.assembly_export.is_some())?;
        let how = self.docs[i].session.cx.assembly_export.take()?;
        let id: DocumentId = self.docs[i].id;
        let made = match self.modelled(id, how.settings.hidden) {
            Some(of) => written(&self.docs[i].session, &of, &how),
            None => Err("err_nothing_to_export"),
        };
        let session = &mut self.docs[i].session;
        match made {
            Ok((request, note)) => {
                session.cx.note = note;
                session.take_note();
                self.file_doc = Some(id);
                Some(request)
            }
            Err(key) => {
                session.give_notice(key, None);
                None
            }
        }
    }
}
