# For agents and scripts

`openkangal --mcp` is the program without a window. It speaks the Model Context Protocol (MCP) and offers every command,
dialog and value of the window, with the same names, the same checks and the same error messages. This page is for
whoever drives it, whether that is a language model or a script. For the protocol, limits and security, see
[design/mcp.md](../design/mcp.md).

## Start it

| | Command | How to connect |
|---|---|---|
| Without a window | `openkangal --mcp` | JSON-RPC over stdin and stdout, one message per line |
| Without a window, over HTTP | `openkangal --mcp --http 8765 --root DIR` | `POST http://127.0.0.1:8765/mcp`; files stay inside DIR |
| In the window that a person is using | `openkangal --mcp-port 8765` | the same address; you both work on the same document |

An MCP client only needs the command or the address. Most clients accept an entry like one of these:

```json
{"mcpServers": {"openkangal": {"command": "openkangal", "args": ["--mcp"]}}}
{"mcpServers": {"openkangal": {"type": "http", "url": "http://127.0.0.1:8765/mcp"}}}
```

| Where | How |
|---|---|
| Windows, macOS, Linux | The command is the same on every system (`openkangal.exe` on Windows). Give the full path if it is not in the search path. `--mcp` has to be the first word after it |
| From source | Run `cargo build --release -p kangal-app`. The program is then in `target/release` |
| Another machine | The port only accepts connections from its own machine and is not encrypted. Set `OPENKANGAL_MCP_TOKEN` there and open a tunnel with `ssh -L 8765:127.0.0.1:8765 user@machine`. The address stays the same; add the header `Authorization: Bearer <token>`. Alternatively, let the client start `ssh user@machine openkangal --mcp` as its command. File paths refer to the remote machine |
| In a browser | The web version does not open a port, so nothing can connect to it. Install the program on a computer instead |

If you write the messages yourself, start with these three:

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"script","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"abilities","arguments":{}}}
```

Answers are text containing JSON; pictures are returned as image content. `isError` means that a call was refused.

The program includes this page and every chapter of the guide. Read the resource `openkangal://guide`, or
`openkangal://guide/sketcher` for a single chapter.

For assistants that read files instead, there is [skill/SKILL.md](skill/SKILL.md), with one page for each kind of task.

## The map

`abilities` shows what the program can do and leads to everything else:

```text
abilities {}                                     all kinds of tasks, and what is possible with the open document
abilities {"aim":"will this bracket hold 500 N"}   what matches your words
abilities {"at":"strength"}                      one kind of task: how to begin, commands, limits, recipe
abilities {"at":"pad"}                           one command, with the keys of its dialog
abilities {"at":"recipe/sketch-and-pad"}         calls that run as written
abilities {"at":"guide/sketcher"}                a chapter of the guide
```

The initial list of tools is short. `tool_sets {"on":"parameters"}` turns on another set and returns the arguments of its
tools. If your client cannot pick up new tools while it is running, call them through
`call_tool {"tool":"list_parameters","arguments":{}}`, or start the program with `--tools all`. The recipes below use tools
from all sets.

## The basic loop

Work the way a person does at the window:

1. **Read the state.** `get_state` returns everything: tree, dialog, selection and errors. The answer is long, so read it
   at the start and when you are lost, not after every step.
2. **Start a command.** Use `run_command` with its id. To find an id, use `list_commands` with a `query`. To learn how
   a command works, use `get_tool_help`.
3. **Fill in the dialog.** The reply lists the `fields` with key, label, unit and options. Fill a selection box with a
   click (`click_feature`, `click_sub`) and a value with `set_field`. The reply contains `can_ok`, or `why_not`.
4. **Finish with `ok`** or `cancel`. If you start another command, the current one ends and its values are lost.
5. **Check the result.** If the command was refused, `failed` gives the reason. `volumes` gives the volume before and after.
   A pad that adds nothing or a hole that removes nothing is a mistake, even if there was no error. After a larger step, look
   at the model with `render_shaded`.

Good to know:

- Lengths are in mm, angles in degrees, forces in N and stresses in MPa.
- For a choice, send its text or its key. For a list, send the text of the row, or as much of it as no
  other row has, or its number, counted from 0; read the rows in the
  state first.
