# The ribbon: families, size limit, compact palette, tabs

The tools at the top would crowd the window, so their size is limited and the menus are
tiered. The ribbon stays one row (ADR-0006); what this note describes is how a group's
content is organised. Every group is a toolbar that can also be docked outside the ribbon
("Toolbars and docks"). The data lives in `kangal-core` (`workbench.rs`, `ribbon.rs`);
`kangal-app` draws it and reports clicks; `kangal-mcp` translates.

## Items and families

A group (`Toolbar`) lists its commands in `commands` and may name **families**
(`Toolbar::families`): ordered sets of commands of one kind with a name key
(`fam_rectangle`, ...). Family members sit side by side in `commands`; the
group's **items** (`Toolbar::items()`) are its single commands and its
families, a family standing where its first member is.

Examples; the modules that declare the groups have the full lists.

| Group | Items |
|---|---|
| Sketcher CREATE | Profile, Line, families such as **Rectangles** (rectangle, rectangle_centered, rectangle_oriented), **Circles**, **Arcs**, **Shapes**, **Points** |
| Sketcher MODIFY | **Corners** (corner, chamfer), **Trimming** (trim, quick_trim, break), **Transform** (mirror, symmetry, translate, rotate, scale, offset) |
| Sketcher INSPECT, Part Design INSPECT | one **Measure** family (measure_between, measure_item; a mode family), in both workbenches |
| Part Design TRANSFORM | **Transformation** family `fam_part_transform`; Mirror (`part_mirror`); **Patterns** family `fam_pattern` |
| Part Design CREATE | families **Pad** (with Drafted Filleted Pad, Multi-Pad) and **Pocket**, then Shaft, Groove, Hole, Stiffener, Rib, Slot, Multi-sections Solid and Removed Multi-sections Solid; Pad, Pocket, Shaft and Hole are large, the others small |
| Part Design MODIFY | Edge Fillet, Chamfer, Shell large; Thickness, Draft Angle, Thread/Tap and the Variable Radius and Tritangent Fillet family small |
| Part Design REFERENCE | Point, Line, Plane large; Axis System and Planes Between small |
| Part Design BODIES | the Body and Boolean families large, Geometrical Set small |
| VIEW (bottom bar) | the view and display commands as a palette (always icons, no pins) |

A command is in at most one family; a family has at least two commands (tests).

## The family button

One large button shows the family's **current** command: the one run last in
this session (a command run from anywhere counts: button, flyout, menu, MCP;
`Session::run` notes it), initially the family's first. The icon runs the
current command (a double-click makes it sticky, as for every tool). While any
command of the family runs, the family button is the highlighted one. F2 over
the button opens the current command's entry. The current command is kept with
the pins (`"current"` in the stored form), so it survives a restart.

