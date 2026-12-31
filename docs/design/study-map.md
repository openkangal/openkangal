# Study map

The first page of an analysis: which studies it has, how far each is, and what goes from one into another. One chooses the kind of
analysis here and goes into a study for the details. The map is a view of the document (`Analysis::studies`, their `inputs`, `mesh`,
`material` and `open`); of its own it stores where the cards stand and the source cards the user put there (`Analysis::sources`).
Nothing comes or connects by itself: the map of a new analysis is empty, and every
wire is drawn by the user.

```
+-------------------------------------------------------------------------------------------------+
| Analysis1 of Bracket                                       [Compute All]  [Arrange]  [Show All] |
+----------------------+--------------------------------------------------------------------------+
| [ search           ] |  +- Computed on -----+      +- Steady Heat.1 ---+      +- Static.1 -----+  |
| COMPUTED ON          |  | Geometry  Bracket o--*-->| o Geometry Bracket| +-->| o Geometry ... |  |
|  All of it           |  | Material  S355    o--|*->| o Material S355   | |   | O Material not |  |
|  Geometry: Bracket   |  | Mesh      5 mm    o--||*>| o Mesh     5 mm   | |   |     connected  |  |
|  Material: S355      |  +-------------------+  |||  |   Loads    3      | |+->| o Mesh         |  |
|  Mesh: 5 mm          |                         |||  |   Results        o|=||=>| o From others  |  |
| STRUCTURE            |                         |||  | [Open]  [Compute] | ||  | [Open] [Comp.] |  |
|  [pic] Static        |                         |||  +-------------------+ ||  +----------------+  |
|   Does it hold?  ... |                         *+*------------------------++                      |
+----------------------+--------------------------------------------------------------------------+
```

## What is on it

- **Kinds**, on the left: grouped by `Kind::family` (structure, vibration, heat, flow, shape, life), each with its icon, name and
  the question it answers (`Kind::question`). Double-click or drag onto the canvas makes a study. A family without a kind is not shown.
  Its name opens and closes it, one family at a time, as in the menu Analysis; a search opens all that have a match.
  Above them stands **Computed on**: the part or product, each material and each mesh, and All of it. Drag one onto the map, or
  double-click it, as often as wanted.
- **Cards.** A row for each step the kind has: Geometry, Material, Connections (several bodies), Mesh, Supports, Loads, Solution,
  Results. Each has a state: *missing, ready, out of date, computing, done, failed*. The first reason for *missing* or *failed* stands
  below the rows, all of them in the hint of the row. A click on a row opens the dialog of that step in that study. A finished
  study shows a small picture and up to two key figures: what is watched in it (its first
  sensors), else what its kind gives. A rotor without a critical speed says up to where there is none.
  Results and the report miss a picture only where there was one (`Study::has_picture`, `is_picture_lost`).
- **Source cards**, Computed on: a row with a dot for the geometry, a material or a mesh. **Thin wires** lead from the dots to the
  inputs of the studies, one trunk with branches for each dot. A click on a row opens its dialog.
- **Inputs** have a dot at the left edge of their row: full with a wire, a ring without one, a red ring when the study cannot be
  computed without it. While a wire is drawn, the inputs that take it light up.
- **Strong wires** carry a result, named after what travels (`Feed::name`), from Results of one card to the card that takes it.

## Open inputs

A new study is on the map without a wire. What it is computed on, geometry, material and mesh, and results it cannot do without, are
**open inputs**: the row says "not connected", the card what is missing, and Compute is not offered. The rules are in the model
(`analysis/open.rs`), so that the tree, the report, macros and agents say the same:

- `Study::open` lists what the study was not given. Material and mesh keep a number in the study so that the rest of the program
  need not ask, but an open one says nothing and is computed on nowhere (`Missing::Open`).
- A click on an open input lists what could go there: the geometry, each material or mesh, a mesh of its own, or the results that
  fit. Choosing connects.
- A wire that is cut leaves the input open; nothing takes its place. Its Own Copy, in the menu of a wire to a material or mesh, gives
  the study a copy of what it has.
- What the user does on purpose stays one step: a kind dropped on a card, Study from This Result and a command of a study choose
  what they connect. Mesh, Local Mesh Size or Analysis Material, used on a study without one, give it one.
- The dialog of a study made from the ribbon asks **Computed on**: nothing yet (chosen), the part with its material and its mesh, or
  the same as another study. OK says in the status line what is still to connect.

## Source cards

What studies are computed on belongs to the analysis, not to the study that was
made first. Wires drawn from that study would run backwards behind the cards as soon
as a study made later stood left of it, and one study would seem to feed another that
in truth feeds it. So it has cards of its own.

- The user puts them on the map (`MapEdit::Place`): a card with one row or several, the same thing on as many cards as wanted.
  `SourceRow::to` says which studies are wired from which card. They are in the file and change no result.
- What a study uses and no card on the map shows, as after a choice in a dialog, is shown by one more card
  left of all others, so that no wire comes from nowhere. Dragging it makes it a card like the others.
- Deleting a card cuts the wires that leave it. A mesh or material without a wire stays in the list at the left.

## Editing

