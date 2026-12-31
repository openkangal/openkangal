// SPDX-License-Identifier: AGPL-3.0-or-later
//! The application shell, laid out around one ribbon (ADR-0006) while behaving
//! the way large CAD programs do: menus and quick access on top, one ribbon with the command
//! groups of the current workbench, the specification tree and a bottom bar
//! (selection and view toolbars) floating over the 3D view, the prompt in the
//! status bar, command dialogs floating over the view. Every group is a
//! toolbar the user can move to another dock (toolbar_dock.rs).
//!
//! Every button, menu entry and dialog is generated from `kangal-core` tables; the
//! shell only forwards events to the session.

use crate::files::{self, FileEvent, FileIo};
use crate::icons;
use crate::viewport::Viewport;
use eframe::egui::{self, Color32, Key, RichText};
use kangal_core::command::FileRequest;
use kangal_core::doc::FeatureId;
use kangal_core::i18n::tr;
use kangal_core::toolbar_layout::Dock;
use kangal_core::workbench::{
    camera_commands, data_commands, edit_commands, file_commands, help_menu_commands,
    mode_families, navigation, quick_access, render_style, scene_menu_commands,
    select_menu_commands, theme_menu_commands, tree_menu, tree_menu_commands, view_menu_commands,
    visibility_menu_commands, workbench, Family, Item, Toolbar, TreeMenuEntry,
};
use kangal_core::workspace::Workspace;
use ribbon_plan::{plan_ribbon, GroupWidths, RibbonWidths};
use std::collections::HashSet;

/// Edge length of a small button (quick access, navigation bar) and of the
/// icon inside it, in points.
const TOOL_SIZE: f32 = 30.0;
const ICON_SIZE: f32 = 22.0;
/// The same for the ribbon.
const RIBBON_TOOL: f32 = 40.0;
const RIBBON_ICON: f32 = 28.0;
/// Gap between the icons of a ribbon group, and between icons and name.
const RIBBON_GAP: f32 = 2.0;
/// Height of a group's name button (small text) and, in a compact group, of
/// the name button (normal text).
const NAME_HEIGHT: f32 = 18.0;
const COMPACT_NAME_HEIGHT: f32 = 24.0;
/// Height of a ribbon group: icons, gap, name.
const GROUP_HEIGHT: f32 = RIBBON_TOOL + RIBBON_GAP + NAME_HEIGHT;
/// Space on each side of a line between ribbon sections.
const SECTION_GAP: f32 = 8.0;
/// Horizontal padding inside the workbench name and the finish button.
const CHIP_PADDING: f32 = 8.0;
const FINISH_PADDING: f32 = 14.0;
/// Width of the overflow ("more") button.
const OVERFLOW_WIDTH: f32 = 30.0;
/// The down arrow after a group's name.
/// Distance of a command dialog's right edge from the right edge of the view:
/// the compass is to its right.
const DIALOG_RIGHT_MARGIN: f32 = 170.0;
const ARROW_SIZE: egui::Vec2 = egui::vec2(8.0, 5.0);
/// Width of a quick access button (icon and padding), points.
const QUICK_BUTTON: f32 = 30.0;
/// Room for the bell with its number at the right end of the menus, points.
const BELL: f32 = 48.0;
/// The arrow part of a family button: the lower right corner of the button.
/// Seconds a family button is held before its flyout opens.
const FLYOUT_HOLD: f64 = 0.4;
const FAMILY_ARROW_PART: egui::Vec2 = egui::vec2(13.0, 13.0);
/// A small toggle of the compact sketch palette, its icon, and the width of
/// a palette row of two (the palette is two rows high, as high as a large
/// button).
const PALETTE_BUTTON: f32 = (RIBBON_TOOL - RIBBON_GAP) / 2.0;
const PALETTE_ICON: f32 = 16.0;
const PALETTE_ROWS: usize = 2;

