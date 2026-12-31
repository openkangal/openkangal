// SPDX-License-Identifier: AGPL-3.0-or-later
//! File access for the application.
//!
//! The session asks for file work with a `FileRequest`; how a file is chosen and
//! stored depends on the platform: native dialogs on desktop, upload / download
//! in a browser, memory in tests. Results arrive through `poll`, because in a
//! browser they are asynchronous.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use kangal_core::analysis::EXTENSION as ANALYSIS_EXTENSION;
use kangal_core::drawing::EXTENSION as DRAWING_EXTENSION;
pub use kangal_core::format::EXTENSION;
#[cfg(not(target_arch = "wasm32"))]
use kangal_core::format::FILE_TYPE_NAME as FILTER_NAME;
use kangal_core::name::shown;
use kangal_core::product::EXTENSION as PRODUCT_EXTENSION;

/// The documents File > Open offers: parts, products, drawings, analyses.
const DOCUMENTS: &[&str] = &[
    EXTENSION,
    PRODUCT_EXTENSION,
    DRAWING_EXTENSION,
    ANALYSIS_EXTENSION,
];
/// The name of that filter.
const DOCUMENTS_NAME: &str = concat!(shown!(), " documents");
/// What Existing Component offers: parts and products.
const COMPONENTS: &[&str] = &[EXTENSION, PRODUCT_EXTENSION];
const COMPONENTS_NAME: &str = "Parts and products";
/// What File > Open offers first: documents and the foreign files it
/// opens as new documents (docs/design/import.md).
const OPENABLE: &[&str] = &[
    EXTENSION,
    PRODUCT_EXTENSION,
    DRAWING_EXTENSION,
    ANALYSIS_EXTENSION,
    "stl",
    "ply",
    "obj",
    "xyz",
    "asc",
    "pts",
    "stp",
    "step",
    "igs",
    "iges",
    "emn",
    "idf",
    "gcode",
    "gco",
];
const OPENABLE_NAME: &str = concat!(
    shown!(),
    " documents, meshes, STEP, IGES, IDF and printer paths"
);
/// The foreign files File > Import reads.
const FOREIGN: &[&str] = kangal_core::import::EXTENSIONS;
const FOREIGN_NAME: &str = "Meshes (STL, PLY, OBJ), points, STEP, IGES, IDF and printer path files";

/// The bytes of a foreign file, with those of the file that belongs to it.
#[cfg(not(target_arch = "wasm32"))]
fn foreign_bytes(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    let bytes = std::fs::read(path)?;
    let more = |name: &str| std::fs::read(name).ok();
    let name = path.to_string_lossy();
    Ok(kangal_core::import::with_companion(&name, bytes, more))
}

/// The event of a chosen file: a foreign one is read as bytes.
#[cfg(not(target_arch = "wasm32"))]
fn opened_file(path: &std::path::Path) -> FileEvent {
    let location = path.to_string_lossy().into_owned();
    if kangal_core::import::is_foreign(&location) {
        return match foreign_bytes(path) {
            Ok(bytes) => FileEvent::Foreign {
                name: location,
                bytes,
                import: false,
            },
            Err(_) => FileEvent::Failed,
        };
    }
    match std::fs::read_to_string(path) {
        Ok(text) => FileEvent::Opened {
            text,
            location: Some(location),
        },
        Err(_) => FileEvent::Failed,
    }
}

#[derive(Debug, PartialEq)]
pub enum FileEvent {
    Opened {
        text: String,
        location: Option<String>,
    },
    Saved {
        location: String,
    },
    /// Save As chose a place of an exchange type (STEP, IGES, STL): nothing
    /// is written yet; the session makes the bytes
    /// (`Workspace::save_as_type`) and `store` writes them there.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    SaveAsType {
        location: String,
    },
    /// An export was stored.
    Exported {
        location: String,
    },
    /// A journal file was chosen to run as a macro.
    Macro {
        text: String,
    },
    /// A text file was chosen for a row of the open dialog (settings, a
    /// material library).
    Text {
        field: &'static str,
        location: String,
        text: String,
    },
    /// An STL, STEP or IGES file was read: File > Open (`import: false`, new
    /// documents) or File > Import (into the part).
    Foreign {
        name: String,
        bytes: Vec<u8>,
        import: bool,
    },
    /// Existing Component: the chosen documents, text and location.
    Components {
        files: Vec<(String, Option<String>)>,
    },
    Cancelled,
    Failed,
    /// The file was not written, and what was there is as it was: why, in
    /// words for the user.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    NotWritten {
        why: String,
    },
}

