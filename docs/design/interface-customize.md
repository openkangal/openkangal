# Customizing the interface

Part of [application-breadth.md](application-breadth.md). What the user may
change about the window, where it is kept, and what stays as it is.

## Rules

- **One interface.** There is one ribbon (ADR-0006) with the same tools for
  everybody. There are no levels or styles that change which tools exist or how
  the program is laid out. What a user adds (a toolbar, a tab, favourites, a
  hidden tool) comes on top of it.
- **One click back.** Tools > Standard Layout brings the ribbon and toolbars back
  as delivered; *Put My Layout Back* undoes that.
- **Nothing changes without a choice.** Every row starts at its default; without a
  choice nothing touches the style of the window.
- **A user preference, not a document.** No document format changes. Values are in
  two preferences: `ribbon_pins` (layout, with the user's own toolbars) and
  `interface` (rows, commands used last, recent files, macros).
- **Changes show at once.** The Customize window has no OK: each page can be reset.

## Where it is

| Part | File |
|---|---|
| Own toolbars, tabs, favourites, changed toolbars | `kangal-core/src/toolbar_custom.rs`, `customize.rs` |
| Names this build does not know | `kangal-core/src/ribbon_unknown.rs` |
| Command list | `kangal-core/src/command_list.rs` |
| Rows, stored form | `kangal-core/src/interface/rows.rs`, `mod.rs` |
| Tree, panes, navigation, recent files, macros | `kangal-core/src/interface/*.rs` |
| The commands | `kangal-core/src/interface/run.rs`, `kangal-cmd-general/src/modules/interface.rs` |
| The window | `kangal-app/src/customize_*.rs` |
| Look | `kangal-app/src/look.rs`, `command_icon.rs` |
| Tree | `kangal-app/src/tree_view.rs`, `tree_room.rs`, `tree_find.rs` |
| Panes, start page, readings of the status line | `kangal-app/src/document_panes.rs`, `start_page.rs`, `viewport/still.rs` |
| Agents | `kangal-mcp/src/tools/interface.rs` (`interface_settings`, `customize_layout`), `macros.rs`, `program_window.rs` (`program_window`, `recent_files`) |
| The window itself | `kangal-core/src/interface/program_window.rs`, `kangal-app/src/app/program_window.rs` |

The window reports events; every rule is in kangal-core and works without it.

## Toolbars and tabs

- An own toolbar has a key `user_...`, a title and a list of command ids or family
  names. It is in one workbench or in every one. It is an ordinary toolbar for
  the ribbon: it can be docked, floated, hidden, and its tools are large, small
  or in the menu only.
- The favourites are such a toolbar with a fixed key. It exists while it has a
  tool. Right-click a button, or tick the box in the command list.
- Tools can be added to and taken off the program's toolbars. Only the difference
  is stored, so a tool a later version adds to a toolbar appears. *Reset tools*
  forgets the difference. The command that leaves a mode cannot be taken off.
- An own tab belongs to a workbench and lists toolbars. Own tabs are at the end of
  the workbench switcher. Toolbars can also be added to the program's tabs; what
  a program tab has of its own stays in it.
- A command without an icon shows its initials.

### Names this build does not know

A small build leaves workbenches out, and an older build lacks newer tools. A
stored layout may name them. Such a name is kept and written back, shown as
"not in this build" in the Customize window, and skipped everywhere else.
Importing a layout lists them.

## Command list

Tools > Command List, a page of the Customize window: every command, with its
place (menu or toolbar and workbench), shortcut, whether it can run now and why
not, and whether it has a button in sight. Filters: text, this workbench, without
a button, favourites. A click on a name runs it. The commands used last are above
the list; Edit > Repeat Last Command starts the newest that can run now.

The tool search (Ctrl+K) stays the quick way; the list is for looking around.

## Tree

The tree's rows are built as before; `Interface::tree_rows` then chooses and
orders them. A row that is left out takes the rows below it along. Ordering sorts
siblings only: every row stays under its parent. *As made* is the default because
the order of features is the order they are built in.

*Expand* and *Collapse* change only what is open. A sketch opens only with Expand
All or a level that reaches into it. Find Duplicate Names selects the features
that share a name; names are not refused.

The width of the tree, the names in it, the rows that stand for several components and
the filter are in [product-tree.md](product-tree.md).

The tree's commands are in View > Tree, and what is shown round the model in View >
Scene: with all of them in one list the View menu was higher than the window, and
Toolbars and Render Style could not be reached.

## Documents

Panes: the active document is live, each other pane is a picture of its document
from the camera it was left with, painted once and kept until the document or the
pane changes. A click makes it active. With too little room, one pane is shown.
A drawing beside the active document shows only its title.

The start page lists files the program can open again from their place, so not in a
browser. A picture (96 x 72 grey levels) is made on the processor when a document
is opened or stored. A file that is gone is reported once and taken off the list.

Files an agent opens and saves are on the list as those of the person, with their
full path. The tool `recent_files` names only places its server reaches and counts
the others.

## The window itself

The front end tells the session each frame how large the window is
(`Interface::note_program_window`) and does what was asked of it: a size between
800 x 500 and the screen, maximized or not. It also closes the windows that
lie over the model (macros, plugins, tool library, Customize) when asked; dialogs
of commands end with Cancel. Without a window every such order is refused in
words. The tool is `program_window`; it types into the filter of the tree too, and
shares the window between the canvas of a graph and the 3D view (`order_canvas`, `note_graph_canvas`).

## Mouse

Styles are named by what the buttons do. The left button alone always selects, and
Alt with the left or right button turns or pans in every style. Two fingers pan and
zoom. One finger does what the left button does, unless chosen otherwise. The
wheel's direction stays in Tools > Options.

## Macros

Record Macro takes the steps of the session journal from one click to the next and
stores them, as a text people can read and change ([macros.md](macros.md)), as one of
ten commands. Being a command, a macro gets a button and a
shortcut where every command does. It stops at the first step that is refused, as
Run Macro does, and is one undo step. A macro cannot run another macro.

## Theme

`background` (the default) makes the window light on a light background of the 3D
view and dark on a dark one, for the ready-made and for the user's own colours: the
same rule (`Options::background_is_light`) that gives the lines and texts of the view
their colours. A theme chosen by hand stays whatever the background is.
`Session::theme` says which theme is in force; front ends ask it and never the row.
A document made or brought to the front takes the window over as it is.

Theme and background stand together. View > Theme and Background has the four themes,
below them the two ready-made backgrounds, and last `view_background`, which opens
Tools > Options on the page Appearance: its group "Theme and background" holds the
theme, the background and its colours. Customize > Look has the theme too, with a
button to that page. Each is stored once: the background in the options, the theme in
the row `theme`. For the Options window the options hold a copy
(`Options::theme`) that is not stored with them; an exported settings file has it.

Fixed colours of marks, wires and notes were chosen on the dark window. On the light
one `kangal-app/src/ink.rs` darkens them, hue kept, to a contrast of 4.5 for words and 3
for lines and signs on the darkest ground a light window writes on; the dark window has
them unchanged. Icons take it from the colour of the text beside them.

## Settings

The rows, for the settings window. The table is `interface::rows::ROWS`.

| Key | Page | Group | Kind | Default | Range or choices |
|---|---|---|---|---|---|
| `theme` | Look | Window | list | background | background, dark, light, high_contrast |
| `scale` | Look | Window | number | 100 % | 70 to 200 |
| `density` | Look | Window | list | normal | normal, compact, relaxed |
| `icon_size` | Look | Ribbon and toolbars | number | 100 % | 70 to 200 |
| `captions` | Look | Ribbon and toolbars | box | off | |
| `tooltips` | Look | Ribbon and toolbars | list | full | full, short, none |
| `tree_place` | Tree | Look | list | view | view, left, right, window |
| `tree_width` | Tree | Look | number | 320 pt | 160 to 900 |
| `tree_text` | Tree | Look | number | 14 pt | 9 to 28 |
| `tree_lines` | Tree | Look | list | none | none, branches |
| `tree_order` | Tree | Branches | list | history | history, name, kind |
| `tree_depth` | Tree | Branches | list | all | all, 1, 2, 3 |
| `tree_follow` | Tree | Branches | box | off | |
| `tree_names` | Tree | Components of a product | list | both | both, part_number, instance |
| `tree_fold` | Tree | Components of a product | box | on | |
| `tree_groups` | Tree | Components of a product | box | on | |
| `tree_fold_from` | Tree | Components of a product | number | 4 | 2 to 100 |
| `tree_planes` | Tree | The tree lists | box | on | |
| `tree_axis_parts` | Tree | The tree lists | box | on | |
| `tree_parameters` | Tree | The tree lists | box | on | |
| `tree_relations` | Tree | The tree lists | box | on | |
| `tree_sketch_geometry` | Tree | The tree lists | box | on | |
| `tree_sketch_constraints` | Tree | The tree lists | box | on | |
| `tree_materials` | Tree | The tree lists | box | on | |
| `tree_constraints` | Tree | The tree lists | box | on | |
| `arrange` | Documents | Open documents | list | single | single, horizontal, vertical, cascade |
| `start_page` | Documents | Start page | box | on | |
| `recent_files` | Documents | Start page | number | 8 | 0 to 20 |
| `recent_pictures` | Documents | Start page | box | on | |
| `status_units` | Documents | Status line | box | off | |
| `status_filter` | Documents | Status line | box | off | |
| `status_coordinates` | Documents | Status line | box | off | |
| `navigation` | Mouse | Buttons | list | middle_pan | middle_pan, middle_rotate, right_rotate |
| `wheel_step` | Mouse | Wheel | number | 100 % | 20 to 400 |
| `wheel_centre` | Mouse | Wheel | list | pointer | pointer, centre |
| `touch_drag` | Mouse | Touch and pen | list | select | select, rotate, pan |

## The commands

| Command | Accepts | Options | Default | Remembers | Editing again | Our own choices |
|---|---|---|---|---|---|---|
| Customize | - | nine pages | page Commands or Toolbars | every value | open it again | changes show at once; one ribbon stays; one-click standard layout |
| Command List | text, filters | this workbench, without button, favourites | all | commands used last | - | tool search (Ctrl+K), tool library with help and the reason a tool is off |
| Standard Layout | - | - | - | the layout before it | Put My Layout Back | pins, small buttons and families of the standard ribbon |
| Repeat Last Command | - | - | the newest that can run | twenty commands used | - | double-click keeps a tool on |
| Collapse All, Expand First Level, Expand Two Levels, Expand All | - | - | - | open branches per document, from one run to the next for one with a file | - | tree over the view, zoomed with Ctrl + wheel |
| Filter the Tree | words of a name | - | closed; open by itself from 40 components on | - | again: closed | Enter selects the first one; spaces do not matter; all documents |
| Find Duplicate Names | the active document | - | - | - | - | names are free; nothing is refused |
| Tile Horizontally, Tile Vertically, Cascade | two or more documents | - | one at a time | the arrangement | choose it again: one at a time | Ctrl+Tab, per-document camera |
| Record Macro | steps of the session | - | - | ten macros | record again | the journal: macros are readable text and work for agents too |
| Macro 1 to 10 | the active document | name | - | - | rename, delete | same entry points as clicks, each step undoable |
| Keyboard Shortcuts | a key per command | - | the table of shortcuts.md | every key | open it again | records the key pressed, names conflicts |
| Save Journal, Run Macro (file) | a journal file | - | - | - | - | plain text, also through MCP |
| Next Document, Previous Document | - | - | - | camera and branches | - | Window menu with the modified mark |
| Specifications (F3) | - | place, size, order, rows | over the view | every value | - | light tree over the view, icons with state |

The one ribbon with large and small buttons, families of tools under one button, the
tool settings window, the value bar, tool search, the tool library, the workbench
switcher and floating and docked toolbars are the same for everybody.

## Not built

- Several windows of the operating system (one window with panes instead), two views of
  one document, pane sizes dragged by hand.
- An overview of the tree: a small picture of the whole tree to jump in.
- An icon or colour chosen per command or macro, and dragging a tool from the command
  list to a toolbar.
- Sorting the columns of the command list.
- Repeat Last Command with the same values as last time.
- A check of names while naming, and renaming in one go.
- Editing the steps of a macro, values asked for when it runs, more than ten macros.
- Sequences of keys as shortcuts.
