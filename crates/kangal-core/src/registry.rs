// SPDX-License-Identifier: AGPL-3.0-or-later
//! The registry: every table a tool stands in, filled by the modules that own
//! the tools (ADR-0007, docs/design/registry.md).
//!
//! A **module** is a plain unit of compiled-in code with one
//! `register(&mut Registrar)` function. It registers what it owns: its
//! commands (id, behaviour, the workbench it needs, default shortcut), where
//! they sit (ribbon groups, families, menus), its i18n strings, its help
//! entries and the hooks of the feature kinds it makes. The built-in modules
//! are listed once, in `kangal_commands::modules::BUILTIN`; that list is the only
//! place a new module is named. They are a crate above this one, which is
//! installed at program start ([`install_built_in`], ADR-0009).
//!
//! The registry is built once, the first time it is read ([`registry`]),
//! and never changes afterwards. Its order is deterministic: commands,
//! groups, menu entries and workbenches are sorted by an explicit order key,
//! ties in registration order. The built-in modules use the order of the old
//! central tables, so nothing a user, an agent or a test sees moved.
//!
//! Building checks the tables ([`Registry::problems`]): duplicate ids, an
//! item without a command, a command without strings or help, a family that
//! is not in its group, shortcut clashes. A debug build panics at start-up
//! with the list; tests assert it is empty. Icons are GUI-only and checked by
//! the front end (`kangal-app/src/icons`), so the core stays free of egui.
//!
//! Plugins will be modules that are not built in: [`install`] adds modules
//! before the first read. Tests use it to prove that a module shows up
//! everywhere without touching a central file (`tests/registry_module.rs`).

pub mod icon;
mod moves;
mod partial;
mod settings;

use crate::artisan_report::{Choice, GraphReport};
use crate::command::{Command, Cx};
use crate::doc::{FeatureId, FeatureKind};
use crate::help::ToolHelp;
use crate::import::MeshBody;
use crate::session::Session;
use crate::sketch::{ConstraintId, Ref, Sketch};
use crate::workbench::{CommandInfo, Family, Tab, Toolbar, TreeMenuEntry, Workbench, WorkbenchId};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Makes the state machine of an interactive command.
pub type Factory = fn(&Cx) -> Box<dyn Command>;

/// Makes the state machine of a command that is data, by its id.
pub type DescribedFactory = fn(&'static str, &Cx) -> Option<Box<dyn Command>>;

/// A unit of code that registers what it owns.
#[derive(Clone, Copy, Debug)]
pub struct Module {
    /// Short name (`sketch_create`): shown in problems and in `modules()`.
    pub name: &'static str,
    pub register: fn(&mut Registrar),
}

/// A table of user-visible texts: `(key, English, Turkish)`.
pub type Strings = &'static [(&'static str, &'static str, &'static str)];

/// The order key of entries that do not give one: after every built-in one.
pub const LATE: u32 = 1_000_000;

/// A command as a module registers it (builder).
#[derive(Clone, Copy)]
pub struct Cmd {
    info: CommandInfo,
    order: u32,
}

impl Cmd {
    /// A command available in every workbench, with no shortcut, handled by
    /// the session's own dispatch unless [`Cmd::create`] gives a factory.
    pub const fn new(id: &'static str) -> Self {
        Cmd {
            info: CommandInfo {
                id,
                workbench: None,
                shortcut: None,
                create: None,
                described: None,
                tool_option: false,
                without_document: false,
                in_every_document: false,
                in_macros: false,
                module: "",
            },
            order: LATE,
        }
    }

    /// Only in workbench `wb` (the command needs it).
    pub const fn on(mut self, wb: WorkbenchId) -> Self {
        self.info.workbench = Some(wb);
        self
    }

    /// The default shortcut(s): "Ctrl+Y, Ctrl+Shift+Z".
    pub const fn shortcut(mut self, keys: &'static str) -> Self {
        self.info.shortcut = Some(keys);
        self
    }

    /// An interactive command: `f` makes its state machine.
    pub const fn create(mut self, f: Factory) -> Self {
        self.info.create = Some(f);
        self
    }

    /// An interactive command that is data: `f` makes it by its id.
    pub const fn described(mut self, f: DescribedFactory) -> Self {
        self.info.described = Some(f);
        self
    }

    /// An option of a running command (Profile's segment types).
    pub const fn tool_option(mut self) -> Self {
        self.info.tool_option = true;
        self
    }

    /// Available while no document is open.
    pub const fn without_document(mut self) -> Self {
        self.info.without_document = true;
        self
    }

    /// Available with a document of any kind: it reads nothing of a part.
    pub const fn in_every_document(mut self) -> Self {
        self.info.in_every_document = true;
        self
    }

    /// Macros and plugins may run it. A command is closed to them until it is
    /// opened: here, or in the list of the module `macros`
    /// ([`Registrar::in_macros`]).
    pub const fn in_macros(mut self) -> Self {
        self.info.in_macros = true;
        self
    }

    /// Where the command stands in the list of every command.
    pub const fn order(mut self, order: u32) -> Self {
        self.order = order;
        self
    }
}