pub struct App {
    /// The open documents; it dereferences to the active one's session
    /// (docs/design/workspace.md).
    session: Workspace,
    /// The camera and tree state of the documents not shown (workspace_ui.rs).
    doc_views: workspace_ui::DocumentViews,
    viewport: Viewport,
    /// The paper of the active drawing, shown instead of the 3D view
    /// (sheet_canvas.rs).
    sheet_canvas: sheet_canvas::SheetCanvas,
    /// The canvas of the Artisan graph being edited, beside the view (G2).
    artisan_canvas: artisan_canvas::ArtisanCanvas,
    /// The first page of an analysis (study_map/).
    study_map: study_map::MapView,
    /// What is being dragged from the tree to the graph canvas.
    carried: Option<artisan_panel::Carried>,
    /// A tree row dragged onto another one (tree_drop.rs).
    tree_drag: Option<tree_drop::TreeDrag>,
    files: Box<dyn FileIo>,
    title: String,
    /// Collapsed tree branches (`None` is the part node). Presentation only.
    collapsed: HashSet<Option<FeatureId>>,
    /// Those of the documents used before.
    tree_memory: tree_memory::TreeMemory,
    /// The sketches whose rows (axis, geometry, constraints) are shown in the
    /// tree; sketches open closed.
    expanded_sketches: HashSet<FeatureId>,
    /// Text scale of the specification tree (Ctrl + wheel over it).
    tree_zoom: f32,
    /// The MCP port, when the application was started with one (remote.rs).
    remote: Option<crate::remote::Remote>,
    /// Layout memory of the value bar of sketch tools.
    bar: value_bar::ValueBar,
    /// Layout memory of the settings window of the running tool.
    settings: tool_settings::SettingsWindow,
    /// Where the command dialog was drawn last frame (nothing when closed).
    dialog_rect: egui::Rect,
    /// Enter and Tab in the command dialog (dialog.rs).
    dialog_keys: dialog::DialogKeys,
    /// Keys that wait for a frame of their own (held_input.rs).
    held_input: held_input::HeldInput,
    /// The way of the keyboard into the running tool (tool_keyboard.rs).
    tool_keyboard: tool_keyboard::ToolKeyboard,
    /// The tool library window and the tool under the pointer.
    library: tool_library::ToolLibrary,
    /// The tool search box in the status bar.
    search: tool_search::ToolSearch,
    /// The colours used last in the colour picker.
    recent_colours: colour_picker::Recent,
    /// The formula line open under a value row (formula_cell.rs).
    formula_edit: formula_cell::FormulaEdit,
    /// The keyboard shortcut editor window (Tools > Keyboard Shortcuts).
    shortcut_ui: shortcut_editor::ShortcutUi,
    /// The menu of a command that was right-clicked.
    command_menu: command_menu::CommandMenu,
    /// Where user preferences (the ribbon's large buttons) are kept.
    prefs: Box<dyn prefs::Prefs>,
    /// The preferences as last stored, to store again only on a change.
    stored_ribbon: kangal_core::ribbon::RibbonPins,
    /// The window is on the full screen (full_screen.rs).
    full: bool,
    /// GPU failures wgpu reports, when the 3D view draws with wgpu.
    gpu_health: Option<crate::gpu::Health>,
    /// The pages of a drawing waiting to be shown (Print).
    print_url: Option<String>,
    /// A picture of the view being taken (picture.rs).
    picture: Option<picture::PictureJob>,
    /// The device of the window, for pictures larger than it.
    render_state: Option<eframe::egui_wgpu::RenderState>,
    /// Set where another window can take over from this one (window.rs).
    reopen: Option<window::Reopen>,
    /// Recovery records and the start-up dialog (recovery_ui.rs).
    recovery: recovery_ui::RecoveryUi,
    /// The toolbar being dragged and where the docks were drawn.
    docking: toolbar_dock::Docking,
    /// The sizes, colours and tooltips the user chose (look.rs).
    look: look::Look,
    /// The branches a document just shown is to open with, the feature the
    /// tree followed last, and whether the tree is not over the view
    /// (tree_view.rs).
    first_levels: Option<usize>,
    tree_followed: Option<FeatureId>,
    tree_on_panel: bool,
    /// Its width (tree_room.rs), its filter (tree_find.rs) and what was
    /// selected when a product's tree was drawn last.
    tree_room: tree_room::TreeRoom,
    tree_finder: tree_find::TreeFinder,
    tree_seen: Option<FeatureId>,
    /// The documents beside the active one, and the pictures of the recent
    /// files.
    panes: document_panes::Panes,
    pictures: start_page::Pictures,
    /// The project's site (site/).
    site: site::SiteDesk,
    /// The bell, its panel, and what floats over the view.
    messages: messages_ui::Desk,
    /// What is typed in the Customize window.
    customize: customize_window::CustomizeUi,
    /// The macro window and the run it shows.
    macros: macro_window::MacroDesk,
    plugins: plugin_window::PluginDesk,
    /// Opening, Update and OK away from the window, with their progress
    /// dialog (long_ops.rs).
    jobs: long_ops::Jobs,
}

impl Default for App {
    fn default() -> Self {
        Self::with_files(files::platform())
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Also while the window is hidden or covered (remote.rs).
        self.serve_remote_logic(ctx);
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.take_input(ctx, &mut raw_input.events);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let _watched = standstill::watch(self.session.active_id());
        self.root(ui);
    }
}

mod full_screen;
mod picture;
mod program_window;
mod table_files;
// The web page has its one canvas: nothing opens there again.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
#[cfg(not(target_arch = "wasm32"))]
pub mod next_window;
#[path = "../value_bar.rs"]
mod value_bar;
pub mod window;

#[path = "../dialog.rs"]
mod dialog;

#[path = "../held_input.rs"]
mod held_input;
#[path = "../tool_keyboard.rs"]
mod tool_keyboard;

#[path = "../still_picture.rs"]
mod still_picture;

#[path = "../waiting_panel.rs"]
mod waiting_panel;

#[path = "../standstill.rs"]
mod standstill;

#[path = "../filling_ui.rs"]
mod filling_ui;
#[path = "../long_ops.rs"]
pub(crate) mod long_ops;
#[path = "../run_list_ui.rs"]
mod run_list_ui;

