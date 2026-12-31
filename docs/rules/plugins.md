# Plugins

**Belongs here:** the way plugins are found, allowed, run and drawn, and what they can reach. The plugins themselves live in
a repository of their own; whether a thing becomes one is judged in [program or plugin](program-or-plugin.md).

**Where:** `kangal-plugin`, `kangal-macro` (runs their scripts), examples in `docs/examples/plugins`; tests in
`kangal-plugin/tests`. Notes: [plugins](../design/plugins.md), [results](../design/plugin-results.md),
[computations](../design/plugin-computations.md), [generators](../design/generators.md); [ADR-0011](../adr/0011-plugins.md).

## The standard

| Of | What holds |
|---|---|
| Absent | The document opens with its shape and names the plugin that made it |
| Opening | Never runs anything |
| Rights | Asked for, shown, kept; more rights in a new version turn it off until the person agrees |
| Fault | A plugin with a mistake adds nothing and says why; a script that fails leaves no trace in the part |
| Looks | Its dialogs, preview, undo and edit are those of a command |
| Names | `plugin_<id>__`; two plugins cannot disturb each other |

## With every change

- What plugins may call is a promise to others: a function or a dialog key that changes is told in the
  changelog; from 1.0.0 on only with notice one version before ([updates](updates.md)).
- A new ability for plugins is one for macros too, unless a reason stands beside it.
- The two examples still load and run.

## Tests

`kangal-plugin/tests` (`every_form_of_the_example_comes_into_the_part_as_one_step`), macro reach tests.

## Who else is touched

Agents (their commands run with `run_command`), Artisan (blocks), recovery and journal (steps without the plugin).

## Judged here

- "Plugins should be able to ..." is a wish for the program. Judge the general ability, not the plugin that asks.
- A way to reach the network or other programs needs a permission of its own and the owner's word.
