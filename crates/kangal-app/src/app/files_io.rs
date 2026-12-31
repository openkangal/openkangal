// SPDX-License-Identifier: AGPL-3.0-or-later
//! Saving and the file requests of the session, and the message boxes.

use super::*;
use kangal_core::workspace::ResultsFile;

impl App {
    /// Carries out the file work the session asked for and reports the results.
    /// Stores the document of the file request at `location` (asks where
    /// when `None`).
    pub(super) fn save_file(&mut self, location: Option<String>) {
        // Its own file: is it still as it was left?
        let own = self.session.file_session().location.clone();
        if let Some(at) = location.as_deref().filter(|at| own.as_deref() == Some(*at)) {
            let there = self.files.content(at);
            if !self.session.may_save(there) {
                return;
            }
        }
        let s = self.session.file_session();
        let (name, text) = (s.cx.doc.state.name.clone(), s.document_text());
        let extension = kangal_core::workspace::DocumentKind::of(&s.cx.doc).extension();
        // Options > Files: keep the replaced file as `.bak` (desktop).
        let backups = s.cx.options.backup_copies();
        // Save As lists the exchange types too (a save to the document's
        // place does not ask).
        let lang = s.lang;
        let types: Vec<crate::files::SaveType> = if location.is_none() {
            self.session
                .save_types()
                .iter()
                .map(|t| crate::files::SaveType {
                    name: tr(lang, t.name).to_owned(),
                    extensions: t.extensions,
                })
                .collect()
        } else {
            Vec::new()
        };
        self.files
            .save(location, &name, extension, text, backups, &types);
    }

    pub(super) fn file_work(&mut self) {
        // A long operation asked for in this frame goes first.
        if self.jobs.busy() {
            return;
        }
        // The request and its results belong to the document that made it.
        let request = self.session.take_file_request();
        if request.is_some() {
            let folder = self
                .session
                .options()
                .text(&kangal_core::options::table::START_FOLDER);
            self.files.start_in(&folder);
        }
        if request.is_none() {
            self.jobs.opens_done();
        }
        match request {
            Some(FileRequest::Open | FileRequest::NewFrom) => self.files.open(),
            Some(FileRequest::Import) => {
                let (name, extensions) = self.session.file_session().import_filter();
                self.files.import(name, extensions)
            }
            Some(FileRequest::Macro) => self.files.open_macro(),
            Some(FileRequest::Text { field, extensions }) => {
                self.files.open_text(field, extensions)
            }
            Some(FileRequest::TextAgain { field, location }) => match self.files.read(&location) {
                Some(text) => self.session.text_file(field, &location, &text),
                None => self.session.file_failed(),
            },
            Some(FileRequest::WriteFiles { files }) => {
                for (location, text) in files {
                    self.files.write_copy(location, text);
                }
            }
            Some(FileRequest::PrepareFolders { folders }) => {
                let ready = folders
                    .iter()
                    .try_for_each(|f| self.files.prepare_folder(f));
                self.session.folders_ready(ready);
            }
            Some(FileRequest::ReadTexts { field, locations }) => {
                for location in locations {
                    if let Some(text) = self.files.read(&location) {
                        self.session.text_file(field, &location, &text);
                    }
                }
            }
            Some(FileRequest::WriteLibraries { files }) => {
                let own = &mut self.files;
                let left = (self.session).libraries_to_write(files, |l| own.read(l));
                for (location, text) in left {
                    self.files.write_copy(location, text);
                }
            }
            Some(FileRequest::OpenVault { directory, create }) => {
                match self.files.vault_store(&directory, create) {
                    Ok(store) => {
                        let _ = self.session.attach_vault(store, &directory, create);
                    }
                    Err(e) => self.session.vault_failed(&e),
                }
            }
            // A new document of a product: never over a file already there.
            Some(FileRequest::SaveNew { location }) => {
                let files = &mut self.files;
                let at =
                    kangal_core::product::free_location(&location, |l| files.read(l).is_some());
                self.save_file(Some(at));
            }
            Some(FileRequest::Save { location }) => self.save_file(location),
            Some(FileRequest::OpenComponents) => self.files.open_components(),
            Some(FileRequest::ReadComponents { locations }) => {
                let read = |l: String| Some((self.files.read(&l)?, Some(l)));
                let files: Vec<_> = locations.into_iter().filter_map(read).collect();
                self.long(long_ops::Kind::Open, move |ws| {
                    ws.component_files(files);
                });
            }
            // A document a product points to: read where it may be, by id.
            // Read here; opened (and updated) as a long operation.
            Some(FileRequest::Find {
                candidates, folder, ..
            }) => {
                let files = std::cell::RefCell::new(&mut self.files);
                let found = self.session.look_up_found(
                    &candidates,
                    folder.as_deref(),
                    |l| files.borrow_mut().read(l),
                    |f| {
                        let top = folder.as_deref().unwrap_or(f);
                        files.borrow_mut().list_below(top, f)
                    },
                );
                match found {
                    Some((text, location)) => self.long(long_ops::Kind::Find, move |ws| {
                        ws.found(&text, location);
                    }),
                    None => self.session.find_failed(),
                }
            }
            Some(FileRequest::BlockLibrary { folder }) => {
                let files = std::cell::RefCell::new(&mut self.files);
                self.session.read_block_library(
                    &folder,
                    |l| files.borrow_mut().read(l),
                    |f| files.borrow_mut().list(f),
                );
            }
            Some(FileRequest::OwnParts { folder }) => {
                let files = std::cell::RefCell::new(&mut self.files);
                self.session.read_own_parts(
                    &folder,
                    |l| files.borrow_mut().read(l),
                    |f| files.borrow_mut().list(f),
                );
            }
            Some(FileRequest::LookAt { location }) => {
                let there = self.files.read(&location);
                self.session.looked_at(&location, there.as_deref());
            }
            Some(FileRequest::DrawingsBeside { folder }) => {
                let files = std::cell::RefCell::new(&mut self.files);
                self.session.read_drawings(
                    &folder,
                    |l| files.borrow_mut().read(l),
                    |f| files.borrow_mut().list(f),
                );
            }
            Some(FileRequest::Export {
                name,
                extension,
                bytes,
            }) => self.files.export(&name, extension, bytes),
            Some(FileRequest::ExportFiles { files }) => self.files.export_all(files),
            Some(FileRequest::Picture { name, print }) => self.take_picture(name, print),
            Some(FileRequest::PictureOf { name, size, clear }) => {
                self.draw_picture(&name, size, clear);
            }
            Some(FileRequest::Print { name, bytes }) => {
                self.print_url = self.files.print(&name, bytes);
            }
            None => {}
        }
        while !self.jobs.busy() {
            let Some(event) = self.files.poll() else {
                break;
            };
            match event {
                FileEvent::Opened { text, location } => {
                    self.open_text(text, location);
                }
                FileEvent::Saved { location } => {
                    self.note_stored(&location);
                    self.session.saved(location);
                }
                // Save As to STEP, IGES or STL: a copy in that format.
                FileEvent::SaveAsType { location } => {
                    if let Some(bytes) = self.session.save_as_type(&location) {
                        self.files.store(location, bytes);
                    }
                }
                FileEvent::Exported { .. } => {}
                // The result is the status bar's (`Session::macro_message`).
                FileEvent::Macro { text } => {
                    self.session.run_journal_file(&text);
                }
                FileEvent::Text {
                    field,
                    location,
                    text,
                } => self.session.text_file(field, &location, &text),
                FileEvent::Components { files } => {
                    self.long(long_ops::Kind::Open, move |ws| {
                        ws.component_files(files);
                    });
                }
                FileEvent::Foreign {
                    name,
                    bytes,
                    import,
                } => self.long(long_ops::Kind::Open, move |ws| {
                    if import {
                        ws.import_file(&name, &bytes);
                    } else {
                        ws.open_foreign(&name, &bytes);
                    }
                }),
                FileEvent::Cancelled => self.session.file_cancelled(),
                FileEvent::Failed => self.session.file_failed(),
                FileEvent::NotWritten { why } => self.session.file_not_written(&why),
            }
        }
        self.results_files();
    }

