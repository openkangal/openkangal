# Plugins

## Install and use a plugin

1. Copy the plugin's folder into the `plugins` folder of the program:
   `%APPDATA%\OpenKangal` on Windows, `~/Library/Application Support/OpenKangal` on
   macOS, `~/.config/openkangal` on other systems.
2. Restart the program. The plugin is now listed under **Tools > Plugins...**, turned off.
3. Read what it is allowed to do, then turn it on.

Its commands appear in the Tools menu and on the Plugins tab of the ribbon.

The features a plugin creates belong to the part. Double-click one of them to open the plugin's dialog again with
the values you used. OK updates the features in place, and everything you built on them is kept, as are any
names and colours you assigned. If you changed such a feature by hand in another way, the dialog names it, and you
have to tick **Replace the changes made by hand** before OK works. Undo brings your changes back. The tree's
context menu offers two more commands:

- **Edit This Feature Alone** opens the feature itself instead of the plugin's dialog.
- **Release from the Plugin** permanently turns the plugin's features into ordinary ones.

The part also opens, with the same shape, on a computer that does not have the plugin. The program then tells you which
plugin is missing. Opening a part never runs a plugin.

## Write a plugin

You will find a complete example in [examples/plugins/flange](../examples/plugins/flange).

```
flange/
  plugin.json    what it adds
  flange.txt     the script of its command
  on_circle.txt  the script of its block
  circle.txt     a function both use
  screws.csv     a table
```

### plugin.json

| Entry | Meaning |
|---|---|
| `openkangal_plugin` | 1, the version of this file format |
| `id` | lower-case letters, digits and single `_`. Never change it |
| `name`, `version`, `about`, `author` | shown in the plugin window |
| `needs` | the oldest program version that the plugin works with, like `0.1.1`; a release candidate of that version counts |
| `may` | the permissions it needs: `change_document`, `save_files`, `run_program` (see [generators](generators.md)). Leave out what you do not need |
| `commands`, `blocks` | see below |
| `shared` | files with functions that every script of the plugin can call |
| `tables` | files with comma-separated values. The first line holds the column names |
| `materials` | material libraries, as saved from the material window |

A misspelt entry is an error. The plugin window tells you which one it is.

### Commands

`id`, `name`, `help` and `script` are required. `steps` (texts for the tool help), `icon`, `workbench` (`part_design`,
`sketcher`, `assembly`, `drafting`, `analysis`), `computes` (see below) and `rows` are optional.

Each row has a `key`, a `label` and a `kind`:

| Kind | What `value("key")` returns |
|---|---|
| `length`, `angle`, `number`, `whole` | a number, in mm or degrees. Options: `value`, `least`, `most` |
| `number` with a `quantity` | a number in the unit of the table below; the dialog shows it in the units of the user |
| `check` | true or false |
| `choice` | the chosen text. Give either `options`, or `from` with a table and a column |
| `text` | a string |
| `pick` | a map. `takes` can be `plane`, `face`, `edge`, `sketch`, `line`, `body` or `feature`. With `"many": true` it takes several and returns a list |
| `file` | the contents of a text file chosen by the user. `endings` lists the allowed extensions |
| `heading` | nothing |

A `pick` or `file` row with `"optional": true` may be left empty; its value is then `nil`.
To use a picked item in a step, write:

```
let p = value("support");
if p.contains("name") { click_sub(p.feature, p.name); } else { click(p.feature); }
```

`when` shows a row only if earlier checks or choices have certain values. To allow several values, use a list:

```
{"key": "head", "label": "Head", "kind": "choice", "options": ["flat", "sunk", "none"]},
{"key": "depth", "label": "Depth", "kind": "length", "when": {"head": ["flat", "sunk"]}}
```

A hidden row has the value `nil`. If it appears again, it still contains what the user typed.

While the dialog is open, the program runs the script on a copy of the part and shows the result as a preview. If the
script stops, the dialog shows the reason and OK stays disabled until the values are changed, so write the messages in
`fail("...")` for your users. What the script prints with `print(...)` appears in the dialog under **Result** and follows
the values, so a plugin can also be a calculator, a check or a list that changes nothing in the part. There is no preview
for scripts that ask for values with `ask` or that take very long to compute.

An icon is a list of strokes in a square from 0 to 1, with y pointing down: `line` and `closed` (points), `circle`
and `dot` (`[x, y, radius]`) and `arrow` (two points). Add `"accent": true` to use the second colour.

### Scripts

Scripts use the same language and functions as [macros](macros.md), plus these:

