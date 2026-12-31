# Computations of plugins

A plugin whose command `computes` makes no feature: its script takes the values of the
dialog and shows numbers, tables and charts. How to write one:
[guide/plugins.md](../guide/plugins.md). What a plugin is: [plugins.md](plugins.md).

Code: `kangal-macro/src/shown.rs` (the three functions), `kangal-plugin/src/computing.rs`
(the rows), `kangal-model/src/computation/` (what a part keeps),
`kangal-core/src/{computed_shown,session_computations}.rs` (texts, keeping),
`kangal-cmd-analysis/src/analysis_report/plugins.rs` (the report).

## What a script shows

`show_result`, `show_table` and `show_chart` fill a `Shown` beside what is printed. Any
plugin's script may call them; one that also makes features shows them in its dialog only.
Numbers are in the unit their quantity is held in (`units/table.rs`), angles in degrees as
everywhere in a script, and become the unit held inside (radians). Everything after
that, dialog, file and report, goes through `computed_shown.rs`, so all show the same digits
and units. Limits: 100 results, 10 tables of 2000 rows and 20 columns, 10 charts of 20
lines and 10 000 points. A name of a quantity (`units/keys.rs`) never changes, for files have it.

The rows are ordinary rows of a dialog (lists and charts), so agents and the window read the
same: `f_plugin_results`, `f_plugin_table_1`..., `f_plugin_chart_1`...

## Rows with a quantity

A row of the kind `number` can have a `quantity`. `Command::field_quantity` then does the rest:
shown and typed in the units of the user, held in the program's own unit, which the script
gets. Lengths and angles have kinds of their own; naming them as a quantity is refused.

## Varying a value

*Vary a value* names one row with a number, a range and up to 21 values. The preview runs the script
once more for each (`ScriptCall::sweep`, `Trial::swept`); values the row does not take are left out,
and one the script refuses is a gap. It is part of the preview and not kept.

A parameter study, a sensor and a design graph read results of studies and know no plugin. It varies the part, and a computation does not follow
the part by itself (below).

## Kept in the part

`DocState::computations` holds for each its id, the user's name, the command with its rows (a
`PluginResult` whose `made` is empty) and the whole `Shown`. So a part opens and is reported
without the plugin, and nothing runs by opening it.

OK runs the script and keeps the outcome in the undo group of the run
(`Session::keep_computation`, `Step::KeepComputation`). The step has the computation itself: a journal
needs no plugin. The dialog of the command lists the computations it made in this part; the one
chosen fills the rows, and OK then takes its place. *Delete This Computation* is one undo step too.

With *Results are parameters of the part* each result is held by a user parameter in a folder with
the name of the computation: `Feed pipe Loss`. Kinds the parameters do not have are plain
numbers with their unit in the comment. When the computation is made again, a result keeps its
parameter by its name and quantity, so formulas stay; one that is not given any more goes, and what
read it keeps the value. A parameter the user drives by a formula is not written over.

**It does not follow by itself.** A script run by every update would let a file run a plugin, which
is ruled out ([ADR-0011](../adr/0011-plugins.md)). A computation is as old as its last OK.

The report of an analysis has a section *Computed by plugins* with all computations of the
analysed document and those below it.

## Work

The script changes nothing (`may.change` is off for it, whatever the plugin was allowed). Its preview may use
the whole of what any script may do (`Limits::work`), not the smaller share of a preview that makes
features, for there is no part to build; after a slow one the dialog waits for Preview as always, and
Cancel stops it. The limit itself is the same as before.

Where no part is open (an analysis, a drawing) the dialog computes and does not offer to keep; the
script finds an empty part.
Such a command is available with a document of any kind (`Cmd::in_every_document`); one that makes
features needs a part.

## When a study of the program, when a plugin

A computation with formulas alone can be either. A study stands in an analysis: its numbers go
into sensors, limits, parameter studies over several inputs and design graphs, and its state tells when it is
old. A computation of a plugin has none of that. So a study becomes a
plugin only where nobody loses it, as with a calculator whose dialog keeps nothing.

## Not built

- Results as sensors and as answers for parameter studies and design graphs.
- Computations kept in products, drawings and analyses, and their own rows in the tree.
- Charts with bars, two axes or marks.