    /// Opens the document `text` read from `location`, as a long operation.
    pub(super) fn open_text(&mut self, text: String, location: Option<String>) {
        let read_only = location
            .as_deref()
            .is_some_and(|l| self.files.is_read_only(l));
        self.long(long_ops::Kind::Open, move |ws| {
            if ws.opened(&text, location.clone()) {
                ws.note_recent();
                // Not when its document was open from another place.
                if read_only && ws.location == location {
                    ws.open_read_only();
                }
            }
        });
    }

    /// Writes and reads the results files of analyses (docs/format/
    /// kresults.md).
    fn results_files(&mut self) {
        while !self.jobs.busy() {
            match self.session.take_results_file() {
                None => return,
                Some(ResultsFile::Write { location, bytes }) => {
                    self.files.write_beside(&location, &bytes);
                }
                Some(ResultsFile::Read { document, location }) => {
                    let bytes = self.files.read_beside(&location);
                    self.session.results_read(document, bytes.as_deref());
                }
            }
        }
    }

    /// The save question and error notices of the session.
    pub(super) fn questions(&mut self, ctx: &egui::Context) {
        let lang = self.session.lang;
        if let Some((title, text)) = self.session.question() {
            let mut answer = None;
            egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
                ui.heading(title);
                ui.label(text);
                ui.separator();
                ui.horizontal(|ui| {
                    for (value, key) in self.session.answers() {
                        if ui.button(tr(lang, key)).clicked() {
                            answer = Some(*value);
                        }
                    }
                });
            });
            if let Some(answer) = answer {
                self.session.answer(answer);
            }
        }
    }
}
