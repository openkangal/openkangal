// SPDX-License-Identifier: AGPL-3.0-or-later
//! Workbenches, their command groups and the commands: the types, and the
//! accessors front ends read them through.
//!
//! The tables themselves are filled by the modules that own the tools
//! (`kangal_commands::modules`, `crate::registry`). Front ends build their menus,
//! ribbon and bars from them; they never hard-code a button. Names are i18n keys.
//!
//! The window is laid out as docs/adr/0006-window-layout.md says: a quick access bar
//! ([`quick_access`]), one ribbon whose groups are the toolbars of the current
//! workbench and, in a workbench that is left explicitly, its finish command;
//! and a small bar over the bottom of the view with the selection groups
//! ([`ribbon_end`]) and the view tools ([`view_bar`], made of the
//! [`navigation`] groups). Every group is a toolbar that the user can move to
//! another dock (`toolbar_layout`, the amendment of 2026-11-18).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkbenchId {
    PartDesign,
    Sketcher,
    /// Assembly Design: the workbench of a product document
    /// (docs/design/assembly.md).
    Assembly,
    /// Drafting: the workbench of a drawing document
    /// (docs/design/drafting.md).
    Drafting,
    /// Analysis: the workbench of an analysis document
    /// (docs/design/analysis-document.md).
    Analysis,
    /// Design Graph: the workbench of a design graph
    /// (docs/design/design-loop.md).
    DesignGraph,
}

/// Commands of one kind that share one ribbon button and one sub-menu
/// (Rectangle, Rectangle Centered, ...). `name` is an i18n key; the first
/// command is the family's default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Family {
    pub name: &'static str,
    pub commands: &'static [&'static str],
}

/// What a group offers as one large button: a command, or a family of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Single(&'static str),
    Family(&'static Family),
}

impl Item {
    /// The id the preferences use: the command id, or the family's name key.
    pub fn key(&self) -> &'static str {
        match self {
            Item::Single(id) => id,
            Item::Family(f) => f.name,
        }
    }

    /// The commands the item stands for (one for a single command).
    pub fn commands(&self) -> Vec<&'static str> {
        match self {
            Item::Single(id) => vec![*id],
            Item::Family(f) => f.commands.to_vec(),
        }
    }
}

/// A named group of commands: a ribbon group, or a part of a bar.
#[derive(Clone, Copy, Debug)]
pub struct Toolbar {
    pub name: &'static str,
    /// Every command of the group, family members side by side.
    pub commands: &'static [&'static str],
    /// Sets of `commands` that are drawn as one button each. A command is in
    /// at most one family.
    pub families: &'static [Family],
    /// A compact group: these toggles are always shown as small icons, in the
    /// order given, and are not pinned; the other commands are in the menu only.
    pub palette: &'static [&'static str],
}

impl Toolbar {
    pub const fn new(name: &'static str, commands: &'static [&'static str]) -> Self {
        Toolbar {
            name,
            commands,
            families: &[],
            palette: &[],
        }
    }

    /// The group's items in table order: a family stands where its first
    /// command is.
    pub fn items(&self) -> Vec<Item> {
        let mut out: Vec<Item> = Vec::new();
        for id in self.commands {
            let item = self.item_of(id).unwrap_or(Item::Single(id));
            if !out.contains(&item) {
                out.push(item);
            }
        }
        out
    }

    /// The item that contains command `id`, or the family named `id`.
    pub fn item_of(&self, id: &str) -> Option<Item> {
        if let Some(f) = self
            .families
            .iter()
            .find(|f| f.name == id || f.commands.contains(&id))
        {
            return Some(Item::Family(f));
        }
        self.commands
            .iter()
            .find(|c| **c == id)
            .map(|c| Item::Single(c))
    }
}

/// One tab of a workbench's ribbon: groups left to right. A workbench with a
/// single tab shows no tab (the ribbon looks as before).
#[derive(Clone, Copy, Debug)]
pub struct Tab {
    pub name: &'static str,
    pub toolbars: &'static [Toolbar],
}

pub struct Workbench {
    pub id: WorkbenchId,
    pub name: &'static str,
    /// The ribbon of the workbench: one or more tabs of groups.
    pub tabs: &'static [Tab],
    /// The command that leaves the workbench, shown as a prominent button at
    /// the right of the ribbon (Finish Sketch).
    pub finish: Option<&'static str>,
}

/// One row of the Start menu and of the workbench switcher at the left of
/// the ribbon: a workbench, and the ribbon tab it opens on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartEntry {
    /// i18n key of the row's name; also the key of its icon.
    pub name: &'static str,
    pub workbench: WorkbenchId,
    /// The tab of the workbench's ribbon the row shows (surface design is
    /// Part Design's SURFACE tab); `None`: the tab shown last.
    pub tab: Option<&'static str>,
}