- Buttons in a dialog are fields too. To press one, use `set_field` with `true`.
- Each `ok` is one undo step. To undo it, send `run_command` with `undo`.
- Every document has a number, which `list_documents` shows. Tools act on the document in front unless you
  specify `document`.

## Choosing faces and edges

Do not guess an index. `find_subs` searches by geometry and returns names:

```text
find_subs {"kind":"face","normal":[0,0,1]}            faces that look up
find_subs {"kind":"face","type":"cylinder","radius":12.5}   the wall of a bore
find_subs {"kind":"edge","type":"circle","radius":25}
find_subs {"kind":"face","near":[0,0,42],"limit":1}   the nearest one
```

`list_subs` lists everything on a body. A name such as `Face(Pad.1:EndCap.1)` says which feature created the face. It stays
the same when the part changes, while an index may not. Pass the name to `click_sub`. If the exact point matters, for
example because a hole is placed where you click, add it as `at`.

In products and analyses, names use feature numbers instead, such as `Face(#6:EndCap.1)`. Get them with `find_subs` in that
document. In a product, `feature` is the instance, such as `flange.1`. To use a part's planes, axes and points in
constraints, put the component in front: `click_feature {"feature":"flange.1\\xy plane"}`.
`list_components {"elements_of":"flange.1"}` lists them.

`list_components` also says what counts of a component: `off`, `not_listed`, `weightless`, `lifted`, `typed_mass_kg` and
`number`, each only when set. Set them with `asm_component_state`.

## Files

- `save_file` with a `path` saves to a new file; without one, it saves to the current file. Extensions: `.kpart`,
  `.kproduct`, `.kdraw`, `.kanalysis`, `.kgraph`. A name without a folder goes into the folder the program was started in.
  If somebody else changed the file since you opened or saved it, nothing is written and `answer` decides: `yes`,
  `other_name` with a `path`, `open_theirs` or `cancel`.
  A path where another file is already is refused; `overwrite` true writes over it. The same holds for every tool that
  writes to a `path`. A file made by another version of the program is never written over: choose another name.
- `open_file` opens these files as well as STEP and STL. `close_document` refuses to close a document with unsaved changes
  unless you pass `discard`.
- `import_file` adds a STEP or STL file to the part. While a sketch is open it takes a DXF or SVG file, and in a drawing
  a DXF file: the dialog opens with the file in it, then `ok` or a click places it.
- `export_file` writes STEP, IGES, STL, OBJ and 3MF, and drawings as PDF, SVG or DXF. The extension decides the
  format. In a part, `.dxf` is the selected flat face or sketch.
- `new_document` takes `units` (mm, m, cm, in, ft-in) for a document that keeps its own. Numbers you send and
  receive stay in millimetres and degrees.
- `export_file` writes STEP, IGES, STL, OBJ, 3MF and glb (a light copy to look at, of a product too), and drawings as PDF, SVG or DXF. The extension decides the
  format.
- `get_document_text` returns the document as text, without a file.

Save after every step that works. It costs nothing, and you can always go back to the last good state.

## Pictures

`render_shaded` returns a PNG and does not need a window (`view`: iso, front, top, ...; `size`). `render` returns lines as
SVG or, for a drawing, the sheet. `pick_point` tells you what is under a pixel of such a picture, and also the value
there while Draft or Curvature Analysis is open.
While a Section is on, `render_shaded` and `pick_point` follow it: the model is cut open as in the window. `whole` true shows all of it.

```text
render_shaded {"from":[1,-2,0.5],"size":800}          from any side: the direction from the model to the eye
render_shaded {"view":"front","on":"Pocket.1","zoom":2}   one feature, twice as near
render_shaded {"view":"iso","path":"look/plate.png"}  into a file
pick_point {"from":[1,-2,0.5],"size":800,"x":410,"y":300}   the same picture, one pixel of it
```

`screenshot` shows the window as the user sees it, with dialogs, tree and messages. It only works when there is a window.
`screenshot {"scale":0.5}` is enough to check the layout and quicker to read. For the text in it, `get_state` is the better
source: it contains the prompt, the dialog and the messages, with `help` next to each row.

