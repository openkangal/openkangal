// SPDX-License-Identifier: AGPL-3.0-or-later
//! `plugin.json`: what a plugin is called, adds and may do
//! (docs/guide/plugins.md). A field this program does not know is a mistake,
//! not something to pass over: the plugin would do less than it says.

use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// The name of the file.
pub const FILE: &str = "plugin.json";

/// The version of the description, its first entry.
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(rename = "openkangal_plugin")]
    pub version_of_description: u32,
    /// Small letters, digits and `_`.
    pub id: String,
    pub name: String,
    pub version: String,
    /// The program version it was written for, or a later one.
    #[serde(default)]
    pub needs: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub may: Vec<May>,
    #[serde(default)]
    pub commands: Vec<Command>,
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// Files of functions every script of the plugin may call.
    #[serde(default)]
    pub shared: Vec<String>,
    /// Comma separated texts its scripts and rows read.
    #[serde(default)]
    pub tables: Vec<String>,
    /// Material libraries, as the material window writes them.
    #[serde(default)]
    pub materials: Vec<String>,
}

/// What a plugin may do beyond reading the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum May {
    ChangeDocument,
    SaveFiles,
    /// Start the programs its commands name (generators).
    RunProgram,
}

impl May {
    pub fn key(self) -> &'static str {
        match self {
            May::ChangeDocument => "change_document",
            May::SaveFiles => "save_files",
            May::RunProgram => "run_program",
        }
    }

    /// The text key of what it means, in plain words.
    pub fn text(self) -> &'static str {
        match self {
            May::ChangeDocument => "pw_may_change_document",
            May::SaveFiles => "pw_may_save_files",
            May::RunProgram => "pw_may_run_program",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub id: String,
    pub name: String,
    pub help: String,
    /// How to use it, step by step.
    #[serde(default)]
    pub steps: Vec<String>,
    #[serde(default)]
    pub icon: Vec<crate::icon::Mark>,
    /// Its place in the ribbon; without one it is in the Tools menu only.
    #[serde(default)]
    pub workbench: Option<Bench>,
    #[serde(default)]
    pub script: String,
    /// It computes and makes no feature: what it shows can be kept in the
    /// part, and a value of its rows can be varied.
    #[serde(default)]
    pub computes: bool,
    /// In a script's place: the program of a generator and what it is
    /// started with (docs/guide/generators.md).
    #[serde(default)]
    pub program: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Row>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bench {
    PartDesign,
    Sketcher,
    Assembly,
    Drafting,
    Analysis,
}

/// A row of a dialog.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// What the script calls it.
    pub key: String,
    pub label: String,
    pub kind: RowKind,
    /// Its first value: a number (mm, degrees), a text, true or false.
    #[serde(default)]
    pub value: Value,
    /// What a number measures (`pressure`): the dialog shows and takes it in
    /// the units of the user, the script gets the unit it is held in.
    #[serde(default)]
    pub quantity: Option<String>,
    #[serde(default)]
    pub least: Option<f64>,
    #[serde(default)]
    pub most: Option<f64>,
    /// The options of a choice, or a table and a column of it.
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub from: Option<(String, String)>,
    /// What a pick takes.
    #[serde(default)]
    pub takes: Option<Takes>,
    /// A pick takes several.
    #[serde(default)]
    pub many: bool,
    /// A pick may stay empty.
    #[serde(default)]
    pub optional: bool,
    /// The row is there only while other rows have these values: the key of
    /// a check or a choice before it, and a value or a list of values.
    #[serde(default)]
    pub when: BTreeMap<String, Value>,
    /// The endings of a file row.
    #[serde(default)]
    pub endings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    Length,
    Angle,
    Number,
    Whole,
    /// Yes or no.
    Check,
    Choice,
    Text,
    Pick,
    /// The text of a file the user chooses.
    File,
    Heading,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Takes {
    Plane,
    Face,
    Edge,
    Sketch,
    Line,
    Body,
    Feature,
}

/// A block for Artisan. It counts and builds texts and points; it does not
/// see the document.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    pub id: String,
    /// Goes up when its ports or what it does change.
    pub version: u32,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub group: Option<kangal_artisan::node::Group>,
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
    pub script: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Port {
    pub name: String,
    pub kind: PortKind,
    /// The whole list at once.
    #[serde(default)]
    pub list: bool,
    /// The value without a wire.
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub about: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortKind {
    Number,
    Integer,
    Bool,
    Text,
    Point,
    Vector,
}

impl Manifest {
    pub fn may(&self) -> kangal_core::plugin_script::May {
        kangal_core::plugin_script::May {
            change: self.may.contains(&May::ChangeDocument),
            save: self.may.contains(&May::SaveFiles),
            run: self.may.contains(&May::RunProgram),
        }
    }

    /// Has it a command that is done by a program of its own?
    pub fn generates(&self) -> bool {
        self.commands.iter().any(|c| !c.program.is_empty())
    }

    /// The id of its command `id` in the program.
    pub fn command_id(&self, id: &str) -> String {
        format!("{}{}__{id}", kangal_core::plugin_script::PREFIX, self.id)
    }

    /// The files it names, each once.
    pub fn files(&self) -> Vec<&str> {
        let scripts = self.commands.iter().map(|c| &c.script);
        let scripts = scripts.filter(|s| !s.is_empty());
        let scripts = scripts.chain(self.blocks.iter().map(|b| &b.script));
        let scripts = scripts.chain(&self.shared);
        let all = scripts.chain(&self.tables).chain(&self.materials);
        let mut all: Vec<&str> = all.map(String::as_str).collect();
        all.sort_unstable();
        all.dedup();
        all
    }
}
