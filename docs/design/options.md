# Tools > Options

One window, **Tools > Options...**, holds the user's global preferences and the
defaults a new session starts with. It is a command dialog like the others
(`options`, `kangal-cmd-general/src/commands/options.rs`): session-driven rows, OK
and Cancel, so an agent drives it with `run_command`, `set_field`, `ok`, or
reaches the settings without the window (`get_settings`, `set_setting`,
`export_settings`, `import_settings`).

## Rules

- **Per user, never in a part file.** The values are `kangal_core::options::Options`,
  owned by the session (`Cx::options`). No option changes what a part file
  contains or how a part rebuilds (test: the document text is the same before
  and after OK). Stored values stay mm, radians and SI; the units only change
  what is shown and how typed numbers are read.
- **A row without an effect is not shown.** A row is declared together with the
  code that reads it.
- **Draft, then OK.** The dialog edits a copy. OK writes `Cx::options`; the
  session applies it (`Session::sync_options`) and the front end stores it
  (`Session::take_options_change`). Cancel drops the copy.
- **Defaults and global preferences only.** A setting that already lives in a
  tool's own window or palette (Grid Options, Circle's mode, Polygon's sides)
  stays there. Options holds the value a *new session* or a tool starts with.
  When the user changes such a default, the running session takes the new value
  too, but only for the values that changed.
- **Forgiving reading.** Preferences are one JSON object under the key `options`
  (`prefs.rs`: a file on the desktop, local storage on the web). A missing or
  invalid value is the default, numbers are clamped, and a name this version does not know is kept and written
  back.
- **No interface levels.** The "advanced" switch folds rows inside this window
  only; it never changes which tools exist or how the program is laid out.

## The window

- **Pages** in two sections, *Program* (General, Units and numbers, Display,
  Appearance, Custom style, Camera, Light and space, Accuracy and speed,
  Navigation, Interface, Selection, Files) and *Workbenches* (Sketcher, Part,
  Assembly, Drawing, Analysis), at the left; the rows of the page, under group
  headings, at the right. A page without rows is not listed.
- **Few rows first.** A row declared `.advanced()` is folded away until *Show
  advanced settings* is on. A changed row is always shown.
- **Search** finds a row by the words of its label, help, page, group and
  choices, folded rows too, and shows the finds of all pages together.
- **Changed rows** are marked by a *Reset* button behind the value. *Reset this
  page* and *Reset to defaults* reset a page or everything (on OK, like every
  change).
- **Export...** writes the user's own values as JSON (`"openkangal_settings": 1`);
  **Import...** replaces them in the draft, so Cancel undoes an import.
- The explanation of a row is the tooltip of its label.

The window layout is generic (`kangal-app/src/paged_dialog.rs`): a command that
answers `Command::pages` gets it. `row_note`, `row_help`, `folded_field` and
`live_text` are the matching hooks of the trait.

## More: the refinements of a command's window

Not a setting, but the same idea in every other window: the rows most uses need
first, the rest under one heading, **More**. There is one way to do it, for all
commands and front ends:

- A command puts `more_heading()` (`kangal-model/src/command/field.rs`) into its
  rows and the refinements **after** it, at the end. Notes, results and lists
  stand before the heading, so that they are seen when it is folded away.
- The rows after the heading are always part of the window. An agent sets one
  without opening anything, and a command that remembers its rows remembers them.
- `Session::more_open` says whether the section is shown (`session/more.rs`):
  closed at first (the option `more_open` turns that round), then as the user
  left it for that command while the program runs. It opens by itself when the
  edited feature uses a value in it (`Command::refined`) and when a box in it
  waits for a pick. A user who closes it all the same is obeyed.
- Folded away, a box that waited for a pick hands over to the first box shown,
  so no click goes where nobody sees it.
- The settings of the sketch tools (`ToolSettings::more`) follow the same rule.
- What a folded row leaves out of a result is said: the clash list shows *Left
  out* while Take as meant or List hides something.

## Three layers

| Layer | From | Wins over |
|---|---|---|
| Default | the declaration of the row | |
| Administrator's value | `admin-settings.json` in `%PROGRAMDATA%\OpenKangal`, `/Library/Application Support/OpenKangal` or `/etc/openkangal`, or the file `OPENKANGAL_ADMIN_SETTINGS` names | the default |
| The user's own value | the preferences | both, unless the administrator locked the row |

The administrator's file holds the same names as the preferences under
`options`, and under `locked` those a user may not change:

```json
{ "options": { "length_unit": "in", "undo_steps": 500 }, "locked": ["length_unit"] }
```

A locked row is greyed and says why. The value the user had before is kept
aside (`Options::shadowed`) and comes back when the lock goes. Only values that
differ from the layer below are stored, so a changed default or administrator's
value reaches everyone who never touched the row. This is a convenience for
workshops, not a protection: whoever can write the user's files can run another
program.

