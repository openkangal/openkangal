// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the dialog of a plugin's command leaves for the program to run
//! (docs/design/plugins.md). The core knows plugins only by this: their
//! commands begin with [`PREFIX`], and what they do is in the journal as the
//! steps their scripts take.

use crate::command::{Command, Cx};
use crate::computation::Shown;
use crate::doc::FeatureId;
use crate::plugin_result::PluginResult;
use crate::session::Session;
use kangal_kernel::geom::Mesh;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// How the ids of the commands of plugins begin.
pub const PREFIX: &str = "plugin_";

/// A script with what the user gave in the dialog.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptCall {
    /// The name of the command, for messages.
    pub name: String,
    pub text: String,
    /// The values of the rows: numbers in mm and degrees, texts, picks by
    /// lasting names.
    pub values: Map<String, Value>,
    /// The tables of the plugin, by file name, as text.
    pub tables: BTreeMap<String, String>,
    pub may: May,
    /// Files of functions the script shares with others: name and text.
    pub shared: Vec<(String, String)>,
    /// The plugin and the rows of its dialog, for the part to remember.
    pub result: PluginResult,
    /// The result this feature is of is made again, with these values.
    pub again: Option<FeatureId>,
    /// What was changed by hand in that result may be replaced.
    pub replace: bool,
    /// A command that computes and makes no feature (docs/design/
    /// plugin-computations.md); its script changes nothing.
    pub computes: bool,
    /// What becomes of the computation once the script is done.
    pub keeps: Option<Keeps>,
    /// A row whose value is varied in the preview.
    pub sweep: Option<Sweep>,
    /// A generator: this program gives the shapes or the steps, and there is
    /// no script (docs/design/generators.md).
    pub program: Option<ProgramCall>,
}

/// What becomes of a computation in the part.
#[derive(Clone, Debug, PartialEq)]
pub enum Keeps {
    /// It is kept under this name: in the place of the one with this id, or
    /// as a new one (0).
    Put {
        id: u64,
        name: String,
        as_parameters: bool,
    },
    /// The one with this id is taken out; no script runs.
    Forget(u64),
}

/// The script runs once more for each of these values of a row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sweep {
    /// The row by the name the script knows.
    pub row: String,
    /// As the script gets them.
    pub values: Vec<f64>,
}

/// The program of a generator.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgramCall {
    /// The program and what it is started with.
    pub line: Vec<String>,
    /// The folder of the plugin, in which it is started.
    pub folder: String,
}

/// The tab of the ribbon with the generators; there while one is on.
pub const GENERATE_TAB: &str = "tab_generate";

/// The row of a plugin's dialog that agrees to it, and the error of OK
/// without it.
pub const REPLACE_ROW: &str = "f_plugin_replace";
pub const ERR_BY_HAND: &str = "err_plugin_by_hand";

/// What a script may do beyond reading the model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct May {
    /// Take steps in the document.
    pub change: bool,
    /// Offer files; the user chooses where, every time.
    pub save: bool,
    /// Start its own program beside this one.
    pub run: bool,
}

/// Is the plugin of a result here?
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Here {
    /// In the version that made the result, and on.
    Ready,
    /// On, in this other version.
    Other(String),
    Off,
    /// Not installed, or it cannot be used, or it has no such command.
    Missing,
}

impl Here {
    /// Does its dialog open on the result?
    pub fn opens(&self) -> bool {
        matches!(self, Here::Ready | Here::Other(_))
    }
}

/// What the core asks the plugins.
pub struct Hooks {
    pub here: fn(&PluginResult) -> Here,
    /// The dialog of the command that made a result, with its values.
    pub open: fn(&mut Cx, &PluginResult, FeatureId) -> Option<Box<dyn Command>>,
    /// Runs a script in a copy of the open part.
    pub attempt: fn(&Session, &ScriptCall) -> Trial,
    /// Is a generator on?
    pub generates: fn() -> bool,
}

/// What came of a script in a copy of the part: the preview of a plugin's
/// dialog (docs/design/plugins.md, "Preview").
#[derive(Clone, Debug, Default)]
pub struct Trial {
    /// The bodies, surfaces and curves that are new or other than now.
    pub mesh: Mesh,
    /// The body of now they are drawn instead of.
    pub replaces: Option<FeatureId>,
    /// They stand for every body.
    pub replaces_all: bool,
    /// Why the script stopped, in its words.
    pub problem: Option<String>,
    /// What it printed, a line each: the report of its dialog.
    pub said: Vec<String>,
    /// The numbers, tables and charts it showed.
    pub shown: Shown,
    /// For each value of the sweep the results, in the order of those of
    /// `shown`; empty where the script stopped.
    pub swept: Vec<Vec<f64>>,
    /// It asks for something or does too much for a preview: only OK tells.
    pub is_cut: bool,
    pub ms: f64,
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// Called once, when the plugins are read.
pub fn install_hooks(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

pub(crate) fn hooks() -> Option<&'static Hooks> {
    HOOKS.get()
}
