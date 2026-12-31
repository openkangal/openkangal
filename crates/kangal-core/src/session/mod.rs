// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session: the single entry point for every front end.
//!
//! This file holds the session's state; one file per area of events and
//! queries: `queries` and `shown` (what front ends read), `run` (commands),
//! `click`, `activate` (editing a feature), `sketch_events`, `tool_settings`,
//! `dialog`, `options`, `files`, `refresh`. More areas are in the
//! `session_*.rs` files beside this folder.

mod activate;
mod aimed_snap;
mod click;
mod copied_values;
mod decimal_sign;
mod dialog;
mod dialog_pages;
pub mod document_units;
mod feed;
mod files;
pub mod forced_snap;
mod grips;
mod line_up;
mod more;
mod names_on;
mod neighbours;
mod notice;
mod ok;
mod options;
pub mod outline;
mod part_notes;
mod queries;
mod refresh;
mod run;
mod selection_commands;
mod shown;
mod sketch_cut;
mod sketch_events;
pub mod standing;
mod tool_settings;
mod tree_drop;
mod visibility;
mod warnings;

pub use grips::{GripTo, ShownGrip};
pub use names_on::NamesOn;
pub use neighbours::NEIGHBOURS;
pub use part_notes::{NoteLine, NoteState};
pub use visibility::Isolated;

use crate::build::Build;
use crate::command::{Command, Cx, Display, GridSettings, SelItem, SelectionFilter, TrapMode};
use crate::constrain::Solved;
use crate::doc::{Document, FeatureId};
use crate::i18n::{tr, Lang};
use crate::workbench::WorkbenchId;
use glam::DVec3;
use kangal_kernel::geom::Mesh;

/// Reply to the "document has been modified, save it?" question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    Cancel,
    /// Save under another name (workspace_changed_file.rs).
    OtherName,
    /// Open the file as somebody else left it.
    Theirs,
}

impl Answer {
    /// The name an agent gives.
    pub fn name(self) -> &'static str {
        match self {
            Answer::Yes => "yes",
            Answer::No => "no",
            Answer::Cancel => "cancel",
            Answer::OtherName => "other_name",
            Answer::Theirs => "open_theirs",
        }
    }
}

