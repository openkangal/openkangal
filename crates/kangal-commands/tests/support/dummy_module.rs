// SPDX-License-Identifier: AGPL-3.0-or-later
//! A module that is not built in: one command with its ribbon group, strings
//! and help, registered by tests only (`registry::install`). It shows that a
//! tool reaches the ribbon, the tool search, the help and MCP without a line
//! in any central file. Shared by the tests of `kangal-core` and `kangal-mcp`
//! (`#[path]`).

use kangal_core::command::{Command, Cx, Flow, Request};
use kangal_core::help::{t, Dev, ToolHelp, NONE};
use kangal_core::registry::{Cmd, Group, Module, Place, Registrar};
use kangal_core::workbench::WorkbenchId;

/// The id of the module's command.
pub const ID: &str = "dummy_tool";

/// The module, for `registry::install`.
pub const MODULE: Module = Module {
    name: "dummy",
    register,
};

/// A command that waits for OK and then ends: the smallest interactive tool.
struct DummyTool;

impl Command for DummyTool {
    fn id(&self) -> &'static str {
        ID
    }

    fn prompt(&self) -> &'static str {
        "prompt_dummy_tool"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Request::default()
        }
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(ID)
            .on(WorkbenchId::PartDesign)
            .shortcut("Ctrl+Shift+D")
            .create(|_| Box::new(DummyTool)),
    );
    r.group(Group {
        name: "tb_dummy",
        place: Place::Ribbon(WorkbenchId::PartDesign, "tab_tools"),
        order: 1_000,
        large: &[],
        small: &[],
    });
    r.item("tb_dummy", 10, ID);
    r.strings(&[
        ("dummy_tool", "Dummy Tool", "Deneme Aracı"),
        (
            "dummy_tool_title",
            "Dummy Tool Definition",
            "Deneme Aracı Tanımı",
        ),
        ("tb_dummy", "DUMMY", "DENEME"),
        (
            "prompt_dummy_tool",
            "Press OK to finish the dummy tool",
            "Deneme aracını bitirmek için Tamam'a basın",
        ),
    ]);
    r.help(HELP);
}

const HELP: &[ToolHelp] = &[ToolHelp {
    id: ID,
    summary: t(
        "A tool registered by a test module, to prove the registry.",
        "Kayıt defterini kanıtlamak için bir test modülünün kaydettiği araç.",
    ),
    when: NONE,
    steps: &[t("Start it and press OK.", "Başlatın ve Tamam'a basın.")],
    inputs: &[],
    creates: NONE,
    shortcuts: NONE,
    tips: NONE,
    dev: Dev {
        code: "DummyTool",
        files: &["crates/kangal-commands/tests/support/dummy_module.rs"],
        events: "run; ok",
        data: "nothing",
        kernel: "",
        tests: &["crates/kangal-commands/tests/registry_module.rs::a_module_shows_up_everywhere_without_a_central_table"],
        notes: &["docs/design/registry.md"],
    },
}];
