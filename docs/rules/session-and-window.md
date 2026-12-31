# Session, commands and window: the root

**Belongs here:** events, dialogs, the registry, the ribbon, options, undo, texts, the view, waiting. The window
reports what a person does and shows what the session answers.

**Where:** `kangal-base`, `kangal-core`, `kangal-cmd-base`, `kangal-cmd-general`, `kangal-commands` (list and tests),
`kangal-app`. Patterns: [core](../patterns/core.md), [app](../patterns/app.md).
Notes: [registry](../design/registry.md), [ribbon](../design/ribbon.md), [options](../design/options.md),
[long operations](../design/long-operations.md).

## The standard

| Of | What holds |
|---|---|
| Dialog | Opens at once. Boxes for what is needed; what was selected before is in them. OK with something missing says what, and the dialog stays with all its values |
| Values | Units, formulas and the chosen decimal sign everywhere; a sentence shows a number as people read it |
| Tool window | All options and measures of a tool stand in its own window |
| Waiting | Within a blink the window shows that it works. It says what goes on, a bar only where the whole is known, and Cancel works |
| View | Turning and zooming never wait for a computation |
| Order | A new thing goes to the workbench of its trade. No workbench for one tool |
| Selection | Tree, view and dialogs mean the same thing with the same colour |
| Words | English, from the text tables, plain; an error says what to do |
| Options | For the person, never in a document; one that has no effect now is not shown; rare ones under *advanced* |

## With every change

- The checklist of [a new command](fitting-together.md#a-new-command), [an option](fitting-together.md#a-new-option) or
  [a message](fitting-together.md#a-message).
- Something the window can do has a way for agents, or a reason in `window_parity/ways.rs`.
- Work that can last longer than a frame goes to the worker (`long_ops.rs`). This holds for changes of the view as well.
- A look that changed: its pictures are looked at one by one, on a light and on a dark background.

## Tests

| Guard | What it finds |
|---|---|
| `the_built_in_modules_register_without_problems` | two of one id, a command without name, help or icon |
| `every_command_stands_in_a_workbench_a_bar_or_a_menu` | a command nobody can find |
| `every_text_the_code_names_is_there` | a key without words |
| `dialog_behaviour.rs` | a dialog that errs when empty |
| `options_never_reach_the_document`, `every_setting_reads_back_what_it_writes` | options that leak or forget |
| `window_parity` | something only the window can do |
| click tests and snapshots of `kangal-app` | a button that does nothing, a changed look |

## Who else is touched

All branches use the shared dialog rows. A new kind of row needs the window, agents and macros at once; the compiler
names the places (`FieldValue`).

## Judged here

- "I cannot find it" is a fault of the place or the name, not of the person.
- A crash on one graphics card is weight 2 for all: the card is asked, never assumed.
- A wish for another look is first a choice in the options, and only then a new default.
