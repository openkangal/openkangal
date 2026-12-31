// SPDX-License-Identifier: AGPL-3.0-or-later
//! The interactive command model shared by every command and every front end.
//!
//! This file holds the [`Command`] trait; `cx` and `accepts` what a command
//! may read and change, `requests` what a command asks of the front end.
//! Selection items, the rows of dialogs and overlays, which the document
//! model knows too, are `kangal_model::command`.

mod accepts;
mod aim;
mod cx;
mod knowledge_state;
mod picture;
mod requests;
mod row_sign;
mod sheet;

pub use aim::{Aim, AimKind};
pub use cx::{Carried, Cx, SketchOpening, ToolMemory};
pub use kangal_model::command::*;
pub use knowledge_state::{FileState, KnowledgeState};
pub use picture::Picture;
pub use requests::{AssemblyExport, FileRequest, Flow, LibraryFile, ViewRequest};
pub use row_sign::RowSign;
pub use sheet::{cell_name, Axis, Cell, Chart, DialogColumns, Dot, Level, Series, Sheet, SheetRow};

use crate::doc::FeatureId;
use crate::grip::Grip;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Mesh;

/// An interactive command: a small state machine driven by the session.
/// `Send`: the session goes to a worker thread for long operations
/// (long-operations.md).
pub trait Command: Send {
    /// Registry id, also the i18n key of the command name and dialog title.
    fn id(&self) -> &'static str;
    /// i18n key of the status bar prompt for the current state.
    fn prompt(&self) -> &'static str;
    /// Does Enter in the open dialog close it (OK, the usual rule)? A dialog
    /// whose changes apply at once (Formulas) says no: Enter applies the
    /// field and the dialog stays; only its OK button closes it.
    fn enter_closes(&self) -> bool {
        true
    }
    fn request(&self) -> Request;

    /// Can it not do without the 3D view? A page without one (the study map)
    /// makes way for it. A command that draws what it found there says yes;
    /// one whose box is filled from the start says no, until the user wants
    /// to pick something else.
    fn needs_view(&self) -> bool {
        let r = self.request();
        r.pick.is_some() || r.point
    }

    /// The existing feature this command is redefining, if any.
    fn editing(&self) -> Option<FeatureId> {
        None
    }

    /// The items the dialog's selection boxes hold, for the views to draw
    /// highlighted (Measure shows what it measures).
    fn held(&self) -> Vec<SelItem> {
        Vec::new()
    }

    /// The faces of the two sides the dialog sets (a connection), drawn in
    /// two colours with the rest translucent.
    fn two_sides(&self) -> Option<[Vec<SelItem>; 2]> {
        None
    }

    /// Why the dialog's values cannot make the feature now, or why the last
    /// pick was refused: the faces it names are drawn highlighted.
    fn at_fault(&self) -> Option<&crate::body::Failure> {
        None
    }

    /// The dialog was started by a switch of mode (a member of a mode family
    /// with a dialog): takes over the items the previous mode held. The
    /// default picks them in turn.
    fn adopt(&mut self, cx: &mut Cx, items: Vec<SelItem>) {
        for item in items {
            self.pick(cx, &item);
        }
    }

    /// A sketch that is shown while the dialog is open although it is in the
    /// hidden space (the sketch of a Shaft being redefined, whose lines the
    /// Axis box can pick). Not stored: the hidden flag is untouched.
    fn shown_sketch(&self) -> Option<FeatureId> {
        None
    }