## Declaring a setting (for any crate)

Three things in the crate that uses it; nothing central has to change:

```rust
// my-crate/src/settings.rs
use kangal_core::options::table::DRAWING; // the page
use kangal_core::options::{Row, RowKind};

pub static HIDDEN_LINES: Row = Row::new(
    "o_drw_hidden_lines", // key: text key of the label, name in the window
    "view_hidden_lines",  // name in the preferences; never changes again
    &DRAWING,
    "og_new_view",        // the heading it stands under (a text key)
    RowKind::Flag(false), // kind and default
);
pub const ROWS: &[Row] = &[HIDDEN_LINES];
pub const TEXTS: &[(&str, &str, &str)] = &[
    ("og_new_view", "New views", ""),
    ("o_drw_hidden_lines", "Hidden lines", ""),
    ("o_drw_hidden_lines_help", "A view made from now on shows them.", ""),
];

// in the register function of a module
r.settings(crate::settings::ROWS);
r.strings(crate::settings::TEXTS);

// where it has its effect
let hidden = cx.options.flag(&settings::HIDDEN_LINES);
```

- Kinds: `Flag`, `Pair` (two named states), `Whole`, `Length` (mm, shown in the
  user's unit), `Angle` (degrees), `Number`, `Choice`, `Colour`, `OwnColour` (a
  colour, or the program's own), `Text`. Readers: `flag`, `whole`, `length`,
  `number` (also angles), `choice`, `text`, `value`.
- Builders: `.advanced()` folds it, `.effect(Effect::NewDocuments | Restart)`
  adds a sentence to the help, `.shown(|o| ..)` hides it while it means nothing,
  `.over(read, write)` makes a row that sets other rows (a unit system),
  `.set_by(Setter::Person)` closes it to agents and macros (where the program connects),
  `Setter::PersonAtWindow` only while a person sits at the window (a folder the program reads by itself).
- Pages: `options::table` (`GENERAL`, `UNITS`, `DISPLAY`, `APPEARANCE`, `NAVIGATION`,
  `INTERFACE`, `SELECTION`, `FILES`, `SKETCHER`, `PART`, `ASSEMBLY`, `DRAWING`,
  `ANALYSIS`). A crate may declare a `Page { key, section, order }` of its own.
- The registry refuses at start: a key or a stored name used twice, a missing
  text of the label, page or group, and a default outside its own range.
- A running session that keeps a copy of a value takes the change in
  `Session::sync_options` (`session/options.rs`).

A crate that kept its values in a small structure of its own replaces each field
by such a row and each read by `cx.options.flag(&ROW)`; search, reset, locks,
export and the agents' tools come with the declaration.

## The settings

| Page | Rows (stored name) | Read in |
|---|---|---|
| General | language, live preview; advanced: undo steps (`undo_steps`), log level | `Session::lang`, `gate_preview`, `doc/history.rs`, `diag::logger` |
| Units and numbers | see "Units" | `units::settings::format`, through `Options::number_format` / `reading_format` |
| Display | view mode, projection, origin; surface views | `Cx::display`, the viewport, renderer.md §8, §9 |
| Appearance | background and its colour; colours, edges and lines of the view | the viewport |
| Custom style, Camera, Light and space, Accuracy and speed | the rows of [view-display.md](view-display.md) §8 | `Cx::view` |
| Interface | the rows under More shown at once (`more_open`) | `Session::more_open` |
| Selection | reach of the cursor, highlight before the click, trap through faces, trap rule and scope at the start ([selection.md](selection.md) §6) | `selecting::settings` |
| Navigation | zoom direction, rotation speed | `Viewport::navigate` |
| Files | recovery data, seconds between writes (`recovery_interval`), backup copy, number of versions kept (`backups`), folder of the dialogs (`start_folder`), STEP schema, what an import reads beside solids (`import_surfaces`, `import_curves`), surfaces of an import exactly as in the file (`import_exact`), unit of a STEP file that names none (`import_unit`) | `recovery::Keeper::sync`, `disk::save_file`, `files.rs` |
| Sketcher | grid spacing, graduations, display (`grid_display`), snapping, constraint symbols, make geometrical / dimensional constraints, view square to the sketch (`square_view`), shaded plane, colours of the diagnosis, what a drag takes along, what is said on leaving a sketch that can still move | `Cx::grid`, `Cx::enter_sketch` |
| Part | update mode, new part with a geometrical set (`new_part_set`), always ask before deleting (`delete_ask`), children deleted too (`delete_children`); length of a pad, depth of a pocket, patterns keep specifications | `defer_update`, `Workspace::new_document`, `Session::delete_features`, the Delete window |
| Assembly | Manipulation respects constraints, Smart Move makes the constraint, constraints update at once | the `begin` of the two tools |
| Drawing | paper, orientation, projection, frame and title block of a new drawing; hidden lines, axes, centre marks, threads of a new view; dimension offset and spacing | the New Drawing window, `drawing_views.rs`, `drawing_dim::Spacing` |
| Analysis | elements of a new analysis; the volume mesh kept with the results; report with pictures, of every study; threads (`computing_threads`, 0: all), memory of the equations (`computing_memory`, GB), studies in a process of their own (`computing_apart`, on by default) | `Workspace::new_analysis`, `Workspace::save_results`, the report window, `options::computing::apply`, `apart::is_wanted` |

Notes:

- *The view*: a value is kept in the options only. `Cx::view` is what the view
  shows now: it takes the options when they change, and a view command (Ground,
  Lighting...) that changed it writes them (`Session::sync_view`), at the
  latest when the front end stores the preferences. So the small windows of the
  View menu, the toggles, the Options window and the agents set the same value.
  The rows are made from the one table `view_settings::ROWS`.
- *Selection*: the commands Preselection, Trap Above Geometry and Trap Visible
  Only switch the option itself. The trap rule and the scope are states of the
  work; the options hold what the program starts with.
- *Values a window starts with* (pad length, pocket depth, view dress, sheet
  frame, Update at once): a tool that remembers its last values goes on doing so
  for the run of the program; the option is what the first one starts with.
- *Undo steps* hold for the whole program, from the next change on.
- *Backups*: the newest is `.bak`, then `.bak2`, `.bak3`, ... Fewer kept later
  leaves the older files alone.
- *Recovery interval* 1 writes each step as it is done. A larger
  value is the work a crash can cost.
- *Dimension offset and spacing* are used when a dimension is placed; the lines
  of a drawing never move by a setting.

## Units

One table (`kangal_core::units::table`): for each quantity its units and the factor
to the stored unit. The dialogs, the value bar, Measure, the tree, the analysis
results and the agents write through `NumberFormat`; typed values are read by
the formula parser with the same units ([parameters.md](parameters.md) §6).

- **Unit system**: millimetre-kilogram-newton, metre (SI), centimetre, inch-pound,
  feet-inch, or *own choice* once a single unit was changed. It is no stored
  value: it reads as the system all single units agree with.
- **Decimals** per quantity, for typed (length, angle) and computed values;
  unset, the two general numbers hold. Analysis results show four significant
  digits unless their quantity has decimals of its own.
- **Decimal sign**: point or comma, beside the unit system; the person's own, not the
  computer's.
- **Writing**: trailing zeros, powers of ten for large and
  small values, inches as fractions down to 1/128.
- **Reading** takes both decimal signs (what `1,234` means:
  [parameters.md](parameters.md) §6), any unit of the quantity, and the way the
  program itself writes (`1' 3 1/2"`, `12° 30' 15"`, `2.5e6`).
- **What is hidden is not lost.** A field whose text was not changed keeps its
  value to the last bit (`NumberFormat::parse_over`): opening and accepting a
  dialog in feet and inches rounds nothing.
- The texts of drawing dimensions are content of the drawing and do not follow
  the user's units.

## Compared with the usual way

Studied for behaviour only.

| Subject | Usual | OpenKangal | Judgement |
|---|---|---|---|
| Finding a setting | a tree of pages with many tabs, no search | search over labels, help and choices | ours, better: keep |
| Number of rows | all at once | few first, the rest behind a switch and the search | ours, better: keep |
| What did I change? | not shown | mark and reset at each row | ours, better: keep |
| Reset | per tab, page or all | per row, page or all | ours, better: keep |
| Apply | OK writes at once, some at the next start | the same; a row says when it acts | same |
| Live preview off with a Preview button | no | yes | ours, better: keep |
| Analysis values with four significant digits | fixed decimals per magnitude | significant digits unless decimals are chosen | ours, better: keep |
| Fields left alone keep the hidden digits | display rounding is only display | the same, to the last bit | same |
| Administrator's values and locks | environment and setting files | one JSON file | same, simpler |
| Units | about 60 magnitudes | the 12 the program shows | grows with what is shown |
| Unit systems in one step | unit by unit | five systems | ours, better: keep |
| Interface levels (P1, P2, P3) | yes | none | ours: keep |
| Interactive undo depth | yes | yes | same |
| Automatic backup | timed or per operation | each step, or every n seconds | ours, better: keep |
| Earlier versions beside the file | no | up to 20 | ours, better: keep |
| Sketcher: colours of the diagnosis | a colour per state | a colour per state | same |
| Part: what the tree shows | several switches | with the tree itself | not built |
| Assembly: depth of the update, paste with constraints | yes | the program does not have the behaviour | not built |
| Drawing: standards files | administrator's files | ISO only | not built |

## Not built

- User parameters of kinds mass, force and so on: they would need a new kind in
  the part file. The formulas know the units already.
- Colours of the sketch diagnosis, further pages whose behaviour the
  program does not have: a row comes with the behaviour.