## The window

`recent_files` returns the list on the start page. `program_window` reports and changes the size of the window, closes
windows that cover the model and filters the tree.

You never need a mouse. Everything a person can do in the window is available as a tool or a command:

```text
set_toolbar_layout {"toolbar":"tb_view","dock":"left"}      moves a toolbar; get_state names them
set_toolbar_layout {"toolbar":"tb_view","dock":"floating","x":200,"y":80}
set_toolbar_layout {"reset":true}                           everything back in its place
activate {"feature":"Pad.1"}                                a double-click, also on a group or a formula
sketch_point {"x":20,"y":5,"snap":"middle"}                 the snaps of the sketch menu
run_command {"command":"hide_show","on":["flange.1"]}       puts away what covers a face
```

If a command is greyed out, `why_not` in `list_commands` and the answer of `run_command` say why. Some things are left to
the person: turning on plugins, approving macros that came with a part, sending a problem report, and the settings that
say where the program connects and which folders it reads by itself (`person_only` in `get_settings`; you can read them).
`problem_report` only writes the report and saves it as a file. In the window, *Update* reads only files inside your own
folder; for another one ask the person to press Update.

## Long-running calls

An analysis or a design loop can take minutes. The call returns when it has finished, so give your client a long timeout.
Over HTTP, a call that takes longer than a minute is answered with "still running" while the work continues. Poll
`running_work` until `busy` is false, and do not send the command again: it answers at once and briefly, and gives the
answer of the call as `answer` when it has ended. The answer is kept for you until you call another tool. Clients that
send a progress token receive progress messages.
`stop_calls` stops whatever you have running, like Cancel in the window. If you connected again since, `running_stops` is
false in its answer; `stop_calls {"all":true}` then stops the calls of every client. Try things out with a coarse mesh first.

To go on while studies are computed, set `f_ana_in_list` in `ana_compute` before `ok`. The call returns at once;
`running_work` then has `runs`, a row for each study with `state` (waiting, running, done, failed, stopped), `text` and
`seconds`, and `runs_go`, which is false when nothing is left to do. `ana_run_list` orders, holds and stops them.

```
run_command {"command":"ana_compute"}
set_field {"key":"f_ana_in_list","value":true}
ok {}
running_work {}
```

A script that only needs the numbers of a file can start [`openkangal-run`](command-line.md) instead.

## Questions at startup

After a crash, the window asks whether to recover documents, and the question covers the model. `get_state` reports it as
`recovery_question`. Close it with `answer_recovery {"answer":"later"}`, which keeps every record. `list_recovery` shows
what the records contain; `answer_recovery {"answer":"recover"}` opens them, or only some of them if you pass `keys`. Never
discard records unless the user asks you to. Answer a question about unsaved changes with `answer {"reply":"yes"}`, `no` or
`cancel`, and close a message with `dismiss_notice`.

At its first start the window also says, for some seconds, that it asks the site for notices once a day. `get_state`
reports this as `first_word_on_notices` until a person has answered it in the panel of messages. No tool answers it, and
it gets in the way of nothing: go on with your work.

What the program told in this run, failed features, refusals, warnings, computations that ended, is listed by `messages`,
the newest first. The person sees the same list behind the bell at the upper right of the window.

## Recipes

Each line is a tool and its arguments. The recipes work exactly as written, in this order, because later ones open files
that earlier ones created. `python tools/guide.py --try openkangal-mcp` runs all of them; add a number to run just
one.

### 1. Sketch and pad

A round plate with a boss. `click_element` and `edit_constraint` use the ids that `get_state` lists under `sketch`.

```jsonl
new_document {}
run_command {"command":"sketch"}
click_feature {"feature":"xy plane"}
run_command {"command":"circle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":48,"y":0}
run_command {"command":"constraint"}
click_element {"element":1}
sketch_point {"x":60,"y":30}
edit_constraint {"constraint":2}
set_field {"key":"f_value","value":100}
ok {}
run_command {"command":"exit_sketch"}
run_command {"command":"pad"}
set_field {"key":"f_length","value":12}
ok {}
run_command {"command":"sketch"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Pad.1:EndCap.1)"}
run_command {"command":"circle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":25,"y":0}
run_command {"command":"exit_sketch"}
run_command {"command":"pad"}
set_field {"key":"f_length","value":30}
ok {}
save_file {"path":"flange.kpart"}
```