/// The event of a write that failed.
#[cfg(not(target_arch = "wasm32"))]
fn not_written(e: std::io::Error) -> FileEvent {
    let why = kangal_mcp::disk::why(&e);
    FileEvent::NotWritten { why }
}

pub trait FileIo {
    /// Let the user choose a document to open.
    fn open(&mut self);
    /// Let the user choose a file to import: of the filter `name` with
    /// `extensions` (STL and STEP into a part, DXF into a drawing:
    /// `Session::import_filter`).
    fn import(&mut self, name: &'static str, extensions: &'static [&'static str]);
    /// Let the user choose a journal file to run as a macro.
    fn open_macro(&mut self);
    /// Let the user choose one or more part or product documents to insert
    /// as components (Existing Component).
    fn open_components(&mut self);
    /// Store `text` at `location`, or ask where (proposing `name` with
    /// `extension`) if it is `None`.
    /// With `backups` above 0, the file it replaces is first kept as
    /// `<name>.bak`, that many earlier versions in all (a desktop; the write is atomic either way). A failure leaves the file as it
    /// was and is reported as `FileEvent::NotWritten`.
    /// The dialog also lists `types` ("Save as type": STEP, IGES,
    /// STL); a place chosen with one of their extensions is reported as
    /// `FileEvent::SaveAsType` and nothing is written.
    fn save(
        &mut self,
        location: Option<String>,
        name: &str,
        extension: &str,
        text: String,
        backups: usize,
        types: &[SaveType],
    );
    /// Store `bytes` at `location` (a copy Save As wrote in an exchange
    /// type), reported as `FileEvent::Exported`.
    fn store(&mut self, location: String, bytes: Vec<u8>);
    /// Write the text of a copy of a document (File > Send To Directory):
    /// stored at `location` without asking where.
    fn write_copy(&mut self, location: String, text: String) {
        self.store(location, text.into_bytes());
    }
    /// Make sure files can be written into `folder`, making it where it is
    /// missing, or say why not. A browser has no folders: nothing to do.
    fn prepare_folder(&mut self, _folder: &str) -> Result<(), String> {
        Ok(())
    }
    /// The text of the file at `location`, where files can be read by name
    /// (a desktop); `None` otherwise. Used to find the documents a product
    /// points to.
    fn read(&mut self, location: &str) -> Option<String>;
    /// What the file at `location` holds, whatever it is; `None` when there is
    /// none, and in a browser, which saves by a download.
    fn content(&mut self, location: &str) -> Option<Vec<u8>> {
        self.read(location).map(String::into_bytes)
    }
    /// The file a document keeps beside itself at `location` (the results of
    /// an analysis); `None` when there is none, and in a browser, which
    /// reads only the files the user chooses.
    fn read_beside(&mut self, _location: &str) -> Option<Vec<u8>> {
        None
    }
    /// Write such a file, whole or not at all. No event: a failure is one
    /// for the log, the document is stored. A browser has no place beside a
    /// document and writes none.
    fn write_beside(&mut self, _location: &str, _bytes: &[u8]) {}
    /// Is the file at `location` read-only (a file attribute)? A document
    /// opened from it refuses edits (docs/design/file-management.md).
    /// False where files have no such attribute (a browser).
    fn is_read_only(&mut self, _location: &str) -> bool {
        false
    }
    /// The store of the vault in `directory` (made when `create`): a folder
    /// on a desktop, the browser's local storage on the web
    /// (docs/design/vault.md).
    fn vault_store(
        &mut self,
        _directory: &str,
        _create: bool,
    ) -> Result<Box<dyn kangal_vault::VaultStore>, String> {
        Err("this front end cannot keep a vault".into())
    }
    /// The files in `folder` (full locations), where folders can be listed;
    /// empty otherwise.
    fn list(&mut self, folder: &str) -> Vec<String>;
    /// [`FileIo::list`] of `folder`, `top` or one below it, without links
    /// that lead out of `top`.
    fn list_below(&mut self, _top: &str, folder: &str) -> Vec<String> {
        self.list(folder)
    }
    /// Store an export (`bytes` of a file with `extension`): the user chooses
    /// where, proposing `name`; in a browser it is a download.
    fn export(&mut self, name: &str, extension: &str, bytes: Vec<u8>);
    /// Store several exports, each named with its ending: the user chooses
    /// where the first one goes, the others go beside it; a browser asks for
    /// each.
    fn export_all(&mut self, files: Vec<(String, Vec<u8>)>) {
        for (name, bytes) in files {
            let (stem, extension) = name.rsplit_once('.').unwrap_or((name.as_str(), ""));
            self.export(stem, extension, bytes);
        }
    }
    /// Let the user choose a text file with one of `extensions` for the row
    /// `field` of the open dialog (`FileEvent::Text`).
    fn open_text(&mut self, field: &'static str, extensions: &'static [&'static str]);
    /// File dialogs open in `folder` from now on; empty: where the system
    /// opens them. A browser has no say in it.
    fn start_in(&mut self, _folder: &str) {}
    /// Puts the pages of a drawing (a PDF) where the system can show them,
    /// and gives their address; `None`: done otherwise (a browser downloads
    /// them), or it failed.
    fn print(&mut self, name: &str, pdf: Vec<u8>) -> Option<String> {
        self.export(name, "pdf", pdf);
        None
    }
    /// The next finished request, if any.
    fn poll(&mut self) -> Option<FileEvent>;
    /// The window's context, so a request that finishes on its own (a
    /// browser dialog) can ask for a repaint to be seen; default: none.
    fn set_context(&mut self, _ctx: &eframe::egui::Context) {}
}

type Queue = Rc<RefCell<VecDeque<FileEvent>>>;

/// A type the Save As dialog lists besides the document's own: its name
/// in the dialog and its extensions (the first proposed).
#[derive(Clone, Debug, PartialEq)]
pub struct SaveType {
    pub name: String,
    pub extensions: &'static [&'static str],
}

/// Whether `location` has an extension of one of `types`.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn of_type(location: &str, types: &[SaveType]) -> bool {
    location.rsplit_once('.').is_some_and(|(_, ext)| {
        let ext = ext.to_ascii_lowercase();
        types.iter().any(|t| t.extensions.contains(&ext.as_str()))
    })
}

/// The file access of the platform the application was built for.
pub fn platform() -> Box<dyn FileIo> {
    Box::new(PlatformFiles::default())
}

#[derive(Default)]
struct PlatformFiles {
    events: Queue,
    /// Where file dialogs start (Options > Files).
    #[cfg(not(target_arch = "wasm32"))]
    folder: Option<std::path::PathBuf>,
    /// Woken when an async dialog has queued its event (a browser does not
    /// repaint an idle page by itself).
    #[cfg(target_arch = "wasm32")]
    ctx: Option<eframe::egui::Context>,
}

/// Queues `event` and wakes the UI so that it is polled.
#[cfg(target_arch = "wasm32")]
fn push(events: &Queue, ctx: &Option<eframe::egui::Context>, event: FileEvent) {
    events.borrow_mut().push_back(event);
    if let Some(ctx) = ctx {
        ctx.request_repaint();
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl PlatformFiles {
    /// A file dialog in the folder of the options, if there is one; else
    /// where the system opens it (the folder used last).
    fn dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        match &self.folder {
            Some(folder) if folder.is_dir() => dialog.set_directory(folder),
            _ => dialog,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl FileIo for PlatformFiles {
    fn start_in(&mut self, folder: &str) {
        self.folder = (!folder.is_empty()).then(|| folder.into());
    }

    fn open_text(&mut self, field: &'static str, extensions: &'static [&'static str]) {
        let filter = extensions.join(", ").to_uppercase();
        let chosen = self.dialog().add_filter(filter, extensions).pick_file();
        let event = match chosen {
            None => FileEvent::Cancelled,
            Some(path) => match std::fs::read_to_string(&path) {
                Ok(text) => FileEvent::Text {
                    field,
                    location: path.to_string_lossy().into_owned(),
                    text,
                },
                Err(_) => FileEvent::Failed,
            },
        };
        self.events.borrow_mut().push_back(event);
    }

    fn open(&mut self) {
        let chosen = self
            .dialog()
            .add_filter(OPENABLE_NAME, OPENABLE)
            .add_filter(DOCUMENTS_NAME, DOCUMENTS)
            .add_filter(FOREIGN_NAME, FOREIGN)
            .pick_file();
        let event = match chosen {
            None => FileEvent::Cancelled,
            Some(path) => opened_file(&path),
        };
        self.events.borrow_mut().push_back(event);
    }

    fn import(&mut self, name: &'static str, extensions: &'static [&'static str]) {
        let chosen = self.dialog().add_filter(name, extensions).pick_file();
        let event = match chosen {
            None => FileEvent::Cancelled,
            Some(path) => match foreign_bytes(&path) {
                Ok(bytes) => FileEvent::Foreign {
                    name: path.to_string_lossy().into_owned(),
                    bytes,
                    import: true,
                },
                Err(_) => FileEvent::Failed,
            },
        };
        self.events.borrow_mut().push_back(event);
    }

    fn open_components(&mut self) {
        let chosen = self
            .dialog()
            .add_filter(COMPONENTS_NAME, COMPONENTS)
            .pick_files();
        let event = match chosen {
            None => FileEvent::Cancelled,
            Some(paths) => {
                let files: Option<Vec<_>> = paths
                    .iter()
                    .map(|p| {
                        let text = std::fs::read_to_string(p).ok()?;
                        Some((text, Some(p.to_string_lossy().into_owned())))
                    })
                    .collect();
                match files {
                    Some(files) => FileEvent::Components { files },
                    None => FileEvent::Failed,
                }
            }
        };
        self.events.borrow_mut().push_back(event);
    }

    fn read(&mut self, location: &str) -> Option<String> {
        std::fs::read_to_string(location).ok()
    }

    fn content(&mut self, location: &str) -> Option<Vec<u8>> {
        std::fs::read(location).ok()
    }

    fn read_beside(&mut self, location: &str) -> Option<Vec<u8>> {
        self.content(location)
    }

    fn write_beside(&mut self, location: &str, bytes: &[u8]) {
        let path = std::path::Path::new(location);
        if let Err(e) = kangal_mcp::disk::write_file(path, bytes) {
            log::warn!("{location} was not written: {e}");
        }
    }

    fn prepare_folder(&mut self, folder: &str) -> Result<(), String> {
        kangal_mcp::disk::prepare_folder(std::path::Path::new(folder))
    }

    /// The folder of the working copies is made with the first of them.
    fn write_copy(&mut self, location: String, text: String) {
        if let Some(folder) = std::path::Path::new(&location).parent() {
            if let Err(e) = std::fs::create_dir_all(folder) {
                log::warn!("{} was not made: {e}", folder.display());
            }
        }
        self.store(location, text.into_bytes());
    }

    fn is_read_only(&mut self, location: &str) -> bool {
        std::fs::metadata(location).is_ok_and(|m| m.permissions().readonly())
    }

    fn vault_store(
        &mut self,
        directory: &str,
        create: bool,
    ) -> Result<Box<dyn kangal_vault::VaultStore>, String> {
        kangal_mcp::vault_store::FolderStore::open(std::path::Path::new(directory), create)
            .map(|s| Box::new(s) as Box<dyn kangal_vault::VaultStore>)
    }

    fn list(&mut self, folder: &str) -> Vec<String> {
        let Ok(dir) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        dir.filter_map(|e| Some(e.ok()?.path().to_string_lossy().into_owned()))
            .collect()
    }

    fn list_below(&mut self, top: &str, folder: &str) -> Vec<String> {
        let top = std::path::Path::new(top);
        let mut all = self.list(folder);
        all.retain(|l| !kangal_mcp::disk::leads_outside(top, std::path::Path::new(l)));
        all
    }

    fn open_macro(&mut self) {
        let chosen = self
            .dialog()
            .add_filter(
                concat!(shown!(), " journal"),
                &[kangal_core::journal::EXTENSION],
            )
            .pick_file();
        let event = match chosen {
            None => FileEvent::Cancelled,
            Some(path) => match std::fs::read_to_string(&path) {
                Ok(text) => FileEvent::Macro { text },
                Err(_) => FileEvent::Failed,
            },
        };
        self.events.borrow_mut().push_back(event);
    }

    fn save(
        &mut self,
        location: Option<String>,
        name: &str,
        extension: &str,
        text: String,
        backups: usize,
        types: &[SaveType],
    ) {
        use kangal_core::workspace::DocumentKind;
        let kinds = [
            DocumentKind::Product,
            DocumentKind::Drawing,
            DocumentKind::Analysis,
            DocumentKind::Graph,
        ];
        let filter = kinds
            .into_iter()
            .find(|k| k.extension() == extension)
            .map_or(FILTER_NAME, |k| k.file_type_name());
        let path = location.map(std::path::PathBuf::from).or_else(|| {
            let mut dialog = self.dialog().add_filter(filter, &[extension]);
            for t in types {
                dialog = dialog.add_filter(&t.name, t.extensions);
            }
            dialog
                .set_file_name(format!("{name}.{extension}"))
                .save_file()
        });
        let event = match path {
            None => FileEvent::Cancelled,
            Some(path) if of_type(&path.to_string_lossy(), types) => FileEvent::SaveAsType {
                location: path.to_string_lossy().into_owned(),
            },
            Some(path) => match kangal_mcp::disk::save_file(&path, text.as_bytes(), backups) {
                Ok(()) => FileEvent::Saved {
                    location: path.to_string_lossy().into_owned(),
                },
                Err(e) => not_written(e),
            },
        };
        self.events.borrow_mut().push_back(event);
    }

    fn store(&mut self, location: String, bytes: Vec<u8>) {
        let event = match kangal_mcp::disk::write_file(std::path::Path::new(&location), &bytes) {
            Ok(()) => FileEvent::Exported { location },
            Err(e) => not_written(e),
        };
        self.events.borrow_mut().push_back(event);
    }

    fn export(&mut self, name: &str, extension: &str, bytes: Vec<u8>) {
        let chosen = self
            .dialog()
            .add_filter(extension.to_uppercase(), &[extension])
            .set_file_name(format!("{name}.{extension}"))
            .save_file();
        let event = match chosen {
            None => FileEvent::Cancelled,
            Some(path) => match kangal_mcp::disk::write_file(&path, &bytes) {
                Ok(()) => FileEvent::Exported {
                    location: path.to_string_lossy().into_owned(),
                },
                Err(e) => not_written(e),
            },
        };
        self.events.borrow_mut().push_back(event);
    }

    fn export_all(&mut self, files: Vec<(String, Vec<u8>)>) {
        let mut files = files.into_iter();
        let Some((name, bytes)) = files.next() else {
            return;
        };
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name.as_str(), ""));
        self.export(stem, extension, bytes);
        let first = match self.events.borrow().back() {
            Some(FileEvent::Exported { location }) => std::path::PathBuf::from(location),
            _ => return,
        };
        let folder = first.parent().unwrap_or(std::path::Path::new(""));
        for (name, bytes) in files {
            let beside = folder.join(name);
            let free = kangal_core::product::free_location(&beside.to_string_lossy(), |l| {
                std::path::Path::new(l).exists()
            });
            self.store(free, bytes);
        }
    }

    fn print(&mut self, name: &str, pdf: Vec<u8>) -> Option<String> {
        let path = crate::print_pages::file(name);
        let stored = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| kangal_mcp::disk::write_file(&path, &pdf));
        if let Err(e) = stored {
            log::error!("{} was not written: {e}", path.display());
            self.events.borrow_mut().push_back(not_written(e));
            return None;
        }
        Some(crate::print_pages::address(&path.to_string_lossy()))
    }

    fn poll(&mut self) -> Option<FileEvent> {
        self.events.borrow_mut().pop_front()
    }
}

/// In a browser a document is uploaded to open it and downloaded to save it; the
/// "location" is just the file name.
#[cfg(target_arch = "wasm32")]
impl FileIo for PlatformFiles {
    fn set_context(&mut self, ctx: &eframe::egui::Context) {
        self.ctx = Some(ctx.clone());
    }

    fn vault_store(
        &mut self,
        directory: &str,
        create: bool,
    ) -> Result<Box<dyn kangal_vault::VaultStore>, String> {
        crate::vault_web::BrowserStore::open(directory, create)
            .map(|s| Box::new(s) as Box<dyn kangal_vault::VaultStore>)
    }

    fn open(&mut self) {
        let events = self.events.clone();
        let ctx = self.ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let chosen = rfd::AsyncFileDialog::new()
                .add_filter(OPENABLE_NAME, OPENABLE)
                .add_filter(DOCUMENTS_NAME, DOCUMENTS)
                .add_filter(FOREIGN_NAME, FOREIGN)
                .pick_file()
                .await;
            let event = match chosen {
                None => FileEvent::Cancelled,
                Some(file) => {
                    let name = file.file_name();
                    let bytes = file.read().await;
                    if kangal_core::import::is_foreign(&name) {
                        FileEvent::Foreign {
                            name,
                            bytes,
                            import: false,
                        }
                    } else {
                        match String::from_utf8(bytes) {
                            Ok(text) => FileEvent::Opened {
                                text,
                                location: Some(name),
                            },
                            Err(_) => FileEvent::Failed,
                        }
                    }
                }
            };
            push(&events, &ctx, event);
        });
    }

    fn import(&mut self, name: &'static str, extensions: &'static [&'static str]) {
        let events = self.events.clone();
        let ctx = self.ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let chosen = rfd::AsyncFileDialog::new()
                .add_filter(name, extensions)
                .pick_file()
                .await;
            let event = match chosen {
                None => FileEvent::Cancelled,
                Some(file) => FileEvent::Foreign {
                    name: file.file_name(),
                    bytes: file.read().await,
                    import: true,
                },
            };
            push(&events, &ctx, event);
        });
    }

    fn open_components(&mut self) {
        let events = self.events.clone();
        let ctx = self.ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let chosen = rfd::AsyncFileDialog::new()
                .add_filter(COMPONENTS_NAME, COMPONENTS)
                .pick_files()
                .await;
            let event = match chosen {
                None => FileEvent::Cancelled,
                Some(chosen) => {
                    let mut files = Vec::new();
                    let mut ok = true;
                    for file in chosen {
                        match String::from_utf8(file.read().await) {
                            Ok(text) => files.push((text, Some(file.file_name()))),
                            Err(_) => ok = false,
                        }
                    }
                    if ok {
                        FileEvent::Components { files }
                    } else {
                        FileEvent::Failed
                    }
                }
            };
            push(&events, &ctx, event);
        });
    }

