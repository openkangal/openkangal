# Macros

A macro is a text version of the steps you carried out. You can record it, edit it and run it again.

## Record and run

1. Choose **Tools > Record Macro**, carry out the steps, then choose it again to stop.
2. **Tools > Macros...** shows the text. Run executes all of it, Next Line one line at a time.
3. To add a button or a shortcut, open Tools > Customize. A macro is a command like any other.

A single Undo reverses the whole run. If a step is refused, the run stops and shows the line and the reason.

```
// openkangal macro 1
run("sketch");
click(feature("xy plane"));
run("circle");
point(0, 0);
point(5, 0);
run("exit_sketch");
run("pad");
set("f_length", 10);
ok();
```

Lengths are in mm and angles in degrees. A recording also contains a `settings(...)` line with the snapping and similar
settings that were active at the time. They only apply while the macro runs.

## Store a macro in a part

**Keep in the Part** saves the macro with the part. Anyone who opens the part finds it in the macro window under "In this
part". It never runs by itself. The first time you run a macro that came with a part, you are asked to read it first.

## Ask for values

Place the cursor on a line that sets a number and click **Ask for This Value**. You can also write the question yourself, with a
default value and, if you like, a minimum and a maximum.

```
let count = ask("Holes", 6, 2, 60);
let circle = ask("Bolt circle diameter", 80);
let hole = ask("Hole diameter", 8.5);

run("sketch");
click(feature("xy plane"));
for i in 0..count {
    let a = 360 / count * i;
    let x = circle / 2 * cos(a);
    let y = circle / 2 * sin(a);
    run("circle");
    point(x, y);
    point(x + hole / 2, y);
}
run("exit_sketch");
```

## The language

- `let a = 1;`, `a += 2;`, `const D = 8;`
- `if a > 2 { ... } else { ... }`, `while ... { ... }`, `loop { ... break; }`
- `for i in 0..10 { ... }` (0 to 9), `for i in 1..=10`, `for f in features("Pad")`
- `fn area(d) { PI * d ** 2 / 4 }`: the last value without a `;` is the result
- Lists `[1, 2]`, maps `#{x: 1}`, strings `"a"`, strings with values `` `hole ${i}` ``
- `print(x)` writes a line below the text, `fail("why")` stops the run

`/` always gives a decimal number (`5 / 2` is 2.5); `div(5, 2)` is 2.

## Reading the model

| Function | Returns |
|---|---|
| `feature("Pad.1")` | the feature with this name |
| `made("Pad", 1)` | the first pad created in this run |
| `features()`, `features("Hole")` | all features, or all features of one kind |
| `selected()` | the selected features |
| `f.name`, `f.kind`, `f.hidden`, `f.active`, `f.failed`, `f.message` | properties of a feature |
| `f.solid` | the body whose solid the feature is in (of a body that was added to another one, the other one), or `nil` |
| `free_name("Rib")` | this name, or `Rib (2)` and so on if a feature already has it |
| `parameter("Width")`, `parameters()` | the value of a parameter, or the names of all parameters |
| `measure(f)` | `volume` (mm³), `area` (mm²), `centre`, `low` and `high` (the corners of its box along the axes) and `mass` (kg, `nil` without a material) of its solid |
| `rows("f_ana_vary_table")` | a list in the open dialog: first the column headings, then the rows, each as a list of the texts shown |
| `row("f_length")` | what a row of the open dialog contains, unrounded: a number in mm or degrees, true or false, or the chosen text; `nil` for a result that is no number |
| `shown("f_ana_vary_why")` | the text of a row in the open dialog |
| `has_command("pad")` | true if this version of the program has the command and allows macros to run it |

## Changing the model

| Function | What it does |
|---|---|
| `run("pad")` | starts a command by its id (the tool library shows the ids) |
| `set("f_length", 10)` | sets a row of the open dialog, a choice by the text shown. In a row for numbers, a string is read as a formula or, in a list, as the first cell of the row to choose |
| `box("f_profile", f)` | fills a selection box |
| `live("lf_width", 40)` | sets a value while drawing |
| `press("...")`, `ok()`, `cancel()` | clicks a button in the dialog |
| `click(f)`, `activate(f)` | selects a feature, or opens it for editing |
| `click_sub(f, face(f, "EndCap.1"))` | selects a face; `edge([face1, face2])` stands for an edge |
| `change("Width", 50)` | gives a parameter a new value |
| `rename(f, "Boss")` | renames a feature |