/// Where a group of commands is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A ribbon group of a workbench, in its tab `tab` (an i18n key).
    Ribbon(WorkbenchId, &'static str),
    /// The quick access bar beside the menus (also a common group).
    QuickAccess,
    /// The view tools (the View menu's groups and the view bar).
    Navigation,
    /// The selection groups of every workbench (SELECT, FILTER).
    Selection,
    /// The ribbon while no document is open.
    NoDocument,
}

/// A group as its owning module declares it.
#[derive(Clone, Copy, Debug)]
pub struct Group {
    /// i18n key (`tb_profile`); its text is in capitals.
    pub name: &'static str,
    pub place: Place,
    /// Order among the groups of the same place.
    pub order: u32,
    /// The items shown large by default (command ids or family names);
    /// empty: the first ones (`ribbon::MAX_LARGE`).
    pub large: &'static [&'static str],
    /// The items shown as small buttons by default, beside the large ones
    /// (at most `ribbon::MAX_SMALL`); empty: none, the rest is in the menu.
    pub small: &'static [&'static str],
}

/// The menus that list commands by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    File,
    Edit,
    /// The View menu below the navigation groups.
    View,
    /// The Tools menu below the ribbon check boxes.
    Tools,
    /// The Window menu below the list of open documents.
    Window,
    /// View > Render Style.
    RenderStyle,
    /// View > Camera: the previous view, turning, named views.
    Camera,
    /// The Help menu (the `?` in the menu bar) below the tool library.
    Help,
    /// The Data menu: the vault (docs/design/vault.md).
    Data,
    /// Edit > Select (docs/design/selection.md).
    Select,
    /// View > Visibility.
    Visibility,
    /// View > Tree: opening and closing its branches.
    Tree,
    /// View > Scene: what is shown round the model, light, accuracy.
    Scene,
    /// View > Theme and Background.
    Theme,
}

impl Menu {
    const COUNT: usize = 14;
    pub const ALL: [Menu; Self::COUNT] = [
        Menu::File,
        Menu::Edit,
        Menu::View,
        Menu::Tools,
        Menu::Window,
        Menu::RenderStyle,
        Menu::Camera,
        Menu::Help,
        Menu::Data,
        Menu::Select,
        Menu::Visibility,
        Menu::Tree,
        Menu::Scene,
        Menu::Theme,
    ];

    fn index(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).unwrap_or(0)
    }
}

/// What the registry knows about a feature kind beside its command: the
/// hooks a later plugin feature will also need (ADR-0007).
#[derive(Clone, Copy, Debug)]
pub struct FeatureHooks {
    /// The kind's name in the file format (`FeatureKind::tag`): `Pad`.
    pub kind: &'static str,
    /// The command that makes it and edits it (its help is that command's);
    /// `None` for kinds no command makes (the origin planes).
    pub command: Option<&'static str>,
    /// The icon of its tree row (an icon id the front end draws).
    pub tree_icon: &'static str,
}

