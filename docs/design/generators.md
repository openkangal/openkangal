# Generators

A place for programs that make shapes, whoever writes them. How to write one, and the
interface: [guide/generators.md](../guide/generators.md). The program knows nothing of how a
shape comes about.

## A plugin with a program

A generator is a plugin ([plugins.md](plugins.md)) whose command names a `program` instead of a
`script`. The folder, the dialog, the switch and what a part remembers are those of plugins.

`Dialog::ok` leaves a `ScriptCall` with a `ProgramCall`. `kangal_macro::Run` has a stage before
its first line (`run.rs`, `Generator`): started, at work, answer here. The process is in
`outside/process.rs`, what it is sent in `send.rs`, what it gives in `answer.rs`. The answer
becomes a script (`place(1);` ... or its own), which runs as that of a plugin does: one undo
step, taken back when it fails.

Nothing is begun in the part before the answer is here, so a person can go on in it. In the window
the answer waits while a dialog or a sketch is open or another document is active
(`Run::be_polite`). A result that is made again is worked out in a copy of the part
([plugin-results.md](plugin-results.md)) and is refused when the part changed meanwhile.

There is no preview: a generator may take hours.

## What stays in the part

`Session::add_shape` adds a stored solid, a mesh or a field. Its step in the journal,
`add_shape`, holds the whole feature, so a journal and a recovery need no generator. A field
of voxels is an implicit body with a stored grid; an expression one with its graph. The
values, the version and the picks are the `PluginResult`; a row for several picks is kept in
`picks`.

## Safety

| Point | Answer |
|---|---|
| Permission | `run_program`, asked of the person with the plugin; an agent cannot give it |
| Which program | a name the system knows or a file in the plugin's folder, no other path |
| Network | none of ours. The program itself is not confined, and the permission says so |
| Files | read only from the folder of the run; no links out of it; at most 400 MB each |
| Its steps | the functions of macros, with what is closed to them |
| End | told to stop, ended after 1.5 s. When OpenKangal itself ends, its input closes |

## What it may ask

It starts the server for agents without a window on the copy of the part it was sent. `try_variants`
(`kangal-mcp/src/tools/variants.rs`) sets the values of a variant, makes the calls and undoes, for each
in turn.

## The tab

Generators stand in the tab Generate (`tab_generate`) of the workbench they name. `Session::ribbon_tabs`
leaves the tab out while no generator is on.

## Not built

- In a browser there are no other programs.
- Processes a generator starts itself are its own to end.