`save_file("name", "csv", text)` offers a file for saving, and you choose where it goes. A macro cannot access other files or
the network, and it is stopped if it never finishes.

## Ready-made macros

These are in [examples/macros](../examples/macros). To use one, open **Tools > Macros...**, choose New Macro and paste the
text.

| Macro | What it does |
|---|---|
| [release_check](../examples/macros/release_check.txt) | lists what fails, gives a warning, is deactivated or has no material |
| [bodies_to_file](../examples/macros/bodies_to_file.txt) | saves the size, volume, area and mass of every body as a table |
| [holes_to_file](../examples/macros/holes_to_file.txt) | saves a table of all holes with type, diameter, depth and screw |
| [sweep_parameter](../examples/macros/sweep_parameter.txt) | gives a parameter several values and saves the volume and mass for each |
| [set_parameters](../examples/macros/set_parameters.txt) | sets several parameters at once from `Width = 50; Height = 20` |
| [parameters_to_file](../examples/macros/parameters_to_file.txt) | saves all parameters with their values |
| [replace_in_names](../examples/macros/replace_in_names.txt) | replaces a word in the names of all features |
| [stock_block](../examples/macros/stock_block.txt) | finds the block of stock for a part and how much of it becomes chips |
| [name_and_check](../examples/macros/name_and_check.txt) | numbers the pads and checks the part |
| [bolt_circle](../examples/macros/bolt_circle.txt) | draws holes on a circle |

## Every command of this field

<!-- commands: start (tools/guide.py) -->

| Command | What it does |
|---|---|
| [Save Journal](../TOOLS.md#save-journal-journal_save) `journal_save` | Saves the journal of this session to a text file: every step that changed the session, in the order it happened. |
| [Run Macro](../TOOLS.md#run-macro-journal_run) `journal_run` | Runs a macro: replays the steps of a journal file on the document you have open. |
| [Record Macro](../TOOLS.md#record-macro-macro_record) `macro_record` | Records what you do until you choose it again, as a macro. |
| [Macro 1](../TOOLS.md#macro-1-user_macro_1) `user_macro_1` | Runs the macro stored in this place, under the name you gave it. |
| [Macro 2](../TOOLS.md#macro-2-user_macro_2) `user_macro_2` | Runs the macro stored in this place, under the name you gave it. |
| [Macro 3](../TOOLS.md#macro-3-user_macro_3) `user_macro_3` | Runs the macro stored in this place, under the name you gave it. |
| [Macro 4](../TOOLS.md#macro-4-user_macro_4) `user_macro_4` | Runs the macro stored in this place, under the name you gave it. |
| [Macro 5](../TOOLS.md#macro-5-user_macro_5) `user_macro_5` | Runs the macro stored in this place, under the name you gave it. |
| [Macro 6](../TOOLS.md#macro-6-user_macro_6) `user_macro_6` | Runs the macro stored in this place, under the name you gave it. |
| [Macro 7](../TOOLS.md#macro-7-user_macro_7) `user_macro_7` | Runs the macro stored in this place, under the name you gave it. |
| [Macro 8](../TOOLS.md#macro-8-user_macro_8) `user_macro_8` | Runs the macro stored in this place, under the name you gave it. |
| [Macro 9](../TOOLS.md#macro-9-user_macro_9) `user_macro_9` | Runs the macro stored in this place, under the name you gave it. |
| [Macro 10](../TOOLS.md#macro-10-user_macro_10) `user_macro_10` | Runs the macro stored in this place, under the name you gave it. |
| [Macros](../TOOLS.md#macros-macro_window) `macro_window` | Shows your macros as text: change them, run them, run them line by line. |
| [Plugins](../TOOLS.md#plugins-plugin_window) `plugin_window` | Shows your plugins: what each adds, what it may do; turns them on and off. |
| [Edit This Feature Alone](../TOOLS.md#edit-this-feature-alone-result_alone) `result_alone` | Opens a feature a plugin made by itself, not the dialog of the plugin. |
| [Release from the Plugin](../TOOLS.md#release-from-the-plugin-result_release) `result_release` | The features a plugin made are the part's own from now on. |

<!-- commands: end -->