/// A tab of a workbench being built: its name and its groups with their
/// order keys.
type TabGroups = (&'static str, Vec<(u32, usize, Toolbar)>);

/// An entry of a group with its order key.
#[derive(Clone, Copy)]
struct Placed {
    order: u32,
    seq: usize,
    id: &'static str,
    palette: bool,
}

/// What modules register into; [`Registrar::finish`] turns it into the
/// immutable [`Registry`].
#[derive(Default)]
pub struct Registrar {
    module: &'static str,
    modules: Vec<&'static str>,
    seq: usize,
    problems: Vec<String>,
    commands: Vec<(u32, usize, CommandInfo)>,
    workbenches: Vec<(u32, usize, Workbench)>,
    groups: Vec<(usize, Group, &'static str)>,
    /// Groups shown in a second tab too: workbench, tab, group, order, seq.
    shared: Vec<(WorkbenchId, &'static str, &'static str, u32, usize)>,
    items: HashMap<&'static str, Vec<Placed>>,
    families: Vec<(&'static str, Family)>,
    menus: Vec<(Menu, u32, usize, &'static str)>,
    tree_menu: Vec<(u32, usize, TreeMenuEntry)>,
    aliases: Vec<(&'static str, &'static str)>,
    mode_families: Vec<&'static str>,
    strings: Vec<(&'static str, Strings)>,
    help: Vec<(&'static str, &'static [ToolHelp])>,
    features: Vec<FeatureHooks>,
    settings: Vec<&'static crate::options::Row>,
    design_graphs: Vec<DesignGraphs>,
    macros: Option<MacroHooks>,
    part_costs: Option<PartCosts>,
    standing: Vec<StandingHooks>,
    in_macros: Vec<&'static str>,
    icons: Vec<icon::Icon>,
}

/// Says what the blocks of the design graph in front hold.
pub type GraphReporter = fn(&Session) -> GraphReport;

/// What a setting of a block of the design graph in front can be set to.
pub type GraphChooser = fn(&Session, &kangal_artisan::Node, &str) -> Vec<Choice>;

/// What design graphs need of the crate that runs them.
#[derive(Clone, Copy)]
pub struct DesignGraphs {
    /// Puts its blocks among those a graph may have.
    pub blocks: fn(&mut kangal_loop::Blocks),
    pub report: GraphReporter,
    /// What a setting of a block can be set to; none: it is typed.
    pub choices: GraphChooser,
}

/// Works out the costings of the part (docs/design/cost.md) whose body or
/// prices changed, and keeps what they come to; true when a value changed.
pub type PartCosts = fn(&mut crate::command::Cx) -> bool;

pub use crate::session::standing::StandingHooks;

/// What macros need of the crate that holds their language
/// (docs/design/macros.md).
#[derive(Clone, Copy)]
pub struct MacroHooks {
    /// Writes recorded steps as the text of a macro.
    pub write: fn(&Session, &crate::interface::macros::Recorded) -> String,
    /// How many statements a macro text has, or what is wrong with it.
    pub check: fn(&str) -> Result<usize, String>,
    /// Runs a macro text to its end: whether it got there. `None`, and
    /// nothing done, when it asks for values first: that is for the front
    /// end.
    pub run: fn(&mut crate::workspace::Workspace, &str, &str) -> Option<bool>,
}

impl Registrar {
    fn next(&mut self) -> usize {
        self.seq += 1;
        self.seq
    }

    /// The module that is registering now.
    pub fn module(&self) -> &'static str {
        self.module
    }

    /// Registers a command.
    pub fn command(&mut self, c: Cmd) {
        let seq = self.next();
        let mut info = c.info;
        info.module = self.module;
        self.commands.push((c.order, seq, info));
    }

    /// Registers a workbench (its ribbon is made of the groups placed in it).
    pub fn workbench(
        &mut self,
        id: WorkbenchId,
        name: &'static str,
        finish: Option<&'static str>,
        order: u32,
    ) {
        let seq = self.next();
        self.workbenches.push((
            order,
            seq,
            Workbench {
                id,
                name,
                tabs: &[],
                finish,
            },
        ));
    }

    /// Declares a group.
    pub fn group(&mut self, g: Group) {
        let seq = self.next();
        self.groups.push((seq, g, self.module));
    }

    /// Shows group `group` (declared by its owner in another tab) in tab
    /// `tab` of workbench `wb` too, at `order` among that tab's groups: one
    /// group, its pins and menu shared by both tabs (the SKETCH group in
    /// the SOLID and SURFACE tabs).
    pub fn share_group(
        &mut self,
        wb: WorkbenchId,
        tab: &'static str,
        group: &'static str,
        order: u32,
    ) {
        let seq = self.next();
        self.shared.push((wb, tab, group, order, seq));
    }

    /// Places command `id` in group `group` at `order`.
    pub fn item(&mut self, group: &'static str, order: u32, id: &'static str) {
        self.place(group, order, id, false);
    }

    /// Places command `id` in group `group` at `order` as a palette toggle:
    /// always shown as a small icon, never pinned (`Toolbar::palette`).
    pub fn palette_item(&mut self, group: &'static str, order: u32, id: &'static str) {
        self.place(group, order, id, true);
    }

    fn place(&mut self, group: &'static str, order: u32, id: &'static str, palette: bool) {
        let seq = self.next();
        self.items.entry(group).or_default().push(Placed {
            order,
            seq,
            id,
            palette,
        });
    }

    /// Makes `family` one button of group `group` (its members must be
    /// items of the group, side by side).
    pub fn family(&mut self, group: &'static str, family: Family) {
        self.families.push((group, family));
    }

    /// Places command `id` in menu `menu` at `order`.
    pub fn menu(&mut self, menu: Menu, order: u32, id: &'static str) {
        let seq = self.next();
        self.menus.push((menu, order, seq, id));
    }

    /// Adds an entry to the contextual menu of a feature in the tree.
    pub fn tree_menu(&mut self, order: u32, entry: TreeMenuEntry) {
        let seq = self.next();
        self.tree_menu.push((order, seq, entry));
    }

    /// An old command id that still runs `to` (agents and scripts use it).
    pub fn alias(&mut self, old: &'static str, to: &'static str) {
        self.aliases.push((old, to));
    }

    /// Marks family `name` as modes of one tool (`workbench::mode_family`).
    pub fn mode_family(&mut self, name: &'static str) {
        self.mode_families.push(name);
    }

    /// Registers user-visible texts: `(key, English, Turkish)`. An empty
    /// Turkish text falls back to English.
    pub fn strings(&mut self, table: Strings) {
        self.strings.push((self.module, table));
    }

    /// Registers tool library entries.
    pub fn help(&mut self, entries: &'static [ToolHelp]) {
        self.help.push((self.module, entries));
    }

    /// Registers the hooks of a feature kind.
    pub fn feature(&mut self, hooks: FeatureHooks) {
        self.features.push(hooks);
    }

    /// Registers settings of the Options window (docs/design/options.md).
    pub fn settings(&mut self, rows: &'static [crate::options::Row]) {
        self.settings.extend(rows);
    }

    /// Registers icons that are data; the others are code of the front end.
    pub fn icons(&mut self, icons: &[icon::Icon]) {
        self.icons.extend(icons);
    }

    /// Registers what design graphs are made of (docs/design/design-loop.md).
    pub fn design_graphs(&mut self, own: DesignGraphs) {
        self.design_graphs.push(own);
    }

    /// Registers the language of macros; the first one counts.
    pub fn macros(&mut self, hooks: MacroHooks) {
        self.macros.get_or_insert(hooks);
    }

    /// Registers features that draw over the model all the time.
    pub fn standing(&mut self, hooks: StandingHooks) {
        self.standing.push(hooks);
    }

    /// Registers who works out what a part costs; the first one counts.
    pub fn part_costs(&mut self, costs: PartCosts) {
        self.part_costs.get_or_insert(costs);
    }

    /// Opens commands `ids` to macros and plugins ([`Cmd::in_macros`]); ids
    /// this build does not have are passed over.
    pub fn in_macros(&mut self, ids: &'static [&'static str]) {
        self.in_macros.extend(ids);
    }

    fn problem(&mut self, text: String) {
        self.problems.push(text);
    }

    /// Runs `modules` in order and builds the registry.
    pub fn build(modules: &[Module]) -> Registry {
        let mut r = Registrar::default();
        r.run(modules);
        r.finish()
    }

    fn run(&mut self, modules: &[Module]) {
        let r = self;
        for m in modules {
            if r.modules.contains(&m.name) {
                r.problem(format!("module {} is registered twice", m.name));
                continue;
            }
            r.module = m.name;
            r.modules.push(m.name);
            (m.register)(r);
        }
        r.module = "";
    }

    /// Turns what was registered into the immutable registry and checks it.
    pub fn finish(mut self) -> Registry {
        // Commands, by order; the first of a duplicate id wins.
        self.commands.sort_by_key(|c| (c.0, c.1));
        let mut commands: Vec<CommandInfo> = Vec::new();
        let mut command_index = HashMap::new();
        let mut dups = Vec::new();
        for (_, _, info) in std::mem::take(&mut self.commands) {
            if let Some(&i) = command_index.get(info.id) {
                let first: &CommandInfo = &commands[i];
                dups.push(format!(
                    "command {} is registered twice (modules {} and {})",
                    info.id, first.module, info.module
                ));
                continue;
            }
            command_index.insert(info.id, commands.len());
            commands.push(info);
        }
        for d in dups {
            self.problem(d);
        }
        for id in std::mem::take(&mut self.in_macros) {
            if let Some(&i) = command_index.get(id) {
                commands[i].in_macros = true;
            }
        }
        let known = |id: &str| command_index.contains_key(id);

        // Strings.
        let mut strings: HashMap<&'static str, (&'static str, &'static str)> = HashMap::new();
        let mut string_keys = Vec::new();
        let mut string_module = HashMap::new();
        let mut problems = Vec::new();
        for (module, table) in &self.strings {
            for &(key, en, tr) in table.iter() {
                if let Some(first) = string_module.get(key) {
                    problems.push(format!(
                        "the string {key} is defined twice (modules {first} and {module})"
                    ));
                    continue;
                }
                if en.is_empty() {
                    problems.push(format!("the string {key} ({module}) has no English text"));
                }
                string_module.insert(key, *module);
                strings.insert(key, (en, tr));
                string_keys.push(key);
            }
        }
        // Help.
        let mut help: Vec<&'static ToolHelp> = Vec::new();
        let mut help_index = HashMap::new();
        for (module, table) in &self.help {
            for e in table.iter() {
                if help_index.contains_key(e.id) {
                    problems.push(format!("help for {} is registered twice ({module})", e.id));
                    continue;
                }
                if !known(e.id) {
                    problems.push(format!("help entry {} ({module}) names no command", e.id));
                }
                help_index.insert(e.id, help.len());
                help.push(e);
            }
        }
        for c in &commands {
            if !strings.contains_key(c.id) {
                problems.push(format!(
                    "command {} ({}) has no name string",
                    c.id, c.module
                ));
            }
            if !help_index.contains_key(c.id) {
                problems.push(format!("command {} ({}) has no help entry", c.id, c.module));
            }
        }

        // Groups and their items.
        let mut group_defs: Vec<(usize, Group)> = Vec::new();
        for (seq, g, module) in &self.groups {
            if group_defs.iter().any(|(_, d)| d.name == g.name) {
                problems.push(format!("group {} is declared twice ({module})", g.name));
                continue;
            }
            if !strings.contains_key(g.name) {
                problems.push(format!("group {} ({module}) has no name string", g.name));
            }
            group_defs.push((*seq, *g));
        }
        for name in self.items.keys() {
            if !group_defs.iter().any(|(_, g)| g.name == *name) {
                problems.push(format!("items are placed in the unknown group {name}"));
            }
        }
        for (group, f) in &self.families {
            if !group_defs.iter().any(|(_, g)| g.name == *group) {
                problems.push(format!("family {} is in the unknown group {group}", f.name));
            }
            if !strings.contains_key(f.name) {
                problems.push(format!("family {} has no name string", f.name));
            }
        }
        let mut toolbars: HashMap<&'static str, Toolbar> = HashMap::new();
        for (_, g) in &group_defs {
            let mut items = self.items.get(g.name).cloned().unwrap_or_default();
            items.sort_by_key(|p| (p.order, p.seq));
            let mut ids: Vec<&'static str> = Vec::new();
            for p in &items {
                if !known(p.id) {
                    problems.push(format!("group {} lists unknown command {}", g.name, p.id));
                }
                if ids.contains(&p.id) {
                    problems.push(format!("group {} lists {} twice", g.name, p.id));
                    continue;
                }
                ids.push(p.id);
            }
            let palette: Vec<&'static str> =
                items.iter().filter(|p| p.palette).map(|p| p.id).collect();
            let families: Vec<Family> = self
                .families
                .iter()
                .filter(|(group, _)| *group == g.name)
                .map(|(_, f)| *f)
                .collect();
            for f in &families {
                let at: Vec<Option<usize>> = f
                    .commands
                    .iter()
                    .map(|c| ids.iter().position(|x| x == c))
                    .collect();
                if at.iter().any(Option::is_none) {
                    problems.push(format!(
                        "family {} has a member that is not in group {}",
                        f.name, g.name
                    ));
                } else if !at.windows(2).all(|w| w[1] == w[0].map(|i| i + 1)) {
                    problems.push(format!(
                        "the members of family {} are not side by side in {}",
                        f.name, g.name
                    ));
                }
            }
            for key in g.large {
                let ok = ids.contains(key) || families.iter().any(|f| f.name == *key);
                if !ok {
                    problems.push(format!("group {} shows unknown item {key} large", g.name));
                }
            }
            for key in g.small {
                let ok = ids.contains(key) || families.iter().any(|f| f.name == *key);
                if !ok {
                    problems.push(format!("group {} shows unknown item {key} small", g.name));
                } else if g.large.contains(key) {
                    problems.push(format!("group {} shows item {key} large and small", g.name));
                }
            }
            if g.small.len() > crate::ribbon::MAX_SMALL {
                problems.push(format!(
                    "group {} shows more than {} small items",
                    g.name,
                    crate::ribbon::MAX_SMALL
                ));
            }
            toolbars.insert(
                g.name,
                Toolbar {
                    name: g.name,
                    commands: leak(ids),
                    families: leak(families),
                    palette: leak(palette),
                },
            );
        }
        let placed = |place: &dyn Fn(Place) -> bool| -> Vec<Toolbar> {
            let mut gs: Vec<&(usize, Group)> =
                group_defs.iter().filter(|(_, g)| place(g.place)).collect();
            gs.sort_by_key(|(seq, g)| (g.order, *seq));
            gs.iter().map(|(_, g)| toolbars[g.name]).collect()
        };

        // Workbenches.
        self.workbenches.sort_by_key(|w| (w.0, w.1));
        let mut workbenches: Vec<Workbench> = Vec::new();
        for (_, _, mut wb) in std::mem::take(&mut self.workbenches) {
            if workbenches.iter().any(|w| w.id == wb.id) {
                problems.push(format!("workbench {} is registered twice", wb.name));
                continue;
            }
            if !strings.contains_key(wb.name) {
                problems.push(format!("workbench {} has no name string", wb.name));
            }
            if let Some(f) = wb.finish {
                if !known(f) {
                    problems.push(format!("workbench {} finishes with unknown {f}", wb.name));
                }
            }
            let groups = placed(&|p| matches!(p, Place::Ribbon(id, _) if id == wb.id));
            // Each tab's groups with their order keys (a shared group sorts
            // among the tab's own by the order it is shared at).
            let mut tabs: Vec<TabGroups> = Vec::new();
            for g in groups {
                let Some(&(seq, def)) = group_defs.iter().find(|(_, d)| d.name == g.name) else {
                    continue;
                };
                let tab = match def.place {
                    Place::Ribbon(_, tab) => tab,
                    _ => "tab_tools",
                };
                let entry = (def.order, seq, g);
                match tabs.iter_mut().find(|t| t.0 == tab) {
                    Some(t) => t.1.push(entry),
                    None => tabs.push((tab, vec![entry])),
                }
            }
            for &(id, tab, group, order, seq) in &self.shared {
                if id != wb.id {
                    continue;
                }
                let Some(&g) = toolbars.get(group) else {
                    problems.push(format!("shared group {group} is not declared"));
                    continue;
                };
                match tabs.iter_mut().find(|t| t.0 == tab) {
                    Some(t) if t.1.iter().any(|e| e.2.name == group) => {
                        problems.push(format!("group {group} is in tab {tab} twice"));
                    }
                    Some(t) => t.1.push((order, seq, g)),
                    None => problems.push(format!("group {group} is shared to unknown tab {tab}")),
                }
            }
            wb.tabs = leak(
                tabs.into_iter()
                    .map(|(name, mut groups)| {
                        groups.sort_by_key(|e| (e.0, e.1));
                        Tab {
                            name,
                            toolbars: leak(groups.into_iter().map(|e| e.2).collect()),
                        }
                    })
                    .collect(),
            );
            workbenches.push(wb);
        }
        for (_, g) in &group_defs {
            if let Place::Ribbon(id, _) = g.place {
                if !workbenches.iter().any(|w| w.id == id) {
                    problems.push(format!("group {} is in an unregistered workbench", g.name));
                }
            }
        }
        let quick = placed(&|p| p == Place::QuickAccess);
        let navigation = placed(&|p| p == Place::Navigation);
        let selection = placed(&|p| p == Place::Selection);
        let no_document = placed(&|p| p == Place::NoDocument);
        let empty = |name| Toolbar::new(name, &[]);
        let quick_access = quick.first().copied().unwrap_or(empty("tb_standard"));
        let view_bar_commands: Vec<&'static str> = navigation
            .iter()
            .flat_map(|g| g.commands.iter().copied())
            .collect();
        let view_bar_commands = leak(view_bar_commands);
        let view_bar = Toolbar {
            name: navigation.first().map_or("tb_view", |g| g.name),
            commands: view_bar_commands,
            families: &[],
            palette: view_bar_commands,
        };
        let no_document = no_document
            .first()
            .copied()
            .unwrap_or(empty("tb_no_document"));
        let common: Vec<Toolbar> = quick
            .iter()
            .chain(navigation.iter())
            .chain(selection.iter())
            .copied()
            .collect();

        // Menus.
        self.menus.sort_by_key(|m| (m.1, m.2));
        let mut menus: [&'static [&'static str]; Menu::COUNT] = [&[]; Menu::COUNT];
        for menu in Menu::ALL {
            let ids: Vec<&'static str> = self
                .menus
                .iter()
                .filter(|m| m.0 == menu)
                .map(|m| m.3)
                .collect();
            for id in &ids {
                if !known(id) {
                    problems.push(format!("menu {menu:?} lists unknown command {id}"));
                }
            }
            menus[menu.index()] = leak(ids);
        }
        self.tree_menu.sort_by_key(|t| (t.0, t.1));
        let tree_menu: Vec<TreeMenuEntry> = self.tree_menu.iter().map(|t| t.2).collect();
        for e in &tree_menu {
            if let TreeMenuEntry::Command(id) = e {
                if !known(id) {
                    problems.push(format!("the tree menu lists unknown command {id}"));
                }
            }
        }

        // Aliases, tool options, mode families.
        for (old, to) in &self.aliases {
            if known(old) {
                problems.push(format!("alias {old} is also a command"));
            }
            if !known(to) {
                problems.push(format!("alias {old} runs unknown command {to}"));
            }
        }
        let all_families: Vec<&'static str> = self.families.iter().map(|f| f.1.name).collect();
        for name in &self.mode_families {
            if !all_families.contains(name) {
                problems.push(format!("mode family {name} is no family"));
            }
        }
        let tool_options: Vec<&'static str> = commands
            .iter()
            .filter(|c| c.tool_option)
            .map(|c| c.id)
            .collect();

        // Shortcut clashes between commands that can be available together.
        let mut taken: Vec<(crate::shortcuts::Shortcut, &CommandInfo)> = Vec::new();
        for c in &commands {
            for s in c
                .shortcut
                .map(crate::shortcuts::parse_list)
                .unwrap_or_default()
            {
                if let Some((_, other)) = taken.iter().find(|(t, o)| {
                    t.clashes(&s)
                        && (o.workbench.is_none()
                            || c.workbench.is_none()
                            || o.workbench == c.workbench)
                }) {
                    problems.push(format!(
                        "the shortcut {s} of {} is already the shortcut of {}",
                        c.id, other.id
                    ));
                }
                taken.push((s, c));
            }
        }

        // Feature hooks.
        let mut features: Vec<FeatureHooks> = Vec::new();
        for h in &self.features {
            if features.iter().any(|f| f.kind == h.kind) {
                problems.push(format!("feature kind {} is registered twice", h.kind));
                continue;
            }
            if let Some(c) = h.command {
                if !known(c) {
                    problems.push(format!("feature kind {} names unknown command {c}", h.kind));
                }
            }
            features.push(*h);
        }

        let settings = self.ordered_settings(&|key| strings.contains_key(key), &mut problems);

        let mut graph_blocks = kangal_loop::Blocks::standard();
        for own in &self.design_graphs {
            (own.blocks)(&mut graph_blocks);
        }
        let design_graphs = self.design_graphs.first().copied();

        let mut all_problems = std::mem::take(&mut self.problems);
        all_problems.extend(problems);
        let large = group_defs
            .iter()
            .filter(|(_, g)| !g.large.is_empty())
            .map(|(_, g)| (g.name, g.large))
            .collect();
        let small = group_defs
            .iter()
            .filter(|(_, g)| !g.small.is_empty())
            .map(|(_, g)| (g.name, g.small))
            .collect();
        Registry {
            modules: self.modules,
            commands: leak(commands),
            command_index,
            aliases: leak(self.aliases),
            tool_options: leak(tool_options),
            workbenches: leak(workbenches),
            quick_access: Box::leak(Box::new(quick_access)),
            navigation: leak(navigation),
            selection: leak(selection),
            view_bar: Box::leak(Box::new(view_bar)),
            no_document: Box::leak(Box::new(no_document)),
            common: leak(common),
            menus,
            tree_menu: leak(tree_menu),
            large,
            small,
            mode_families: leak(self.mode_families),
            strings,
            string_keys,
            help,
            help_index,
            features,
            settings,
            graph_blocks,
            design_graphs,
            macros: self.macros,
            part_costs: self.part_costs,
            standing: self.standing,
            icons: self.icons,
            problems: all_problems,
        }
    }
}

/// Built once at start-up and never freed: the registry lives as long as
/// the program.
fn leak<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

/// Every table, filled by the modules. Read it through [`registry`].
pub struct Registry {
    modules: Vec<&'static str>,
    commands: &'static [CommandInfo],
    command_index: HashMap<&'static str, usize>,
    aliases: &'static [(&'static str, &'static str)],
    tool_options: &'static [&'static str],
    workbenches: &'static [Workbench],
    quick_access: &'static Toolbar,
    navigation: &'static [Toolbar],
    selection: &'static [Toolbar],
    view_bar: &'static Toolbar,
    no_document: &'static Toolbar,
    common: &'static [Toolbar],
    menus: [&'static [&'static str]; Menu::COUNT],
    tree_menu: &'static [TreeMenuEntry],
    large: Vec<(&'static str, &'static [&'static str])>,
    small: Vec<(&'static str, &'static [&'static str])>,
    mode_families: &'static [&'static str],
    strings: HashMap<&'static str, (&'static str, &'static str)>,
    string_keys: Vec<&'static str>,
    help: Vec<&'static ToolHelp>,
    help_index: HashMap<&'static str, usize>,
    features: Vec<FeatureHooks>,
    settings: Vec<&'static crate::options::Row>,
    graph_blocks: kangal_loop::Blocks,
    design_graphs: Option<DesignGraphs>,
    macros: Option<MacroHooks>,
    part_costs: Option<PartCosts>,
    standing: Vec<StandingHooks>,
    icons: Vec<icon::Icon>,
    problems: Vec<String>,
}

impl Registry {
    /// The modules that registered, in order.
    pub fn modules(&self) -> &[&'static str] {
        &self.modules
    }

    /// The blocks a design graph may have.
    pub fn graph_blocks(&self) -> &kangal_loop::Blocks {
        &self.graph_blocks
    }

    /// What runs design graphs, if a crate of the program does.
    pub fn design_graphs(&self) -> Option<&DesignGraphs> {
        self.design_graphs.as_ref()
    }

    /// The language of macros, if a crate of the program has one.
    pub fn macros(&self) -> Option<&MacroHooks> {
        self.macros.as_ref()
    }

    /// Who works out what a part costs, if a crate of the program does.
    pub fn part_costs(&self) -> Option<PartCosts> {
        self.part_costs
    }

    /// The features that draw over the model all the time.
    pub fn standing(&self) -> &[StandingHooks] {
        &self.standing
    }

    /// The icons that are data, in registration order.
    pub fn icons(&self) -> &[icon::Icon] {
        &self.icons
    }

    /// What the checks found; empty for a sound set of modules.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Every command, in order.
    pub fn commands(&self) -> &'static [CommandInfo] {
        self.commands
    }

    pub fn command(&self, id: &str) -> Option<&'static CommandInfo> {
        self.command_index.get(id).map(|&i| &self.commands[i])
    }

    pub fn aliases(&self) -> &'static [(&'static str, &'static str)] {
        self.aliases
    }

    pub fn tool_options(&self) -> &'static [&'static str] {
        self.tool_options
    }

    pub fn workbenches(&self) -> &'static [Workbench] {
        self.workbenches
    }

    pub fn quick_access(&self) -> &'static Toolbar {
        self.quick_access
    }

    pub fn navigation(&self) -> &'static [Toolbar] {
        self.navigation
    }

    pub fn selection(&self) -> &'static [Toolbar] {
        self.selection
    }

    pub fn view_bar(&self) -> &'static Toolbar {
        self.view_bar
    }

    pub fn no_document(&self) -> &'static Toolbar {
        self.no_document
    }

    pub fn common(&self) -> &'static [Toolbar] {
        self.common
    }

    pub fn menu(&self, menu: Menu) -> &'static [&'static str] {
        self.menus[menu.index()]
    }

    pub fn tree_menu(&self) -> &'static [TreeMenuEntry] {
        self.tree_menu
    }

    /// The items group `name` shows large by default, if it names them.
    pub fn large(&self, group: &str) -> Option<&'static [&'static str]> {
        self.large.iter().find(|l| l.0 == group).map(|l| l.1)
    }

    /// The items group `name` shows small by default (none if it names none).
    pub fn small(&self, group: &str) -> &'static [&'static str] {
        self.small
            .iter()
            .find(|l| l.0 == group)
            .map_or(&[], |l| l.1)
    }

    /// Every group that names small items, in declaration order.
    pub fn small_defaults(&self) -> &[(&'static str, &'static [&'static str])] {
        &self.small
    }

    /// Every group that names its large items, in declaration order.
    pub fn large_defaults(&self) -> &[(&'static str, &'static [&'static str])] {
        &self.large
    }

    pub fn mode_families(&self) -> &'static [&'static str] {
        self.mode_families
    }

    /// The English and Turkish text of `key`.
    pub fn text(&self, key: &str) -> Option<(&'static str, &'static str)> {
        self.strings.get(key).copied()
    }

    /// Every string key, in registration order.
    pub fn string_keys(&self) -> &[&'static str] {
        &self.string_keys
    }

    /// Every help entry, in registration order.
    pub fn help(&self) -> &[&'static ToolHelp] {
        &self.help
    }

    pub fn help_entry(&self, id: &str) -> Option<&'static ToolHelp> {
        self.help_index.get(id).map(|&i| self.help[i])
    }

    /// The hooks of feature kind `kind` (`FeatureKind::tag`).
    pub fn feature(&self, kind: &str) -> Option<&FeatureHooks> {
        self.features.iter().find(|f| f.kind == kind)
    }

    pub fn features(&self) -> &[FeatureHooks] {
        &self.features
    }
}

/// The commands the session opens itself, on data instead of by id: the
/// layer that holds the commands says how each is made.
pub struct Openers {
    /// The dialog that edits feature `id`, whose data is `kind`, with its
    /// inputs shown; `None` for a kind without a dialog.
    pub edit_feature: fn(&mut Cx, FeatureId, FeatureKind) -> Option<Box<dyn Command>>,
    /// The definition of a point of the sketch being edited.
    pub edit_point: fn(&Cx, FeatureId, Ref) -> Option<Box<dyn Command>>,
    /// The definition of a constraint of sketch `id`.
    pub edit_constraint: fn(FeatureId, &Sketch, ConstraintId) -> Option<Box<dyn Command>>,
    /// The Import Mesh dialog of a mesh read from a file.
    pub import_mesh: fn(MeshBody) -> Box<dyn Command>,
    /// The wait for the product a new component goes into, for command `id`.
    pub choose_product: fn(&'static str) -> Box<dyn Command>,
}

/// The commands the program comes with: a layer above this crate
/// (`kangal-commands`, ADR-0009).
pub struct BuiltIn {
    /// Its modules, in registration order.
    pub modules: &'static [Module],
    /// Some workbenches were left out of the program when it was built: what
    /// the others expect of them is dropped, not reported (`partial.rs`).
    pub partial: bool,
    pub open: Openers,
}

static BUILT_IN: OnceLock<&'static BuiltIn> = OnceLock::new();
static REGISTRY: OnceLock<Registry> = OnceLock::new();

/// Installs the commands the program comes with: `kangal_commands::install`
/// calls it, once at program start. A second call changes nothing.
pub fn install_built_in(built_in: &'static BuiltIn) {
    BUILT_IN.get_or_init(|| built_in);
    crate::i18n::set_texts(|key| registry().text(key));
}

/// The installed commands. Without them there is no ribbon, no text and
/// nothing to run, so a program that forgot them stops here.
fn built_in() -> &'static BuiltIn {
    BUILT_IN
        .get()
        .copied()
        .unwrap_or_else(|| panic!("{}", crate::i18n::NO_COMMANDS))
}

/// How the session opens a command on data.
pub(crate) fn openers() -> &'static Openers {
    &built_in().open
}