The volume is 153 153 mm³. A sketch is fully defined when `sketch.solve` says `iso`.

### 2. Holes on a circle, fillet, material

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"hole"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Pad.2:EndCap.1)","at":[0,0,42]}
set_field {"key":"f_hole_extension","value":"Up to last"}
set_field {"key":"f_hole_diameter","value":25}
ok {}
run_command {"command":"hole"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Pad.1:EndCap.1)","at":[38,0,12]}
set_field {"key":"f_hole_extension","value":"Up to last"}
set_field {"key":"f_hole_diameter","value":11}
ok {}
run_command {"command":"circ_pattern"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Hole.1:Side.1)"}
set_field {"key":"f_cp_mode","value":"Complete crown"}
set_field {"key":"f_cp_instances","value":6}
ok {}
run_command {"command":"edge_fillet"}
click_sub {"feature":"PartBody","kind":"edge","name":"Edge(Pad.1:EndCap.1,Pad.2:Side.1)"}
set_field {"key":"f_fillet_radius","value":5}
ok {}
run_command {"command":"apply_material"}
set_field {"key":"f_mat_search","value":"S355"}
set_field {"key":"f_mat_list","value":"Steel S355"}
ok {}
save_file {}
```

`solids` in the state now reports 126 574 mm³ and 0.994 kg. Circular Pattern takes the last feature automatically; the
wall of the bore provides the axis.

### 3. Assembly with constraints

A shaft with a collar, inserted into the flange from below.

```jsonl
new_document {}
run_command {"command":"sketch"}
click_feature {"feature":"xy plane"}
run_command {"command":"circle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":12.5,"y":0}
run_command {"command":"exit_sketch"}
run_command {"command":"pad"}
set_field {"key":"f_length","value":90}
ok {}
run_command {"command":"sketch"}
click_feature {"feature":"xy plane"}
run_command {"command":"circle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":20,"y":0}
run_command {"command":"exit_sketch"}
run_command {"command":"pad"}
set_field {"key":"f_length","value":8}
ok {}
save_file {"path":"shaft.kpart"}
new_document {"kind":"product"}
insert_components {"paths":["flange.kpart","shaft.kpart"]}
run_command {"command":"asm_fix"}
click_feature {"feature":"flange.1"}
ok {}
run_command {"command":"asm_coincidence"}
click_sub {"feature":"flange.1","kind":"face","name":"Face(#10:Side.1)"}
click_sub {"feature":"shaft.1","kind":"face","name":"Face(#6:Side.1)"}
ok {}
run_command {"command":"asm_contact"}
click_sub {"feature":"flange.1","kind":"face","name":"Face(#6:StartCap.1)"}
click_sub {"feature":"shaft.1","kind":"face","name":"Face(#8:EndCap.1)"}
ok {}
run_command {"command":"asm_update"}
list_constraints {}
run_command {"command":"asm_clash"}
set_field {"key":"f_clash_apply","value":true}
cancel {}
save_file {"path":"flange_with_shaft.kproduct"}
```

`list_constraints` reports `satisfied` for each constraint and how freely the parts can still move: the shaft has one
degree of freedom left, its rotation. The clash check finds one contact and no clashes.

### 4. Drawing with dimensions

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"new_drawing"}
set_field {"key":"f_drw_paper","value":"A3 ISO"}
set_field {"key":"f_drw_title","value":"Flange"}
ok {}
run_command {"command":"drw_front_view"}
set_field {"key":"f_drw_plane","value":"ZX plane"}
set_field {"key":"f_drw_with","value":"From the left and above, isometric"}
set_field {"key":"f_drw_axes","value":true}
set_field {"key":"f_drw_center_marks","value":true}
ok {}
run_command {"command":"drw_generate_dimensions"}
ok {}
save_file {"path":"flange.kdraw"}
export_file {"path":"flange.pdf"}
```