    /// A browser reads only the files the user chooses.
    fn read(&mut self, _location: &str) -> Option<String> {
        None
    }

    fn list(&mut self, _folder: &str) -> Vec<String> {
        Vec::new()
    }

    fn open_macro(&mut self) {
        let events = self.events.clone();
        let ctx = self.ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let chosen = rfd::AsyncFileDialog::new()
                .add_filter(
                    concat!(shown!(), " journal"),
                    &[kangal_core::journal::EXTENSION],
                )
                .pick_file()
                .await;
            let event = match chosen {
                None => FileEvent::Cancelled,
                Some(file) => match String::from_utf8(file.read().await) {
                    Ok(text) => FileEvent::Macro { text },
                    Err(_) => FileEvent::Failed,
                },
            };
            push(&events, &ctx, event);
        });
    }

    fn open_text(&mut self, field: &'static str, extensions: &'static [&'static str]) {
        let events = self.events.clone();
        let ctx = self.ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let chosen = rfd::AsyncFileDialog::new()
                .add_filter(extensions.join(", ").to_uppercase(), extensions)
                .pick_file()
                .await;
            let event = match chosen {
                None => FileEvent::Cancelled,
                Some(file) => match String::from_utf8(file.read().await) {
                    Ok(text) => FileEvent::Text {
                        field,
                        // A browser tells the name, never the folder.
                        location: file.file_name(),
                        text,
                    },
                    Err(_) => FileEvent::Failed,
                },
            };
            push(&events, &ctx, event);
        });
    }

    fn save(
        &mut self,
        location: Option<String>,
        name: &str,
        extension: &str,
        text: String,
        _backups: usize,
        // A browser's save is a download of the document; exchange types
        // are written by File > Export.
        _types: &[SaveType],
    ) {
        let events = self.events.clone();
        let ctx = self.ctx.clone();
        let file_name = location.unwrap_or_else(|| format!("{name}.{extension}"));
        wasm_bindgen_futures::spawn_local(async move {
            let chosen = rfd::AsyncFileDialog::new()
                .set_file_name(file_name.as_str())
                .save_file()
                .await;
            let event = match chosen {
                None => FileEvent::Cancelled,
                Some(file) => match file.write(text.as_bytes()).await {
                    Ok(()) => FileEvent::Saved {
                        location: file_name,
                    },
                    Err(_) => FileEvent::Failed,
                },
            };
            push(&events, &ctx, event);
        });
    }

    fn store(&mut self, location: String, bytes: Vec<u8>) {
        let (name, extension) = location
            .rsplit_once('.')
            .map_or((location.clone(), String::new()), |(n, e)| {
                (n.to_owned(), e.to_owned())
            });
        self.export(&name, &extension, bytes);
    }

    fn export(&mut self, name: &str, extension: &str, bytes: Vec<u8>) {
        let events = self.events.clone();
        let ctx = self.ctx.clone();
        let file_name = format!("{name}.{extension}");
        wasm_bindgen_futures::spawn_local(async move {
            let chosen = rfd::AsyncFileDialog::new()
                .set_file_name(file_name.as_str())
                .save_file()
                .await;
            let event = match chosen {
                None => FileEvent::Cancelled,
                Some(file) => match file.write(&bytes).await {
                    Ok(()) => FileEvent::Exported {
                        location: file_name,
                    },
                    Err(_) => FileEvent::Failed,
                },
            };
            push(&events, &ctx, event);
        });
    }

    fn poll(&mut self) -> Option<FileEvent> {
        self.events.borrow_mut().pop_front()
    }
}

