// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `plugins`: puts the commands of every plugin that can be used into
//! the program, off or on; one that is off says so when it is started.
//! Every key begins with the id of its plugin, so none can take the place
//! of a command or text of the program.

use crate::command::{create, Ready, BY_HAND, OTHER_VERSION, PROBLEM, SAYS};
use crate::describe::text_of;
use crate::keep;
use crate::loaded::usable;
use crate::manifest::{Bench, Command, Manifest};
use crate::rows::Described;
use kangal_core::help::{en, Dev, Text, ToolHelp};
use kangal_core::plugin_result::PluginResult;
use kangal_core::plugin_script::{Here, ProgramCall, ERR_BY_HAND, GENERATE_TAB, REPLACE_ROW};
use kangal_core::registry::{Cmd, Group, Menu, Module, Place, Registrar};
use kangal_core::workbench::WorkbenchId;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub(crate) const MODULE: Module = Module {
    name: "plugins",
    register,
};

/// After the commands of the program.
const ORDER: u32 = 900_000;
const TAB: &str = "tab_plugins";

static COMMANDS: OnceLock<BTreeMap<&'static str, Ready>> = OnceLock::new();

pub(crate) fn command(id: &str) -> Option<&'static Ready> {
    COMMANDS.get()?.get(id)
}

/// The command that made `result`, in the version that is here.
pub(crate) fn command_of(result: &PluginResult) -> Option<&'static Ready> {
    let mut all = COMMANDS.get()?.values();
    all.find(|c| c.plugin.id == result.plugin && c.what.id == result.command)
}

/// Is the plugin that made `result` here, on and of the same version?
pub(crate) fn here(result: &PluginResult) -> Here {
    match command_of(result) {
        None => Here::Missing,
        Some(c) if !crate::is_on(&c.plugin.id) => Here::Off,
        Some(c) if c.plugin.version != result.version => Here::Other(c.plugin.version.clone()),
        Some(_) => Here::Ready,
    }
}

type Row = (&'static str, &'static str, &'static str);

const TEXT: &[Row] = &[
    (TAB, "Plugins", ""),
    (GENERATE_TAB, "Generate", ""),
    ("prompt_plugin", "Give the values and press OK", ""),
    (OTHER_VERSION, "Version", ""),
    (PROBLEM, "Does not work", ""),
    (SAYS, "Result", ""),
    (BY_HAND, "Changed by hand", ""),
    (
        "plugin_by_hand",
        "{}: no longer as the plugin made it. OK makes it anew",
        "",
    ),
    (REPLACE_ROW, "Replace the changes made by hand", ""),
    (
        ERR_BY_HAND,
        "Check 'Replace the changes made by hand' first; to keep them, Cancel and choose Release from the Plugin or Edit This Feature Alone",
        "",
    ),
    (
        "err_plugin_values",
        "The plugin cannot work with these values",
        "",
    ),
    (
        "plugin_other_version",
        "Made with {}; OK makes it anew with {}",
        "",
    ),
    (
        "err_plugin_off",
        "The plugin of this command is off: turn it on in Tools > Plugins",
        "",
    ),
];

fn register(r: &mut Registrar) {
    r.strings(TEXT);
    r.strings(crate::computing::TEXT);
    let shown = crate::computing::TABLES.iter().map(|k| (k, "Table"));
    let shown = shown.chain(crate::computing::CHARTS.iter().map(|k| (k, "Chart")));
    let shown: Vec<Row> = shown
        .flat_map(|(k, name)| [(k[0], name, ""), (k[1], name, "")])
        .collect();
    r.strings(Box::leak(shown.into_boxed_slice()));
    let ready = COMMANDS.get_or_init(prepare);
    let mut texts: Vec<Row> = Vec::new();
    let mut help = Vec::new();
    let mut groups: Vec<&'static str> = Vec::new();
    for (order, c) in ready.values().enumerate() {
        let order = ORDER + order as u32;
        let command = Cmd::new(c.id).described(create).order(order);
        r.command(match c.what.computes {
            true => command.in_every_document(),
            false => command,
        });
        r.menu(Menu::Tools, order, c.id);
        r.icons(&[(c.id, crate::icon::strokes(&c.what.icon))]);
        texts.push((c.id, keep(&c.what.name), ""));
        texts.extend(c.rows.iter().flat_map(Described::texts));
        help.push(help_of(c));
        if let Some(bench) = c.what.workbench {
            // Generators have a tab of their own, there while one is on.
            let (tab, own) = match c.program {
                Some(_) => (GENERATE_TAB, "generator"),
                None => (TAB, "plugin"),
            };
            let name = keep(format!("tb_{own}_{}__{bench:?}", c.plugin.id));
            if !groups.contains(&name) {
                groups.push(name);
                texts.push((name, keep(c.plugin.name.to_uppercase()), ""));
                r.group(Group {
                    name,
                    place: Place::Ribbon(workbench(bench), tab),
                    order,
                    large: &[],
                    small: &[],
                });
            }
            r.item(name, order, c.id);
        }
    }
    r.strings(Box::leak(texts.into_boxed_slice()));
    r.help(Box::leak(help.into_boxed_slice()));
}

fn prepare() -> BTreeMap<&'static str, Ready> {
    let mut out = BTreeMap::new();
    for (plugin, found) in usable() {
        let files = &found.files;
        for what in &plugin.commands {
            let program = (!what.program.is_empty()).then(|| ProgramCall {
                line: what.program.clone(),
                folder: found.place.clone(),
            });
            let script = match (&program, text_of(files, &what.script)) {
                (Some(_), _) => "",
                (None, Ok(script)) => script,
                (None, Err(_)) => continue,
            };
            let id = keep(plugin.command_id(&what.id));
            let shared = crate::describe::shared(plugin, files).unwrap_or_default();
            let table = |t: &String| Some((t.clone(), files.get(t)?.clone()));
            let rows: Vec<Described> = (what.rows.iter())
                .map(|row| Described::new(id, row, files))
                .collect();
            let ready = Ready {
                id,
                plugin,
                what,
                script,
                program,
                shared: (shared.iter())
                    .map(|(n, t)| ((*n).to_owned(), (*t).to_owned()))
                    .collect(),
                tables: plugin.tables.iter().filter_map(table).collect(),
                rows,
            };
            out.insert(id, ready);
        }
    }
    out
}

