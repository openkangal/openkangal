# Selecting, searching and putting a part in order

Picking many objects at once, searching, and keeping sets and groups. Templates:
[feature-templates.md](feature-templates.md). Behaviour was studied in an
established program; names, texts and code are ours.

## 1. One way into the selection

Everything that picks more than one object goes through
`Session::select_items(items, op)`: a trap, a neighbour command, a click on a
group, an agent. `op` is replace, add, remove or toggle. It asks the User
Selection Filter and the scope, and then:

- with no command running it changes the selection;
- with a selection box waiting it feeds the box (`session/feed.rs`). The
  preview is made once, at the end. A box for one object keeps the first
  object it takes. When the dialog moves on to another box, the rest is
  left, so a chain of edges never spills into the next box.

A click in the tree passes the filter by.

### Traps

| Setting | Values | Remembered |
|---|---|---|
| Rule | inside (default), touching, outside, outside or touching | session |
| Shape | rectangle (default), polygon (one trap, then the rectangle again), free hand (stays) | session |
| Above geometry | off; on: a drag on a sketch element begins a trap | session |
| Only what is seen | off (a trap goes through the part) | session |
| Keys | none: replace; Ctrl: add; Shift: remove; both: toggle | - |

In a waiting box a trap takes edges when the box takes any, else faces, else
corners, else features. With no command it takes features, or faces, edges
and corners when the Feature Element Filter is off.

### Neighbours (`session/neighbours.rs`)

They work on the selection or on what the active box holds, and add to it:

| Command | From | Adds |
|---|---|---|
| Tangent Chain | edges, faces | the edges or faces that go on smoothly |
| | sketch elements | the curves that go on smoothly |
| Loop | an edge | its loop on the first of its faces; run again: on the other |
| | a face | the edges around it, holes too |
| | sketch elements | the chain joined end to end |
| Connected Faces | faces, edges | one ring more each time |
| Same Radius | round faces, circular edges | all with that radius in the document's bodies |
| Same Colour | any | what is shown in that colour |
| Same Type | any | the same surface or curve type; the same kind of feature |
| Faces of the Same Feature | faces, edges | what the feature made |
| Parents, Children | features | one level each time |

Tangent Chain goes over a turn of 1 degree between edges, 0.5 between faces and
0.6 between sketch curves, or over the one value of the option `chain_turn`
(`selecting/going_on.rs`). Only picking follows it: fillets and chamfers keep
their own exact limit, so nothing already made changes.

They are in Edit > Select, in the context menu of an object (Add Neighbours)
and in the context menu of a selection box, which lists only those that can
do something there.

### Under the cursor

Alt+click, or Other Selection..., lists what lies under the cursor from front
to back, then the sketches, planes, features and bodies those belong to. A row
under the mouse is lit in the view. Only what the waiting box takes is listed.

### Scope

Select Everywhere, This Part Only, This Body Only limit clicks and traps in
the view as the filters do. Reset Selection Filters takes both away; it is
greyed out while nothing is limited, which answers "why can I not pick this?".

## 2. Search

Ctrl+F. A bare word is a part of a name; `*` stands for any letters. The
language (`kangal-core/src/selecting/query`):

    condition = term { ("or" | ",") term } ;  term = factor { ["and"] factor }
    factor    = ["not"] ( "(" condition ")" | word | key op value )
    op        = "=" | "!=" | "<" | "<=" | ">" | ">="

Keys: `name`, `kind`, `colour`, `in` (body or set), `set` (selection set),
`group`, `visible`, `active`, `failed`; any other key is a parameter of the
feature (`Radius<5`), compared in mm and degrees unless a unit is written (`Radius<0.5in`). OpenKangal has no
layers; a selection set does their work, and `layer` is not a key.

The rows under More conditions write the common ones without the language.
What is found is lit while the dialog is open. The result is selected, added,
shown, hidden or kept as a selection set.

## 3. Kept with the document

`DocState::organisation`: selection sets (features, and faces, edges and
corners by topological name), groups of the tree, saved searches. None of
them changes geometry, so nothing is rebuilt. Ids no feature has are left out
wherever they are read; deleting a feature takes it out. All changes are undo
steps. Written only when there are any.

**Groups.** A group shows where its first member stands, its members one level
below it. The order of the update stays the stored one. Members are of one
body or geometrical set; a feature is in one group; bodies, sets and origin
planes cannot be members. A sketch that a feature uses stays below that
feature.

## 4. Seen and not seen

Hide/Show belongs to the document. **Isolate in View** is a state of the
session on top of it: it shows the selected objects and what is made
afterwards, and gives the view back when it is run again. Hide Others, Show
All, Swap Hidden and Shown and Show by Kind change Hide/Show, each in one undo
step. Show by Kind changes only the kinds whose box was touched.

## 5. Every command of this area

Kept: what we do better than others and leave as it is.