fn build_with(extra: &[Module]) -> Registry {
    let mut modules: Vec<Module> = built_in().modules.to_vec();
    modules.extend_from_slice(extra);
    if built_in().partial {
        let r = Registrar::build_partial(&modules);
        for p in &r.problems {
            log::debug!("small build: {p}");
        }
        return r;
    }
    let r = Registrar::build(&modules);
    if cfg!(debug_assertions) && !r.problems.is_empty() {
        panic!("the registry has problems:\n  {}", r.problems.join("\n  "));
    }
    r
}

/// The registry of the built-in modules (and of those [`install`]ed before).
pub fn registry() -> &'static Registry {
    REGISTRY.get_or_init(|| build_with(&[]))
}

/// Adds `extra` modules after the built-in ones. Must be called before the
/// registry is first read (at start-up); returns false if it was already
/// built, and changes nothing then.
pub fn install(extra: &[Module]) -> bool {
    let mut done = false;
    REGISTRY.get_or_init(|| {
        done = true;
        build_with(extra)
    });
    done
}

#[cfg(test)]
mod tests {
    /// The tests of this crate install no commands, as a program that
    /// forgot to.
    #[test]
    #[should_panic(expected = "call `kangal_commands::install()` once at program start")]
    fn a_registry_without_commands_stops_with_what_to_call() {
        super::registry();
    }
}
