// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool search: finds a tool of the program by what the user types.
//!
//! The search runs over the command table, the ribbon tables and the tool
//! library, so it finds every tool, also one the Tools menu hides from the
//! ribbon. Front ends (the status bar box, MCP `list_commands`) only draw the
//! rows; ranking and the reason a tool cannot run are decided here.

use crate::help;
use crate::i18n::{tr, Lang};
use crate::session::Session;
use crate::workbench::{
    aliases, command_info, commands, family, family_of, file_commands, mode_families, mode_family,
    tool_options, tools_menu_commands, workbench, Toolbar, WorkbenchId,
};

/// Words people use for a tool that the tool's own name does not contain:
/// (word, command id). A query word that starts a synonym finds the tool.
pub const SYNONYMS: &[(&str, &str)] = &[
    ("extrude", "pad"),
    ("boss", "pad"),
    ("add", "pad"),
    ("cut", "pocket"),
    ("hole", "pocket"),
    ("revolve", "shaft"),
    ("lathe", "shaft"),
    ("turn", "shaft"),
    ("round", "corner"),
    ("fillet", "corner"),
    ("bevel", "chamfer"),
    ("finish", "exit_sketch"),
    ("box", "rectangle"),
    // "3 point" is "Three Point ...": the digit form finds the modes.
    ("3pt", "circle_3pt"),
    ("3pt", "arc_3pt"),
    ("3pt", "arc_3pt_limits"),
    ("square", "rectangle"),
    ("distance", "measure_between"),
    ("ruler", "measure_between"),
    ("copy", "translate"),
    ("move", "translate"),
    ("reflect", "mirror"),
    ("split", "break"),
    ("zoom", "fit_all"),
    ("remove", "delete"),
    ("hexagon", "polygon"),
    ("pentagon", "polygon"),
    ("octagon", "polygon"),
    ("round", "edge_fillet"),
    ("blend", "edge_fillet"),
    ("radius", "edge_fillet"),
];

/// One row of the result list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolHit {
    /// The command id.
    pub id: &'static str,
    /// Shown as a large button of its group: `Some(pinned)` for a command in
    /// a group of the current workbench that has pins (the pin toggle of the
    /// row, the same state as the group menu's boxes), `None` otherwise.
    pub pin: Option<bool>,
    pub name: String,
    /// Where it lives: `Workbench > group > family`.
    pub location: String,
    /// Whether it can start now.
    pub enabled: bool,
    /// When it cannot start: why, in words.
    pub reason: Option<String>,
    /// Its shortcut(s) now ("Ctrl+Z"), the user's bindings included.
    pub shortcut: Option<String>,
}

#[doc(hidden)]
pub fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Score of a word found only in the library summary (the weakest match).
const SUMMARY_SCORE: u32 = 40;

/// How well query word `w` (lower case) matches command `id`; 0 = not at all.
fn word_score(lang: Lang, id: &str, name: &str, w: &str) -> u32 {
    let name = name.to_lowercase();
    if name == w {
        return 110;
    }
    if name.starts_with(w) {
        return 100;
    }
    if words(&name).iter().any(|x| x.starts_with(w)) {
        return 80;
    }
    if SYNONYMS.iter().any(|(s, c)| *c == id && s.starts_with(w)) {
        return 70;
    }
    if let Some(f) = family_of(id) {
        if words(tr(lang, f.name)).iter().any(|x| x.starts_with(w)) {
            return 60;
        }
    }
    if let Some(e) = help::entry(id) {
        if words(e.summary.get(lang)).iter().any(|x| x.starts_with(w)) {
            return SUMMARY_SCORE;
        }
    }
    0
}

/// The name of the workbench `wb` where the command `id` stands: that of the
/// row in the workbench menu whose tab holds it. So a tool is told to be
/// where the menu leads, and not in the part workbench behind the row.
fn row_name(wb: WorkbenchId, id: &str) -> &'static str {
    let holds = |tab: &str| {
        let tab = workbench(wb).tabs.iter().find(|t| t.name == tab);
        tab.is_some_and(|t| t.toolbars.iter().any(|g| g.commands.contains(&id)))
    };
    let mut rows = crate::start_rows::start_entries().filter(|e| e.workbench == wb);
    let row = rows.find(|e| e.tab.is_some_and(holds));
    row.map_or(workbench(wb).name, |e| e.name)
}