**Two kinds of family.** A family that is not a mode family (Shapes, Corners,
Trimming, Transform, ...) has a small arrow in the button's lower right corner
that opens a flyout of its commands with icon and name; choosing one runs it and
makes it the current one. A press-and-hold on the icon opens the same flyout
without running the command, and F2 over the arrow opens the current command's
entry (the arrow's tooltip names the family). A **mode family**
(marked by its module with `Registrar::mode_family`: Rectangles, Circles, Arcs,
Points, Measure, ...)
has **no arrow and no flyout**: its modes are variants of one tool, chosen in the
tool's own window (mode row) or with the key M, never from the ribbon. A click
starts the tool in its last used mode; the button shows that mode's icon.

**One entry per mode family, everywhere.** A mode family is one tool, so
every list shows it once, under the family's name, and running that entry
starts the current mode exactly as the ribbon button does: the group menu
(one row with the family's pin box, no sub-menu), the Insert menu
(`App::menu_entries`), and tool search. Tool search treats a mode's name as a
synonym of the family: "3 point" finds Circles and Arcs, "centered" finds
Rectangles, "measure item" finds Measure; when the mode's own name matches
better than the family's, the row starts that mode directly, otherwise the
family's current mode. The row's `id` is the command that starts, its name is
the family's and its location has no family part. Other (flyout) families are
unchanged: their commands are listed one by one in the Insert menu and in
search. MCP can still run every mode by id (`list_commands` lists them all).

## Group menus, tiered

The group's drop-down lists single commands, one row per mode family, and one
sub-menu per other family (the family's name, its commands inside). **One pin per item**: a single command's
row carries its pin box; a family's row carries the box of the family; the
commands inside a sub-menu have none. Pinning any command of a family through
the API (`RibbonPins::set`, MCP `set_ribbon_pin`) pins the family; the family
key (`fam_arc`) works too. "Reset to default" stays at the end. The overflow
menu lists the hidden groups the same way.

## Size limit: large and small buttons (ADR-0006)

Every item of a group is a large button, a small button or only in the menu
(`ribbon::Pin`). At most `ribbon::MAX_LARGE` (4) large and
`ribbon::MAX_SMALL` (6) small items per group, a family counting as one.
Small buttons are icon only (tooltip, F2, family flyout with a smaller arrow
part), in columns of two beside the large ones, filled top to bottom in table
order, so the group keeps its height. Defaults: `Group::large` (or the first
four) and `Group::small` (none unless the module names them; the registry
checks they are items of the group, not large too, at most six).

The box in the group's menu has three states (tick: large; small accent
square: small; empty: menu only; its accessible value names the state) and a
click steps large -> small -> menu -> large (`RibbonPins::step`), skipping a
size that is full. `RibbonPins::set_pin` returns `false` and changes nothing
when the size asked for is full; the session says why in the status bar
(`ribbon_limit_large`, `ribbon_limit_small`, or `ribbon_limit` when a menu
item finds both sizes full). `RibbonPins::show` (tool search pin, MCP
`set_ribbon_pin` without `size`) gives a button, large while there is room,
else small. Loading a stored preference applies the same rule (menu items
first to make room, then small, then large, in file order; the rest are
dropped), so an edited or damaged preference never shows more. Only what differs
from the default is stored: `{"groups": {"tb_profile": {"large": [..], "small":
[..], "menu": [..]}}}`. The limit refuses rather than letting the oldest pin give
way, because a click then never changes something the user did not touch.

## Compact palette

A group with `Toolbar::palette` (SKETCH PALETTE) always shows those commands as
small icon-only toggles in two rows of two, together as high as a large
button, on a regular grid (one size, one gap in both directions) where every
small button has a frame, filled and accented while pressed: the element type, Snap to Point and Grid (Construction/Standard Element
first, then Snap to Point on the first row, Grid on the second); tooltips and F2
as for every tool. The element type is **one** toggle, `element_toggle`
("Construction/Standard Element"): with sketch
elements selected it turns them to Construction, or back to Standard when they
all are Construction; with none it flips the type of the elements drawn next
(`checked` follows the selection, else the mode). The old ids
`element_standard` and `element_construction` are not commands but
`workbench::ALIASES`: `Session::run` still accepts them from agents and scripts
and sets that type explicitly (idempotent), MCP refuses them for the reasons of
the toggle. It has no pins
and no limit; the group menu keeps all its commands, so Grid Options and the
Profile options stay reachable. It sits where the group was, so the ribbon
keeps one row and the value bar is untouched; at 1280 it is 64 points wide
instead of 124 for three large buttons would be. The layout planner treats it as one slot
of fixed width that is shown whole or by its name.

## Menus come from tables

The menus the window builds are tables the modules register
([registry.md](registry.md)), read through `workbench.rs`: `file_commands()`,
`edit_commands()` (Edit), `view_menu_commands()` (View, below the `navigation()`
groups), `render_style()`, and `tree_menu()` (the contextual menu of a tree row:
commands, a separator and the one non-command row, Definition). The same
menu opens on a right click on the part in the 3D view when no command runs
and no sketch is open: the face, edge or vertex under the cursor
selects the feature that made it and the menu is that feature's
(`Viewport::feature_menu`, `App::feature_menu`). On the background and during
a command a right click opens no feature menu. The Start menu
leaves the Sketcher with the workbench's `finish` command. The application only
iterates them.

## Tabs and the workbench switcher (ADR-0006)

A workbench's ribbon is `Workbench::tabs`: one or more `Tab`s, each a list of
groups. One tab is shown at a time and there is no tab strip: the Start menu has a
row for each, so Surface Design is Part Design's SURFACE tab. The session
keeps the tab shown per workbench (`Session::ribbon_tab`, `set_ribbon_tab`,
`step_ribbon_tab`; Ctrl+PageDown and Ctrl+PageUp step round).

The switcher at the left of the ribbon (`workbench_switcher.rs`) shows the
workbench's icon over its name in capitals with a down arrow; its list and
the menu bar's Start menu are both drawn from one table,
`workbench::START_MENU` (categories of rows, a row a workbench and the tab
it opens on). A category is a drawer: Design, Analysis (its kinds of study,
[study-map.md](study-map.md)), Manufacturing (its checks,
[manufacturability.md](manufacturability.md)), and Electrical, which has no rows
and is shown as coming soon. The Sketcher has no row: a sketch is started from the
SKETCH group and left with Finish Sketch. The session says how each row is drawn
(`Session::start_row`: current, enabled, the tooltip) and does the choice
(`Workspace::start`: shows the tab, finishes the sketch first, opens a new product
for Assembly Design in a part or a new part for Part Design in a product). A new
workbench is one row of the table and an icon (`IconRegistrar::workbench_icon`,
keyed by the row's name).

## Why Pad and Shaft are not a family

A family is *variants of one tool* (a flyout): its button shows only
the command run last. Pad and Shaft (and Pocket and Groove) are different
tools a user alternates between in one part; as a family one of them would
always be hidden behind the arrow. The usual toolbars keep them apart too: a Pad flyout (Pad, Drafted Filleted Pad,
Multi-Pad), a Pocket flyout and separate Shaft and Groove buttons. So variants
join their tool's family, and different tools are items of their own. Hole, the
most used feature after Pad and Pocket, is large by default; Groove and the other
sketch-based features are small buttons, and the user's boxes still win.

## Showing and hiding groups and families

**View > Toolbars** lists the toolbars of the current workbench (its own
groups, SELECT, FILTER and VIEW, wherever they are docked), each with a check
box; the families of a ribbon group are indented under it. The
`Tools` menu keeps
`Reset ribbon` and the commands with a window of their own (Options,
shortcuts, Update Diagnosis, macros).
Unticking a group takes it out of the ribbon; unticking a family takes only its
button out. Nothing else changes: the tools stay in the group menus, the other
menus, the tool library and MCP, and a running command is never cut off.
Example: someone who never uses the selection filter hides FILTER.

- **Where it lives.** `kangal_core::ribbon::RibbonPins` holds the hidden groups
  and families per workbench, beside the pins, and
  `Session::{ribbon_layout, ribbon_pinned, ribbon_entries, set_ribbon_group,
  set_ribbon_family, reset_ribbon}` are the events. The window draws what
  `ribbon_layout` returns and reports clicks; `toolbar_dock.rs::toolbars_menu`
  is generic and knows no group by name (a protected group's row is greyed).
- **Rules.** A group is shown unless it is hidden or all its items are hidden
  families (a group of families only, such as MODIFY, disappears with its last
  family; a group that also has single tools keeps them). Showing a group shows
  its families again. A group that lists the workbench's finish command cannot
  be hidden; the workbench button and the Finish Sketch button are not groups
  and are always there.
- **Reset ribbon** clears pins and hidden groups and families (the command each
  family button shows is kept).
- **Stored** with the pins in the same preference (`ribbon_pins`):
  `"hidden": {"wb_sketcher": {"groups": [...], "families": [...]}}`. Unknown names
  are ignored.
- **MCP.** `get_state` reports `ribbon.groups` (group, shown, protected,
  families); `set_ribbon_visibility` takes a group or family key and `shown`,
  or `reset`.

## Toolbars and docks

The toolbars can be arranged, the single ribbon being the default.
Toolbars of the user's own: [interface-customize.md](interface-customize.md).

- **Toolbars.** Every group is a toolbar of one kind: the workbench's groups,
  SELECT, FILTER (`workbench::ribbon_end()`) and VIEW (`workbench::view_bar()`,
  the commands of the `NAVIGATION` groups as one palette). The workbench
  button and the Finish Sketch button are not toolbars: always in the ribbon.
- **Docks** (`toolbar_layout::Dock`): the ribbon; the bottom bar (centred over
  the bottom of the view, compact); the left and right edges of the view
  (panels, so the view's usable area, the tree, the compass, value fields and
  dialogs keep clear of them); floating (a small window over the view at a
  stored position, kept inside the view). The position counts from the corner
  below the ribbon at the left edge of the window, so a bar stays where it is
  when a side dock takes room from the view. A dock holds its toolbars in order.
- **Default:** the workbench's groups in the ribbon; SELECT, FILTER, VIEW in
  the bottom bar, separated by thin lines.
- **Drawing.** In the ribbon a toolbar is a group as described above (icons,
  name with arrow under them). Elsewhere it has no name: a grip at its start,
  its large and small items as icons of one size (family buttons with their flyouts, a
  palette's toggles, tooltips, F2, pressed states, all as in the ribbon), and
  an arrow at its end that opens the group's menu (accessible name: the
  group's name). The bottom bar and floating toolbars are rows; the side docks
  are columns.
- **Moving.** Drag the name (ribbon) or the grip (elsewhere). A drag starts
  after the pointer moved a few points (egui's click/drag decision), so a
  plain click on the name still opens the menu. While dragging, the dock under
  the pointer is highlighted with an insertion mark between its toolbars (the
  ribbon, the bottom bar or a band 56 points high along the bottom of the
  view, the side docks or a band 48 points wide along each edge); elsewhere
  over the view a frame of the bar's size shows where the floating toolbar will
  be, inside the view. A
  translucent ghost of the toolbar (its frame and icons, as a row) follows
  the pointer, held where it was grabbed (`paint_drag_ghost`). Release
  drops it there; Esc, or a release outside the view and docks, cancels. The
  geometry is `toolbar_dock::drop_target` (pure, tested); the drop is
  `Session::move_toolbar(name, dock, index, at)`.
- **View > Toolbars:** a check box per toolbar of the workbench with its
  families under it (the hidden state above), one per dock but the ribbon (Bottom bar,
  Left edge, Right edge, Floating toolbars), and Reset layout (default places,
  every toolbar, family and dock shown; pins kept; current workbench only).
  `Reset ribbon` in `Tools` resets the layouts of every workbench too.
  Moving a hidden toolbar, or into a hidden dock, shows it.
- **Stored** per workbench in `ribbon_pins` under `layout`, only
  where it differs from the default: `{"wb_sketcher": {"ribbon": [...],
  "bottom": [...], "left": [...], "right": [...], "floating": [{"toolbar":
  ..., "x": .., "y": ..}], "hidden_docks": [...]}}`. Unknown workbenches,
  toolbars and docks are ignored; a toolbar the preference does not name appears in
  its default dock after the toolbars that precede it by default. Not part of the
  document, not journalled, not undone.
- **MCP.** `get_state.toolbars.docks` lists each dock (key, shown, can_hide)
  with its toolbars (key, name, shown; x and y when floating);
  `set_toolbar_layout` moves (`toolbar`, `dock`, `index`, `x`, `y`), shows or
  hides a toolbar (`toolbar`, `shown`) or a dock (`dock`, `shown`), or resets.
  As `set_ribbon_visibility`, an interface tool, not a command.

## Room planning in every dock

- **Ribbon** (`ribbon_plan::plan_ribbon`, pure, tested for any number of
  groups including none): the groups docked there in order, the workbench
  button at the left, the finish button at the right. Degradation as the
  window narrows: the columns of small buttons go first, one at a time (the
  group with the most columns, the right-most of equals), then groups lose
  large buttons (the group with the most, the
  right-most of equals) down to two, then down to one; a group shows its name
  alone only where that is narrower than its name under one icon, so narrow
  windows keep icons; then the groups that still do not fit go into the
  overflow menu ("..."), right-most first. With SELECT and FILTER out of the
  ribbon the Sketcher shows icons in all five groups at 800 points.
- **Bottom bar, side docks, floating** (`ribbon_plan::plan_strip`): whole
  toolbars from the start while they fit (each is grip + icons + arrow long);
  the last ones go into the dock's overflow menu ("More: Bottom bar", ...),
  whose sub-menus are the group menus. Never clipped, never overlapping. The
  default bottom bar fits from about 790 points; below that VIEW goes into the
  overflow menu first.