/// A drawer of the Start menu and its rows.
#[derive(Clone, Copy, Debug)]
pub struct StartCategory {
    /// i18n key of the heading.
    pub name: &'static str,
    /// Empty: a layer that is announced but not there yet ("coming soon").
    pub entries: &'static [StartEntry],
}

/// The Start menu: front ends build the menu bar's Start menu and the
/// workbench switcher from it, and report a choice with
/// `Workspace::start`. A new workbench (Drafting, Sheetmetal, ...) or a
/// workbench that is a tab of another is one row here. The switcher is the
/// only place a workbench is chosen: the ribbon has no tab strip, so
/// Surface Design, Part Design's SURFACE tab inside, is a row of
/// its own. The Sketcher has no row: a sketch is started from the SKETCH
/// group of any workbench and left with Finish Sketch.
pub const START_MENU: &[StartCategory] = &[
    StartCategory {
        name: "start_workbenches",
        entries: &[
            StartEntry {
                name: "wb_part_design",
                workbench: WorkbenchId::PartDesign,
                tab: Some("tab_solid"),
            },
            StartEntry {
                name: "wb_generative_shape_design",
                workbench: WorkbenchId::PartDesign,
                tab: Some("tab_surface"),
            },
            StartEntry {
                name: "wb_assembly",
                workbench: WorkbenchId::Assembly,
                tab: Some("tab_assembly"),
            },
            StartEntry {
                name: "wb_drafting",
                workbench: WorkbenchId::Drafting,
                tab: None,
            },
            StartEntry {
                name: "wb_design_graph",
                workbench: WorkbenchId::DesignGraph,
                tab: None,
            },
        ],
    },
    // Analysis stands apart from design: a drawer of its own.
    StartCategory {
        name: "start_analysis",
        entries: &[StartEntry {
            name: "wb_analysis",
            workbench: WorkbenchId::Analysis,
            tab: None,
        }],
    },
    // The third layer: a part against the ways of making it, and the
    // programs for the machine that makes it.
    StartCategory {
        name: "start_manufacturing",
        entries: &[
            StartEntry {
                name: "wb_manufacturing",
                workbench: WorkbenchId::PartDesign,
                tab: Some("tab_manufacturing"),
            },
            StartEntry {
                name: "wb_machining",
                workbench: WorkbenchId::PartDesign,
                tab: Some("tab_machining"),
            },
        ],
    },
    // Announced: wiring and harnesses.
    StartCategory {
        name: "start_electrical",
        entries: &[],
    },
];

/// Every row of the Start menu, in order.
pub fn start_entries() -> impl Iterator<Item = &'static StartEntry> {
    START_MENU.iter().flat_map(|c| c.entries.iter())
}

/// The Start menu row named `name` (an i18n key such as `wb_sketcher`).
pub fn start_entry(name: &str) -> Option<&'static StartEntry> {
    start_entries().find(|e| e.name == name)
}