pub(crate) fn location(s: &Session, id: &str) -> String {
    let lang = s.lang;
    let Some(info) = command_info(id) else {
        return String::new();
    };
    let mut parts: Vec<String> = vec![match info.workbench {
        Some(w) => tr(lang, row_name(w, id)).to_owned(),
        None => tr(lang, "help_every_workbench").to_owned(),
    }];
    if file_commands().contains(&id) {
        parts.push(tr(lang, "menu_file").to_owned());
    } else if tools_menu_commands().contains(&id) {
        parts.push(tr(lang, "menu_tools").to_owned());
    } else if let Some(g) = crate::ribbon::group_of(id) {
        parts.push(tr(lang, g.name).to_owned());
    }
    // A mode family is the tool itself (the row's name), not a place.
    if let Some(f) = family_of(id).filter(|f| !mode_families().contains(&f.name)) {
        parts.push(tr(lang, f.name).to_owned());
    }
    parts.join(" \u{203A} ")
}

/// Where a command sits among the toolbars of the current workbench: the
/// toolbar, the key of its item (the command or its family), whether the
/// toolbar is shown and whether the item is a button of it (large or small).
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub group: Toolbar,
    pub key: &'static str,
    pub shown: bool,
    pub pinned: bool,
}

/// The place of `id` among the toolbars of the current workbench.
pub fn place_of(s: &Session, id: &str) -> Option<Place> {
    let wb = s.cx.workbench;
    s.ribbon
        .layout()
        .toolbars(wb)
        .into_iter()
        .find_map(|group| {
            let key = group.item_of(id)?.key();
            Some(Place {
                key,
                shown: s.ribbon.group_shown(wb, &group),
                pinned: s.ribbon.on_ribbon(&group, key),
                group,
            })
        })
}

/// The pin state of a search row: `None` where there is nothing to pin (a
/// palette's toggle, a tool of another workbench, a menu command).
#[doc(hidden)]
pub fn pin_state(s: &Session, id: &str) -> Option<bool> {
    place_of(s, id)
        .filter(|p| p.group.palette.is_empty())
        .map(|p| p.pinned)
}

impl Session {
    /// The pin toggle of a tool search row: gives command `id` a button of
    /// its group (large while there is room, else small), or leaves it in
    /// the group's menu only. A group whose large and small buttons are all
    /// in use refuses and says so (`ribbon_limit`). False when nothing
    /// changed.
    pub fn toggle_search_pin(&mut self, id: &str) -> bool {
        let Some(p) = place_of(self, id).filter(|p| p.group.palette.is_empty()) else {
            return false;
        };
        self.set_ribbon_pin(&p.group, p.key, !p.pinned)
    }

    /// Runs `id` chosen in the tool search. When it has no button in sight
    /// (its toolbar is hidden, or it is only in its group's menu) the status
    /// line says where it is. Returns the toolbar that holds it, for the
    /// window to flash (or to report as being in an overflow menu).
    pub fn run_found(&mut self, id: &str) -> Option<&'static str> {
        let place = place_of(self, id);
        self.run(id);
        let p = place?;
        let lang = self.lang;
        let fill = |key: &str| {
            tr(lang, key).replacen("{}", tr(lang, id), 1).replacen(
                "{}",
                &self.bar_title(p.group.name),
                1,
            )
        };
        if !p.shown {
            self.status_text = Some(fill("search_found_hidden"));
        } else if !p.pinned {
            self.status_text = Some(fill("search_found_menu"));
        }
        Some(p.group.name)
    }

    /// The window found the toolbar of `id` in an overflow menu: the status
    /// line says so.
    pub fn note_found_in_overflow(&mut self, id: &str, group: &'static str) {
        let lang = self.lang;
        self.status_text = Some(
            tr(lang, "search_found_overflow")
                .replacen("{}", tr(lang, id), 1)
                .replacen("{}", &self.bar_title(group), 1),
        );
    }
}