    /// Called once when the command starts, before the current selection is
    /// offered to `pick`. Commands that work on the selection as a whole read
    /// it here. On failure returns the i18n key of a message for the user.
    fn begin(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Continue)
    }

    /// Asked after `begin`: has it read the selection itself? Then nothing is
    /// offered to `pick`, where a component that comes twice would leave the
    /// list again.
    fn reads_selection(&self) -> bool {
        false
    }

    /// Whether the feature being edited uses a value under the More heading
    /// ([`MORE`]): the section then opens by itself.
    fn refined(&self) -> bool {
        false
    }

    /// Whether dialog row `key` takes input now; front ends grey out the
    /// others and `Session::set_field` refuses them (Manipulation's "With
    /// respect to constraints" until there are constraints).
    fn field_enabled(&self, _key: &str) -> bool {
        true
    }

    /// Whether [`FieldValue::Edit`] row `key` holds several lines (a
    /// drawing text): front ends give it a box of a few lines where Enter
    /// starts a new line.
    fn multiline(&self, _key: &str) -> bool {
        false
    }

    /// How a drag of components behaves beyond its motion, where the
    /// command says it (Manipulation); compass drags go by it afterwards.
    fn drag_rules(&self) -> Option<crate::compass::DragRules> {
        None
    }

    /// The command moves components dragged in the view (Manipulation):
    /// the motion of a drag of a component whose box centre is `centre`,
    /// or the i18n key of why it cannot move now. `None`: drags in the
    /// view are not the command's (session_move.rs).
    fn drag_motion(
        &self,
        _cx: &Cx,
        _centre: glam::DVec3,
    ) -> Option<Result<crate::compass::Motion, &'static str>> {
        None
    }

    /// The pages of a dialog with many rows; `None`: one list of rows.
    fn pages(&self) -> Option<DialogPages> {
        None
    }

    /// The three columns of a wide dialog; `None`: one below the other.
    fn columns(&self) -> Option<DialogColumns> {
        None
    }

    /// The table of row `key` ([`FieldValue::Table`]).
    fn sheet(&self, _key: &str) -> Sheet {
        Sheet::default()
    }

    /// The user typed `text` into a cell of table `key` that takes it. On
    /// refusal returns the i18n key of the reason; the cell keeps its text.
    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        _key: &str,
        _cell: (usize, usize),
        _text: &str,
    ) -> Result<(), &'static str> {
        Ok(())
    }

    /// Why this cell of table `key` takes no text, where there is more to say
    /// than that.
    fn cell_refusal(&self, _key: &str, _cell: (usize, usize)) -> Option<&'static str> {
        None
    }

    /// Is what is typed into row `key`, or into this cell of table `key`, a
    /// number? The session then reads it by the decimal sign of the person
    /// before [`Self::set_text`] and [`Self::set_cell`] get it. Not for names
    /// or for a pasted table: a file reads the same on every computer.
    fn takes_number(&self, _key: &str, _cell: Option<(usize, usize)>) -> bool {
        false
    }

    /// The chart of row `key` ([`FieldValue::Chart`]).
    fn chart(&self, _key: &str) -> Chart {
        Chart::default()
    }

    /// The points of chart `key` that can be dragged, in its own terms.
    fn chart_handles(&self, _key: &str) -> Vec<[f64; 2]> {
        Vec::new()
    }

    /// Named points of chart `key` that stand alone and can be clicked.
    fn chart_dots(&self, _key: &str) -> Vec<Dot> {
        Vec::new()
    }

    /// The user clicked the point `at` of [`Command::chart_dots`].
    fn pick_dot(&mut self, _key: &str, _at: usize) -> Result<(), &'static str> {
        Ok(())
    }

    /// The user dragged the point `at` of [`Command::chart_handles`] to
    /// `to`. On refusal returns the i18n key of the reason; it stays.
    fn move_handle(&mut self, _key: &str, _at: usize, _to: [f64; 2]) -> Result<(), &'static str> {
        Ok(())
    }

    /// How the rows of list `key` stand in a tree; empty: a plain list.
    fn levels(&self, _key: &str) -> Vec<Level> {
        Vec::new()
    }

    /// The user chose the file at `location` for text row `key`
    /// ([`FileRequest::Text`]); its text follows as [`Command::set_text`].
    fn file_chosen(&mut self, _key: &str, _location: &str) {}

    /// Row `key` when it is folded away (on another page): it can still be
    /// read and set by key.
    fn folded_field(&self, _key: &str) -> Option<Field> {
        None
    }

    /// How row `key` stands to its default; front ends mark it.
    fn row_note(&self, _key: &str) -> RowNote {
        RowNote::default()
    }

    /// What row `key` does, for its tooltip; empty: no tooltip.
    fn row_help(&self, _key: &str, _lang: crate::i18n::Lang) -> String {
        String::new()
    }

    /// Whether [`FieldValue::Edit`] row `key` is reported at every letter
    /// (a search), not when it is left.
    fn live_text(&self, _key: &str) -> bool {
        false
    }

    /// What the [`FieldValue::Number`] row `key` measures when it is no
    /// plain number (a force, a pressure): it is shown and typed in the
    /// display unit of that quantity; the value stays in the unit the
    /// quantity is held in (units/table.rs).
    fn field_quantity(&self, _key: &str) -> Option<crate::units::Quantity> {
        None
    }

    fn fields(&self) -> Vec<Field> {
        Vec::new()
    }
    fn set_field(&mut self, _key: &str, _value: FieldValue) {}

    /// A row changed, for commands that change the document at once (the
    /// Formula dialog). The default is [`Command::set_field`].
    fn set_field_in(&mut self, _cx: &mut Cx, key: &str, value: FieldValue) {
        self.set_field(key, value);
    }

    /// The parameter the value row `key` edits when it is not a number of
    /// the feature being redefined (a sketch dimension's value,
    /// parameters.md §4). Rows of a feature dialog map to the feature's
    /// numbers through `params::fields` and need nothing here.
    fn param_target(&self, _key: &str) -> Option<crate::params::ParamRef> {
        None
    }

    /// Can a formula on the value row `key` drive something? `Some` when the
    /// command knows (it writes the formula itself, see
    /// [`Command::set_formula_in`], or the row drives nothing as the dialog
    /// stands); `None` lets the row's key decide (`params::fields`).
    fn formula_row(&self, _key: &str) -> Option<bool> {
        None
    }

    /// A formula typed into the value row `key`, for a command that gives
    /// it to the document at once (the Formula dialog's Value row): `None`
    /// lets the session keep it with the row until OK (the default).
    fn set_formula_in(
        &mut self,
        _cx: &mut Cx,
        _key: &str,
        _text: &str,
    ) -> Option<Result<(), crate::params::ParamError>> {
        None
    }

    /// Values shown (and typeable) while the command waits for a point; empty
    /// for commands that have none.
    fn live_fields(&self) -> Vec<LiveField> {
        Vec::new()
    }
    /// The user typed `value` into live field `key` (locking it), or cleared it
    /// (`None`, unlocking it). The command creates its point when the locked
    /// values determine it.
    fn set_live(&mut self, _cx: &mut Cx, _key: &str, _value: Option<FieldValue>) -> Flow {
        Flow::Continue
    }

    /// The user ended the input (a double-click in the view): a command that
    /// takes a varying number of points (Profile) finishes.
    fn finish(&mut self, _cx: &mut Cx) -> Flow {
        Flow::Continue
    }

    /// The preview of this command is a copy placed somewhere else (pattern,
    /// mirror, transformation): the view shows all of it once when it first
    /// appears (`ViewRequest::ShowPreview`).
    fn reframes_preview(&self) -> bool {
        false
    }

    /// The command reads the expressions of the part's textures, not only
    /// their meshes: those a file came without are made for it
    /// (kept-geometry.md, "Textures").
    fn reads_textures(&self) -> bool {
        false
    }

    /// The command waits for a rectangle dragged in the view (Zoom Area):
    /// front ends take a primary drag as that rectangle and report it with
    /// `Session::drag_area`; no point or pick is wanted.
    fn wants_area(&self) -> bool {
        false
    }

    /// The rows of the tool's settings window while it runs without a dialog
    /// (Profile: the segment type). A `Choice` whose options are
    /// `workbench::tool_options` commands can also be set by running them.
    fn settings(&self) -> ToolSettings {
        ToolSettings::default()
    }
    /// The user changed settings row `key`; returns whether the command has it.
    /// The command keeps running.
    fn set_setting(&mut self, _key: &str, _value: FieldValue) -> bool {
        false
    }
    /// Called after a setting changed: writes what the tool keeps for its
    /// next run (the session's [`ToolMemory`]).
    fn remember(&self, _memory: &mut ToolMemory) {}

    /// The first point indicated so far, with what it stands for; a switch of
    /// mode within a family offers it to the new mode (`adopt_first`).
    fn first_point(&self) -> Option<Carried> {
        None
    }
    /// The first point of the previous mode: take it as the first click if it
    /// stands for the same thing here (same `role`); returns whether it did.
    fn adopt_first(&mut self, _carried: Carried) -> bool {
        false
    }

    /// The mouse button was pressed at `p` on the sketch plane and the cursor
    /// moved away with it held (a drag), while the command waits for a point;
    /// `tol` is the pick distance. Return true to take the drag: the cursor
    /// then keeps arriving through `hover` and the release through
    /// `drag_end`, and no click is reported. Commands that do not use drags
    /// ignore it (Profile draws a tangent arc from the end of its chain).
    fn drag_start(&mut self, _cx: &Cx, _p: DVec2, _tol: f64) -> bool {
        false
    }
    /// The button of a drag taken by `drag_start` was released at `p` (snapped
    /// like an indicated point; `cx.snapped` is set).
    fn drag_end(&mut self, _cx: &mut Cx, _p: DVec2) -> Flow {
        Flow::Continue
    }

    /// Called after every update of the document (the sketch has been solved
    /// and the model rebuilt): a command that shows a report of the document
    /// recomputes it.
    fn sync(&mut self, _cx: &mut Cx) {}

    /// OK and the buttons need nothing [`Command::sync`] works out: where it is
    /// still to come they do not wait for it.
    fn acts_without_sync(&self) -> bool {
        false
    }

    /// Would OK make the feature with the current values: `Ok`, or the i18n
    /// key of why not (a missing input, or why the values cannot make it).
    /// `None` when the command does not tell before OK.
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        None
    }

    /// The dialog button `key` was pressed. On failure returns the i18n key
    /// of the error. A command that returns `Flow::Finish` ends.
    fn press(&mut self, _cx: &mut Cx, _key: &str) -> Result<Flow, &'static str> {
        Ok(Flow::Continue)
    }

    /// The text of the dialog row `key` of type [`FieldValue::Text`], in
    /// `lang` where it has words (a feature dialog's note says why its values
    /// cannot make the feature: `Failure::text`).
    fn text(&self, _key: &str, _lang: crate::i18n::Lang) -> String {
        String::new()
    }

    /// The user typed `text` into the dialog row `key` of type
    /// [`FieldValue::Edit`]. On refusal returns the i18n key of the reason; the
    /// row keeps its value.
    fn set_text(&mut self, _cx: &mut Cx, _key: &str, _text: &str) -> Result<(), &'static str> {
        Ok(())
    }

    /// Shapes the views draw instead of those of the document while the
    /// dialog is open: two revisions over each other.
    fn scene(&self) -> Option<&Scene> {
        None
    }

    /// Do the views paint the selected solids and faces in the selection
    /// colour while the dialog is open? Properties says no: its targets are the
    /// selection, and the colours it previews would be hidden under it.
    fn paints_selection(&self) -> bool {
        true
    }

    /// Does the selection show a pick the command holds while it waits for the
    /// next one (Constraint's first element, Trim's first element), or the
    /// objects its dialog holds (Edge Fillet's and Chamfer's edges, Corner's
    /// elements, a transformation's elements)? When the command is cancelled,
    /// the selection is cleared, so the next command does not take those picks
    /// as its own.
    fn holds_pick(&self) -> bool {
        false
    }

    /// Graphic properties the view draws instead of the document's while the
    /// dialog is open (Properties previews its draft live).
    fn graphics_preview(&self) -> Option<&crate::graphics::GraphicsTable> {
        None
    }

    /// The dialog plays (a simulation): the row and the value it has
    /// `seconds` later, which the session sets as if the user had
    /// (`Session::tick`). `None`: nothing moves by itself.
    fn play(&self, _seconds: f64) -> Option<(&'static str, FieldValue)> {
        None
    }

    /// The rows of the dialog list `key`.
    fn rows(&self, _key: &str) -> Vec<ListRow> {
        Vec::new()
    }

    /// The heads of the columns of list `key`, when it is a table: the text
    /// of each row then holds its cells, parted by tabs.
    fn list_columns(&self, _key: &str, _lang: crate::i18n::Lang) -> Vec<String> {
        Vec::new()
    }

    /// A picture for every row of the dialog list `key`; none by default.
    fn pictures(&self, _key: &str) -> Vec<std::sync::Arc<Picture>> {
        Vec::new()
    }

    /// The sign before row `row` of list `key`, if it has one.
    fn list_sign(&self, _key: &str, _row: usize) -> Option<RowSign> {
        None
    }

    /// Row `row` of the dialog list or table `key` was chosen. A command
    /// without its own gets it as the new value of that row: one that waits for
    /// it in [`Command::set_field`] would else never hear of the choice.
    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        let shown = self.fields().into_iter().find(|f| f.key == key);
        let selected = row;
        let value = match shown.map(|f| f.value) {
            Some(FieldValue::List { rows, .. }) => FieldValue::List { rows, selected },
            Some(FieldValue::Table { rows, .. }) => FieldValue::Table { rows, selected },
            _ => return,
        };
        self.set_field_in(cx, key, value);
    }

    /// An object passing the requested filter was selected.
    fn pick(&mut self, _cx: &mut Cx, _item: &SelItem) -> Flow {
        Flow::Continue
    }
    /// OK made an object: does the dialog stay open for the next one? The
    /// formulas of its rows are written then; the command gets ready.
    fn go_on(&mut self, _cx: &mut Cx) -> bool {
        false
    }
    /// A plane, axis or point of a part was picked in a product's tree
    /// (asm_datum.rs). False: the command takes no such elements.
    fn pick_element(&mut self, _cx: &mut Cx, _element: &crate::asm_constraint::ElementRef) -> bool {
        false
    }
    /// Why the active box does not take `item`, which the requested filter
    /// refused: an i18n key the session shows as the click's error. `None`
    /// (the default) leaves a refused click silent.
    fn refusal(&self, _cx: &Cx, _item: &SelItem) -> Option<&'static str> {
        None
    }
    /// Whether the active box would take `item`, which passes the
    /// requested filter, rather than refuse it: of what lies under the
    /// cursor the view picks the elements preferred first, so that a thin
    /// edge the box refuses does not take a click meant for the face.
    fn prefers(&self, _cx: &Cx, _item: &SelItem) -> bool {
        true
    }
    /// Another command starts with this one still open: a note for the
    /// status bar on what was not made of its picks, if that would
    /// surprise.
    fn abandoned(&self) -> Option<&'static str> {
        None
    }
    /// Why the pick just offered (which passed the filter), or the click just
    /// made on the sheet of a drawing or the plane of a sketch, was not taken: an i18n key the
    /// session shows as the click's error, taken once.
    /// `None` (the default): it was taken, or the refusal is silent.
    fn take_refusal(&mut self) -> Option<&'static str> {
        None
    }
    /// A point was indicated on the active sketch plane.
    fn point(&mut self, _cx: &mut Cx, _p: DVec2) -> Flow {
        Flow::Continue
    }
    /// The cursor moved on the active sketch plane.
    fn hover(&mut self, _p: DVec2) {}
    /// [`Self::hover`] with the snapping distance on the sketch plane (the
    /// screen's snapping radius at the current zoom; 0 from an agent that
    /// gives none): a tool whose preview snaps like its clicks (Profile's
    /// SmartPick) keeps it. By default only the point is passed on.
    fn hover_within(&mut self, p: DVec2, _tol: f64) {
        self.hover(p);
    }

    /// What the command has to say about the place `ray` meets, in a few
    /// words: the value of an analysis there. Front ends show it beside the
    /// cursor.
    fn read_at(&self, _cx: &Cx, _ray: &kangal_kernel::geom::Ray) -> Option<String> {
        None
    }

    /// The cursor moved over the sheet of a drawing to `p` (sheet mm)
    /// while the command takes sheet points (`Session::drawing_hover`).
    fn sheet_hover(&mut self, _cx: &Cx, _p: DVec2) {}

    /// What the command shows on the sheet while it runs, sheet mm (a
    /// dimension following the cursor); drawn over the sheet.
    fn sheet_preview(&self, _cx: &Cx) -> Vec<kangal_kernel::draw2d::Stroke> {
        Vec::new()
    }

    /// A sheet shown in place of the drawing's own while the command runs:
    /// two states of it over each other.
    fn sheet_instead(&self) -> Option<&kangal_kernel::draw2d::Sheet> {
        None
    }

    /// Temporary sketch geometry following the cursor.
    fn rubber(&self) -> Vec<SketchEntity> {
        Vec::new()
    }
    /// The constraints the next point would get from SmartPick where the
    /// cursor is now ([`Hint`]); none by default.
    fn hints(&self) -> Vec<Hint> {
        Vec::new()
    }
    /// The straight line the next point is on because SmartPick found a
    /// direction for the segment being drawn: a point of it and its
    /// direction. Ctrl holds the point there.
    fn run_along(&self) -> Option<(DVec2, DVec2)> {
        None
    }
    /// The start of the straight segment being drawn, when its end is what
    /// the tool waits for: the contextual menu can then aim it
    /// (`cx.aim`).
    fn run_from(&self) -> Option<DVec2> {
        None
    }
    /// A dimension about to be placed, and where its value would go (the
    /// cursor). Its value is filled in by the session.
    fn dimension_preview(&self) -> Option<(crate::sketch::ConstraintKind, DVec2)> {
        None
    }
    /// A dimension the command has made whose value it is placing: the view
    /// draws it as [`Self::dimension_preview`] (following the cursor) instead
    /// of where it stands.
    fn placing(&self) -> Option<crate::sketch::ConstraintId> {
        None
    }
    /// Temporary 3D result shown while the dialog is open.
    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        None
    }

    /// The script whose outcome is the preview (a plugin's command), unless
    /// it was tried already with the values of now. The session tries it in
    /// a copy of the part and hands the outcome to [`Self::tried`].
    fn to_try(&mut self, _cx: &Cx) -> Option<crate::plugin_script::ScriptCall> {
        None
    }

    fn tried(&mut self, _outcome: crate::plugin_script::Trial) {}

    /// Did the last trial take long? Then the next one waits for Preview,
    /// where the front end would have to wait for it.
    fn slow_to_try(&self) -> bool {
        false
    }

    /// The body the preview stands for, when it is the whole body changed
    /// (a dress-up feature): front ends draw the preview instead of it.
    /// `None` when the preview is drawn over the model (a pad's tool).
    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        None
    }

    /// Does the preview stand for every body, not only the one of
    /// [`Self::preview_replaces`] (a result of an assembly)?
    fn preview_replaces_all(&self) -> bool {
        false
    }

    /// The exact solid the preview mesh was made from, when the preview is the
    /// whole changed body ([`Self::preview_replaces`]): the same solid OK
    /// commits, so its exact volume is the committed one. The mesh alone is a
    /// 64-segment approximation of curved faces.
    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        None
    }

    /// The arrows in the view that set numbers of the dialog: which row, and
    /// where it moves (docs/design/grips.md). Only rows the dialog shows and
    /// that take a value become arrows, so a command names all it knows.
    fn grips(&self, _cx: &Cx) -> Vec<Grip> {
        Vec::new()
    }

    /// Points, lines and labels drawn over the view while the command runs.
    fn overlay(&self) -> Overlay {
        Overlay::default()
    }

    /// A point of `Overlay::handles` was clicked in the view (by its
    /// index). Returns whether the command took it.
    fn click_handle(&mut self, _cx: &mut Cx, _index: usize) -> bool {
        false
    }

    /// Does the command move its overlay handles when they are dragged in
    /// the view? Front ends then take a primary drag that starts on a
    /// handle as that move and report it with `Session::drag_handle`.
    fn drags_handles(&self) -> bool {
        false
    }

    /// Does the command follow a handle while it is being dragged, and not
    /// only at the release? Only for one that changes the picture alone (a
    /// section): each step then costs a frame, not an update.
    fn drags_live(&self) -> bool {
        false
    }

    /// A point of `Overlay::handles` was dragged in the view by `by` (in
    /// the plane through it square to the view). Returns whether the
    /// command took it.
    fn drag_handle(&mut self, _cx: &mut Cx, _index: usize, _by: DVec3) -> bool {
        false
    }

    /// One counted step of what is picked, the way `way` points (an arrow key):
    /// the handle and the move, for [`Command::drag_handle`].
    fn step_handle(&self, _way: DVec3) -> Option<(usize, DVec3)> {
        None
    }

    /// The command is cancelled (Cancel, Esc, another command started):
    /// one that changed the document while its dialog was open, as a
    /// preview of placements (Explode), puts it back. Returns whether the
    /// document changed.
    fn cancel(&mut self, _cx: &mut Cx) -> bool {
        false
    }

    /// OK was pressed. On failure returns the i18n key of the error.
    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }

    /// Does the command make a solid feature in the In Work Object's body
    /// (Pad, Hole, a dress-up, a pattern, a boolean, ...)? It does not
    /// start while a geometrical set is in work (features.md §16).
    fn needs_body(&self) -> bool {
        false
    }

    /// Can the feature it makes act on a Generative Texture result (Pad,
    /// Pocket, Shaft, Groove, Hole, the patterns and Mirror)? Then it starts
    /// with a geometrical set in work that holds one, and the feature goes
    /// there (`Document::texture_target`).
    fn acts_on_texture(&self) -> bool {
        false
    }
}

/// The state machine of interactive command `id`: made by the factory its
/// module registered (`registry::Cmd::create`); `None` for an unknown id or
/// a command the session handles itself.
pub fn create(id: &str, cx: &Cx) -> Option<Box<dyn Command>> {
    let info = crate::workbench::command_info(id)?;
    if let Some(make) = info.described {
        return make(info.id, cx);
    }
    Some(info.create?(cx))
}
