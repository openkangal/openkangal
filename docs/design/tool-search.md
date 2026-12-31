# Tool search

A search box at the right end of the status bar finds a tool by what the user
types and starts it. The same list is available to agents through MCP.

## Where the logic lives

`kangal-core/src/tool_search.rs`, reached through `Session::search_tools(query)`.
It returns rows (`ToolHit`): command id, readable name, location
(`Workbench › group › family`), whether the tool can start now and, when it
cannot, the reason in words. The GUI and MCP draw rows; they do not rank or
decide availability.

The search runs over every command of `workbench::commands()`, so a tool the Tools
menu hides from the ribbon is found too. Location comes from the ribbon tables
(`ribbon::group_of`, `workbench::family_of`); the library text (`help.rs`)
supplies the summary words.

## Matching

Case-insensitive; the query is split into words and every word must match.
A word scores by the best of these, highest first:

1. the name equals it / starts with it,
2. a word of the name starts with it,
3. a synonym of the tool starts with it (`SYNONYMS`: extrude is Pad, cut is
   Pocket, revolve is Shaft, round is Corner, ...),
4. a word of the family name starts with it (`Circles` finds every circle),
5. a word of the tool library summary starts with it. Such a hit is only
   shown when no tool matches by name, synonym or family ("circ" does not
   list Offset or Elongated Hole for the word "circle" in their summaries).

A mode family (Rectangles, Circles, Arcs, Measure; `workbench::MODE_FAMILIES`)
is one row: the best of its modes' scores and of its own name's, and the
modes' names count as synonyms of it. The row starts the mode whose own name
matched better than the family's (`3 point`, `centered`), else the family's
current mode, as its ribbon button does. Its name is the family's and its
location has no family part.

A query that is a prefix of the whole name gets a small bonus. Ties go to the
shorter name, then to table order. There is no fuzzy matching and no
dependency. An empty query finds nothing.

## Why a tool cannot run

`Session::enabled` is the single source. The reason text (`search_why_*` keys)
is derived from the same conditions: wrong workbench ("Needs the Sketcher
workbench"), a tool option offered only by a running tool, nothing to undo or
redo, otherwise "Select something first".

## The box

`kangal-app/src/tool_search.rs`. Ctrl+K puts the cursor in it. While it has the
focus, `App::shortcuts` ignores the keyboard (the same rule as for any text
field), and the box consumes its own keys first, so nothing typed reaches the
running tool, the value bar or the view shortcuts.

| Key | Effect |
|---|---|
| Up / Down | move the highlighted row |
| Enter, click | start the tool, clear the box (a disabled row does nothing) |
| F2 | open the row's tool library entry |
| Esc | clear the box and give the keyboard back; the running tool stays |

The list opens above the box while it has the focus, up to ten rows. A disabled
row is greyed and shows the reason in the warning colour. Rows are generic: an
icon when `icons::has(id)`, the name, the location.

## MCP

`list_commands` takes an optional `query`; with it the reply is the ranked rows
(`id`, `name`, `enabled` or `why_not`; with `full` also `location`, `shortcut`,
`pinned` and the rest); `set_ribbon_pin` pins.

## The command line (`c:`)

The usual input line runs a command typed as `c:command name`. In the same box,
text that starts with `c:` (any case, spaces before it ignored) is a command
line, not a search (`tool_search::command_line_text`).

- **Enter** runs the command whose *id* or *name* equals the rest
  (`command_line_target`): case-insensitive, spaces, hyphens and underscores
  equivalent, the name in English or in the session language. A mode of a mode
  family has its own name (`c:centered rectangle`); the name of a mode family
  starts the mode its button would (`c:circles`), as the search does.  Synonyms and part-words are not: the
  line is exact, the list is for learning.
- **While typing** the list shows the commands whose id or name starts with the
  text (no synonyms, no descriptions), table order, with the **id** drawn after
  the name so the user learns ids. A mode family is not folded into one row
  here: every mode is its own command.
- **No match** on Enter: the box keeps its text and a note beside it says
  "Unknown command: ..." (`search_cmd_unknown`). A command that exists but
  cannot start now gives the same reason words as a disabled row
  (`unavailable_reason`). The note goes away when the text changes or the box
  closes.
- The logic is `Session::run_command_line` (`CommandLineResult`); the box only
  draws it. MCP needs nothing: `run_command` takes the same ids, and
  `list_commands` with a `c:` query returns the prefix list.

## Show in the ribbon

- **The pin.** A row of a tool that lives in a group of the current
  workbench with pins (not a palette's toggle, not a menu command, not a
  tool of the other workbench) ends with a pin (`ToolHit::pin`: filled in
  the accent colour when the tool is a large or small button of its group,
  an outline when it is only in the group's menu; tooltip "Show in the
  ribbon"; accessible as a check box named like the group menu's box). A
  click gives it a button, large while the group has room, else small, or
  leaves it in the menu only (`Session::toggle_search_pin`, the same state as
  the group menu's boxes, `RibbonPins`); a group whose large and small
  buttons are all in use refuses and the status line says so
  (`ribbon_limit`). The list stays open; a click on the

  pin does not start the tool.
- **Where it is.** Choosing a row (click or Enter) goes through
  `Session::run_found`: the tool starts, and its toolbar
  (`tool_search::place_of`) is highlighted for 1.6 s with a fading accent
  frame wherever it is drawn (ribbon, bottom bar, side dock, floating). When
  the tool has no button in sight the status line says where it is
  (`Session::status_text`): in the menu of its group
  (`search_found_menu`), in a hidden toolbar (`search_found_hidden`, "View >
  Toolbars shows it"), or in a toolbar in an overflow menu
  (`search_found_overflow`; only the window knows what did not fit, it
  reports it with `note_found_in_overflow`).
- The group menu is not opened; the toolbar
  is highlighted instead.
