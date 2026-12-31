# Generators

A generator is a separate program that makes a shape for OpenKangal: it gets the values and the geometry you choose in a
dialog and gives back a solid, a mesh, voxels, an expression or commands. It can be written in any language.

## Use a generator

A generator is installed like any [plugin](plugins.md): copy its folder into the `plugins` folder, restart, and turn it on in
**Tools > Plugins...**. Turn it on only if you trust who made it: its program can do whatever you can do on this computer.
While a generator is on, the ribbon has a tab **Generate** in the workbenches it names.

1. Start its command and fill in the dialog. A box such as *Keep free* may take several bodies; click one again to take it out.
2. Click OK. A small window shows how far the generator is; you can go on working, or click **Stop**.
3. The result appears in the tree as one undo step. If you have a dialog or a sketch open, it waits until you close it.

Double-click the result to open the dialog with the same values, change them and click OK to generate it again. The part
stores the shape, the values and the version of the generator, so it opens on any computer without the generator.

## Write a generator

The complete example [ribbed-plate](../examples/plugins/ribbed-plate) makes a plate with ribs in about 150 lines of Python.

In `plugin.json`, the command has a `program` instead of a `script`: the program and what it is started with. The program is
found by its name (`python`), or it is a file in the plugin's folder. The plugin needs the permission `run_program`, and
`change_document` to put anything into the part.

```
"may": ["change_document", "run_program"],
"commands": [{"id": "plate", "name": "Ribbed Plate...", "help": "...", "program": ["python", "ribs.py"], "rows": [...]}]
```

The rows are those of [plugins](plugins.md#commands): numbers with units, choices, texts, faces, edges, bodies. A `pick` with
`"many": true` takes several objects. A region to keep free is a row that takes bodies.

### Interface, version 1

The program is started in the plugin's folder when the user clicks OK. Each message is one line of JSON.

**It reads one line from its input:**

| Entry | Meaning |
|---|---|
| `openkangal_generator` | 1, the version of this interface |
| `do` | `generate` |
| `generator`, `version` | the `id` of the command and the version of the plugin |
| `again` | true when an earlier result is made again |
| `values` | the rows by `key`; lengths in mm, angles in degrees, `null` for a row that is hidden or empty |
| `part` | the name of a file with the whole part |
| `folder` | the folder for all files of this run. It is deleted afterwards |
| `agent` | how to start the program without a window: its path and `--mcp`, in a list |

A picked object is a map, and a row with `many` a list of them. Besides `feature` and, for a face or edge, `name`, it has:

| Picked | Entries |
|---|---|
| body | `box` (its two corners), `stl`, and `step` if it is a solid: names of files in `folder` |
| face | `stl`, and `plane` with `at` and `normal` if it is flat |
| edge | `lines`: pairs of points along it |

**It writes any number of progress lines, then one line that ends the run.** Lines that are not JSON are ignored.

| Line | Meaning |
|---|---|
| `{"progress": 0.4, "says": "ribs"}` | how far it is, from 0 to 1, and what it does. Both are optional |
| `{"failed": "The plate is too thin"}` | it gives up; the user sees this text |
| `{"done": {"results": [...], "says": "3 ribs"}}` | the result, and a text for the status bar |

Each entry of `results` has a `kind` and may have a `name`:

| `kind` | Entries |
|---|---|
| `solid` | `file`: a STEP file |
| `mesh` | `file`: an STL file in mm |
| `voxels` | `file`: distances to the surface in mm, negative inside, as 32-bit little-endian numbers, x fastest, then y, then z. `dims` (how many along x, y, z), `cell` (their spacing), `origin` (the first one) |
| `expression` | `expression`: as in the Expression row of Generative Texture. `inputs`: the rows whose bodies it uses as `in0`, `in1` |

Instead of, or together with, shapes it can give commands: `"script"`, a [macro](macros.md). The script puts the shapes into
the part with `place(1)`, `place(2)`, which return the new features. Without a script all shapes are placed in order.

**To stop it**, the program sends the line `{"do": "stop"}` and closes the input. A generator that has not ended after one and a
half seconds is ended.

### Ask the program

A generator can measure, mesh and compute studies: start the program named in `agent`, open the file `part` and call its
[tools](agents.md) over input and output. No window opens. One tool is meant for this: `try_variants` sets many sets of
parameters one after the other and returns, for each, what the same calls answer.

```
{"variants": [{"Height": 10}, {"Height": 20}], "calls": [{"tool": "get_state"}]}
```