| Function | What it does |
|---|---|
| `value("key")` | returns the value of a row in the dialog |
| `table("screws.csv")` | returns the table as a list of maps |
| `save_file("name", "csv", text)` | offers a file for saving when the script has finished |

The easiest way to start is to record a macro and replace the numbers with `value(...)`. The whole script counts as one undo
step. If it fails, all its changes are undone; use `fail("...")` to explain why.

If your script uses a command that only newer versions have, check for it first:
`if has_command("gsd_table_curve") { ... }`.

Put functions that several scripts need into a file listed under `shared`. The file may only contain functions
(`fn on_circle(radius, count, i) { ... }`), and scripts call them like their own. Functions called from a block can only use
`value` and `give`.

### Computations: numbers, tables and charts

With these functions a script shows more than text. The dialog updates them as the values change, and
*Save as a Table...* writes all of them to a CSV file.

| Function | What it does |
|---|---|
| `show_result("Loss", x, "pressure")` | shows a number with its unit. Leave out the quantity for a plain number |
| `show_table("Pieces", heads, rows)` | shows a table. A head is a name or `["Loss", "pressure"]`; a row is a list with one number or text per head |
| `show_chart("Loss over the speed", x, y, lines)` | draws lines. An axis is a head, or `["Speed", "speed", "log"]` for a logarithmic one; a line is `["this bore", [[x, y], ...]]` |

A command that only computes gets `"computes": true` in `plugin.json`:

```
{"id": "loss", "name": "Pipe Loss...", "help": "...", "script": "loss.txt", "computes": true,
 "rows": [{"key": "speed", "label": "Speed", "kind": "number", "quantity": "speed", "value": 100}]}
```

Its script cannot change the part, and its dialog offers more:

- **Vary a value** computes the results for up to 21 values of one row and draws the chosen result. It offers the rows that are there.
- **Keep in the part** stores the values and everything shown under a name. When you open the command again, you can
  choose the computation, change its values and press OK to replace it.
- **Results are parameters of the part** makes a parameter of each result, for example `Feed pipe Loss`. Formulas can use it.

A kept computation does not follow the part: open it and press OK to compute it again. The report of an analysis of the part
contains it.

Quantities and the units a script reads and gives them in:

| Unit | Quantities |
|---|---|
| mm, degrees, mm², mm³, mm⁴ | `length`, `angle` (as rows these two are kinds: `"kind": "length"`), `area`, `volume`, `second_moment` |
| kg, kg/m³, kg·mm² | `mass`, `density`, `inertia` |
| N, N·m, MPa, J, N/mm³, MPa·√m | `force`, `moment`, `pressure` (also stress), `energy`, `stiffness`, `stress_intensity` |
| K, W, W/m², W/(m²·K), W/cm³ | `temperature`, `temperature_difference`, `power`, `heat_flux`, `heat_transfer`, `heat_density` |
| s, Hz, GHz, mm/s, m/s², rpm, rad/s² | `time`, `frequency`, `wave_frequency`, `speed`, `acceleration`, `turning_speed`, `angular_acceleration` |
| V, A, A/mm², ohm, pF, mH, nC, kV/mm | `voltage`, `current`, `current_density`, `resistance`, `capacitance`, `inductance`, `charge`, `electric_field` |
| T, kA/m, mWb | `flux_density`, `magnetic_field`, `magnetic_flux` |
| Pa, dB, lx, lm, cd | `sound_pressure`, `level`, `illuminance`, `luminous_flux`, `luminous_intensity` |

### Results that can be edited later

The part remembers the plugin, its version and the values in the dialog, so users can reopen your command without any
extra work on your side. The script then runs as if for the first time, on the part as it was before. The new features
replace the old ones by type and order: the first new sketch replaces the first old one, the second pad replaces the
second pad, and so on. For this to work:

- Create the features in the same order whatever the values are, and optional ones last.
- Keep the `key` of each row and the `id` of each command when you publish a new version. A new row starts with its
  default `value`.
- Get values from the dialog, not from questions (`ask`), because answers are not stored.
- Do not rely on updating tables, rules and checks: those that a script creates cannot be replaced in place.

### Blocks

A block needs `id`, `version`, `title`, `summary`, `inputs`, `outputs` and `script`, and a `group` that sets its place in
the palette. A port has a `name` and a `kind` (`number`, `integer`, `bool`, `text`, `point`, `vector`). You can also give it a
default `value`, a description in `about`, and `"list": true` to receive the whole list at once. The script reads
`value("input")` and writes `give("output", x)`. Points are lists of three numbers. Increase `version` whenever you change
the ports or what the block does.
