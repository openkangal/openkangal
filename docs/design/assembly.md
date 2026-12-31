# Products: Assembly Design

- **Code:** `crates/kangal-model/src/product.rs` (model, file), `product_format.rs`
  (description, schema, spec); `crates/kangal-core/src/workspace_assembly.rs`
  (commands, resolving, finding; `_save.rs`, `_tree.rs` beside it);
  `crates/kangal-cmd-assembly/src/` (commands, `modules/assembly.rs`, help);
  `crates/kangal-app/src/product_tree.rs`, `files.rs` (Find, OpenComponents); MCP
  `list_components`, `insert_components`, `new_document` with `kind`.
- **File:** `.kproduct` ([format/kproduct.md](../format/kproduct.md)).
- **Tests:** `kangal-commands/tests/assembly/`, `product_format_tests.rs`,
  `app_assembly_tests.rs`, `kangal-mcp/tests/assembly.rs`.

## Model

A **product** is a document of the workspace ([workspace.md](workspace.md))
like a part: a `Session` whose `Document` holds `DocState::product` instead of
features. Being in `DocState` makes every change one undo step, counts as a
modification and survives a crash through the recovery snapshot. The
`FileMeta` identity (permanent id, origin, written by) is the part's.
`DocumentKind` is `Part` or `Product`; a product session is in the Assembly
Design workbench (`WorkbenchId::Assembly`).

A product holds **components** in tree order. A component has an id (unique in
the file, never reused), an **instance name** (`Bolt.1`, "Bolt (Bolt.1)" in the tree), a rigid **placement** (rotation + translation,
relative to its parent) and a source:

- `Document(id)`: an instance of a part or product **document**, named by its
  permanent id through the product's `documents` table (id, kind, name, path);
- `Component { name, components }`: a component of the product's own, with no
  file (New Component), its children stored in place.

New instances go to the origin (Existing Component and New
Part both place there; the same part twice is two instances on top of each other; they are not offset; Existing Component With
Positioning, which does, is not built; Fast Multi Instantiation is in
[assembly-structure.md](assembly-structure.md)).

## Links by identity

A product refers to documents by **permanent id**, never by location only
. `path` in the documents table is a hint, relative to the product
file's folder (`/` separated; absolute only across drives), written when the
product is saved.

### Finding the documents

Resolving a component looks:

1. at the open documents of the workspace, by id;
2. else the front end is asked (`FileRequest::Find`, once per id; again after
   the document was found and closed) to read the
   hint path, then `<name>.<ext>` next to the product, then every part and
   product file in the product's folder, then those in the folders below it
   (five deep, no link that leads out of it; first the ones with its name, then up to 200 others), offering each text to
   `Workspace::offer_found` until the id matches. When several of those found
   by searching hold the document and differ (a copy of an older state), none is
   taken: the diagnosis names them, and opening one says which is meant.
   A file at the hint with
   another id is not the document. A path on another server than the product's
   waits for Update or Find ([linked-files.md](linked-files.md)). A browser cannot read by name: it answers
   `find_failed` at once.

A found document is opened as a workspace document but not made active (it is
in the Window menu). A file renamed or moved next to the product is found by
id; one found nowhere leaves the component in place, **marked missing**, with
the diagnosis "Part3.kpart was not found (looked for: ...). Open its file to
load the component, or take another file with Replace Component." (tree row in
red, its hover text, MCP `status`). When a document lies at the hint but is
another one (a part made anew and saved under the old name), the diagnosis says
so and where: "Another document lies at ...". It is not taken silently, its
faces may be others; Take the Document Found (`asm_take_found`,
workspace_take_found.rs, also a button in the status bar) takes it for the selected
components or for all, Replace Component takes any file, and the place and the
constraints stay. The product says on opening which components are not there and
why (`Workspace::not_loaded`, workspace_not_loaded.rs): in the status bar, and to
an agent as `not_loaded` in the answer of `open_file` and in `get_state`. Opening
that file by hand (File > Open) resolves it, since resolution is by id. A
product opened again looks again for what was not found. Nothing about a
missing file is an error that stops the product.

## What is not here

An answer about a product does not sound whole when parts of it were not looked
at. While its view is made the workspace lists what is not here
(`workspace_absent.rs`, kept in `Cx::constraints.absent`, model in
`absent.rs`), each component with its instance name and the reason:

- its document is not there: no file, another document at its place, still being
  looked for, or it contains the product;
- the part has no solid to look at: no body (and the feature that failed, if one
  did), all bodies hidden in its document, only surfaces or curves, geometry
  still being computed;
- the part is there but not as its features say: one failed, or it waits for
  Update.

