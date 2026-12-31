<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Macros and plugins

Many steps in one call, asked values, commands of plugins.

**Begin.** run_macro runs a text and is one undo step; get_journal gives what was done as a text to learn from.

**Tools.** `tool_sets {"on": "macros"}` lists those that are not in the first set.

**Limits.**

- Turning plugins on and agreeing to a macro that came with a part are left to the person.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Menus**

- `journal_save`: Saves the journal of this session to a text file: every step that changed the session, in the order it happened
- `journal_run`: Runs a macro: replays the steps of a journal file on the document you have open
- `macro_record`: Records what you do until you choose it again, as a macro
- `user_macro_1`: Runs the macro stored in this place, under the name you gave it
- `user_macro_2`: Runs the macro stored in this place, under the name you gave it
- `user_macro_3`: Runs the macro stored in this place, under the name you gave it
- `user_macro_4`: Runs the macro stored in this place, under the name you gave it
- `user_macro_5`: Runs the macro stored in this place, under the name you gave it
- `user_macro_6`: Runs the macro stored in this place, under the name you gave it
- `user_macro_7`: Runs the macro stored in this place, under the name you gave it
- `user_macro_8`: Runs the macro stored in this place, under the name you gave it
- `user_macro_9`: Runs the macro stored in this place, under the name you gave it
- `user_macro_10`: Runs the macro stored in this place, under the name you gave it
- `macro_window`: Shows your macros as text: change them, run them, run them line by line
- `plugin_window`: Shows your plugins: what each adds, what it may do; turns them on and off
- `result_alone`: Opens a feature a plugin made by itself, not the dialog of the plugin
- `result_release`: The features a plugin made are the part's own from now on

## Recipe: Macro with values

A macro carries out many steps in one call and counts as one undo step. For the language, see [Macros](../macros.md).
`get_journal` returns everything done up to now as text, which is a good way to learn the steps.

```jsonl
new_document {}
run_macro {"text":"// openkangal macro 1\nlet count = ask(\"Holes\", 6, 2, 60);\nlet circle = ask(\"Bolt circle diameter\", 76);\nrun(\"sketch\");\nclick(feature(\"xy plane\"));\nrun(\"circle\");\npoint(0, 0);\npoint(50, 0);\nfor i in 0..count {\n  let a = 360 / count * i;\n  let x = circle / 2 * cos(a);\n  let y = circle / 2 * sin(a);\n  run(\"circle\");\n  point(x, y);\n  point(x + 5.5, y);\n}\nrun(\"exit_sketch\");\nrun(\"pad\");\nset(\"f_length\", 12);\nok();\n","answers":{"Holes":8,"Bolt circle diameter":76}}
save_file {"path":"ring.kpart"}
```

`answers` must contain every value the macro asks for.

`macros` lists the stored macros, shows and changes their text, and saves one in the part. A macro that came with a part
runs with `run_macro {"kept": ...}` once the person at the window has read and approved it. `plugins` lists the
commands of plugins; run them with `run_command`.

## Then

[Parameters](sizes.md), [Shapes by blocks](blocks.md). More: [the chapter of the guide](../macros.md).