fn workbench(bench: Bench) -> WorkbenchId {
    match bench {
        Bench::PartDesign => WorkbenchId::PartDesign,
        Bench::Sketcher => WorkbenchId::Sketcher,
        Bench::Assembly => WorkbenchId::Assembly,
        Bench::Drafting => WorkbenchId::Drafting,
        Bench::Analysis => WorkbenchId::Analysis,
    }
}

fn help_of(c: &Ready) -> ToolHelp {
    let Command { help, steps, .. } = c.what;
    let Manifest { name, version, .. } = c.plugin;
    let list = |texts: Vec<Text>| -> &'static [Text] { Box::leak(texts.into_boxed_slice()) };
    ToolHelp {
        id: c.id,
        summary: en(keep(help)),
        when: en(keep(format!("Comes with the plugin {name} {version}."))),
        steps: list(steps.iter().map(|s| en(keep(s))).collect()),
        inputs: list((c.rows.iter()).map(|d| en(keep(&d.row.label))).collect()),
        creates: en(match c.what.computes {
            true => "Numbers, tables and charts in its window. The part keeps them if you want, and the results as parameters.",
            false => "What the plugin does, as one undo step.",
        }),
        shortcuts: en(""),
        tips: en(match c.program {
            Some(_) => "A generator works beside the program: go on meanwhile, or stop it. When it fails, the document is as it was before.",
            None => "When the plugin fails, the document is as it was before.",
        }),
        dev: Dev {
            code: "kangal_plugin::command::Dialog -> Cx::script -> kangal_macro::Run::of_plugin",
            files: &[
                "crates/kangal-plugin/src/command.rs",
                "crates/kangal-plugin/src/computing.rs",
            ],
            events: "run, set_field, pick, ok",
            data: "none of its own",
            kernel: "",
            tests: &[],
            notes: &[
                "docs/design/plugins.md",
                "docs/design/plugin-computations.md",
                "docs/design/generators.md",
            ],
        },
    }
}
