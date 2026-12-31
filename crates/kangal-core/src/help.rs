// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool library: one entry for every command, telling the user how to
//! operate it and developers how it is built. The GUI shows it, the MCP server
//! returns it (`get_tool_help`) and `docs/TOOLS.md` is generated from it, so
//! all three say the same thing.
//!
//! The entries are with the commands (`kangal-cmd-*`, `src/help/*.rs`), in
//! tables their modules register (`Registrar::help`); this file says what an
//! entry is and how the library is listed, searched and written out.

use crate::i18n::{tr, Lang};
use crate::workbench::{commands, navigation, quick_access, ribbon_end, workbenches, Toolbar};

/// A text in English and, optionally for now, Turkish (an empty `tr` falls
/// back to English). Empty when the entry has nothing to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text {
    pub en: &'static str,
    pub tr: &'static str,
}

impl Text {
    pub fn get(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => self.en,
            Lang::Tr if self.tr.is_empty() => self.en,
            Lang::Tr => self.tr,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.en.is_empty()
    }
}

/// Shorthand for the tables (English and Turkish; existing entries).
pub const fn t(en: &'static str, tr: &'static str) -> Text {
    Text { en, tr }
}

/// English only: new entries are written in English for now.
pub const fn en(en: &'static str) -> Text {
    Text { en, tr: "" }
}

/// Nothing to say.
pub const NONE: Text = t("", "");

/// How a tool is defined in code (English only).
#[derive(Clone, Copy, Debug)]
pub struct Dev {
    /// The Rust type or `Session` path that implements it.
    pub code: &'static str,
    /// Source files, relative to the repository root.
    pub files: &'static [&'static str],
    /// The `Session` events it consumes.
    pub events: &'static str,
    /// The document or sketch data it creates or changes (`FeatureKind`,
    /// `Curve2` / `SketchEntity`, `ConstraintKind`, session settings).
    pub data: &'static str,
    /// The kernel operation behind it, if any.
    pub kernel: &'static str,
    /// Tests: `path/to/file.rs::test_name`.
    pub tests: &'static [&'static str],
    /// Design notes, relative to the repository root.
    pub notes: &'static [&'static str],
}

/// One entry of the library.
#[derive(Clone, Copy, Debug)]
pub struct ToolHelp {
    /// The command id (`workbench::commands`).
    pub id: &'static str,
    /// What it does, in one line.
    pub summary: Text,
    /// When to use it.
    pub when: Text,
    /// How to operate it, step by step (both flows where they exist).
    pub steps: &'static [Text],
    /// Its options, value fields and dialog fields.
    pub inputs: &'static [Text],
    /// What it creates or changes: features, elements, constraints.
    pub creates: Text,
    /// Keys, double-click, drag, Esc.
    pub shortcuts: Text,
    /// Tips and limits.
    pub tips: Text,
    pub dev: Dev,
}

/// Double-clicking a creation tool's button (shared wording).
pub const STICKY: Text = t(
    "Double-click the button: the tool starts again after each shape until Esc or another command. Esc ends it. Typing a number goes into the first value field.",
    "Düğmeye çift tıklayın: araç her şekilden sonra yeniden başlar, Esc'e veya başka bir komuta kadar. Esc bitirir. Bir sayı yazmak ilk değer alanına gider.",
);

/// Every entry, in registration order (each module registers the table of
/// its commands).
pub fn entries() -> impl Iterator<Item = &'static ToolHelp> {
    crate::registry::registry().help().iter().copied()
}

/// The entry of command `id`.
pub fn entry(id: &str) -> Option<&'static ToolHelp> {
    crate::registry::registry().help_entry(id)
}

/// A heading of the library's list and the commands under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// i18n keys of the heading, outermost first (workbench, group).
    pub title: Vec<&'static str>,
    pub ids: Vec<&'static str>,
}

impl Section {
    /// The heading as shown: `Sketcher › CREATE`.
    pub fn heading(&self, lang: Lang) -> String {
        self.title
            .iter()
            .map(|k| tr(lang, k))
            .collect::<Vec<_>>()
            .join(" › ")
    }
}

