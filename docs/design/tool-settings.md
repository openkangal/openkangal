# Tool settings window

There is **one way to show a tool's settings, a window**, for drawing tools as
for features. There is no options strip and there are no ribbon buttons for
settings. This note describes the mechanism, the modes of Circle / Rectangle /
Arc, Profile's segment type, the Axis rule, and the tools with settings of
their own.

## Mechanism

- A running command declares its settings as rows: `Command::settings()`
  returns a `ToolSettings { rows, more }` of ordinary `Field`s
  (`FieldValue::Choice`, `Bool`, `Length`, ...). `Command::set_setting(key,
  value)` takes a change; the command keeps running.
- `Session::tool_settings()` returns the window's content, or `None` (no
  command, a command with a dialog, a tool without settings). A member of a
  mode family (`workbench::MODE_FAMILIES`: Rectangles, Circles, Arcs) gets the
  family as its first row, key `session::MODE_ROW` (`tool_mode`), a `Choice`
  whose options are the member command ids.
- A change is `Session::set_field(key, value)`, the same event as a dialog
  row; the session routes it to the settings when the key is one of them.
- The mode row switches to the chosen sibling command
  (`Session::switch_mode`): the tool goes on as that member, sticky if it was,
  and the family button shows it from then on (`RibbonPins::note_used`, kept
  per user with the ribbon preference). The first point already clicked is
  kept where it stands for the same thing in the new mode (see "A first click
  across a mode switch"); elements already drawn stay. The ribbon has no flyout for a mode family: this row and `M` are the only places to choose a mode.
- `Session::cycle_mode()` moves the first row, if it is a choice, to its next
  option; front ends bind it to `workbench::MODE_CYCLE_KEY` (`M`).
- `workbench::TOOL_OPTIONS` (Profile's `profile_line`, `profile_tangent_arc`,
  `profile_arc_3pt`) remain commands for the menu and for agents: running one
  sets the settings row whose `Choice` lists it; `enabled` / `checked` read
  the same row. One source.

## Modes of a tool with a dialog (Measure)

`workbench::MODE_FAMILIES` also lists `fam_measure` (Measure Item, Measure
Between): variants of one tool are never separate tools. For a member with a
dialog the mode row is the first row of `Session::dialog()` (same key
`tool_mode`, same `Choice`, same key M, same remembered last mode through
`RibbonPins::note_used`); the rest of the dialog is the mode's own rows only.
No command-specific code in `session.rs` or `app.rs`:

- `Session::set_field(MODE_ROW, ..)`, `cycle_mode()`, and running a sibling's
  command id (`measure_item`, `measure_between`; MCP, tool search) all go to
  `switch_mode`, which for a dialog keeps the dialog open and hands the held
  items to the new mode through `Command::adopt` (default: pick them in turn;
  Measure Item takes the first, so Between's first element and Item's element
  are the same one, in both directions).
- The dialog window has one identity per family (`command_dialog`, family
  name), so it stays at the same place when the title changes with the mode.
- The ribbon shows one Measure button (the current mode's icon), without a
  flyout, as for Rectangle / Circle / Arc: the mode is chosen in this window.

The SKETCH PALETTE no longer lists Profile's segment commands: they are rows of
Profile's window. The ids stay for MCP. Tool search leaves them out
(`TOOL_OPTIONS`); the Tools menu lists ribbon groups and families, never
commands.

## Window (kangal-app `tool_settings.rs`)

- Generic: no command-specific code. Rows are drawn by `App::field_grid`, the
  same code as command dialogs. A `Choice` whose options all have icons (a
  family's modes, Profile's segments) is a segmented row of icon buttons; the
  accessible name of a button is `row: option` (`Mode: Three Point Circle`) so
  it is never confused with the ribbon button of the same command. A `Choice`
  with a single option is no choice and `field_grid` draws no row for it (a
  dialog such as Rotation, whose only definition mode is Axis-Angle); the
  state agents read keeps the row.
- Small: auto-sized, title `<tool> Settings` in small text. Default place:
  the top right corner of the view, where command dialogs open, left of the
  compass. Once the user drags it, its place
  (relative to the top right corner of the view) is stored as preference
  `tool_settings_window` and used for every tool.
- Tiering: `ToolSettings::more` rows go into the "More" section of
  [options.md](options.md), closed at first and then as left (Polygon's "Add constraints" is the first row in it).
- The values of the step (H, V, length, radius, ...; `value_bar.rs`) are the last rows, below the options: everything of a tool is in this window,
nothing of it in a strip under the ribbon. A tool without
  options has the window for its values. The column of names has a least width
  and a change of rows does not count as moving the window, so it stays put
  from step to step.

## MCP

`get_state` and every mutating reply carry `tool_settings` (`title`,
`fields`, `more`, `cycle_key`), rows in the same JSON as dialog fields;
`set_field` sets them (`{"key": "tool_mode", "value": "circle_3pt"}`).
`list_commands` reports the option commands as checked / enabled and each
family's current mode (`family_current`).

## Axis rule

An axis line is made only by the Axis command in CREATE; it is neither a
standard nor a construction element. The
SKETCH PALETTE has Standard / Construction and snap / grid (a 2 x 2
palette). Lines drawn with Line or Profile take the palette's type and never
become the axis; the Axis command makes an axis whatever the palette says.

## Polygon

Polygon is one tool: `polygon` (the id, the ribbon preference and MCP keep it;
its name is Polygon, and tool search finds it by "hexagon" too, through
`tool_search::SYNONYMS`). Its settings window:

| Row | Key | Value |
|---|---|---|
| Sides | `polygon_sides` | `Integer`, 3 to 64, clamped, default 6 |
| Type | `polygon_base` | `Choice`: Inscribed (the second click is a corner) / Circumscribed (the second click is the middle of a side) |
| Add constraints (More) | `polygon_constrain` | `Bool`, default on |

The clicks are the centre, then a point. The last Sides and
Type are kept while the session runs (`Cx::memory`, a `ToolMemory`; the command
writes it through `Command::remember` after every setting change and reads it
in `commands::create`); they are not stored in the file or the preferences.

Constraints for n sides: closing coincidences, every
corner on a construction circle, n - 1 equal sides, a Radius for a typed radius
(for Circumscribed the typed Radius is the distance to the middle of the side;
the circle gets the circumscribed radius). Centre, radius and turn stay free, so
a polygon is well defined once those are, for any n. When the second click
snapped to a sketch point, Circumscribed ties it to side 0 with a Midpoint
constraint. Without "Add constraints" only the closing coincidences are made
and there is no construction circle. One undo step.

## Offset

Offset has a dialog (it picks elements), so its rows are rows of the dialog, not
of the settings window: `f_propagation` (`Choice`: No propagation / Tangent
propagation / Point propagation) and `f_both_sides` (`Bool`), after Distance and
Reverse Direction. They are set with `set_field` like every dialog row.

- **Propagation** follows lines and arcs of the same role that share an end
  point with the picked element (geometry, not constraints): with tangent
  propagation only where the direction goes on without a kink. The chain stops
  at a point where the way on is not unique (a fork) and closes when it comes
  back to the start. Circles and points are never followed.
- **The chain's offset** (`geom2::offset_chain`) moves every element aside by
  the distance, then moves its ends to the corners: where two offsets cross they
  are trimmed to the crossing, where they do not they are extended to it (an
  outer corner stays sharp, no arc is inserted), where the chain is smooth the
  joint is carried straight out along the normal. Free ends of an open chain
  are cut square. Refused (`err_offset_chain`, nothing is made): an arc whose
  radius would vanish, two neighbours whose offsets never meet, an element that
  would turn round.
- **Both sides** offsets to both sides (a chain: two chains; a circle: a larger
  and a smaller one); if either side is refused, the whole operation is.
- **Constraints:** a line gets Parallel and Distance, an arc Coincident
  centres and a Radius, a circle Concentric and Radius, as for a single
  element; every joint of a chain gets a Coincident. At a smooth joint between
  an arc and another element the lines carry no Parallel / Distance (the
  tangency fixes them) and the joint gets a Tangent as well, so a slot offset
  has no redundant constraint.
- The new elements are made from a snapshot of the sketch taken when the dialog
  opens and at each pick; the preview shows every new curve.

## A first click across a mode switch

`Session::switch_mode` asks the running drawing tool for its first point
(`Command::first_point`: the point, what it stands for - `rect`, `circle`,
`center`, `start` - and the sketch point it snapped to) and offers it to the new
mode (`Command::adopt_first`), which keeps it only when the role is the same.
The roles are chosen so that the point the user already clicked is not lost
where it is only an anchor of the shape:

| From | To | Kept |
|---|---|---|
| Rectangle, Centered Rectangle, Oriented Rectangle | each other | yes (role `rect`: a corner or the centre, the next click reshapes it) |
| Circle, Three Point Circle | each other | yes (role `circle`: the centre or a point on it) |
| Three Point Arc (start) | Arc Starting With Limits (start) | yes |
| Arc (centre) | the two three-point arcs | no: a centre is not on the arc, the arc would jump to start there |

Polygon's Type is not a switch of command but a row, so its first click is
always kept. Points after the first are dropped; so is every typed
value (the value bar's entries are per state of the tool, no hook carries them).

## Whole numbers and number format

A count is a `FieldValue::Integer { value, min, max }` (Polygon's Sides,
Translate / Rotate / Scale instances, Grid Options graduations), not a
`Number`: the settings window shows "5", never "5.0", and the drag box stays
inside `min..=max`. MCP `set_field` takes 8 or 8.0 and refuses 7.5 ("takes a
whole number"); a value outside the limits is clamped by the command. `Number`
stays for ratios (Scale factor).

One number format in dialogs (`command::number_text`, `Unit::suffix`): lengths
are written in `mm` and angles in `deg`, area and volume in `mm²` and `mm³`,
each after a space. An editable value (settings window, dialog row) shows at
most 3 decimals (`FIELD_DECIMALS`), a measured value (Measure and other
`Reading` rows, `FieldValue::reading_text`) at most 4 (`READING_DECIMALS`),
trailing zeros trimmed in both ("10 mm", "2.5 deg", never "10.0"). Front ends
call these and never format a dialog number themselves. The value bar and
the dimension labels in the sketch use the same formatter (at most
`FIELD_DECIMALS`, trailing zeros trimmed: "6", "12.5"); only the "R" / "D"
prefix and, for angles, the degree sign stay: a label reads "45°", the value
bar shows "45" with a "°" beside the field (the sign is not part of the typed
text).

## Tool settings versus Tools > Options

A setting that belongs to a tool or palette stays in that tool's settings
window or palette (the grid in the SKETCH PALETTE and Grid Options, a mode, a
tool's own numbers). **Tools > Options holds only global preferences and the
defaults a new session starts with** (language, decimals, view mode, the grid a
session starts with, mouse navigation; see [options.md](options.md)). Changing
a default in Options does not take a setting away from its tool, and a tool's
window never writes Options. The decimals of the number format above are the
defaults of those two constants, changed by the options (`Session::value_text`).

## Point: two modes

`fam_point` (Point by Clicking, Point by Using Coordinates) is a mode family
(`workbench::MODE_FAMILIES`) of one ribbon button in CREATE. Point by Clicking
is a tool with a settings window whose only row is the mode row; Point by Using
Coordinates has a dialog (mode row first, as Measure). Running
`point_coordinates` starts the tool in that mode (no alias is needed: it is a
command of the family).

Dialog rows: Reference point (a selection box taking a sketch point; a point
selected before the tool starts fills it), a "Measured from" note
row (the sketch origin, or the point with its coordinates), Coordinates
(Cartesian / Polar), then H, V or Radius, Angle. OK makes the point in one undo
step. Only a Cartesian point measured from the origin gets dimensions: its
distances to the V axis (H) and to the H axis (V) as `Distance` constraints,
none for a value of 0. A polar point and a point measured from another point are
made without constraints (the solver has no offset dimension between two
points, and polar values are not kept).

## View tools

- **Zoom Area** (`zoom_area`, View menu) is a command that waits for a rectangle
  (`Command::wants_area`); the front end takes a primary drag as it and reports
  `Session::drag_area(a, b)` with two corners as fractions of the view. The
  session asks `ViewRequest::ZoomArea { min, max }` and ends the tool; a
  rectangle under `ZOOM_AREA_MIN` (1%) of the view in either direction only ends
  it. Not journalled. MCP: `run_command zoom_area`, then `drag_area`.
- **Swap Visible Space** (`swap_visible_space`, navigation bar) is
  `Display::swapped`. The rule "is this element in the visible space" is
  `Session::space_shows(hidden)` / `is_shown(id)`, used by `Session::visible()`
  and by the picking of the 3D view, so GPU, painter, picking and the MCP render
  agree. Part Design only (the Sketcher always shows the shown space); reset by
  New and Open; not stored in the file. The background is
  `options::SWAPPED_SPACE_COLORS`.
- **Reframing a pattern, mirror or transformation preview**
  (`Command::reframes_preview`): when its preview first appears the session asks
  `ViewRequest::ShowPreview` once; the view zooms out to take the preview and
  the model in only when some of the preview lies outside it. Later changes of
  values never move the view.
