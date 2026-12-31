# What a person can do, an agent can do

Nobody should have to move the mouse for an agent. Whatever the window offers is reached over the
agent interface ([mcp.md](mcp.md)) too: the window and the interface report the same events to the same
session. This note says where each way is and what stays with a person. The guide for users of the interface is [agents.md](../guide/agents.md).

## How it stays so

`crates/kangal-mcp/tests/window_parity` reads the sources of the core, the window and the interface. It
fails when

- the window calls a method that changes a session, a workspace, the interface or the recovery keeper,
  and the interface neither calls it nor has a line for it in `ways.rs` (the tool or command that does
  the same, or why only a window needs it);
- a new window or question opens that has no line there;
- a line there is no longer needed, or names a tool or command that does not exist;
- the window names a command that is not registered, so that `list_commands` does not give it.

Rows of dialogs (`FieldValue`) and requests for files (`FileRequest`) need no list: the interface
matches on every kind, or does not compile. The test compares names. It does not see a method of the
window that shares its name with another one the interface calls, nor behaviour written in the window
alone; that is why no behaviour belongs there.

## Where the ways are

| Area of the window | Way of an agent |
|---|---|
| Menus, ribbon, context menus, tool search | `run_command`, `list_commands` (with `why_not` for a greyed one), `get_tool_help` |
| Toolbars, docks, groups, pins | `set_toolbar_layout`, `set_ribbon_visibility`, `set_ribbon_pin`, `customize_layout` |
| Shortcuts, Options, theme | `set_shortcut`, `set_settings`, `interface_settings` |
| Tree: click, double-click, drop | `click_feature`, `activate`, commands `reorder`, `copy`, `paste`, `tree_*`; filter by `program_window` |
| 3D view: click, trap, Select Other | `click_sub`, `click_feature`, `select_trapped`, `find_subs`, `pick_point` |
| Camera | commands `view_*`, `normal_view`, `zoom_area`; pictures from any side without a camera |
| Compass, handles, labels | `compass_edit`, `drag_handle`, `click_handle`, `move_grip`, `drag_label` |
| Dialogs, tables, charts, pages, buttons | `set_field`, `ok`, `cancel`, `preview` |
| Sketch: points, values, snaps, drags | `sketch_point` (`snap`), `set_value_field`, `drag`, `sketch_drag`, `click_constraint`, `edit_constraint` |
| Drawing sheet | the same tools with places of the sheet; `drag` moves views and notes |
| Artisan, design graph, catalogues | `artisan_edit`, `artisan_read`, `graph_edit`, `ready_graphs`, `catalogue_file` |
| Study map, results | `study_map`, `study_map_edit`, the rows of Results by `set_field`, probes by `pick_point` with `click` |
| Macros, plugins | `macros`, `run_macro`, `plugins`; the commands of a plugin by `run_command` |
| Files, start page, recent files, vault | `open_file`, `save_file`, `export_file`, `recent_files`, `vault_*` |
| Questions: save, notices, recovery | `answer`, `dismiss_notice`, `answer_recovery` |
| The panel of messages | `messages`, read only |
| Report of a problem, pages of the site | `problem_report`; `save_bug_report` with the part and the journal |
| Long work | `stop_calls` |
| The window itself | `program_window`, commands `window_*`, `full_screen`; seen by `screenshot` |

## Ways that are not a command of their own

| In the window | Way of an agent |
|---|---|
| A plane, axis or point of a part in a product, for a constraint | by name, `Shaft.1\xy plane`, in `click_feature` and the boxes; `list_components` with `elements_of` lists them |
| A picture from any side, of one feature, nearer, or as a file | `from`, `on`, `zoom` of `render`, `render_shaded`, `pick_point`; `path` of `render_shaded` |
| The value of a draft or curvature analysis under the cursor | `reading` of `pick_point` |
| Snaps of the sketch menu, Ctrl, Shift, Tab | `snap`, `snap_at` of `sketch_point`; `hold` of `set_value_field` |
| Rows of the tree that are no features: group, parameter, formula, table, rule, check, material | `activate` and `click_feature` by name |
| Back from a part to the product it is edited in | `activate` with the name of the product |
| A constraint of a sketch off and on | `active` of `edit_constraint` |
| A component put away while a command runs | `on` of `run_command` `hide_show` |
| Moving a point of a chart | `handles` of the row; `set_field` with `key[#n]` and `x; y` |
| Hover text of a row, changed and locked options, levels of a list, signs of a sketch tool, why a command is greyed | `help`, `changed`, `locked`, `levels`; `messages` of `get_state`; `why_not` |
| A file that can only be read | opens so for an agent too |
| Text of a stored macro, macros kept in the part | `macros`, `kept` of `run_macro` |
| Study map: dialog of a study, step or source, one study computed, a card moved | edits of `study_map_edit` |
| Recent files, plugins, ready graphs, files of catalogues, filter of the tree, size of the window | `recent_files`, `plugins`, `ready_graphs`, `catalogue_file`, `program_window` |

## What stays with a person

- Turning on a plugin, which grants it rights, and removing one.
- Agreeing to a macro that came with somebody else's part.
- Sending a report of a problem to the project's site, and the account there: agents see whether
  somebody is signed in (`problem_report`), not who, and cannot sign in or out.
- Opening, skipping and finishing a notice of the site; agents read them.
- Files outside the folder a server was started with, and starting other programs.
- Deleting what cannot be brought back without the question that asks for it.

What only a window has is not missing: the steps between the start and the end of a drag, hover
marks, playing a result (each step is set in its field), the clipboard shared with other programs,
which part of a graph is in sight, and the pins of the search list.
