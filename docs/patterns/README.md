# Layer patterns

What belongs where, what a person may expect there and how new work is judged stands in the
[rules](../rules/README.md); these pages say what the code looks like.

Each layer of OpenKangal has one fixed shape for the code it holds. A work
package reads [AGENT_BRIEF.md](../AGENT_BRIEF.md) and the pattern file of every
layer it touches, nothing more of the project plan. New code follows the
pattern of its layer; when a package needs a shape the pattern does not have,
it says so in its report and the pattern file is updated on merge.

| Layer | Crate | Pattern | Holds |
|---|---|---|---|
| Solver | `kangal-solve` | [solve.md](solve.md) | sketch constraint solving, data in, report out |
| Kernel | `kangal-kernel` | [kernel.md](kernel.md) | exact geometry and B-rep operations |
| Core | `kangal-core` | [core.md](core.md) | document, features, `Session`, registry |
| Commands | `kangal-cmd-<workbench>`, `kangal-commands` | [core.md](core.md) | commands, their modules, text and help |
| Agent interface | `kangal-mcp` | [mcp.md](mcp.md) | MCP tools over `Session` |
| GUI | `kangal-app` | [app.md](app.md) | egui window and renderer; reports events, draws results |

Dependencies point one way: solve and kernel depend on nothing, core on both,
commands on core, mcp on core and commands, app on all three. A layer never reaches past the one below it
to do that layer's job.

## Rules shared by all layers

- **One way to fail per layer.** Solver: status in the report. Kernel: one
  error enum per operation. Core: `Failure { key, detail }` and `&'static str`
  text keys. MCP: `Err(String)` that names the valid choices. App: shows the
  translated key the core returns, never builds its own message.
- **User-visible text only in the text tables of the commands** (`kangal-cmd-*`) (`modules/<area>.rs`,
  `TEXT`), looked up by key. Key prefixes: `<id>`, `<id>_title`, `prompt_*`,
  `f_*` (dialog row), `err_*`, `face_*`.
- **Names.** Command ids snake_case (`edge_chamfer`); feature tags CamelCase
  (`EdgeFillet`); kernel functions plain verbs (`chamfer`, `unite`); icon id
  equals command id.
- **No platform APIs** in solve, kernel, core; time and entropy come from
  `kangal_core::platform`. Native-only code sits behind
  `#[cfg(not(target_arch = "wasm32"))]`.
- **Tests** are named as sentences that state the behaviour, check geometry or
  state (not only "no panic"), and use realistic multi-feature parts where the
  feature allows it. Every bug fixed gets a regression test.
- **Units.** Core and kernel hold millimetres and radians; degrees exist only
  at the edges (dialog display, MCP wire format).
