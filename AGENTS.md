# Working in this repository

One page for whoever changes the code, a person or an agent. It says where things are and what
to read; the documents it names say the rest. To *use* the program, read the
[guide](docs/guide/README.md); to drive it from a script, [docs/guide/agents.md](docs/guide/agents.md).

## What it is

OpenKangal is a CAD and analysis program in Rust, in many small crates. The window, the agent
interface and the tests all report events to one `Session` and show what it answers.

## Where things are

| You look for | Place |
|---|---|
| Geometry: curves, solids, booleans, fillets | `crates/kangal-geom`, `crates/kangal-kernel` |
| Documents, features, their files | `crates/kangal-model`, `crates/kangal-sketch`, `crates/kangal-exchange` |
| Session, dialogs, registry of commands | `crates/kangal-core` |
| A command, its place in the ribbon, its texts, its help | `crates/kangal-cmd-<workbench>/src/{commands, modules, help}` |
| Behaviour tests of commands | `crates/kangal-commands/tests` |
| Computing: strength, heat, flow, ... | `crates/kangal-fe`, `crates/kangal-heat`, `crates/kangal-flow`, ... |
| Agent interface | `crates/kangal-mcp` |
| Window and pictures | `crates/kangal-app` |

You know the command and not its files? Search [docs/TOOLS.md](docs/TOOLS.md) for its name:
the entry lists files, data, tests and design notes. All crates and what each may depend on:
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#8-layout).

## Build and test

```bash
cargo run -p kangal-app                     # the window
cargo run -p kangal-mcp                     # the program without a window
cargo test -p <crate> <part of a name>   # while you work
```

The first build takes several minutes. What must pass before a merge:
[docs/DEVELOPING.md](docs/DEVELOPING.md#1-build-test-check). Checks run by hand on your own
machine, not on GitHub.

## Which document for which task

| Task | Read |
|---|---|
| A suggestion, a fault or a pull request came in | [docs/rules/judging.md](docs/rules/judging.md): fault or wish, how bad, where it belongs, program or plugin |
| What holds on a branch of the program | [docs/rules/README.md](docs/rules/README.md): the tree, a page for each branch, [what goes with what](docs/rules/fitting-together.md), [lessons](docs/rules/lessons.md) |
| Any change | [docs/AGENT_BRIEF.md](docs/AGENT_BRIEF.md): the rules, the shape of a file, the report |
| In one layer | its [pattern](docs/patterns/README.md): kernel, core, app, agent interface, solver, studies |
| A new command | the checklist in the brief, then [patterns/core.md](docs/patterns/core.md) |
| Why something is as it is | the [design notes](docs/design/README.md), by subject; [decisions](docs/adr/) |
| How a command should behave | [fit for people](docs/rules/people.md), then the [design note](docs/design/README.md) of its subject |
| A stored format | [docs/format/](docs/format/) and its version rules |
| What is open | [docs/BACKLOG.md](docs/BACKLOG.md), [docs/ROADMAP.md](docs/ROADMAP.md) |
| The guide or a new command in it | `python tools/guide.py`, then `--check` |

## Rules that are easily broken

- English everywhere. No code, icon or text from another CAD program.
- No behaviour in the window: if it is only in `kangal-app`, scripts and tests cannot reach it.
- A shape that cannot be made is a clear error, never a broken solid. A number known to be wrong is
  refused or told beside the result, never only noted down.
- A new ability is a command of its workbench first; its block in Artisan is a thin wrapper.
- One job, one firm, one machine: a plugin, not the program.
- Generated files are not edited by hand; their first lines say what writes them.
- A new file is small and has one purpose. Do not grow the largest ones.
- Never push, rewrite history or start a workflow on GitHub unless the owner asked.