Look at the sheet with `render`. The dimensions come from the sketches and features. Anything that no feature defines,
such as the bolt circle here, you add with `drw_dimension`.

**Picking elements yourself.** Under `drawing`, `get_state` lists the sheets with their views, dimensions, notes and tables:
id, name, scale and the `box` on the sheet, in mm from its lower left corner. You can use the names and ids in
`click_feature`, a selection box, `activate` and `drag`. The lines of a view are called `Edge.1`, `Edge.2` and so on;
`find_subs` with the view finds them and `click_sub` clicks one. A position on the sheet is a `sketch_point`.

```text
run_command {"command":"drw_section_view"}
click_feature {"feature":"Front view"}
sketch_point {"at":[150,180]}
sketch_point {"at":[290,180]}
find_subs {"feature":"Front view","type":"circle","radius":12.5}
run_command {"command":"drw_dimension"}
click_sub {"feature":"Front view","name":"Edge.7"}
sketch_point {"at":[300,240]}
run_command {"command":"drw_text"}
set_field {"key":"f_drw_text","value":"Break sharp edges"}
sketch_point {"at":[40,60]}
drag {"targets":[{"feature":"Front view","by":[0,15]}]}
```

`Edge.7.start`, `.end`, `.middle` and `.center` are points of a line or circle; two points give a distance. Always take
the names from the last answer, because a view renames its lines when it is projected again. If two dimensions show the same
text, use their ids. When you move a view, the views aligned with it move too.
A view with `slanted` (an isometric one) refuses lengths, angles and coordinates, because they are not true on it. Older
dimensions there carry `not_true`: make them again in another view.

### 5. Static study with a mesh check

