# Plugins

How to write one: [guide/plugins.md](../guide/plugins.md). Why it is built so:
[ADR-0011](../adr/0011-plugins.md).

## From folder to command

`kangal-plugin` reads the folder `plugins` in the user's folder once, at the start of
the program (`folder.rs`), checks the descriptions (`describe.rs`) and registers a
module like any other (`module.rs`). A plugin with a mistake is listed with the
reason and adds nothing. The registry does not change afterwards, so a new plugin
is there after the next start; on and off (`state.rs`) works at once for commands.
Blocks go into the registry of Artisan, which does not change either: they come
and go with the start.

Every id and text key begins with `plugin_<id>__`, and `__` is not allowed within an
id: no plugin can take the place of a command, or of another plugin's.

## A command

One `Command` (`command.rs`) serves all of them; `Cmd::described` hands it the id.
OK does not run the script, for a command only sees its `Cx`: it leaves a
`ScriptCall` in `Cx::script`. The window and the server for agents take it from there
and run it (`kangal_macro::Run::of_plugin`).

The dialog of a plugin is not in the journal; the steps of its script are, between
`group_start` and `group_end`. So a journal, a recovery and a recorded macro do the
same without the plugin. The part remembers the command and its values beside them, so
that its dialog can be opened again ([plugin-results.md](plugin-results.md)).

When a script fails, is stopped or meets a limit, its undo step is taken back.

## Preview

While a dialog is open, the session asks the command for a script to try
(`Command::to_try`) and runs it in a copy of the part that shares the results already
computed (`kangal_macro::try_plugin`, `Workspace::trial_of`). Bodies, surfaces and curves
that are new or other are drawn, instead of the old ones where there are any. The
outcome is kept until a value or the part changes. The run follows Live preview and
Cancel like any preview; where nothing computes beside the window, a script that took
over a second waits for the Preview button. When the script fails, the dialog says why
and OK refuses. What it prints comes back with the trial (`Trial::said`) and stands in the row
`f_plugin_says`, the first 200 lines or 10 000 characters of it, in a place that scrolls; so a plugin that only reads is tried too. No preview in a product, a drawing or an open sketch; sketches and
points the script makes are not drawn by themselves.

A command that `computes` shows numbers, tables and charts and makes no feature:
[plugin-computations.md](plugin-computations.md).

## Rows and shared files

`when` (`when.rs`) names rows before its own only, so rows never wait for each other. A
row that is not there is not checked and gives `nil`.

Files under `shared` hold functions only. The compiler looks at those that are called
(`Program::compile_with`), for a function made for commands may use what a block does
not have; a mistake is said with the name of the file.

## What it may do

| Permission | Without it |
|---|---|
| (none) | reads the open document while one of its commands runs, and files the user chooses in its dialog |
| `change_document` | every step is refused |
| `save_files` | `save_file` is refused; with it the user still chooses the place |

What was allowed is stored with the plugin's id. A version that wants more is off
until its user turns it on again. Agents cannot turn plugins on or off, nor remove
them; the tool `plugins` lists what each adds and may do, its commands run with
`run_command`, and it reads the material libraries of one that is on.

There is no function for the network, other files or other programs, and commands
that reach files are closed ([macros.md](macros.md), "What a macro reaches").

## Blocks

A block has numbers, texts and points on its ports and no access to the document,
so the same inputs give the same outputs and Artisan may keep them. A graph with a
block whose plugin is missing opens; the node keeps its data and says what it needs.

## Not built

- Artisan blocks with geometry on their ports.
- Kinds of study: a plugin can take the steps that set up a study, not add a new
  kind.
- Families in the standard parts library: a plugin can offer a command with a table
  of sizes, which makes the part.
- Features of a plugin's own kind (ADR-0007).
- In a browser there is no plugin folder.