/// Keeps one document in memory instead of on disk. For tests.
#[cfg(test)]
pub type Export = (String, Vec<u8>);

#[cfg(test)]
#[derive(Clone, Default)]
pub struct MemoryFiles {
    pub stored: Rc<RefCell<Option<String>>>,
    /// The journal the next Run Macro chooses.
    pub macro_text: Rc<RefCell<Option<String>>>,
    /// The foreign file the next Import chooses: name and bytes.
    pub foreign: Rc<RefCell<Option<(String, Vec<u8>)>>>,
    /// The foreign file the next File > Open chooses (a STEP or STL file):
    /// name and bytes. When empty, Open reads `stored`.
    pub foreign_open: Rc<RefCell<Option<(String, Vec<u8>)>>>,
    /// Where File > Open says the file it read lies (default
    /// `memory.kpart`): a product's parts are looked for next to it.
    pub open_location: Rc<RefCell<Option<String>>>,
    /// Where the next save of a document without a location goes (the
    /// Save As dialog's answer); default its name in no folder.
    pub save_as: Rc<RefCell<Option<String>>>,
    /// The last export: file name and bytes.
    pub exported: Rc<RefCell<Option<Export>>>,
    /// The backup copies of each save asked for.
    pub backups: Rc<RefCell<Vec<usize>>>,
    /// Every file saved with its location, and files put there by a test
    /// (Existing Component and the documents of a product are read here).
    pub files: Rc<RefCell<std::collections::BTreeMap<String, String>>>,
    /// The files kept beside documents (`write_beside`).
    pub beside: Rc<RefCell<std::collections::BTreeMap<String, Vec<u8>>>>,
    /// The vaults by their folder (the stores share their contents).
    pub vaults: Rc<RefCell<std::collections::BTreeMap<String, kangal_vault::MemoryStore>>>,
    /// The files the next Existing Component chooses (locations in `files`).
    pub chosen: Rc<RefCell<Vec<String>>>,
    /// Locations whose file is read-only (File > Open marks the document).
    pub read_only: Rc<RefCell<Vec<String>>>,
    events: Queue,
}