#[path = "../colour_picker.rs"]
mod colour_picker;

#[path = "../formula_cell.rs"]
mod formula_cell;
#[path = "../tree_params.rs"]
mod tree_params;

#[path = "../slider_cell.rs"]
mod slider_cell;

#[path = "../arrow.rs"]
mod arrow;
#[path = "../chart_cell.rs"]
mod chart_cell;
#[path = "../column_dialog.rs"]
mod column_dialog;
#[path = "../level_list.rs"]
mod level_list;
#[path = "../list_cell.rs"]
mod list_cell;
#[path = "../more_section.rs"]
mod more_section;
#[path = "../paged_dialog.rs"]
mod paged_dialog;
#[path = "../row_sign.rs"]
mod row_sign;
#[path = "../sheet_cell.rs"]
mod sheet_cell;
#[path = "../wide_table.rs"]
mod wide_table;

#[path = "../settings_check.rs"]
mod settings_check;
#[path = "../tool_settings.rs"]
mod tool_settings;

#[path = "../ribbon_menu.rs"]
mod ribbon_menu;

#[path = "../customize_commands.rs"]
mod customize_commands;
#[path = "../customize_keys.rs"]
mod customize_keys;
#[path = "../customize_macros.rs"]
mod customize_macros;
#[path = "../customize_toolbars.rs"]
mod customize_toolbars;
#[path = "../customize_window.rs"]
mod customize_window;
#[path = "../generator_window.rs"]
mod generator_window;
#[path = "../macro_window.rs"]
mod macro_window;
#[path = "../plugin_window.rs"]
mod plugin_window;

#[path = "../tree_drop.rs"]
mod tree_drop;
#[path = "../tree_find.rs"]
mod tree_find;
#[path = "../tree_rim.rs"]
mod tree_rim;
#[path = "../tree_room.rs"]
mod tree_room;
#[path = "../tree_view.rs"]
mod tree_view;

#[path = "../tree_memory.rs"]
mod tree_memory;

#[path = "../document_panes.rs"]
mod document_panes;
#[path = "../start_page.rs"]
mod start_page;

#[path = "../look.rs"]
mod look;

#[path = "../command_icon.rs"]
mod command_icon;
#[path = "../command_menu.rs"]
mod command_menu;

#[path = "../ribbon_plan.rs"]
mod ribbon_plan;

#[path = "../analysis_drawer.rs"]
mod analysis_drawer;
#[path = "../manufacturing_drawer.rs"]
mod manufacturing_drawer;
#[path = "../scroll_cue.rs"]
mod scroll_cue;
#[path = "../workbench_switcher.rs"]
mod workbench_switcher;

#[path = "../toolbar_dock.rs"]
mod toolbar_dock;

#[path = "../tool_library.rs"]
mod tool_library;

#[path = "../about.rs"]
mod about;

#[path = "../messages_ui/mod.rs"]
mod messages_ui;
#[path = "../site/mod.rs"]
mod site;

#[path = "../tool_search.rs"]
mod tool_search;

#[path = "../shortcut_editor.rs"]
mod shortcut_editor;
#[path = "../shortcut_file_view.rs"]
mod shortcut_file_view;
#[path = "../shortcut_keys.rs"]
mod shortcut_keys;

#[path = "../update_diagnosis.rs"]
mod update_diagnosis;

#[path = "../parents_children.rs"]
mod parents_children;

#[path = "../recovery_table.rs"]
mod recovery_table;

#[path = "../recovery_ui.rs"]
mod recovery_ui;

#[path = "../closed_documents.rs"]
mod closed_documents;

#[path = "../workspace_ui.rs"]
mod workspace_ui;

#[path = "../analysis_tree.rs"]
mod analysis_tree;
#[path = "../drawing_tree.rs"]
mod drawing_tree;
#[path = "../product_many.rs"]
mod product_many;
#[path = "../product_tree.rs"]
mod product_tree;

#[path = "../sheet_canvas.rs"]
mod sheet_canvas;

#[path = "../artisan_canvas/mod.rs"]
pub(crate) mod artisan_canvas;
#[path = "../artisan_panel.rs"]
mod artisan_panel;
#[path = "../node_canvas/mod.rs"]
pub(crate) mod node_canvas;
#[path = "../study_map/mod.rs"]
mod study_map;

#[path = "../prefs.rs"]
pub(crate) mod prefs;

/// GUI behaviour tests: they press the same buttons and click the same pixels a
/// user would, then check what the session ended up with.
#[cfg(test)]
mod tests;

#[cfg(test)]
mod test_modules;
#[cfg(all(test, feature = "snapshots"))]
pub(crate) use test_modules::test_gpu;

mod files_io;
mod frame_loop;
mod group_row;
mod menus;
mod ribbon;
mod ribbon_buttons;
mod startup;
mod tree;
mod tree_child_rows;
#[cfg(test)]
use ribbon_buttons::family_arrow_label;
use ribbon_buttons::{palette_columns, palette_width, small_icons_width};
pub(crate) use site::NOTICES_KEY;
use startup::click_without_time_limit;
