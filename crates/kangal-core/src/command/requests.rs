// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a command asks of the session and the front end.

use crate::doc::FeatureId;
use crate::material::library::{Library, Project};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Finish,
    /// Park the command and edit this sketch of its own (Hole's
    /// Positioning Sketch): its dialog goes away while the Sketcher is open
    /// and comes back on Finish Sketch, `Command::sync` reading the sketch
    /// again. What the command wrote so far and the sketch edits are one
    /// undo step with its OK; its Cancel takes them all back
    /// (session_park.rs). A command that returns this has written the
    /// sketch into the document and goes on as a redefinition.
    EditSketch(FeatureId),
}

/// A camera change the core asks the front end to perform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewRequest {
    NormalTo(Plane),
    /// Remember the view as it is after the requests before this one, for
    /// a later `Restore` (entering the Sketcher). It replaces a view
    /// remembered earlier.
    Save,
    /// Back to the view of the last `Save` (leaving the Sketcher); nothing
    /// when none is remembered. A front end drops the remembered view once
    /// the workbench is no longer the Sketcher.
    Restore,
    FitAll,
    /// Zoom Area: zoom so that a rectangle dragged in the view fills it, the
    /// view direction kept. `min` and `max` are fractions of the view
    /// (0..1, origin at the top left, y down), `min` <= `max`.
    ZoomArea {
        min: DVec2,
        max: DVec2,
    },
    /// Show the whole preview of the running command: when some of it lies
    /// outside the view, zoom out (the direction kept) to take it and the
    /// model in; when all of it is inside, nothing moves. Asked once, when
    /// the preview of a pattern, mirror or transformation first appears
    /// (`Command::reframes_preview`), never on every change of a value.
    ShowPreview,
    /// Fit the view to one feature (Reframe On).
    ReframeOn(FeatureId),
    /// Fit the view to a box of a sketch (sketch coordinates; the sketch is
    /// the one being edited): Sketch Analysis showing a problem.
    ReframeSketch {
        min: DVec2,
        max: DVec2,
    },
    Iso,
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
    /// The view before the last change of it, and back again: front ends
    /// keep the history of each view.
    Previous,
    Next,
    /// Bring a point of the model to the middle of the view.
    LookAt(DVec3),
    /// Fit the view to a box of the model, the direction kept: one element of
    /// a mesh, the faces that could not be meshed.
    ShowBox {
        lo: DVec3,
        hi: DVec3,
    },
    /// Turn the model on the screen about an axis of the view (x right, y
    /// up, z towards the viewer) through its middle, radians.
    TurnView {
        axis: DVec3,
        angle: f64,
    },
    /// Turn the model on the screen about a line of the model, radians.
    TurnAbout {
        origin: DVec3,
        axis: DVec3,
        angle: f64,
    },
    /// Show the model so many times larger about the middle of the view.
    Zoom(f64),
    /// Take this view (a named view).
    Camera(crate::view_settings::CameraState),
}

/// How File > Export writes a whole product (`Cx::assembly_export`,
/// docs/design/hand-over.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AssemblyExport {
    pub settings: crate::export::ExportSettings,
    /// A mesh file for each part, in its own axes, and a list of how many
    /// there are; else one file of the whole.
    pub each: bool,
}