#[cfg(test)]
impl FileIo for MemoryFiles {
    fn open(&mut self) {
        if let Some((name, bytes)) = self.foreign_open.borrow_mut().take() {
            self.events.borrow_mut().push_back(FileEvent::Foreign {
                name,
                bytes,
                import: false,
            });
            return;
        }
        let event = match self.stored.borrow().clone() {
            Some(text) => FileEvent::Opened {
                text,
                location: Some(
                    self.open_location
                        .borrow()
                        .clone()
                        .unwrap_or_else(|| format!("memory.{EXTENSION}")),
                ),
            },
            None => FileEvent::Cancelled,
        };
        self.events.borrow_mut().push_back(event);
    }

    fn import(&mut self, _name: &'static str, _extensions: &'static [&'static str]) {
        let event = match self.foreign.borrow_mut().take() {
            Some((name, bytes)) => FileEvent::Foreign {
                name,
                bytes,
                import: true,
            },
            None => FileEvent::Cancelled,
        };
        self.events.borrow_mut().push_back(event);
    }

    fn open_macro(&mut self) {
        let event = match self.macro_text.borrow().clone() {
            Some(text) => FileEvent::Macro { text },
            None => FileEvent::Cancelled,
        };
        self.events.borrow_mut().push_back(event);
    }

    fn open_text(&mut self, field: &'static str, _extensions: &'static [&'static str]) {
        let event = match self.macro_text.borrow().clone() {
            Some(text) => FileEvent::Text {
                field,
                location: String::new(),
                text,
            },
            None => FileEvent::Cancelled,
        };
        self.events.borrow_mut().push_back(event);
    }

    fn open_components(&mut self) {
        let chosen = std::mem::take(&mut *self.chosen.borrow_mut());
        let event = if chosen.is_empty() {
            FileEvent::Cancelled
        } else {
            let files = self.files.borrow();
            FileEvent::Components {
                files: chosen
                    .into_iter()
                    .map(|l| (files.get(&l).cloned().unwrap_or_default(), Some(l)))
                    .collect(),
            }
        };
        self.events.borrow_mut().push_back(event);
    }

    fn read(&mut self, location: &str) -> Option<String> {
        self.files.borrow().get(location).cloned()
    }

    fn read_beside(&mut self, location: &str) -> Option<Vec<u8>> {
        self.beside.borrow().get(location).cloned()
    }

    fn write_beside(&mut self, location: &str, bytes: &[u8]) {
        let mut beside = self.beside.borrow_mut();
        beside.insert(location.to_owned(), bytes.to_vec());
    }

    fn is_read_only(&mut self, location: &str) -> bool {
        self.read_only.borrow().iter().any(|l| l == location)
    }

    fn vault_store(
        &mut self,
        directory: &str,
        create: bool,
    ) -> Result<Box<dyn kangal_vault::VaultStore>, String> {
        let mut vaults = self.vaults.borrow_mut();
        if !create && !vaults.contains_key(directory) {
            return Err(format!("{directory} is not a folder"));
        }
        Ok(Box::new(
            vaults.entry(directory.to_owned()).or_default().clone(),
        ))
    }

    fn write_copy(&mut self, location: String, text: String) {
        self.files.borrow_mut().insert(location, text);
    }

    fn list(&mut self, folder: &str) -> Vec<String> {
        let files = self.files.borrow();
        let mut out: Vec<String> = (files.keys())
            .filter_map(|k| {
                // The file itself, or the folder it is in.
                let rest = k.strip_prefix(folder)?.strip_prefix('/')?;
                let end = rest.find('/').unwrap_or(rest.len());
                Some(k[..folder.len() + 1 + end].to_owned())
            })
            .collect();
        out.dedup();
        out
    }

    fn save(
        &mut self,
        location: Option<String>,
        name: &str,
        extension: &str,
        text: String,
        backups: usize,
        types: &[SaveType],
    ) {
        let location = location
            .or_else(|| self.save_as.borrow_mut().take())
            .unwrap_or_else(|| format!("{name}.{extension}"));
        if of_type(&location, types) {
            self.events
                .borrow_mut()
                .push_back(FileEvent::SaveAsType { location });
            return;
        }
        self.backups.borrow_mut().push(backups);
        *self.stored.borrow_mut() = Some(text.clone());
        self.files.borrow_mut().insert(location.clone(), text);
        self.events
            .borrow_mut()
            .push_back(FileEvent::Saved { location });
    }

    fn store(&mut self, location: String, bytes: Vec<u8>) {
        *self.exported.borrow_mut() = Some((location.clone(), bytes));
        self.events
            .borrow_mut()
            .push_back(FileEvent::Exported { location });
    }

    fn export(&mut self, name: &str, extension: &str, bytes: Vec<u8>) {
        let location = format!("{name}.{extension}");
        *self.exported.borrow_mut() = Some((location.clone(), bytes));
        self.events
            .borrow_mut()
            .push_back(FileEvent::Exported { location });
    }

    fn poll(&mut self) -> Option<FileEvent> {
        self.events.borrow_mut().pop_front()
    }
}

/// The desktop's own save (a path is given, so no dialog opens): backup copy,
/// atomic write, failure reported as `NotWritten`.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn saving_over_a_file_keeps_a_bak_and_a_failed_save_leaves_the_original() {
        let dir = std::env::temp_dir().join(format!(
            "openkangal-files-test-{}-{}",
            std::process::id(),
            kangal_core::platform::new_uuid()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bracket.kpart");
        let location = path.to_string_lossy().into_owned();
        let mut files = platform();
        let mut save = |text: &str, backup: usize, at: &str| {
            files.save(
                Some(at.to_owned()),
                "bracket",
                EXTENSION,
                text.to_owned(),
                backup,
                &[],
            );
            files.poll().expect("an event")
        };

        assert!(matches!(
            save("first", 1, &location),
            FileEvent::Saved { .. }
        ));
        assert!(matches!(
            save("second", 1, &location),
            FileEvent::Saved { .. }
        ));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
        let bak = dir.join("bracket.kpart.bak");
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "first");
        // Without the option the copy stays as it was.
        assert!(matches!(
            save("third", 0, &location),
            FileEvent::Saved { .. }
        ));
        assert_eq!(std::fs::read_to_string(&bak).unwrap(), "first");

        // A write that cannot happen says why and the original stays: a
        // folder where the backup copy goes is refused, not replaced.
        std::fs::remove_file(&bak).unwrap();
        std::fs::create_dir(&bak).unwrap();
        let FileEvent::NotWritten { why } = save("fourth", 1, &location) else {
            panic!("it was written");
        };
        assert!(why.contains("a link or a folder"), "{why}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "third");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