The flange stands on its plate, and 20 kN push the boss sideways. A new study is not connected to anything: `connect`
gives it geometry, material and mesh.

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"new_analysis"}
ok {}
study_map_edit {"edit":"add","kind":"ana_case_static"}
study_map_edit {"edit":"connect","source":"all","to":"Static.1"}
study_map_edit {"edit":"open","study":"Static.1"}
run_command {"command":"ana_clamp"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(#6:StartCap.1)"}
ok {}
run_command {"command":"ana_force"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(#8:EndCap.1)"}
set_field {"key":"f_ana_force_x","value":20000}
ok {}
run_command {"command":"ana_mesh"}
set_field {"key":"f_ana_size","value":8}
ok {}
run_command {"command":"ana_compute"}
ok {}
cancel {}
run_command {"command":"ana_mesh"}
set_field {"key":"f_ana_size","value":6}
ok {}
run_command {"command":"ana_compute"}
ok {}
cancel {}
study_map {}
save_file {"path":"flange_strength.kanalysis"}
```

After `ok`, the reply of `ana_compute` contains the results: the largest displacement, the largest stress and its location, the
reactions and the estimated error of the mesh. With 6 mm elements the stress is 92.4 MPa, with 4 mm elements 92.3 MPa, so
the mesh is fine enough. A stress that keeps rising as you refine the mesh is at a sharp corner or a support and means
nothing. `ana_solution_quality` explains this in words. Before you compute, `study_map` lists what is missing.

The force and the moment through cuts are read along a path. The table `f_ana_cut_table` and the charts come with the reply:

```text
run_command {"command":"ana_path"}
set_field {"key":"f_ana_path_read","value":"ana_read_cuts"}
set_field {"key":"f_ana_from_x","value":10}
set_field {"key":"f_ana_end_x","value":110}
set_field {"key":"f_ana_cut_count","value":11}
ok {}
```

`study_map_edit` can do everything a click on a card can: `settings` and `step` open the dialog, `compute` computes one study
together with its inputs, and `move` and `arrange` position the cards.

```text
study_map_edit {"edit":"step","study":"Static.1","step":"mesh"}
study_map_edit {"edit":"compute","study":"Static.1"}
study_map_edit {"edit":"move","study":"Static.1","at":[400,0]}
```

### 6. Design loop

How large can the bore be so that the flange is as light as possible and the stress stays below 120 MPa? The loop changes
the part, computes the study and continues.

```jsonl
open_file {"path":"flange_strength.kanalysis"}
run_command {"command":"new_design_graph"}
graph_edit {"edits":[{"edit":"add_node","type":"loop.variable@1","at":[0,0]},{"edit":"set_option","node":1,"name":"of","value":{"Text":"flange\\Hole.1\\Diameter"}},{"edit":"set_option","node":1,"name":"low","value":{"Number":20}},{"edit":"set_option","node":1,"name":"high","value":{"Number":44}},{"edit":"set_option","node":1,"name":"step","value":{"Number":4}}]}
graph_edit {"edits":[{"edit":"add_node","type":"design.study_result@1","at":[320,0]},{"edit":"set_option","node":2,"name":"study","value":{"Text":"flange_strength\\Static.1"}},{"edit":"set_option","node":2,"name":"number","value":{"Text":"max_von_mises"}}]}
graph_edit {"edits":[{"edit":"add_node","type":"design.study_result@1","at":[320,200]},{"edit":"set_option","node":3,"name":"study","value":{"Text":"flange_strength\\Static.1"}},{"edit":"set_option","node":3,"name":"number","value":{"Text":"mass"}}]}
graph_edit {"edits":[{"edit":"add_node","type":"loop.requirement@1","at":[640,0]},{"edit":"set_constant","node":4,"port":"limit","values":[{"Number":120}]},{"edit":"connect","from":{"node":2,"port":"value"},"to":{"node":4,"port":"value"}}]}
graph_edit {"edits":[{"edit":"add_node","type":"loop.goal_search@1","at":[940,100]},{"edit":"set_option","node":5,"name":"most","value":{"Integer":6}},{"edit":"connect","from":{"node":3,"port":"value"},"to":{"node":5,"port":"least"}},{"edit":"connect","from":{"node":4,"port":"use"},"to":{"node":5,"port":"limits"}}]}
run_command {"command":"graph_run"}
graph_read {}
save_file {"path":"flange_bore.kgraph"}
```

The run computes the study six times and takes a few minutes; a coarser mesh in recipe 5 makes it faster. Afterwards,
`graph_read` lists the `rounds` with their dimensions, whether the limit `holds`, and the `best` round, counted from 0: a bore of
36 mm meets the limit, 40 mm does not. Before the run, it lists the `dimensions` and `studies` that blocks can use. The part
itself does not change until you call `graph_apply`.

### 7. Artisan graph

A body built from blocks and controlled by a parameter of the part. `artisan_read` without arguments lists every block with
its inputs, outputs and options.

```jsonl
new_document {}
add_parameter {"kind":"Length","name":"Radius","value":30}
artisan_create {}
artisan_edit {"feature":"Artisan.1","edits":[{"edit":"add_node","type":"part.parameter@1","at":[0,0]},{"edit":"add_node","type":"curve.polygon@1","at":[200,0]},{"edit":"add_node","type":"solid.extrude@1","at":[400,0]},{"edit":"add_node","type":"part.output@1","at":[600,0]}]}
artisan_edit {"feature":"Artisan.1","edits":[{"edit":"set_option","node":1,"name":"parameter","value":{"Text":"Radius"}},{"edit":"set_constant","node":2,"port":"sides","values":[{"Integer":6}]},{"edit":"set_constant","node":3,"port":"height","values":[{"Number":15}]},{"edit":"connect","from":{"node":1,"port":"value"},"to":{"node":2,"port":"radius"}},{"edit":"connect","from":{"node":2,"port":"curve"},"to":{"node":3,"port":"profile"}},{"edit":"connect","from":{"node":3,"port":"body"},"to":{"node":4,"port":"geometry"}}]}
set_parameter {"parameter":"Radius","value":40}
artisan_read {"feature":"Artisan.1"}
save_file {"path":"hexagon.kpart"}
```

The reply to `add_node` contains the number of the new block. `states` in the last answer shows whether each block is `ok`. The
volume grew from 35 074 to 62 354 mm³.

`ready_graphs` lists ready-made graphs and opens one. `catalogue_file` fills a block of items from a table:
`{"action":"fill","feature":"Artisan.1","node":1,"path":"screws.csv"}`.

### 8. Macro with values

A macro carries out many steps in one call and counts as one undo step. For the language, see [Macros](macros.md).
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

### 9. Export

```jsonl
open_file {"path":"flange.kpart"}
export_file {"path":"flange.step"}
export_file {"path":"flange.stl","linear_tolerance":0.05}
export_file {"path":"flange.3mf"}
render_shaded {"view":"iso","size":600}
```

STEP keeps the exact shape. STL and 3MF consist of triangles; the tolerance is the largest distance, in mm, between them
and the part.

### 10. Reading an error (refused on purpose)

A 60 mm fillet does not fit on this plate.

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"edge_fillet"}
click_sub {"feature":"PartBody","kind":"edge","name":"Edge(Pad.1:EndCap.1,Pad.1:Side.1)"}
set_field {"key":"f_fillet_radius","value":60}
ok {}
cancel {}
```

`failed` says "This edge cannot be filleted yet". The `f_fillet_state` row of the dialog has the details: which edge, why, and
what to do, "use a radius below the round's". The dialog stays open, so you can set another value and send `ok` again, or
`cancel`. If a feature worked at first and failed later, `failed_features` in the state gives the reason. Report what you could
not do, and do not leave a failed feature in the tree.

### 11. Sheet metal bracket

A plate with two flanges and a hole. It is checked, then saved as a flat pattern for the laser cutter.

```jsonl
new_document {}
run_command {"command":"sm_parameters"}
set_field {"key":"f_sm_thickness","value":2}
ok {}
run_command {"command":"sketch"}
click_feature {"feature":"xy plane"}
run_command {"command":"rectangle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":80,"y":50}
run_command {"command":"exit_sketch"}
run_command {"command":"sm_wall"}
ok {}
run_command {"command":"sm_wall_on_edge"}
click_sub {"feature":"PartBody","kind":"edge","name":"Edge(Wall.1:EndCap.1,Wall.1:Side.2)"}
click_sub {"feature":"PartBody","kind":"edge","name":"Edge(Wall.1:EndCap.1,Wall.1:Side.4)"}
set_field {"key":"f_sm_wall_on_edge_height","value":30}
ok {}
run_command {"command":"sketch"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Wall.1:EndCap.1)"}
run_command {"command":"circle"}
sketch_point {"x":40,"y":25}
sketch_point {"x":46,"y":25}
run_command {"command":"exit_sketch"}
run_command {"command":"sm_cutout"}
ok {}
run_command {"command":"make_sheet"}
cancel {}
run_command {"command":"sm_flat_dxf"}
ok {"path":"bracket_flat.dxf"}
save_file {"path":"bracket.kpart"}
```

The blank measures 131.1 mm by 50 mm. Openings of Cutout and round holes square through a wall are in the flat pattern; what other tools
cut is named by the check.

### 12. A surface made thick

```jsonl
new_document {}
run_command {"command":"sketch"}
click_feature {"feature":"yz plane"}
run_command {"command":"spline"}
sketch_point {"x":0,"y":0}
sketch_point {"x":30,"y":15}
sketch_point {"x":60,"y":0}
sketch_point {"x":90,"y":10}
sketch_double_click {}
run_command {"command":"exit_sketch"}
run_command {"command":"gsd_extrude"}
set_field {"key":"f_gsd_limit1","value":80}
ok {}
run_command {"command":"pd_thick_surface"}
set_field {"key":"f_pd_thick_surface_first","value":2}
ok {}
save_file {"path":"shell.kpart"}
```

A double-click ends the spline. The surface itself has an area but no volume; thickening it creates a solid body.

### 13. A bore driven by a parameter

```jsonl
open_file {"path":"flange.kpart"}
add_parameter {"kind":"Length","name":"Bore","value":25}
set_formula {"parameter":"Hole.1\\Diameter","formula":"Bore"}
set_formula {"parameter":"Pad.2\\FirstLimit\\Length","formula":"Bore + 5mm"}
set_parameter {"parameter":"Bore","value":30}
list_parameters {}
save_file {"path":"flange_sized.kpart"}
```

The boss follows the bore: with a bore of 30 mm, it is 35 mm high. `list_parameters` lists every number that a formula can
control.

### 14. How can it be made

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"make_check"}
cancel {}
run_command {"command":"make_machining"}
cancel {}
```

The first reply has a row for each process, with its findings, time and cost. The second lists the findings for machining, each
with the measured value and the limit. Costs stay empty until you enter your shop's prices in `make_shop`.

### 15. Natural frequencies

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"new_analysis"}
ok {}
study_map_edit {"edit":"add","kind":"ana_case_frequency"}
study_map_edit {"edit":"connect","source":"all","to":"Natural Frequencies.1"}
study_map_edit {"edit":"open","study":"Natural Frequencies.1"}
run_command {"command":"ana_clamp"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(#6:StartCap.1)"}
ok {}
run_command {"command":"ana_mesh"}
set_field {"key":"f_ana_size","value":10}
ok {}
run_command {"command":"ana_compute"}
ok {}
cancel {}
save_file {"path":"flange_ringing.kanalysis"}
```

The reply to `ok` lists the modes, each with its frequency in Hz and the direction in which most of the mass moves.

### 16. Steady heat

The underside is held at 80 °C, and air at 20 °C cools the boss. Enter temperatures in K.

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"new_analysis"}
ok {}
study_map_edit {"edit":"add","kind":"ana_case_heat"}
study_map_edit {"edit":"connect","source":"all","to":"Steady Heat.1"}
study_map_edit {"edit":"open","study":"Steady Heat.1"}
run_command {"command":"ana_fixed_temperature"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(#6:StartCap.1)"}
set_field {"key":"f_ana_degrees","value":353.15}
ok {}
run_command {"command":"ana_convection"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(#8:EndCap.1)"}
set_field {"key":"f_ana_film","value":25}
set_field {"key":"f_ana_around","value":293.15}
ok {}
run_command {"command":"ana_mesh"}
set_field {"key":"f_ana_size","value":10}
ok {}
run_command {"command":"ana_compute"}
ok {}
cancel {}
save_file {"path":"flange_warm.kanalysis"}
```

### 17. A block filled with a gyroid

```jsonl
new_document {}
run_command {"command":"sketch"}
click_feature {"feature":"xy plane"}
run_command {"command":"rectangle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":30,"y":20}
run_command {"command":"exit_sketch"}
run_command {"command":"pad"}
set_field {"key":"f_length","value":20}
ok {}
run_command {"command":"gt_tpms_fill"}
set_field {"key":"f_gt_cell","value":10}
set_field {"key":"f_gt_wall","value":1.5}
ok {}
save_file {"path":"gyroid.kpart"}
```

`gt_convert_mesh` turns the result into a triangle mesh for a 3D printer. Start with a coarse tolerance.

### 18. A screw from the library

```jsonl
open_file {"path":"flange_with_shaft.kproduct"}
run_command {"command":"asm_standard_parts"}
set_field {"key":"f_std_search","value":"M10 hex"}
ok {}
list_components {}
save_file {"path":"flange_with_screw.kproduct"}
```

If you click the wall of a hole before `ok`, the screw is placed there and takes its size from the hole. Otherwise it is placed
at the origin.

## When it does not work

A result looks wrong, or the program does something else than it says: [trust a result, report a fault](trust.md).

| Message or symptom | Cause and solution |
|---|---|
| `no field 'x'; fields: ...` | The key is wrong, or the command is not running. The reply lists the valid keys |
| `not available now` | The command belongs to another workbench or needs a selection. `list_commands` says where to find it |
| `no face, edge or vertex named ...` | The part has changed, or you are using a name from a part in a product or an analysis. Call `find_subs` again |
| `can_ok: false` | `why_not` says what is missing |
| `can_ok: null` with `computing` | The window is still computing the result. `get_state` and `ok` both wait for it |
| The volume did not change | The feature points the wrong way (`f_reversed`), or a pocket lies outside the part |
| A sketch jumps when you add a dimension | It was not fully defined there. Work outwards from the origin, one constraint at a time |