/// A command as the registry holds it (`registry::Cmd` builds one).
#[derive(Clone, Copy)]
pub struct CommandInfo {
    pub id: &'static str,
    /// The workbench the command belongs to; `None` means available everywhere.
    pub workbench: Option<WorkbenchId>,
    pub shortcut: Option<&'static str>,
    /// The state machine of an interactive command; `None`: the session
    /// handles it itself (immediate commands and toggles of the core).
    pub create: Option<crate::registry::Factory>,
    /// The same for a command that is data (a plugin's): one function makes
    /// all of them, by their id.
    pub described: Option<crate::registry::DescribedFactory>,
    /// An option of the running command (Profile's segment type): available
    /// only while the command's settings window offers it
    /// (`Command::settings`), and it does not end it.
    pub tool_option: bool,
    /// Available while no document is open (docs/design/workspace.md).
    pub without_document: bool,
    /// Available with a document of any kind.
    pub in_every_document: bool,
    /// Macros and plugins may run it (docs/design/macros.md).
    pub in_macros: bool,
    /// The module that registered it.
    pub module: &'static str,
}

impl std::fmt::Debug for CommandInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandInfo")
            .field("id", &self.id)
            .field("workbench", &self.workbench)
            .field("shortcut", &self.shortcut)
            .field("module", &self.module)
            .finish()
    }
}

use crate::registry::{registry, Menu};

/// Every command, in order (registered by the modules, `registry.rs`).
pub fn commands() -> &'static [CommandInfo] {
    registry().commands()
}

pub fn command_info(id: &str) -> Option<&'static CommandInfo> {
    registry().command(id)
}

/// Old command ids that `Session::run` still accepts (agents and scripts use
/// them): (alias, the tool that replaced it). They are not in [`commands`],
/// the menus or the tool library. `element_standard` / `element_construction`
/// set the element type explicitly; the one tool is `element_toggle`.
pub fn aliases() -> &'static [(&'static str, &'static str)] {
    registry().aliases()
}

/// Options of the running command (Profile's segment type): available only
/// while the command's settings window offers them (`Command::settings`), and
/// they do not end it.
pub fn tool_options() -> &'static [&'static str] {
    registry().tool_options()
}

/// View > Render Style.
pub fn render_style() -> &'static [&'static str] {
    registry().menu(Menu::RenderStyle)
}

/// The commands of View > Camera.
pub fn camera_commands() -> &'static [&'static str] {
    registry().menu(Menu::Camera)
}

/// The File menu.
pub fn file_commands() -> &'static [&'static str] {
    registry().menu(Menu::File)
}

/// The Tools menu below the ribbon check boxes: commands with a dialog of
/// their own (Tools > Options).
pub fn tools_menu_commands() -> &'static [&'static str] {
    registry().menu(Menu::Tools)
}

/// The Edit menu.
pub fn edit_commands() -> &'static [&'static str] {
    registry().menu(Menu::Edit)
}

/// Edit > Select.
pub fn select_menu_commands() -> &'static [&'static str] {
    registry().menu(Menu::Select)
}

/// View > Visibility.
pub fn visibility_menu_commands() -> &'static [&'static str] {
    registry().menu(Menu::Visibility)
}

/// View > Tree.
pub fn tree_menu_commands() -> &'static [&'static str] {
    registry().menu(Menu::Tree)
}

/// View > Scene.
pub fn scene_menu_commands() -> &'static [&'static str] {
    registry().menu(Menu::Scene)
}

/// View > Theme and Background.
pub fn theme_menu_commands() -> &'static [&'static str] {
    registry().menu(Menu::Theme)
}

/// The View menu below the navigation groups (the groups come from
/// [`navigation`]: views, then display modes as a sub-menu).
pub fn view_menu_commands() -> &'static [&'static str] {
    registry().menu(Menu::View)
}

/// The Window menu below the list of open documents.
pub fn window_menu_commands() -> &'static [&'static str] {
    registry().menu(Menu::Window)
}