Everything that checks or sums over a product asks this one list, for what was
chosen only, and shows it as **Not included** (`commands/absent_rows.rs`): Clash
(also in its files and in the check kept with the product), Distance and Band
Analysis, Sectioning, Measure Inertia, Bill of Material (only documents that are
not there: a part without a body counts), the materials used, the clash
detection of Manipulation and of a simulation, Distance in Motion. The status
bar names them after a STEP export of a product. Find Connections, Compute and
the report of an analysis of a product warn of each. Agents find them in the
window's rows and as `not_here` in `list_components`.

A scan (a mesh) is checked for clashes, but a section does not cut it.

## Geometry of an instance

What a component shows is the referenced part's **visible solids** (as its own
session shows them, colours included) moved by the composed placements. The
workspace resolves every open product after each event (`sync_products`,
called by `Workspace::run` and `take_file_request`, which both front ends call
every frame / tool call): a key of the product state and the
`(serial, generation)` of every document it reaches decides whether anything
changed, so a part edited after insertion is shown changed in the product as
soon as it is active again, and an unchanged workspace costs a walk of ids.
A sub-product document is walked through (its placements composed).

The view shows them as the product session's `cx.build.shapes` with view ids
`component | k << 40` (k counts the solids of a component: a part with
several bodies, a sub-product's parts), so the GUI's drawing, picking and Fit
All need no product code. A click returns the component (`SelItem::Feature`)
or a face inside it (`SelItem::Sub { feature: the component's view id, name:
the part's face name }`). Measure Between works on faces of two instances:
the shapes are world geometry.

## Commands

| Command | Usual name | What |
|---|---|---|
| `new_product` | File > New > Product | a new product document, active (File menu, START) |
| `asm_new_component` | New Component | a component of the product's own |
| `asm_new_product` | New Product | a new product document and its instance |
| `asm_new_part` | New Part | a new part document and its instance |
| `asm_existing_component` | Existing Component | file dialog (several files); each a new instance |
| `asm_rename` | Properties > Instance name | rename an instance (unique among siblings) |
| `delete` | Delete | removes the selected components (one undo step) |
| `asm_manipulation` | Manipulation | drag components in the view (see Moving components) |
| `compass_edit` | Edit (compass) | Parameters for Compass Manipulation |
| `compass_reset` | View > Reset Compass | the compass back to the corner |
| `asm_explode` | Explode | spread the components apart (see Explode) |
| `asm_fix` | Fix Component | fix / free components (see Fix) |

Where a new component goes: the selected component of the product's own; the
product document of a selected product instance (the change is in that
document, and undone with this one, see Undo and journal); the product holding a selected part instance;
else the active product. An empty selection is never an error.

Existing Component uses a document already open (same id or location) and
opens the others; it refuses, with a notice, a file that is no part or
product, a part that does not read, and a product that contains the product
it would go into (**cycles**: a product cannot contain itself, checked
through every product it reaches); the other chosen files still go in. A file
edited by hand into a cycle is shown with the component marked, never
followed.

The part tools are not available in a product (their workbench); of the
commands of no workbench only those about files, undo, the view, selection and
Measure are.

## Tree

`Product1 > Bracket (Bracket.1) > (the part's own tree, read-only)`; each row
shows the document's part number, which is its file name until one is set
([part-number.md](part-number.md)), and what the instance name adds to
it. Equal neighbours, standard parts and a long list of constraints are one
row each that opens ([product-tree.md](product-tree.md)). A product
instance lists its components below it; a component of the product's own
lists its children. Clicking a row selects the component; a row inside a
referenced sub-product selects that sub-product's instance. **Double-click on
an instance makes its document active**, a part or a product, with the rest of
the product dimmed around it ([in-context.md](in-context.md)); a row inside a
sub-product opens the document it stands for, at its place there.

### The tree while a command runs

- The row of a **plane, axis or point** of a part (its reference elements,
  and the axes and planes below an axis system) is an element for a
  constraint: `ProductRow::element`, `Session::pick_element`,
  `Command::pick_element`. With no constraint waiting it selects the
  component, as before.
- **Hide/Show** (`hide_show`, the button of the View toolbar, and in the
  contextual menu of a row) changes `Component::hidden` and leaves the running command, its dialog
  and its picks alone, like a view command: a housing is hidden while a
  Contact waits for a face inside it. A hidden component is neither drawn nor
  picked; its constraints hold and Update moves it. The flag belongs to the
  product, not to the part.

## Save Management

Save on a product saves, in order, the documents it reaches that are new or
changed (deepest first; a new one next to the product as `<name>.kpart` /
`.kproduct`), then the product, with the paths of all of them. A product
never saved is first asked where (Save As); once stored, its new documents are
saved next to it and it is saved again with their paths. A new document
never replaces a file: when `<name>.kpart` is taken (a part of that name,
another product's new part), it goes to the first free name beside it
(`Part1-2.kpart`, ...), and the product records that path
(`FileRequest::SaveNew`, `product::free_location`; every front end does the
same). One request at a time
goes to the front end (`Workspace::take_file_request`); a cancelled dialog or
a failed write stops the chain. Close / Exit's "Yes" saves the product alone.

Closing a product closes with it the documents it loaded or made (found,
inserted by Existing Component, New Part / New Product) that no other open
product uses and that are not changed (`Workspace::unload_unreferenced`). Documents the user opened stay; a changed
one stays so that nothing is lost. A part closed while its product stays open is
put away (`Workspace::put_away`): it stays loaded for the product, which says
so, and goes with it. Only a changed one whose changes are thrown away is read
again from its file. (Until 0.1.1 every part closed so was read again at once
and the product's view made anew.)

## Moving components

A move changes `Component::placement`; the view, picking, Fit All and Measure
follow without other changes, and a moved instance still shows its part's
latest state. **What moves** is a component of the active product: for
Manipulation and the compass dropped in the view, the component at the top
of the product that holds what was grabbed (a sub-product moves whole, its
children with it, their own placements unchanged); for the compass dialog,
the component picked (one inside a component of the product's own too, picked
in the tree). The motion is rigid and is written as the component's new
placement seen from the component that holds it (`Product::world`,
`Product::set_world`).

**The front ends report rays.** A drag in the view reaches the core as rays
from the eye through the cursor: `Session::move_start(grab, ray)`,
`move_drag(ray)`, `move_end()` (session_move.rs). `compass::Motion` turns the
ray at the press and the ray now into the motion: along a direction (the point
of the line nearest the ray), in a plane (where the ray meets it), or about an
axis (the angle swept in the plane across the axis). The same motions serve
Manipulation and the compass; no front end computes a placement.

- **Manipulation** (`asm_manipulation`, Manipulation Parameters): a
  list of twelve moves (along X, Y, Z or any line / edge; in the XY, YZ, XZ
  plane or any plane / face; about X, Y, Z or any axis). The "any" moves take
  their reference in a selection box (`SelFilter::Direction`, `Plane`,
  `Axis`: an edge, a planar face, the axis of a cylinder, of any component).
  Rotations about X, Y, Z turn about the centre of the component's box.
  While it runs, a primary drag on the model is a move (`Command::drag_motion`,
  `Session::drags_components`), not a selection trap. "With respect to
  constraints" is described under Constraints.
- **The compass** (compass.rs) is in the corner of the view, where it turns
  and moves the view as before, or **placed** (`Cx::compass`): its base (the
  square at its centre) dragged onto a face of a component puts it there, W
  along the face's normal, U along the world axis that lies best across it;
  dropped on nothing, it goes back. Placed, it is drawn at its place along its
  own axes; its arrows move along U, V, W, its plane in UV, its arcs turn about
  U, V, W through its centre, and it moves with the component. Its knobs still
  turn the view. Reset Compass, or opening another document, puts it back.
- **The compass dialog** (`compass_edit`, Parameters for Compass
  Manipulation; also a double-click on the compass): the component it is on
  (a selection box: on a planar face it lies on the face where it was picked,
  else at the component's origin along its axes), its position X, Y, Z with
  "Move to position" (an exact placement), and increments: a translation along
  and a rotation about the chosen axis U, V or W, applied by Move + / - and
  Rotate + / -.

Each drag and each button press is **one undo step**; a press and release
that moved nothing leaves none. The compass itself is not in the document and
not undone.

## Fix

Fix Component (`asm_fix`) adds a **Fix constraint** (`Fix.1`, ...; see
Constraints) to the product, or activates the one the component has; freeing
removes it. On selected components it acts at once: fixed when any of them is
free, freed when all are fixed; with nothing selected its dialog takes the
component. One undo step. The tree marks a fixed component with an anchor. A
deactivated Fix does not hold its component: Update and the moves may move it.

The Fix has two reference types: **Fix in space** (the default) stores the component's placement in the product's
frame (`Fix { component, at }`); **relative** (`at` absent, Fix in space
cleared in Edit Constraint) does not. A fixed component is not refused a move:
Manipulation, the compass drags and the compass dialog move it (no message). The Fix in space then shows as not satisfied and the product needs
an update; Update puts the component back where the Fix holds it (the component
at the top that holds it moves) and solves the others against it. A relative
Fix keeps the component wherever it was moved.

## Constraints

The constraints: Coincidence, Contact, Offset,
Angle (with its Parallelism and Perpendicularity sub-modes) and Fix, then
Update. Code: `asm_constraint.rs` (model, geometry, solve),
`commands/asm_constraints.rs` (dialogs), `kangal-solve/src/rigid.rs` (the
solver).

### Unknowns

One rigid placement per **component at the top of the active product**. A
sub-product (a product document or a component of the product's own) moves
as one rigid body when it is not flexible (see Flexible
sub-assemblies). A component held by an active Fix (on it or
on a component below it) is ground: it does not move. Constraints are
between elements of two different top components; an element inside a
sub-product belongs to the sub-product's body.

### References

An element is stored as `ElementRef { component, path, name }`: the id of
the component the view shows it under, which of its parts when the
component is a product document (`path`, below),
and its **stable topological name** in that part (`SubName`, naming.rs),
never an index. Two parts of one sub-product often have elements of the same
name (both first pads), so the path is needed. The geometry is found again
in what the view shows of that part, by resolving the name in its solids
(the first that has it). What an element stands for:

| Picked | Element |
| --- | --- |
| planar face | plane (normal out of the material) |
| cylindrical face | cylinder: axis and radius |
| conical face | its axis (a line) |
| spherical face | sphere: centre and radius |
| straight edge | line |
| circular edge | the axis of its circle (a line) |
| vertex | point |

For Coincidence a cylinder is its axis and a sphere its centre.

A vertex is an element only where it is a corner (edges end there) or a
lone point. The vertex where a full circle starts (the end of a
cylinder's seam) is not: its place on the rim is where the kernel began
the curve, and in a zoomed-out view it lies within the vertex pick radius
of the whole of a small circle. A Coincidence with it would put an axis
through the rim, a radius off the hole's axis. Such a vertex is not offered to the
constraint commands, Snap or Smart Move (`asm_constraint::is_corner`), so
the click passes on to the circle's edge. A constraint saved with one
still resolves. A click that names such a vertex (a script, an agent)
leaves the box as it is and reports nothing: it is no element the user
made, so no reason is owed.

### What a click takes

A click near an edge finds the edge before the face. While a command runs the
view looks twice: first for an object the active box takes
(`Command::prefers`), then for any. A Contact so gets the face under the
cursor and not its outline. What the box does not take is refused at the
click with the reason (`take_refusal`); a dialog that closes with elements
picked and no constraint made says so (`Command::abandoned`).

### Elements inside a sub-product

`ElementRef::path` holds the component ids from the document of the instance
down to the part, so two instances of one part in a sub-product are told
apart whatever their order (`asm_flexible::Paths`). A reference without a
path is to a component that is a part.

### Planes, axes and points of a part

An element's name is a topological name or a **datum** (`asm_datum.rs`): a
reference plane, line or point of the part by its feature, or an axis, plane
or the origin of one of its axis systems. The workspace collects the datums
of every part shown with its view.

### Equations

The solver (`kangal_solve::rigid`) knows five relations between bodies, each a
few scalar equations in the bodies' own coordinates:

| Relation | Equations |
| --- | --- |
| point on point | 3: the difference of the two points |
| point on line | 2: the difference across the line (two vectors across it, frozen per step) |
| point at a signed distance `d` from a plane | 1: `n · (p - o) - d` |
| directions parallel (same, opposite or either way) | 2: the first direction across the second |
| cosine of the angle between two directions | 1: `a · b - cos` |

A constraint makes these:

| Constraint | Elements | Relations |
| --- | --- | --- |
| Coincidence | point / point | point on point |
| | point / line, point / plane | point on line, point at 0 |
| | line / line (axes) | parallel either way + point on line |
| | line / plane | cosine 0 + point at 0 |
| | plane / plane | parallel (Orientation) + point at 0 |
| Contact | plane / plane | parallel opposite + point at 0 |
| | cylinder / plane | cosine 0 between axis and normal + axis point at the radius |
| | sphere / plane | centre at the radius |
| | cylinder / cylinder (equal radii) | as two coincident axes |
| Offset | plane / plane | parallel (Orientation) + the second plane's point at `distance` along the first's normal |
| | point / plane | point at `distance` |
| Angle | planes or lines | cosine of `angle` read in its sector; Parallelism: parallel either way; Perpendicularity: cosine 0; Planar angle (third element, an axis): the first direction is the second turned about the axis, signed |

Orientation is Same, Opposite or Undefined (whichever is nearer). The **first plane picked gives the positive side** of an Offset (its
normal, out of the material); for a point and a plane, the plane's normal.
Before Newton begins, a parallel (or planar angle) whose directions start
more than 60 degrees apart turns its free body onto the target by the least
turn about the body's origin: across (90 degrees) a parallel has no slope and
Newton cannot leave it, and the wrong way round an oriented one would land on
the opposite side (half a turn). An Undefined one goes to the nearer side. An angle whose directions start within about 6 degrees of parallel
or opposite, where the cosine has no slope, turns its free body to the angle
first.

### Solver

Each free body has six unknowns, a translation and a rotation vector applied
on top of its orientation; after every step the rotation is folded into the
body's matrix and the vector goes back to zero, so no angle set ever meets a
singularity. Rotations are scaled by a length (100 mm) to weigh like
translations. The Jacobian is by central differences. Each step is a
**minimum-norm Newton step** through the column-pivoted QR of the transposed
Jacobian (`linalg::Qrcp`, the sketch solver's): the components move as
little as the constraints need. Steps are halved until the residual drops.

At the end the same factorisation gives:

- **redundant** relations (dependent equations that hold): not an error; a
  shaft in a hole with its shoulder on a face repeats the parallel axes;
- **conflicting** relations: the residuals left, with the relations they are
  dependent with (`Qrcp::dependencies`); a dependent group whose equations
  all hold stays redundant even when the solve fails, so one impossible
  Offset names itself and what it fights, not every seated pin;
- **the degrees of freedom left to each component**: six less the rank of
  its columns of the Jacobian, the other components held where they are.
  `list_constraints` / `list_components` and the tree's tooltip give them.

### States and broken references

Every constraint is, at the placements of the moment:

- **satisfied**;
- **not satisfied**: Update will apply it;
- **conflicting**: the last Update could not make it hold with the others;
- **broken**: an element's name no longer resolves (the face was deleted),
  or the elements no longer suit the kind (a plane became a cylinder). The
  diagnosis says which (`asm_broken_element`, `err_asm_*_types`). A broken
  constraint is kept, never applied and never a crash; editing it and
  picking the element again mends it;
- **inactive**: deactivated (Deactivate / Activate).

### Held twice

Two constraints can hold the same. Analyze Constraints names those that may be
left out, with what holds the same (`asm_doubled.rs`, over
`kangal_solve::rigid_doubled`). Each dependency between the equations is a vector N
with N J = 0; the equations of a constraint can go without anything coming free
exactly when their columns of all those vectors are independent. Of two equal ones
the newer is named; all that are named can go together. Constraints that repeat
each other only in part (an axis and a face square to it) are told as harmless, in
one row. A constraint that does not hold is in conflict, not doubled, and is left out.
It is information, never a warning: the product is the same with it.

What a constraint repeats of itself is not held twice. Fix Together welds three
points, nine equations for six directions, and a revolute joint is an axis and a
plane, seven for five: each is cut down to equations that do not follow from its
own others before the rest are compared.

### Update rule

A new or edited constraint, or a part edit that moves a face a
constraint uses, **moves nothing**: the product is marked as needing an
update (`Session::needs_update`, the Update button enabled, the constraints
not satisfied). **Update All** (`asm_update`, its tooltip; the general Update in a
product) solves and moves the components in one undo step. When the
constraints cannot all hold, nothing moves and the conflicting ones are
named (`err_asm_update_conflict`, their state, MCP). After the move the
constraints are measured again as the view stands; any active one that
still does not hold to 1e-6 makes Update say so
(`err_asm_update_unsatisfied`, with the names and largest residuals in the
status bar, `note_asm_unsatisfied`) and keeps its not-satisfied mark in
the tree, never a silent gap. A broken constraint
does not stop Update: the others are applied. An
over-constrained product is found at Update, never when a constraint is
created: two disagreeing offsets can both be made.

After it the status bar says what came of it (`asm_notes.rs`): the
constraints that broke, those in conflict, or that nothing had to move. The
residual of a constraint is the Euclidean norm of its equations; the tree
shows it on a constraint that does not hold, Analyze Constraints in its row.

### Creation modes and Reconnect

The Creation mode row of a new constraint's dialog has three choices: Default closes
after one; Chain keeps the dialog open with the last element as the first of
the next constraint; Stack keeps the first element. The mode is remembered for
the session (`Command::go_on`). In Edit Constraint the Elements row says
whether both elements are still found; the box whose element is gone is the
active one, and a pick reconnects it.

### Commands

Coincidence, Contact, Offset and Angle open their dialog at once with two
selection boxes (First / Second element), filled by picks of faces, edges or
vertices of components in the view (or by what was selected). An empty box
is never an error until OK. Both elements on one component are refused
(the second box does not take it, `err_asm_same_component`), and so is an
element that does not go with the one in the other box (a point for a
Contact or an Angle, a line for an Offset): the click says why
(`Command::take_refusal`, the key the constraint's check gives) and the box
stays empty. Offset and Angle read the value the
elements have when both are picked, until one is typed. Orientation is
offered for two planes. A double-click on a constraint in the tree (Edit
Constraint) reopens its dialog: value, orientation, elements. Deactivate /
Activate acts on the selected constraints at once, otherwise takes one in a
dialog.

An offset or angle can be driven by a formula
([assembly-structure.md](assembly-structure.md)).

### Manipulation with respect to constraints

The Manipulation dialog's "With respect to constraints" is enabled. When it
is on, each drag step asks for a placement and the solver projects it on
what the constraints allow, the other components held: from the asked
placement, a minimum-norm Newton step back to the constraints. A lever on a
plate slides along the plate; a shaft in a hole turns about its axis and
does not leave it. With it off, components move freely and their
constraints become not satisfied. A compass drag with **Shift** held
respects the constraints the same way; a plain
compass drag moves freely until the next Update.

### Steps and snaps

The dialog's *Step* and *Angle step* (under More; 0 is none) make a drag stop
at whole steps from where it began (`compass::Steps`, `Motion::in_steps`).
*Snap to faces near by* catches a component that comes within 8 screen points
of another (`drag_snap.rs`): a flat face that faces one of the other's is laid
on it, an axis of a round face that runs beside another's on it. The nearest
one wins, a snap goes before a step, and what is caught is let go once the
cursor is farther off. A snap only places: it makes no constraint. The rules
go with the drag (`Command::drag_rules`, `Live::drag`), so the compass, the
arrows of the dialog and an agent's `move` heed the same ones.

### Tree and format

The product's tree ends with a **Constraints** node: one row per constraint,
`Coincidence.1 (Shaft.1, Bracket.1)`, with the icon of its kind and a mark
for its state (broken or conflicting in red with the reason, inactive
dimmed, not satisfied with the update mark). The product stores `constraints`
(docs/format/kproduct.md); constraint ids come from
`next_id` like components'. Deleting a component deletes its constraints.

## Further assembly tools

Commands in `commands/asm_tools.rs` and `commands/asm_snap.rs`; the work
that needs another document is the workspace's (`workspace_asm_tools.rs`).

- **Replace Component** (Product Structure, menu): the component picked, or
  with *Replace all instances of the same document* every instance of its
  document, becomes an instance of the file chosen next, at the same place
  and under the same parent, in one undo step. The front end is asked for a
  file the same way as Existing Component (`FileRequest::OpenComponents`);
  the session keeps the list in `Live::replace` until the file comes. A
  file that is no document or a product that holds this one is refused.
  An instance named after the old part number takes the new one's next
  name. Constraints are kept: an element is found again by its stable name
  (feature, role, element), so a part built the same way keeps them all;
  those that lose an element turn broken and the note names them.
- **Reuse Pattern** (Product Structure, menu): a face of the patterned part
  (of the pattern's original or of a copy) and the component placed on it.
  For each copy of the pattern that copies the face's feature (rectangular,
  circular or user pattern; mirror copies are skipped) a new instance of
  the component's document goes in, placed by the pattern's motion taken
  into the product (applied in turn: the component's world placement, the
  part's inverse, the inverse motion of the copy picked, copy k's motion,
  the part's placement). With *Re-use
  constraints* (on by default) each constraint between the component and
  the part is copied, the component's elements on the new instance and the
  part's faces of the patterned feature renamed to the copy
  (`FaceName::copied`); the part's other faces stay. One undo step. The
  part must be a direct component with its document open.
- **Fix Together** (Constraints, menu): two or more components keep their
  relative places. The constraint stores each member and its place in the
  group (`members`); the solver sees three point-point
  relations per member after the first (a weld). Moving one member with
  the compass or Manipulation takes the others along; editing it changes
  the list (a member kept keeps its stored place).
- **Quick Constraint** (Constraints, menu): the first kind that suits two
  picked elements, in this order: surface contact, coincidence, offset
  (measured), angle (measured; parallelism at 0 or 180 degrees).
- **Change Constraint** (Constraints, menu): a constraint with two elements
  becomes Coincidence, Contact, Offset, Angle, Parallelism or
  Perpendicularity; offset and angle start from the value measured now; a
  kind the elements cannot take is refused with its reason. A name that
  only said the old kind follows the new one.
- **Snap** and **Smart Move** (Move): the first pick's component moves at
  once so that its element lies on the second (Coincidence's geometry,
  solved for that component only); *Reverse* turns it half a turn about an
  axis across the target. OK keeps it, Cancel puts it back. Smart Move also
  creates the constraint (contact for facing planes, else coincidence) in
  the same undo step.
- **Analyze** (Space Analysis, menu): *Constraints* counts the
  constraints by state and lists those not satisfied, conflicting or
  broken; *Degrees of Freedom* gives the motions a component keeps with the
  others held (the null space of its columns in the linearised rigid
  system, `Rigid::freedoms`: translations first, then rotation axes through
  a point, drawn in the view); *Dependencies* lists the constraints of a
  component and the components at their other end.
- **Sectioning** (Space Analysis, menu): a plane normal to the product's
  X, Y or Z axis, starting through the middle of the product, at a typed
  position. Each component's solid is cut by it
  (`kangal_kernel::hlr::cut_faces`, the drawing section's cut without the
  projection): the cut faces' outlines are drawn on the plane in the 3D
  view with the plane's frame, and the list gives each component cut and
  its area, with the total. The plane can be tilted about its two
  directions, repeated, taken from an element, and dragged by its handle;
  the areas are worked out when the drag ends. The view can be cut open at
  it (the live section, [view-display.md](view-display.md)), which stays
  after OK; behind the plane all of the product or only a slice of it.

  *Kept sections* (`Product::sections`, `kept_cuts.rs`,
  `commands/asm_section/kept.rs`): Keep This Section gives the plane a name and a row
  in the tree, with its tilt, its repeats, its slice and whether it cuts the
  view. One that stands on an element of a part keeps the reference and follows
  it; when that is gone the window says so and cuts nothing. A tilted plane
  turns about the point nearest the middle of the product, so it shifts a little when
  the product grows. Any number can be kept, one is shown at a time.

  *Overlaps*: for every two parts the common area of their loops is worked out
  exactly (`kept_cuts::overlap`: between the heights of all corners and crossings
  the borders are straight lines). Its width is twice the area over the length of its
  border. Wider than the band of touching parts (0.4 mm), or for a screw in its
  thread than the ring of the thread, it is painted red and listed with area
  and width. It says nothing of places beside the plane: Check Clash does.

  *Held sections* (`kept_cuts/held.rs`, `asm_section/hold.rs`, format
  `KeptCut::held`): the picture of a cut either follows the plane and the parts (the
  default, nothing is stored), or is made anew on a click, or is held. In the last two
  the outlines, their hatch, the areas, the overlaps and the DXF are those of the
  picture, wherever the plane and the parts are now; the view says beside it *held*, or
  *out of date* once the cut would be another one by more than 1e-6 mm (found when the plane
  is moved and when the section is taken up again). Make Anew takes the cut as it is. A cut
  that fails, or an element that is gone, never takes the picture away. With Keep This
  Section the picture goes into the file. The view cut open is not held: it follows the
  plane. The hatch is not in the DXF.

  Not built: a part left whole in the cut view, a box of six planes, sizes
  written into a section.

## Flexible sub-assemblies

An instance of a product document is one rigid body. **Flexible/Rigid
Sub-Assembly** (`asm_flexible`) lets the components at the top of that
document move in this product: `Component::flexible`, with their places in
the frame of the instance in `Component::inner`. The document does not change (a flexible sub-assembly).

- **Ids.** `asm_flexible::inner_id(c, child)` names component `child` inside
  instance `c`. `Product::world`, `set_world`, `child_in` take it as any
  component id, so the solver, the compass and Manipulation need no case of
  their own.
- **Bodies.** The solver sees the inner components as bodies of the product
  that holds the instance, with the document's own active constraints between
  them. The document's fixed components (its first one when none is fixed)
  are the base: kept together, and in place when the instance is fixed.
- **Following the document.** A component added to the document appears where
  the document has it; one deleted there goes (`complete_flexible`). Rigid
  again, every component is where the document has it.
- Only one level opens: a sub-product inside a flexible instance is rigid.

## Undo and journal

- **Undo across documents.** New Part, New Product, New Component, Existing
  Component and a part number set from the tree may change the document of a
  sub-product. The product the command ran in then gets an undo step of its
  own, linked to the one there (`workspace_linked_undo.rs`): undo or redo of
  either takes both. When the other document has newer steps it is left
  alone, and the status bar says so.
- **Journal.** `Step::Product` (`asm_journal.rs`) records what came of the
  changes that go past the session's commands: instances inserted (by
  document, no file dialog), Replace Component, New Component, Delete, where a drag left the
  components, the compass, Hide/Show, the active product and an element picked
  in the tree. `Workspace::run_macro` replays a product's journal with the
  view brought up to date after each step. The documents must be open, the
  new one of Replace Component too.

## Symmetry

`asm_symmetry` puts the image of components on the other side of a plane. A
component cannot be placed by a reflection, so the image is (`asm_mirror.rs`):

- the **same part, turned**, where the part is its own mirror image about a
  plane through the middle of its box, square to one of its axes
  (`own_plane`, told by points along its edges);
- else a **new part**: a copy of the document with a new permanent id
  (`FileMeta::as_copy` remembers the original), the name of the part with
  `-mirrored`, and a Symmetry about its YZ plane at the end of every body that
  shows a solid. Components of one part share the new document. It opens beside
  the others and is saved with the product.

With M the reflection, W the place of the component and L the part's own
mirror, the image stands at M W L, which is a motion (`placed`). The workspace
does it (`workspace_asm_mirror.rs`); the journal keeps an `Insert`. Limits:
the copy does not follow the original, sub-products are refused, surfaces of
geometrical sets are not mirrored, the images get no constraints.

## Explode

Explode spreads the components of a product so each
can be seen. Its dialog has Depth (All levels or First level), Selection
(the product to explode), Type (3D, 2D, Constrained) and a slider to vary
the spread; Apply shows the result, OK keeps it, Cancel puts every
component back. OpenKangal has Type 3D:

- **The spread** (`explode::spread`, pure, no session): for each level, the
  centre is the mean of the bounding-box centres of the components of that
  level; each component moves away from it by `factor` times its distance.
  A component at the centre goes out along x, y, z, -x, -y, -z in turn, by
  the mean distance of the others. Fixed components stay, as Manipulation
  leaves them.
- **Depth**: First level moves the components just below the product, each
  sub-product as a whole. All levels then spreads each sub-product's own
  components about their own centre, and so on down; the offsets add up.
- **The command** (`asm_explode`, `commands::explode`, Move group): a
  dialog with Depth, Selection (the product: the tree's top row, a
  sub-product of the product's own, or, for a part picked, the product
  that holds it; an empty box is the product itself, never an error),
  Type (3D) and Spread (the factor, 0 to 10, 1 at start). The spread is
  shown at once: when the dialog opens, the command takes one undo step
  and moves the placements of the document inside it, from where every
  component was at the start, at each change of a row. OK keeps that step
  (or drops it when nothing moved); Cancel, Esc or another command rolls
  it back (`Command::cancel`, `Document::roll_back_to`), so nothing in
  the document changed. The box centres are those of the view's solids
  when the dialog opened. The constraints are not updated by Explode, so
  they show as not satisfied until Update.
- **Sub-product instances.** A component of the product's own is spread
  inside at All levels. An instance of a product document opens up too: the
  command makes it flexible, so its document and its other instances stay as
  they are. Flexible/Rigid Sub-Assembly puts it back together. Moving the components in the sub-product itself, for every instance, is the other way and not taken. A sub-product
  inside such an instance goes as one piece.

There is no measured reference for the exact distances; the spread rule above is OpenKangal's own,
chosen to keep the components' order and directions from the centre.

## Equal Gaps

`asm_equal_gaps` moves the components between the first and the last one of a row until all
gaps along a direction are alike: gap = (outer length less the sum of the sizes) / (n - 1).
The rule is `equal_gaps.rs`, the dialog `commands/asm_equal_gaps.rs`.

- Sizes are those of the exact faces along the direction (`extents::along`), of a mesh its triangles.
- The order goes by the middles. The first and the last one stay, so they may be fixed.
- A component between them that is fixed, constrained to something outside of it, or in a joint is
  marked in the list, and nothing moves: the next Update would undo the gaps. A copy or an image
  that follows another is refused.
- A gap below 0 is told before OK. OK is one undo step, none when the gaps are alike already.
- It is done once; no constraint keeps the gaps.

## The active product

- A double-click on a component of the product's own makes it the active
  product; one on the top row makes the top active again
  (`Workspace::activate_product`, `Live::active`, not saved: a product opens with
  its top active). The active row is underlined. A constraint made
  then belongs to it (`owner`); its picks must lie below it and are taken through
  the component just below it; Manipulation and the compass move that component
  too, and nothing outside the active product moves. Update solves each
  product's constraints on its own, the deepest sub-products first
  (`Product::owners`), then the level above, where a sub-product moves as one; a
  Fix belongs to the product it was made in (`Product::fixed_in`). An instance of
  a product document is edited in place on double-click
  ([in-context.md](in-context.md)).
- Update Diagnosis in a product:
  the conflicting and broken constraints are its rows, with Edit, Deactivate and
  Delete as in the tree. Isolate has no meaning for an OpenKangal
  constraint (a constraint without its elements is nothing) and is not offered.
- New Part, New Product, New Component and Existing Component take the product
  selected: the tree's top row (the product itself, `product::root_item()`), a
  component of the product's own, or a sub-product instance. With nothing
  selected they wait for that pick (`ChooseProduct`; the workspace runs the
  command between events, `run_awaited`). A part selected or picked is refused. The product inserted into stays selected, so the same
  command again adds next to it. Agents name the product to pick it
  (`click_feature` with the product's name); `insert_components` goes into the
  product itself when nothing is selected.
- Checked: adding a component below a part fails; a new part's
  part number is its name; a second part given the same part number keeps its
  own; a new part whose part number is taken is refused.

## Behaviour measured



- The component of each constraint's **first pick** moves: Update first solves
  with the components that are never a first pick held, and only when that
  cannot hold moves every free one as little as it can (minimum norm). Measured:
  an Offset between two free parts moved the first pick's part in both pick
  orders.
- Angle has a Sector choice: four regions; a value a of sector 1 reads
  a + 180, 180 - a and 360 - a in the others, with the same placement. Planar
  angle is a signed angle about an axis of the first or second element's
  component (`Relation::Turned` in the rigid solver). Any value is taken, as the
  API takes 120.
- Degrees of Freedom holds the other components where they are and lists the motions as text.

## Not built

- Explode of Type 2D and Constrained, and a slider for the spread (it is typed).
- An update diagnosis dialog with Isolate.
- Flexible sub-assemblies open one level only.
- A sketch of a part is not a constraint element.
- Reuse Pattern follows the part's patterns only, not one made in the product,
  and needs the part as a direct component.
- A mirrored copy does not follow its original.
- Degrees of Freedom drawn as a 3D manipulator.
- The compass is not shown in MCP pictures.
- Existing Component With Positioning.