| Done | Becomes |
|---|---|
| Kind onto empty canvas | a new study there, with open inputs |
| Kind onto a card | the follow-up study: with the link, on the same things, and what holds the first one copied when it fits |
| Row of Computed on onto empty canvas | a source card |
| Row of Computed on onto a card | the study is computed on it |
| Wire from a source card to a study | the same |
| Wire from Results to a card | the `Input` its kind takes; when several fit, a choice |
| Click on an open input | what could go there, to choose |
| Wire dragged off a wire | the same as from its dot: one more branch |
| Wire cut (Cut Wire on its menu, or Delete) | the input is open; other branches stay |
| Its Own Copy on the menu of a wire | the study gets its own mesh or material, as it was |
| Card moved | its place; one undo step. A place more than a million units out is refused; in a file, or no number, it counts as none |
| Delete, rename | as in the tree before, the last study too; a study others need stays and says who needs it |

What cannot be joined is refused with the reason, in the words of `Feed` and `links_hold`: another mesh, a circle, a kind that takes
no such result. Temperatures of a Steady Heat study can close a circle: they come back until both studies agree
([study-loops.md](study-loops.md)). A study with an open mesh takes the mesh of a result that needs the same one. Connections between bodies come with the
geometry.

Compute on a card computes first what goes into it (`Analysis::with_inputs`) and leaves out what is up to date; Compute All does the
same for all. The map stays in front, the cards show how far it is; Results open with a click.

The agent interface has the same edits (`connect`, `disconnect`, `own`, `place`); the reply to a new study names its open inputs. A macro or journal finds no Static.1 in a new analysis and has to make and
connect its study.

## Pages

An analysis shows one of two pages (`Page::Map`, `Page::Study`), a state of the session and not of the file. A new or opened analysis
starts with the map. Double-click on a card, or Open, shows the study: the 3D view and a tree of this study only, in the order of
work: Geometry, Material, Connections, Mesh, then Supports, Loads, inputs, Solution, Results. A sensor stands below Results once, with
its value. **Study Map** at the top of the tree leads back, as does Escape when nothing runs. A command that needs the 3D view
(`Command::needs_view`), started from the ribbon or a card, covers the map while it runs. When it ends without having taken anything
from the view the map is back; the first pick leads into the current study for good. A command that only offers a pick, such as Mesh
with its body filled in, stands over the map until its box is clicked. New Analysis always ends on the map.

What a command found is looked at in the view. A dialog that draws it (Make Mesh, Mesh Quality, Results, Solution Quality) covers the map
as long as it is open, whatever it shows. Find Connections has its result after OK: it leads into the study with the connections
selected, so that their sides are lit. The line Connections on a card does the same, also for those New Analysis found.

## An analysis without a study

New Analysis asks for the part or product and ends on an empty map with one line of what to do. Such an analysis is a document like any
other: it saves, opens, and Undo leads back to it; the last study can be deleted. Mesh, Find Connections and what else belongs to the
model work without a study; restraints, loads, Compute, Results and the report are disabled and say that there is no study. The tree
shows the document with its meshes and connections.

## From the Start menu

The menu at the upper left has a drawer **Analysis**: Study Map first, then every
kind of study under the name of its family, with its icon and its question as
tooltip. The rows are those of the palette (`Session::study_kinds`), so a new
kind appears by itself.

* A click opens the one workbench Analysis on its map and puts such a study there
  (`Workspace::start_study`). There is no workbench for each kind.
* Without an open analysis one is begun for the part or product shown. It has only the
  study asked for, with open inputs like every study that is not made from another.
* A product with several bodies then shows what New Analysis shows: the
  connections found.
* The families are groups that open and close: a click on a name opens its kinds
  below it and closes the group that was open, another click closes it. So the
  drawer stays clear of the menu bar and the ribbon; a group too long for the screen scrolls,
  with a bar that is always seen; the group open last is open again the next time.

## Code

| Where | Holds |
|---|---|
| `kangal-model/src/analysis/kinds/*` | `family`, `question` of each kind |
| `kangal-model/src/analysis/join.rs` | what can be joined, joining and cutting; pure, with reasons |
| `kangal-model/src/analysis/open.rs`, `sources.rs` | open inputs, what there is to compute on, the source cards |
| `kangal-core/src/study_map/` | `Session::study_map()` (cards, rows, states, wires, figures) and `Session::map_edit(MapEdit)` |
| `kangal-app/src/node_canvas/` | camera, fit, pan and zoom, grid, wires ([canvas-wires.md](canvas-wires.md)): shared with the block editor |
| `kangal-artisan/src/columns.rs` | boxes in columns by their links, for every canvas |
| `kangal-core/src/study_map/layout.rs` | the size of a card, and all cards arranged by their links |
| `kangal-app/src/study_map/` | the page: the list at the left, cards, source cards, gestures |
| `kangal-mcp` | the same map and edits as tools; `study_map_edit` also opens the dialogs a card opens, computes one study, moves and arranges cards |

The block editor keeps its blocks: they come from a formula graph with typed ports, a card comes from a study with steps and states.
Only what is the same is shared.

## Tests

A new analysis is empty; a study is connected input by input and then gives the result of one that had all from the start; a cut leaves
the input open. The map of an analysis with heat and static studies: rows, states and reasons; every refusal of a join; a kind dropped on a card; cut and
undo; cards without places are laid out by their links. In the window: an empty map, a study and a source card dragged onto it and
connected by hand; heat, then static, by
dragging alone, against the closed form of a warm bar that cannot grow.