/// The Data menu: the vault commands.
pub fn data_commands() -> &'static [&'static str] {
    registry().menu(Menu::Data)
}

/// The Help menu below the tool library entry (Help > About OpenKangal).
pub fn help_menu_commands() -> &'static [&'static str] {
    registry().menu(Menu::Help)
}

/// One row of the contextual menu of a feature in the specification tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeMenuEntry {
    Command(&'static str),
    Separator,
    /// Opens the definition of the feature under the cursor (not a command:
    /// it acts on that one feature).
    Definition,
}

/// The contextual menu of a feature in the specification tree.
pub fn tree_menu() -> &'static [TreeMenuEntry] {
    registry().tree_menu()
}

/// Every group that is available in all workbenches (for menus and checks):
/// quick access, the navigation groups, the selection groups.
pub fn common_toolbars() -> &'static [Toolbar] {
    registry().common()
}

/// Small buttons beside the menus: files and undo.
pub fn quick_access() -> &'static Toolbar {
    registry().quick_access()
}

/// The selection toolbars of every workbench: how to select. They sit at the
/// left end of the bottom bar by default (`toolbar_layout`); the name is from
/// the time they ended the ribbon.
pub fn ribbon_end() -> &'static [Toolbar] {
    registry().selection()
}

/// The view tools (the View menu's groups): views and display modes.
pub fn navigation() -> &'static [Toolbar] {
    registry().navigation()
}

/// The view tools as one toolbar (VIEW), in every workbench, by default in
/// the bottom bar after the selection toolbars: the commands of the
/// [`navigation`] groups, always shown as icons (a palette, no pins).
pub fn view_bar() -> &'static Toolbar {
    registry().view_bar()
}

pub fn workbench(id: WorkbenchId) -> &'static Workbench {
    workbenches()
        .iter()
        .find(|w| w.id == id)
        .expect("every workbench id is registered")
}

/// Every workbench, in order (for preferences that cover all ribbons).
pub fn workbenches() -> &'static [Workbench] {
    registry().workbenches()
}

impl Workbench {
    /// The groups of every tab, left to right; a group shown in several
    /// tabs once, at its first place.
    pub fn groups(&self) -> Vec<Toolbar> {
        let mut out: Vec<Toolbar> = Vec::new();
        for g in self.tabs.iter().flat_map(|t| t.toolbars.iter()) {
            if !out.iter().any(|o| o.name == g.name) {
                out.push(*g);
            }
        }
        out
    }
}

#[doc(hidden)]
pub fn every_group() -> impl Iterator<Item = &'static Toolbar> {
    workbenches()
        .iter()
        .flat_map(|w| w.tabs.iter())
        .flat_map(|t| t.toolbars.iter())
        .chain(ribbon_end().iter())
}

/// The family that contains command `id` in some ribbon group.
pub fn family_of(id: &str) -> Option<&'static Family> {
    every_group()
        .flat_map(|g| g.families.iter())
        .find(|f| f.commands.contains(&id))
}

/// The family named `name` (an i18n key such as `fam_rectangle`).
pub fn family(name: &str) -> Option<&'static Family> {
    every_group()
        .flat_map(|g| g.families.iter())
        .find(|f| f.name == name)
}

/// Families whose members are modes of one tool: the settings window of a
/// running member shows them as its mode row, switchable while it runs and
/// cycled with [`MODE_CYCLE_KEY`].
pub fn mode_families() -> &'static [&'static str] {
    registry().mode_families()
}

/// The ribbon while no document is open: what works without one
/// (docs/design/workspace.md).
pub fn no_document() -> &'static Toolbar {
    registry().no_document()
}

/// The key that cycles the type / mode row of the running tool's settings
/// window (front ends bind it; shown in the window).
pub const MODE_CYCLE_KEY: &str = "M";

/// The mode family of command `id`, if it is a member of one.
pub fn mode_family(id: &str) -> Option<&'static Family> {
    family_of(id).filter(|f| mode_families().contains(&f.name))
}