pub struct Session {
    pub cx: Cx,
    #[doc(hidden)]
    pub active: Option<Box<dyn Command>>,
    /// The last solve of the sketch being edited (status, colours, conflicts).
    pub sketch_solved: Option<Solved>,
    /// Where the running creation tool began in the sketch being edited, for
    /// the Geometrical / Dimensional Constraints toggles.
    constraint_gate: Option<ConstraintGate>,
    /// SmartPick is off while the front end reports Shift held.
    smartpick_off: bool,
    /// What the next point is held to.
    forced_snap: forced_snap::ForcedSnap,
    /// Increases every time what the 3D view draws may have changed: each
    /// time `cx.build` and `preview` are recomputed, and when a command ends
    /// without that (`cancel`). Front ends key cached scene buffers on it.
    pub generation: u64,
    /// Preview of the active command, if any.
    pub preview: Option<Mesh>,
    /// The view was asked to show the preview of the running command.
    preview_framed: bool,
    /// i18n key of the last command error.
    pub error: Option<&'static str>,
    /// i18n key of a message the user must acknowledge (`dismiss_notice`);
    /// given by [`Session::give_notice`] alone (notice.rs).
    pub notice: Option<&'static str>,
    /// What does not hold together in a file that was refused (with the
    /// notice `err_file_format`); `notice_text` writes it out.
    pub notice_problem: Option<crate::doc::Problem>,
    /// Which of all notices given the last one here is.
    notice_number: u64,
    /// i18n key of a note the status bar shows until the next command (it asks
    /// nothing: leaving a sketch that has problems).
    pub status_note: Option<&'static str>,
    /// A note in words the status bar shows until the next command (where the
    /// tool search found a tool that has no button in sight).
    pub status_text: Option<String>,
    /// The note in words above when it says why something was not done.
    refused: Option<String>,
    /// How often a command took the notes above away, and how often a command or an OK
    /// was refused with an error: the same one said again is known by that
    /// (workspace_messages.rs).
    pub(crate) rounds: (u64, u64),
    /// i18n key of a note about the display the status bar keeps showing
    /// (the GPU failed and the view draws without it); the front end
    /// reports it with `display_failed`.
    pub display_note: Option<&'static str>,
    /// The command (New or Open) waiting for the save question to be
    /// answered, or the journal that waits for whose it is
    /// ([`Session::question`]).
    pub confirm: Option<&'static str>,
    /// That journal.
    pub(crate) journal_waits: Option<crate::journal_trust::Waiting>,
    /// The file somebody else has changed, while its question is open.
    pub(crate) changed_file: Option<crate::workspace::Changed>,
    /// Where the document is stored, as the front end named it in `saved` / `opened`.
    pub location: Option<String>,
    after_save: Option<&'static str>,
    /// The identity this document had before Save As New Document gave it a
    /// new one: put back when the save is cancelled or fails
    /// (docs/design/file-management.md).
    pub(crate) identity_before_copy: Option<crate::identity::FileMeta>,
    /// Replace from File is waiting for its file: the dead solid it reads
    /// into (session_import.rs).
    pub(crate) replace_solid: Option<FeatureId>,
    /// The command that starts again each time it finishes, until Esc or another
    /// command (double-clicking its button).
    sticky: Option<&'static str>,
    /// Set when the application should close (Exit, once unsaved work is dealt with).
    pub quit: bool,
    pub lang: Lang,
    /// Which commands each ribbon group shows as large buttons (a user
    /// preference the front end keeps across runs; `ribbon.rs`).
    pub ribbon: crate::ribbon::RibbonPins,
    /// The tab each workbench's ribbon shows (Part Design: SOLID, SURFACE),
    /// for the workbenches of several tabs (`Session::ribbon_tabs`); a
    /// workbench not listed shows its first. Window state, not stored.
    pub(crate) ribbon_tab: Vec<(WorkbenchId, &'static str)>,
    /// Look, tree, documents, mouse, macros and the commands used last
    /// (`interface/`).
    pub(crate) interface: crate::interface::Interface,
    /// The options last applied to the session (`sync_options`).
    pub(crate) options_applied: crate::options::Options,
    /// The user opened or closed More since the running command started.
    pub(crate) more_shown: Option<bool>,
    /// The options changed since the front end last stored them.
    pub(crate) options_changed: bool,
    /// The settings of the view as the front end last stored them.
    pub(crate) view_stored: crate::view_settings::ViewSettings,
    /// The user's keyboard shortcuts (`shortcuts.rs`), the editor's state
    /// while its window is open, and whether the bindings changed since the
    /// front end stored them.
    pub(crate) shortcut_bindings: crate::shortcuts::Shortcuts,
    pub(crate) shortcut_editor: Option<crate::shortcuts::ShortcutEditor>,
    pub(crate) shortcuts_changed: bool,
    /// A first key was pressed and waits for the second one.
    pub(crate) shortcut_wait: Option<crate::session_shortcut_keys::Waiting>,
    /// Whether the About window is open (command `about`).
    pub(crate) about_open: bool,
    /// A page the front end is asked to open in the browser (command
    /// `report_problem`); the front end takes it with `take_open_url`.
    pub(crate) open_url: Option<String>,
    /// The project's site: a newer version, a problem report (`site/`).
    pub(crate) site: crate::site::Site,
    /// Text for the system clipboard after Copy or Cut (the names of what was
    /// copied); the front end takes it with `take_system_clipboard`. With text
    /// on it, the system turns Ctrl+V into a paste event the front end can
    /// see.
    pub(crate) system_clipboard: Option<String>,
    /// The features and the In Work Object `cx.build` was made from (a
    /// mid-body In Work Object changes what is applied, features.md §15).
    pub(crate) built_from: Option<(Vec<crate::doc::Feature>, Option<FeatureId>)>,
    /// The parameter table `cx.build` was made from (its formula errors).
    pub(crate) built_params: Option<crate::params::Parameters>,
    /// The play of the holes `cx.build` was made with: it stands outside the
    /// features, and every hole is cut with it (hole-extras.md §3).
    pub(crate) built_play: Option<f64>,
    /// The canvas of a graph is open: its edits make one undo step
    /// (session_artisan.rs).
    pub(crate) artisan_edits: Option<crate::session_artisan::EditGroup>,
    /// The Artisan workbench between commands (artisan_workbench.rs).
    pub(crate) artisan_desk: crate::artisan_workbench::Desk,
    /// A graph to show in its canvas: made or double-clicked (G2). The
    /// front end takes it (`take_graph_to_open`).
    pub(crate) graph_to_open: Option<FeatureId>,
    /// Fold/Unfold (sheetmetal-core.md §4): the sheets are shown flat. A
    /// view state, not a feature: not kept in the file, no undo step.
    pub(crate) unfolded: bool,
    /// The Fold/Unfold state `cx.build` was drawn in: a build made in the
    /// other state is redrawn even when no feature changed (opening the same
    /// part again).
    pub(crate) built_unfolded: bool,
    /// The undo depth a group of steps began at (session_group.rs).
    pub(crate) undo_group: Option<usize>,
    /// The first ids the open group gives out (session_plugin_results.rs).
    pub(crate) group_from: Option<crate::plugin_result::FromIds>,
    /// What the session did, for macros and bug reports (`session_journal.rs`).
    pub(crate) journal: crate::session_journal::JournalCell,
    /// The update's cache and the Update Diagnosis window (session_update.rs).
    #[doc(hidden)]
    pub update: crate::session_update::UpdateState,
    /// What is left of it to threads beside the window.
    pub(crate) fill: crate::session_filling::State,
    /// The failures already logged and the last open's timing
    /// (docs/design/diagnostics.md).
    pub(crate) diag: crate::diag::SessionDiag,
    /// The feature in the middle of the Parents/Children window, while it
    /// is open (session_tree.rs).
    pub(crate) parents_children: Option<FeatureId>,
    /// Snapping to the solid and the elements snaps made
    /// (session_projection.rs).
    pub(crate) projection: crate::session_projection::ProjectionState,
    /// Cut Part by Sketch Plane, while it is in force.
    sketch_cut: Option<sketch_cut::SketchCut>,
    /// The workspace's stand-in when no document is open (workspace.rs):
    /// nothing is drawn and only the commands that need no document run.
    pub(crate) blank: bool,
    /// Which document this is, unique in the process and new with every
    /// load: the clipboard remembers where it was copied (workspace.rs).
    pub(crate) serial: u64,
    /// How many documents the workspace holds (0 for a session of its own):
    /// cycling through them needs two.
    pub(crate) open_documents: usize,
    /// The document as last stored / opened / created, for the recovery
    /// record; `None`: a new part never stored (docs/design/recovery.md).
    pub(crate) recovery_snapshot: Option<std::sync::Arc<String>>,
    /// The text this document was read from, by its mark, until it is saved
    /// (workspace_disk.rs).
    pub(crate) read_mark: Option<u64>,
    /// Counts the snapshots taken: a new one means the record starts again.
    pub(crate) snapshot_epoch: u64,
    /// The formulas typed into the value rows of the open dialog
    /// (session_params.rs).
    pub(crate) field_formulas: crate::session_params::FieldFormulas,
    /// What kept checks draw over the model.
    standing: standing::Drawings,
    /// The Preview button and Live preview (session_preview.rs).
    pub(crate) preview_gate: crate::session_preview::PreviewGate,
    /// The front end computes previews when it asks for them
    /// ([`Session::finish_preview`]), not within the event
    /// (docs/design/long-operations.md).
    pub previews_later: bool,
    /// The running command has not followed the last event yet.
    preview_due: bool,
    /// The running command followed the last event without the work of the
    /// kernel ([`Session::verdict_waits`]).
    verdict_open: bool,
    /// Where selected objects were clicked in the 3D view (`click_at`,
    /// `click_sub_at`): a command started on the selection gets the point
    /// with the item (Hole on a preselected face goes where it was clicked).
    /// Only entries whose item is still selected count.
    picked_at: Vec<(SelItem, DVec3)>,
    /// A command parked while a sketch of its own is edited, and the undo
    /// depths its OK and Cancel work from (session_park.rs).
    pub(crate) park: crate::session_park::ParkState,
    /// A product's view: its components' solids, placed, and their states
    /// (workspace_assembly.rs). Empty for a part.
    #[doc(hidden)]
    pub assembly: crate::workspace::assembly::View,
    /// A drag that moves components (session_move.rs).
    pub(crate) moves: crate::session_move::Moves,
    /// A drag of an arrow of the running command (grips.rs).
    pub(crate) grip: Option<grips::Held>,
    /// The product around a part edited in context (in-context.md).
    pub(crate) context: Option<crate::in_context::Scene>,
}

/// What the 3D view shows (`Session::visible`).
pub struct Visible<'a> {
    /// Solids drawn as built, one per body.
    pub solids: Vec<&'a crate::build::Shape>,
    /// How each face of each solid in `solids` is drawn, resolved once from
    /// the graphic properties (face override, feature, body, default): one
    /// entry per face of the solid, in the order of `Shape::faces`. The GPU
    /// and painter paths of the GUI and the MCP picture all read this.
    pub solid_looks: Vec<Vec<crate::graphics::FaceLook>>,
    /// How the lines of each solid in `solids` are drawn when it is a curve
    /// or points (Properties of a curve).
    pub solid_lines: Vec<crate::graphics::LineLook>,
    /// Solids in the model but not drawn: the preview stands for them (a
    /// feature being redefined, a body a dress-up previews whole). They can
    /// still be picked (the edges an Edge Fillet takes).
    pub replaced: Vec<&'a crate::build::Shape>,
    /// Reference planes drawn as plane symbols.
    pub planes: Vec<(FeatureId, kangal_kernel::geom::Plane)>,
    /// The origin is drawn as an axis system (three arrows): in the visible
    /// space by `DocState::origin_axes_hidden` (Hide/Show on an arrow, View >
    /// Origin Axes), and only when Options > Origin display has arrows.
    /// Picked as the part's X, Y, Z axes (`FrameRef`).
    pub origin_axes: bool,
    /// The planes are drawn as full squares; else as small corner patches
    /// between the arrows (Options > Origin display).
    pub plane_squares: bool,
    /// Sketches drawn, with their planes, including the one being edited.
    pub sketches: Vec<ShownSketch<'a>>,
    /// The preview of the running command, drawn translucent.
    pub preview: Option<&'a Mesh>,
    /// The preview is a tool (material a Pad, Pocket, Shaft, Groove or Hole
    /// adds or removes), not a body it stands for: front ends draw it
    /// through the model, so a pocket's removed volume shows inside the
    /// body as a pad's added volume shows outside it (features.md §11).
    pub preview_through: bool,
    /// Reference elements drawn: points as a cross, lines with end marks,
    /// planes as a frame sized to the part (features.md §16).
    pub elements: Vec<ShownElement>,
}