/// Why `id` cannot start now, in words; `None` when it can.
pub fn unavailable_reason(s: &Session, id: &str) -> Option<String> {
    if s.enabled(id) {
        return None;
    }
    let lang = s.lang;
    let key = match command_info(id) {
        None => "search_why_unknown",
        Some(info) if info.workbench.is_some_and(|w| w != s.cx.workbench) => {
            let w: WorkbenchId = info.workbench.unwrap_or(s.cx.workbench);
            return Some(
                tr(lang, "search_why_workbench").replace("{}", tr(lang, workbench(w).name)),
            );
        }
        Some(_) if crate::interface::run::is_interface_command(id) => {
            Session::interface_reason(id).unwrap_or("search_why_selection")
        }
        Some(_) if tool_options().contains(&id) => "search_why_option",
        Some(_) => match id {
            "undo" => "search_why_undo",
            "redo" => "search_why_redo",
            "update_diagnosis" | "mend_picks" => "search_why_no_failures",
            "update" => "search_why_up_to_date",
            "artisan_leave" | "fit_graph" => crate::artisan_workbench::NO_GRAPH,
            _ => "search_why_selection",
        },
    };
    Some(tr(lang, key).to_owned())
}

/// The tools matching `query`, best first. Every word of the query must match
/// (name prefix, then words of the name, synonyms, the family's name, words of
/// the library summary); an empty query matches nothing.
pub fn search(s: &Session, query: &str) -> Vec<ToolHit> {
    if let Some(rest) = command_line_text(query) {
        return command_line_hits(s, rest);
    }
    let lang = s.lang;
    let q: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if q.is_empty() {
        return Vec::new();
    }
    // (score, table order, command to run, shown name)
    let mut scored: Vec<(u32, usize, &'static str, &str)> = Vec::new();
    // Mode families (Rectangles, Circles, ...) are one tool: one row each, the
    // modes' names count as synonyms of it. (family, best mode score, order, mode)
    let mut family_best: Vec<(&'static str, u32, usize, &'static str)> = Vec::new();
    for (order, c) in commands().iter().enumerate() {
        // Profile's segment types are rows of its settings window, not tools
        // (their ids stay for agents).
        if tool_options().contains(&c.id) {
            continue;
        }
        // A macro is found by the name the user gave it, an empty slot not.
        let slot = crate::interface::macros::slot_of(c.id).is_some();
        if slot && s.interface().macro_of(c.id).is_none() {
            continue;
        }
        let name = s.command_name(c.id);
        let worst = q
            .iter()
            .map(|w| word_score(lang, c.id, name, w))
            .min()
            .unwrap_or(0);
        if worst == 0 {
            continue;
        }
        // A whole-query prefix of the name outranks scattered word hits.
        let bonus = if name.to_lowercase().starts_with(&q.join(" ")) {
            5
        } else {
            0
        };
        let score = worst + bonus;
        match mode_family(c.id) {
            None => scored.push((score, order, c.id, name)),
            Some(f) => {
                // The current mode wins a tie, then table order.
                let current = s.ribbon.current(f) == c.id;
                match family_best.iter_mut().find(|e| e.0 == f.name) {
                    Some(e) if score > e.1 || (score == e.1 && current) => {
                        *e = (f.name, score, order, c.id)
                    }
                    Some(_) => {}
                    None => family_best.push((f.name, score, order, c.id)),
                }
            }
        }
    }
    for (fname, mode_score, order, mode) in family_best {
        let Some(f) = family(fname) else { continue };
        let fname_text = tr(lang, fname);
        let by_name = q
            .iter()
            .map(|w| word_score(lang, "", fname_text, w))
            .min()
            .unwrap_or(0);
        let by_name = if by_name > 0 && fname_text.to_lowercase().starts_with(&q.join(" ")) {
            by_name + 5
        } else {
            by_name
        };
        // A mode whose own name matches better than the family's is started
        // directly; otherwise the family's current mode, like its button.
        let id = if mode_score > by_name {
            mode
        } else {
            s.ribbon.current(f)
        };
        scored.push((mode_score.max(by_name), order, id, fname_text));
    }
    // A tool found only by a word of its description is noise next to tools
    // found by name, synonym or family: it shows only when nothing better does.
    if scored.iter().any(|e| e.0 >= SUMMARY_SCORE + 20) {
        scored.retain(|e| e.0 > SUMMARY_SCORE + 5);
    }
    // Tools that can start now come first: Enter runs the top row, and a
    // Sketcher tool of the same name as a Part Design one is of no use outside
    // the Sketcher. For the same reason the blocks of a graph ("Round" for a
    // number) come after the tools until a graph is at hand, and before them
    // then.
    let in_graph = s.in_artisan() || s.graph_in_edit().is_some();
    let at_hand = |id: &str| {
        let block = crate::artisan_blocks::of_command(id).is_some();
        (s.enabled(id), block == in_graph)
    };
    let mut scored: Vec<_> = scored
        .into_iter()
        .map(|(score, order, id, name)| (at_hand(id), score, order, id, name))
        .collect();
    scored.sort_by(|a, b| {
        let len = |n: &str| n.chars().count();
        b.0.cmp(&a.0)
            .then(b.1.cmp(&a.1))
            .then(len(a.4).cmp(&len(b.4)))
            .then(a.2.cmp(&b.2))
    });
    scored
        .into_iter()
        .map(|((enabled, _), _, _, id, name)| ToolHit {
            id,
            pin: pin_state(s, id),
            name: name.to_owned(),
            location: location(s, id),
            enabled,
            reason: unavailable_reason(s, id),
            shortcut: s.shortcut_label(id),
        })
        .collect()
}

/// The text after the `c:` of a command line (Power Input form), or `None`
/// when `query` is an ordinary search.
pub fn command_line_text(query: &str) -> Option<&str> {
    let q = query.trim_start();
    let head = q.get(..2)?;
    head.eq_ignore_ascii_case("c:").then(|| q[2..].trim())
}

/// Lower case, with spaces, hyphens and underscores all one separator.
fn normalized(text: &str) -> String {
    text.to_lowercase()
        .split([' ', '_', '-'])
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

/// The names a command line accepts for `id`: its id and its name in English
/// and in the session language.
fn command_line_names(s: &Session, id: &str) -> [String; 3] {
    [
        normalized(id),
        normalized(tr(Lang::En, id)),
        normalized(tr(s.lang, id)),
    ]
}

/// The command a command line names: the rest of a `c:` line equals a command
/// id, an old id (`workbench::aliases`) or a name (case-insensitive, spaces and
/// underscores equivalent). A mode's name is its own command; the name of a
/// mode family starts the mode its button would, as the search does.
pub fn command_line_target(s: &Session, text: &str) -> Option<&'static str> {
    let want = normalized(command_line_text(text).unwrap_or(text));
    if want.is_empty() {
        return None;
    }
    if let Some((_, id)) = aliases().iter().find(|a| normalized(a.0) == want) {
        return Some(id);
    }
    if let Some(c) = commands()
        .iter()
        .find(|c| command_line_names(s, c.id).contains(&want))
    {
        return Some(c.id);
    }
    mode_families()
        .iter()
        .filter_map(|n| family(n))
        .find(|f| {
            normalized(tr(Lang::En, f.name)) == want || normalized(tr(s.lang, f.name)) == want
        })
        .map(|f| s.ribbon.current(f))
}

/// While typing a command line: the commands whose id or name starts with the
/// text (no synonyms, no descriptions), table order.
fn command_line_hits(s: &Session, rest: &str) -> Vec<ToolHit> {
    let want = normalized(rest);
    commands()
        .iter()
        .filter(|c| !want.is_empty() || !tool_options().contains(&c.id))
        .filter(|c| {
            command_line_names(s, c.id)
                .iter()
                .any(|n| n.starts_with(&want))
        })
        .map(|c| ToolHit {
            id: c.id,
            pin: pin_state(s, c.id),
            name: tr(s.lang, c.id).to_owned(),
            location: location(s, c.id),
            enabled: s.enabled(c.id),
            reason: unavailable_reason(s, c.id),
            shortcut: s.shortcut_label(c.id),
        })
        .collect()
}

/// What running a command line did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandLineResult {
    /// The command started.
    Started(&'static str),
    /// No command has that id or name.
    Unknown,
    /// The command exists but cannot start now; why, in words.
    Unavailable(&'static str, String),
}

impl Session {
    /// Runs a command line `c:command name` (see [`command_line_target`]).
    pub fn run_command_line(&mut self, text: &str) -> CommandLineResult {
        let Some(id) = command_line_target(self, text) else {
            return CommandLineResult::Unknown;
        };
        if self.run(id) {
            return CommandLineResult::Started(id);
        }
        let why = unavailable_reason(self, id)
            .unwrap_or_else(|| tr(self.lang, "search_why_unknown").to_owned());
        CommandLineResult::Unavailable(id, why)
    }

    /// Tool search: the tools matching `query`, best first (see [`search`]).
    pub fn search_tools(&self, query: &str) -> Vec<ToolHit> {
        search(self, query)
    }
}