/// File work the core asks the front end to perform. Storage is platform
/// specific (a file dialog, a browser download, an agent's own storage), so the
/// core never touches it: the front end answers with `Session::opened`,
/// `Session::saved`, `Session::file_cancelled` or `Session::file_failed`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRequest {
    /// Let the user choose a document and hand its text to `Session::opened`
    /// (an STL, STEP or IGES file: its bytes to `Workspace::open_foreign`).
    Open,
    /// File > New From: like `Open`, but the document read becomes a new
    /// one (`Workspace::opened` knows; docs/design/file-management.md).
    NewFrom,
    /// File > Import: let the user choose an STL, STEP or IGES file and hand its
    /// bytes to `Workspace::import_file` (docs/design/import.md).
    Import,
    /// Store `Session::document_text()` at `location`; ask where if it is `None`.
    Save { location: Option<String> },
    /// Store a document that was never stored (Save of a product: its new
    /// parts go next to it) at `location`, or, when a file is already
    /// there, at the first free name beside it (`product::free_location`):
    /// an existing file is never replaced. Answered like `Save`, with the
    /// location used.
    SaveNew { location: String },
    /// Read the file at `location` once more, without opening it, and tell
    /// `Workspace::looked_at` what it holds: a document found in two places
    /// was saved in one of them (workspace_same_document.rs).
    LookAt { location: String },
    /// Write each text at its location, replacing what is there (Send To >
    /// Directory: copies of documents, not the documents themselves). A
    /// failure is answered with `Session::file_failed`.
    WriteFiles { files: Vec<(String, String)> },
    /// Make sure files can be written into each of `folders`, making the ones
    /// that are missing, and tell `Workspace::folders_ready` how it went: a
    /// step of the vault that cannot be taken back waits for the answer
    /// (docs/design/vault.md).
    PrepareFolders { folders: Vec<String> },
    /// Read each of these files that is there, without asking, and hand its
    /// text to `Session::text_file` for the row `field`.
    ReadTexts {
        field: &'static str,
        locations: Vec<String>,
    },
    /// Write the texts `Session::libraries_to_write` leaves of these.
    WriteLibraries { files: Vec<LibraryFile> },
    /// Open the vault folder `directory` (or make a vault there when
    /// `create`) and hand the store to `Workspace::attach_vault`; if it
    /// cannot be opened, tell `Workspace::vault_failed`
    /// (docs/design/vault.md).
    OpenVault { directory: String, create: bool },
    /// Let the user choose a journal file and hand its text to
    /// `Session::run_macro` (Tools > Run Macro...).
    Macro,
    /// Let the user choose a text file and hand its place and text to
    /// `Session::text_file` for the row `field` of the open dialog
    /// (Options > Import, a material library).
    Text {
        field: &'static str,
        extensions: &'static [&'static str],
    },
    /// Read the text file at `location`, chosen once before, again and hand it
    /// over like `Text`. If it cannot be read: `Session::file_failed`.
    TextAgain {
        field: &'static str,
        location: String,
    },
    /// Store a finished export: `bytes` of a file with this `extension`. The
    /// front end asks where, or takes the place an agent named, and answers
    /// with `Session::file_cancelled` or `Session::file_failed` when it did not
    /// work; a success needs no answer.
    Export {
        /// A proposed file name without the extension.
        name: String,
        extension: &'static str,
        bytes: Vec<u8>,
    },
    /// Store several finished exports, each under its name with its ending.
    /// The front end asks once, where the first one goes, and puts the others
    /// beside it by their own names; a file that is there already is not
    /// replaced by those (`product::free_location`). A browser asks for each.
    /// Answered like `Export`.
    ExportFiles { files: Vec<(String, Vec<u8>)> },
    /// Print a drawing: `bytes` of a PDF with a page per sheet, shown where
    /// the system shows such files, which is where it is printed. Answered
    /// like `Export`.
    Print { name: String, bytes: Vec<u8> },
    /// Take a picture of the 3D view as it is shown, without the bars over
    /// it, and store it as a PNG named `name`, or `print` it. Answered like
    /// `Export`.
    Picture { name: String, print: bool },
    /// Draw the model as the 3D view shows it once more, `size` pixels wide
    /// and high, and store it as a PNG named `name`; `clear`: nothing behind
    /// it. Answered like `Export`.
    PictureOf {
        name: String,
        size: [u32; 2],
        clear: bool,
    },
    /// Find the document with permanent id `id` (named `name`) that a
    /// product points to and that is not open (docs/design/assembly.md):
    /// read each of `candidates` in turn, then the part and product files
    /// in `folder`, offering each text to `Workspace::offer_found` until it
    /// returns true; if none does, call `Workspace::find_failed`. A front
    /// end that cannot read files by name (a browser) calls
    /// `find_failed` at once.
    Find {
        id: String,
        name: String,
        candidates: Vec<String>,
        folder: Option<String>,
    },
    /// Read the user's own parts in `folder` for the parts library: carried
    /// out by `Workspace::read_own_parts` with the front end's file access.
    /// A front end without folders (a browser) reads nothing.
    OwnParts { folder: String },
    /// Read the drawings in `folder` for File > All Drawings: carried out by
    /// `Workspace::read_drawings` with the front end's file access. A front
    /// end without folders (a browser) reads nothing.
    DrawingsBeside { folder: String },
    /// Read the user's own blocks of graphs in `folder`: carried out by
    /// `Session::read_block_library` with the front end's file access. A
    /// front end without folders (a browser) reads nothing.
    BlockLibrary { folder: String },
    /// Existing Component: let the user choose one or more part or product
    /// documents and hand their texts and locations to
    /// `Workspace::component_files` (or call `file_cancelled`).
    OpenComponents,
    /// Take the Document Found: read the files at `locations`, which were
    /// read before while the documents of a product were looked for, and
    /// hand those that can be read to `Workspace::component_files`.
    ReadComponents { locations: Vec<String> },
}

/// A material library of a project, to be written over its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryFile {
    pub location: String,
    /// The library as the file held it when it was last read.
    pub was: String,
    pub text: String,
}

impl LibraryFile {
    /// The project libraries of `library` that differ from `stored`, what
    /// their files held, to be written. Every command that changes one asks
    /// here, so that [`FileRequest::WriteLibraries`] can tell what somebody
    /// else changed. Those without a place are kept with the preferences only.
    pub fn changed(stored: &[Project], library: &Library) -> Vec<LibraryFile> {
        let changed = |p: &Project| {
            let was = stored.iter().find(|s| s.location == p.location)?;
            (was.library != p.library).then(|| LibraryFile {
                location: p.location.clone(),
                was: was.library.to_json(),
                text: p.library.to_json(),
            })
        };
        let placed = library.projects().iter().filter(|p| !p.location.is_empty());
        placed.filter_map(changed).collect()
    }
}