/// A reference element the 3D view shows (`Visible::elements`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownElement {
    pub id: FeatureId,
    /// What it is in space, as the update resolved it.
    pub geometry: crate::reference::Resolved,
    /// A plane's frame: four corners around the projection of the part's
    /// centre, sized to the part. `None` for points and lines.
    pub corners: Option<[DVec3; 4]>,
    /// Colour, thickness and type of its lines (graphic properties).
    pub look: crate::graphics::LineLook,
}

/// A sketch the 3D view shows (`Visible::sketches`).
pub struct ShownSketch<'a> {
    pub id: FeatureId,
    pub sketch: &'a crate::sketch::Sketch,
    pub plane: kangal_kernel::geom::Plane,
    /// Colour, thickness and type of its lines (graphic properties).
    pub look: crate::graphics::LineLook,
    /// The sketch being edited (the Sketcher draws it on top, with all its
    /// elements); the others show their standard and axis elements only.
    pub active: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

/// The element role an old command id (`workbench::aliases`) stands for; the
/// palette has one toggle, `element_toggle`. There is no axis type: an axis line
/// is made only by the Axis command.
fn role_command(id: &str) -> Option<crate::sketch::ElementRole> {
    use crate::sketch::ElementRole;
    match id {
        "element_standard" => Some(ElementRole::Standard),
        "element_construction" => Some(ElementRole::Construction),
        _ => None,
    }
}