| Command | Before or after picking | Options and defaults | Remembers | Editing again | Ours, better: keep |
|---|---|---|---|---|---|
| Rectangle Selection Trap | drag at any time, also into a waiting box | rule inside; keys | session | - | a trap never hides the running dialog |
| Intersecting Trap | same | touching | session | - | - |
| Outside Trap, Outside Intersecting Trap | same | outline any shape | session | - | - |
| Polygon Trap | same | closes on first corner, double-click, Enter | one trap | Esc gives it up | keys hold for it too |
| Free Hand Trap | same | - | until changed | - | - |
| Trap Above Geometry | Sketcher | off | session | - | off: an element is dragged without a tool |
| Trap Only What Is Seen | same | off | session | - | - |
| Point, Curve, Surface, Volume, Feature Element, Geometrical Element Filter | before | all on | session | - | several filters at once; the tree passes them by |
| Reset Selection Filters | - | - | - | - | greyed out when nothing is limited |
| Select Everywhere, This Part Only, This Body Only | before | everywhere | session | - | - |
| Select All, Invert Selection | after filters | - | - | - | they fill a waiting box |
| Tangent Chain | selection or box | largest turn: an option | - | undo of a pick: click again | in every box, by right-click |
| Loop | selection or box | first face | - | run again: other face | one command for faces, edges and sketches |
| Connected Faces | selection or box | one ring | - | run again | - |
| Same Radius | selection or box | equal within 1e-6 mm | - | - | - |
| Same Colour, Same Type, Faces of the Same Feature | selection or box | - | - | - | - |
| Parents, Children | features | one level | - | run again | the window of Parents/Children stays |
| Other Selection | Alt+click at any time | pick radius | - | - | names in words, not only highlights |
| Preselection | - | on | session | - | - |
| Search | anytime | see section 2 | last condition | saved ones open in the box | a bare word is enough; found objects are lit at once |
| Selection Sets | selected objects go into a new set | - | document | list, name, box | OK alone keeps a selection |
| Group, Ungroup | features first or in the box | name | document | double-click | the order of the update cannot be broken by a group |
| Isolate in View | after selecting | - | session | again: back | new features are seen |
| Hide Others, Show All, Swap Hidden and Shown | after selecting | - | document | undo | one undo step |
| Show by Kind | - | a box per kind the part has | document | - | untouched kinds stay, mixed too |
| Hide/Show | after selecting | - | document | undo | a pad stands for its body |
| Swap Visible Space | - | off | session | - | - |
| Zoom Area | drag | - | - | - | - |
| Center Graph, Reframe On | selected feature | - | - | - | opens the branches above |
| Specifications (F3), Origin Axes | - | on | session, document | - | the tree floats over the view |
| Reorder | feature, then after which | - | - | - | says why a place is not possible |
| Deactivate, Activate | features | with children: on | - | dialog | lists features that would lose a face |
| Parents/Children | feature | - | - | - | - |
| Cut, Copy, Paste, Paste Special | features | result or with specification | session | - | copies between open documents |
| Rename, Properties | features | - | document | Alt+Enter | - |
| Delete | features | with dependents asked | - | undo | sets and groups follow |

### Clicks

| Task | Clicks |
|---|---|
| Fillet the ten edges of a smooth rim | 3: one edge, right-click the box, Tangent Chain |
| All 5 mm holes of a plate with 20 | 3: one hole, right-click, Same Radius |
| All edges around a face into a fillet | 1: the face; Loop gives them one by one to take some out |
| A face hidden by another | 2: Alt+click, row |
| Select a named feature in a long tree | Ctrl+F, name, OK |
| Pick the same objects again | 3: Selection Sets..., the set, Select |
| See one body among many | 1 after selecting; 1 back |

### Names a user of the other program may look for

Current Selection (a panel listing the selection): the boxes of dialogs show
what they hold, and Selection Sets lists it; there is no panel. Select Faces
by Color: Same Colour. Select Content: a click on a group, or `in=Body.2`.
Quick Select: Add Neighbours. Set pickable only Selected Elements: This Body
Only, not for a free choice of objects. Templates: [feature-templates.md](feature-templates.md).

## 6. Rows of the settings window

Declared in `selecting/settings.rs`; the options are the one place they are kept.

| Stored name | Page | Kind | Default | Range |
|---|---|---|---|---|
| `pick_radius` | Selection | number, points on the screen | 6 | 3 to 20 |
| `preselection` | Selection | yes / no | yes | - |
| `chain_turn` | Selection | angle, degrees; 0: as built in | 0 | 0 to 45 |
| `trap_through` | Selection | yes / no | yes | - |
| `trap_rule` | Selection | choice | inside | inside, touching, outside, outside or touching |
| `pick_scope` | Selection | choice | everywhere | everywhere, part, body |
| `trap_above_geometry` | Sketcher | yes / no | no | - |

All take effect at once. Preselection, Trap Visible Only and Trap Above Geometry
switch the option, so they stay after a restart. The trap rule and the scope are
what a session starts with: their commands change the running one only.

## 7. Where it is

`kangal-core/src/selecting` (settings, scope, query), `organisation.rs`,
`session/{feed,neighbours,selection_commands,visibility}.rs`;
`kangal-cmd-general/src/{modules,help}/selection.rs`, `commands/organise`;
`kangal-app/src/viewport/{trap,trap_draw,under_cursor}.rs`, `app/group_row.rs`.
Agents: `run_command` with every id, `select_trapped` with `op`, dialogs by
their field keys.

## 8. Not built

- Traps: taking back one corner of a polygon; a chosen set as scope.
- Filters: line, circle and plane apart; constraints; meshes.
- Neighbours: a stop at an edge, connected faces
  up to a boundary, smaller or larger radius, same area, convex or hollow.
- Search by date or comment; inside a product only by name, kind and shown.
- Selection sets and groups in a product, joining and cutting two sets, groups in groups.
- A panel listing the current selection; renaming several objects at once.