/// The library's list: every command once, under the first place the window
/// shows it (the ribbon groups of each workbench, the selection groups, the
/// navigation bar, quick access), and the rest under "Menus".
pub fn sections() -> Vec<Section> {
    let mut seen: Vec<&'static str> = Vec::new();
    let mut out = Vec::new();
    let mut add = |title: Vec<&'static str>, group: &Toolbar| {
        let ids: Vec<_> = group
            .commands
            .iter()
            .copied()
            .filter(|id| !seen.contains(id))
            .collect();
        seen.extend(&ids);
        // The group's single commands under the group, each family under
        // its own heading (group › family).
        let single: Vec<_> = ids
            .iter()
            .copied()
            .filter(|id| !group.families.iter().any(|f| f.commands.contains(id)))
            .collect();
        if !single.is_empty() {
            out.push(Section {
                title: title.clone(),
                ids: single,
            });
        }
        for f in group.families {
            let members: Vec<_> = ids
                .iter()
                .copied()
                .filter(|id| f.commands.contains(id))
                .collect();
            if !members.is_empty() {
                let mut title = title.clone();
                title.push(f.name);
                out.push(Section {
                    title,
                    ids: members,
                });
            }
        }
    };
    for wb in workbenches() {
        for group in wb.groups() {
            add(vec![wb.name, group.name], &group);
        }
    }
    for group in ribbon_end() {
        add(vec!["help_every_workbench", group.name], group);
    }
    for group in navigation() {
        add(vec!["help_navigation_bar", group.name], group);
    }
    add(vec!["help_quick_access"], quick_access());
    let rest: Vec<_> = commands()
        .iter()
        .map(|c| c.id)
        .filter(|id| !seen.contains(id))
        .collect();
    if !rest.is_empty() {
        out.push(Section {
            title: vec!["help_menus"],
            ids: rest,
        });
    }
    out
}

/// Does `query` find command `id`? Matches the name in every language, the
/// id and the summary, ignoring case; an empty query finds everything.
pub fn matches(id: &str, query: &str) -> bool {
    let query = fold(query.trim());
    if query.is_empty() {
        return true;
    }
    let summary = entry(id).map(|e| e.summary);
    [Lang::En, Lang::Tr]
        .iter()
        .flat_map(|&lang| [tr(lang, id), summary.map_or("", |s| s.get(lang))])
        .chain([id])
        .any(|text| fold(text).contains(&query))
}

/// Lower case with the Turkish dotted and dotless i made one letter, so
/// "ALTIGEN" finds "Altıgen" and "izometrik" finds "İzometrik".
fn fold(text: &str) -> String {
    text.to_lowercase().replace('ı', "i").replace('\u{307}', "")
}

/// The library as Markdown (English): `docs/TOOLS.md`.
pub fn markdown() -> String {
    let lang = Lang::En;
    let mut md = String::new();
    md.push_str(
        "# Tool Reference\n\n\
         Generated from the tool library (`crates/kangal-cmd-*/src/help/*.rs`) by the \
         test `help::tests::tools_md_is_up_to_date`; do not edit by hand. After changing the \
         library run `UPDATE_TOOLS_MD=1 cargo test -p kangal-commands tools_md`. In the program press \
         **F2** over a tool (or ? > Tool Library) for the same text; \
         agents use the MCP tool `get_tool_help`.\n",
    );
    for section in sections() {
        md.push_str(&format!("\n## {}\n", section.heading(lang)));
        for id in &section.ids {
            let Some(e) = entry(id) else { continue };
            md.push_str(&format!("\n### {} (`{}`)\n\n", tr(lang, id), id));
            md.push_str(&format!("{}\n", e.summary.en));
            let para = |md: &mut String, title: &str, text: Text| {
                if !text.is_empty() {
                    md.push_str(&format!("\n**{title}.** {}\n", text.en));
                }
            };
            para(&mut md, "When", e.when);
            if !e.steps.is_empty() {
                md.push_str("\n**How to use.**\n\n");
                for (i, s) in e.steps.iter().enumerate() {
                    md.push_str(&format!("{}. {}\n", i + 1, s.en));
                }
            }
            if !e.inputs.is_empty() {
                md.push_str("\n**Options and values.**\n\n");
                for s in e.inputs {
                    md.push_str(&format!("- {}\n", s.en));
                }
            }
            para(&mut md, "Creates", e.creates);
            para(&mut md, "Shortcuts", e.shortcuts);
            para(&mut md, "Tips and limits", e.tips);
            md.push_str("\n<details><summary>For developers</summary>\n\n");
            for line in dev_lines(&e.dev) {
                md.push_str(&format!("- {line}\n"));
            }
            md.push_str("\n</details>\n");
        }
    }
    md
}

/// The developer part as `Label: value` lines (the GUI and Markdown use them).
pub fn dev_lines(d: &Dev) -> Vec<String> {
    let list = |v: &[&str]| {
        v.iter()
            .map(|s| format!("`{s}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut out = vec![format!("Code: {}", d.code)];
    let mut push = |label: &str, value: String| {
        if !value.is_empty() {
            out.push(format!("{label}: {value}"));
        }
    };
    push("Files", list(d.files));
    push("Session events", d.events.to_owned());
    push("Data", d.data.to_owned());
    push("Kernel", d.kernel.to_owned());
    push("Tests", list(d.tests));
    push("Design notes", list(d.notes));
    out
}