/// Why a front-end event was refused: an i18n key and, when the text names
/// something (`{}`), the command id it is about. MCP forwards the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub key: &'static str,
    pub command: Option<&'static str>,
}

impl Refusal {
    /// The reason in words, in `lang`.
    pub fn text(&self, lang: crate::i18n::Lang) -> String {
        tr(lang, self.key).replace("{}", self.command.unwrap_or_default())
    }
}

/// The smallest side of a Zoom Area rectangle, as a fraction of the view.
pub const ZOOM_AREA_MIN: f64 = 0.01;

/// The key of the mode row of a tool's settings window (`Session::tool_settings`).
pub const MODE_ROW: &str = "tool_mode";

impl Session {
    pub fn new() -> Self {
        Session {
            cx: Cx {
                without_document: false,
                runs: Default::default(),
                doc: Document::new(),
                build: Build::default(),
                selection: Vec::new(),
                held: Vec::new(),
                workbench: WorkbenchId::PartDesign,
                active_sketch: None,
                sketch_caller: None,
                sketch_to_enter: None,
                view_requests: Vec::new(),
                file_request: None,
                script: None,
                read_only: None,
                files: Default::default(),
                vault: Default::default(),
                compare: Default::default(),
                drawings_out: Default::default(),
                product_file: Default::default(),
                chain: Default::default(),
                sheet_order: Default::default(),
                filter: SelectionFilter::default(),
                snapped: None,
                aim: None,
                pick_tol: 0.0,
                pick_at: None,
                element_mode: crate::sketch::ElementRole::Standard,
                trap: TrapMode::default(),
                selecting: Default::default(),
                noting: None,
                display: Display::default(),
                view: Default::default(),
                camera: None,
                grid: GridSettings::default(),
                tree_focus: None,
                follow_up: None,
                file_name: None,
                memory: Default::default(),
                options: crate::options::Options::default(),
                clipboard: Default::default(),
                field_focus: None,
                formula_open: None,
                committed: None,
                live_hold: false,
                compass: None,
                constraints: Default::default(),
                drawing: Default::default(),
                sketch_file: None,
                analysis: Default::default(),
                graph: Default::default(),
                note: None,
                assembly_export: None,
                knowledge: Default::default(),
                library: Default::default(),
            },
            view_stored: Default::default(),
            active: None,
            sketch_solved: None,
            constraint_gate: None,
            smartpick_off: false,
            forced_snap: Default::default(),
            generation: 0,
            preview: None,
            preview_framed: false,
            error: None,
            notice: None,
            notice_problem: None,
            notice_number: 0,
            status_note: None,
            status_text: None,
            refused: None,
            rounds: (0, 0),
            display_note: None,
            confirm: None,
            journal_waits: None,
            changed_file: None,
            location: None,
            after_save: None,
            identity_before_copy: None,
            replace_solid: None,
            sticky: None,
            quit: false,
            lang: Lang::En,
            ribbon: crate::ribbon::RibbonPins::default(),
            ribbon_tab: Vec::new(),
            interface: Default::default(),
            options_applied: crate::options::Options::default(),
            more_shown: None,
            options_changed: false,
            shortcut_bindings: Default::default(),
            shortcut_editor: None,
            shortcuts_changed: false,
            shortcut_wait: None,
            about_open: false,
            open_url: None,
            site: Default::default(),
            system_clipboard: None,
            built_from: None,
            built_params: None,
            built_play: None,
            artisan_edits: None,
            artisan_desk: Default::default(),
            graph_to_open: None,
            unfolded: false,
            built_unfolded: false,
            undo_group: None,
            group_from: None,
            journal: Default::default(),
            update: Default::default(),
            fill: Default::default(),
            diag: Default::default(),
            parents_children: None,
            projection: Default::default(),
            sketch_cut: None,
            blank: false,
            serial: crate::workspace::next_serial(),
            recovery_snapshot: None,
            read_mark: None,
            snapshot_epoch: 0,
            field_formulas: Default::default(),
            standing: Default::default(),
            preview_gate: Default::default(),
            previews_later: false,
            preview_due: false,
            verdict_open: false,
            open_documents: 0,
            picked_at: Vec::new(),
            park: Default::default(),
            assembly: Default::default(),
            context: None,
            moves: Default::default(),
            grip: None,
        }
    }
}

/// Where a creation tool began in the sketch being edited: the constraints
/// whose ids start at `next` are the ones it made.
#[derive(Clone, Copy, Debug)]
struct ConstraintGate {
    sketch: FeatureId,
    next: u32,
    cmd: &'static str,
}
