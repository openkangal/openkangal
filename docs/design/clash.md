# Clash: Space Analysis in a product

- **Code:** `crates/kangal-model/src/clash.rs` (scopes, conflicts, drag
  check), `clash/pair.rs` (what two parts do), `clash/by_triangles.rs`,
  `clash/places.rs` and `clash/lines.rs` (the same told by triangles),
  `clash/one_axis.rs` and `crates/kangal-kernel/src/turned/` (parts round one axis),
  `clash/distance.rs` (the least distance), `clash/thread.rs` (a screw in its thread), `clash/rules.rs`,
  `clash/news.rs`, `clash/kept.rs` (rules, what is new, what is kept),
  `clash/check.rs` (a whole check), `clash/run.rs` (many pairs
  side by side, time limit, Cancel), `commands/clash.rs` (the Check Clash dialog, `asm_clash`),
  `session_move.rs` (Show clash / Stop on clash while dragging),
  `commands/manipulation.rs` (the Clash detection row), `modules/assembly.rs`,
  `help/assembly.rs`; `crates/kangal-app/src/icons/assembly.rs`.
- **Tests:** `session_clash_tests.rs`, `commands/clash.rs`, `clash.rs`.
- **Behaviour source:** a reference program, measured through its automation interface.

## What is checked

A clash computation takes a list of part pairs and, for each, the solid bodies
of both parts as the view shows them (`Shape::solid`, already placed in the
product's frame). Which pairs (`clash::Scope`, the second Type list):

| Scope | Pairs |
|---|---|
| Between all components | every two parts of the product |
| Inside one selection | every two parts below selection 1 |
| Selection against all | each part below selection 1 with each part outside it |
| Between two selections | each part below selection 1 with each below selection 2 |

A selection is a component, a sub-product or the product itself; "below"
means the leaf parts under it (`clash::parts_below`). The parts of a
sub-product that is a document of its own are told apart by their number
among its leaves (`product::part_id`, kept in the view ids), and a row names
one as `<component instance>/<part instance>`. A pair is made once,
unordered, never a part with itself.

## Threads

Threads are data: a screw is a plain cylinder of its nominal diameter d, a
tapped hole one of the diameter it is drilled to. The two share a ring that is
no clash. It is taken for the thread (`clash/thread.rs`) when

- the axes are parallel within half a degree and at most 0.05 mm apart;
- the screw is wider than the hole, on one side by no more than
  0.5413 P + 0.05 mm: 5/8 of the full triangle (0.8660 P), the most a hole for
  a 60 degree thread leaves. Where the hole has the same thread, 0.6404 P (55
  degree pipe threads);
- a hole with a thread has the same diameter and pitch;
- the common volume lies between the two radii and nowhere else: a screw longer
  than its hole, or 1 mm beside it, is a clash as ever.

Known threads are those of library parts, of holes and of Thread/Tap. This
counts for the check, for dragging and for simulation. More has a switch to be
told all the same ("as drawn"). The number of such pairs is said with the result.

M8 in a hole of 6.8: 0.6 on a side, below 0.7266, silent; as drawn it is a
clash, since the ring is 0.578 thick and the band is 0.4.

## Rules

A check has rules (`clash/rules.rs`): two sides and what is done. A side is any
part, a component with all below it, a name (`*` for any letters), a property
with its value, standard parts, or the same sub-product as the other side. Done
is: not checked, a clearance of their own, or a press fit that may cross by so
much (the contact band is that wide for them, and such contacts are silent). The first rule
that fits a pair, either way round, counts. Pairs left out are counted, and
each rule shows how many it took: one that takes none shows 0.

## New and known

Apply compares with the results in the window, those kept from the last time
included (`clash/news.rs`):

| Before | Now | Told as |
|---|---|---|
| none | there | new |
| there | none | gone |
| there | the pair was not checked | not looked at; nothing when the selections now leave it out and nobody gave it a status or a comment |
| another type | | of another kind now |
| the value differs by more than 0.05 mm and a tenth | | worse or less |
| the place moved by more than 1 mm and twice the depth | | at another place |
| else | | as before |

The comment stays always. The status stays with "as before" and "less"; for the
others it is open again and the row says what it was. A contact and a clash with
the same common volume (a tenth) are the same: at the limit between the two the
type may change without anything having moved. New and changed ones stand first.
Gone ones are told once and not kept. A part is known by the components from the top down to it, so
a part added before it in a sub-product does not take its comment.

The results are "of an earlier state" when a part or a place changed since
(`clash::state_of`).

## Classification

Each pair is either nothing, a contact, a clash, a clearance, or not decided
(`clash::Kind`):

- The **band** is the sum of the two parts' sags, 0.2 mm each by default
  (`clash::DEFAULT_SAG`), so 0.4 mm. The band as measured on the reference: a gap of 0.39 is
  a contact, 0.41 is not.
- When the solids share volume (`boolean::intersect`), the common solid's
  **thickness** (twice its volume over its area: the width of a thin slab or
  ring) says how far the surfaces cross. Thinner than the band: a
  **contact** (measured: overlaps of 0.1 and 0.3, a pin of radius 5 in a hole of
  4.8). Thicker: a **clash**, valued minus the **penetration depth**.
- The penetration depth is the least translation along candidate directions
  (the axes, the planar face normals and the axes of round faces of both
  parts) that takes the parts apart, from their extents along each. Exact for
  boxes and for a pin through a hole (out along its axis: 20 for a pin through
  10 mm of plate from 10 below). It is an upper bound for shapes that could
  come apart in a direction not in that list.
- Without common volume, the **minimum distance** (`measure::solids_within`,
  exact between the faces that can hold it) decides: within the band, a contact; below
  the clearance (Clearance + Contact + Clash type only), a **clearance**,
  valued by the distance.

The interference volume is exact. The clash value of the reference comes from its tessellation and is about the band less than the true depth (overlap 1 gives
-0.658, overlap 2 -1.618, the pin -19.648); ours is the exact depth, an
accepted difference.

- **Not decided** (`Kind::Unknown`): a pair whose check was cancelled.
  **Not decided in time** (the same with `Conflict::late`): one that neither the
  exact way nor the triangles could tell in the time they had ("Many pairs").
  Every other pair gets an answer, exact or with its accuracy
  (`Conflict::accuracy`; the next section but one).

## One pair

A boolean intersection of every pair whose boxes meet, and after it the
exact distance of every pair of faces, would give no result in a reasonable
time for an assembly of a dozen parts with round faces. So, cheapest first:

1. The boxes of the bodies farther apart than the contact band (or the
   clearance): nothing. The boxes are those of the faces
   ([kernel.md](kernel.md), "Extents"): those of the triangles stand apart
   where two large rounds cross by less than their chords cut off.
2. The distance of the two boundaries up to that reach
   (`measure::nets_within`, [large-documents.md](large-documents.md)). What it
   needs of each part (its triangles in a tree, its faces made ready) is made
   for the first pair that asks and kept for the others. Of the faces that may touch those come first
   whose triangles are nearest: for parts that do touch the first is mostly
   enough.
3. Only when the boundaries touch or cross (nearer than 1e-6), or a corner
   of one solid lies inside the other, can they share a volume: only then
   the boolean intersection.

## Parts round one axis

An engine is rings: a casing, stators whose rims touch its bore, rotors that
touch each other, each with a hundred blades. From face to face such a pair took
10 s, its intersection 30 s, and its triangles are too coarse to tell a contact
from a clash; thirteen pairs with one casing were left undecided. Two bodies
with 64 faces or more between them are therefore asked first by radius and
height (`clash/one_axis.rs`, `kangal_kernel::turned`):

- A turn about the axis changes neither, and two points are never nearer to each
  other than their radii and heights are. So what is apart in the half plane of
  radius and height is apart in space, by at least as much.
- A face turned about the axis (plane square to it, cylinder, cone, torus,
  sphere) is a line there. Lines are measured exactly. Where one of two faces goes
  all the way round without an opening, the distance of their lines is theirs.
- Any other face is an area: the radii and heights of its triangles, each grown
  by how far the face may lie off it. It only has to stay away from the lines and
  areas of the other body. Faces in doubt are looked at with 128, 256 and 512
  segments per turn, they alone. Of blades that are each other turned about the
  axis (their control points and edges are, within 1e-6) one is looked at.
- **Nothing is shared** when no line of one body goes into the other (between two
  places where it meets a line of the other all of it is on one side: one point of
  it is asked, by the lines a ray crosses), lines lying on each other have their
  material on opposite sides, and all areas stay away.
- A blade nearer than every pair of rounds is told by its nearest corner, within
  0.02 mm.

Whatever this does not tell (a real clash, a rotor blade between the teeth of
a seal, two axes) goes the way of every other pair. It gives no wrong answer
where the bodies are not quite round: a face that is off the axis by more than
1e-7 mm is an area like a blade.

## When the exact way gives no answer

The exact distance of many free-form faces that lie along each other, and
the intersection of a wheel of blades with its housing, may take minutes, and
the kernel may refuse the intersection. Then the pair's triangles answer
(`by_triangles.rs`), which always ends:

1. **How far off.** Every triangle lies within a known sag of its face
   (`measure::triangle_sags`, the bound the exact distance culls by). The
   largest sag of each part among the triangles near the other part, added up,
   is how far off their distance may be; for a volume they share, the largest in
   the box both lie in. Coarser than the band, the triangles cannot tell a
   contact from a clash: the next two steps are left out until the triangles
   are fine enough. (Two rounds of 400 mm that touch cross with their chords all
   the way round; to measure that took 20 s and told nothing.)
2. **What they share** (`places.rs`, `lines.rs`). A common volume has a crossing
   of two triangles on its rim, or is a whole piece of one part inside the
   other. Cubes four times the band wide are laid around each of these, and on
   from cube to cube through all that is shared, so nothing depends on how
   large the parts are: a pin that grazes a plate of a metre is met as any
   other. 64 by 64 lines along each axis run through a cube; the stretches
   inside both add up to the volume, and each hit that begins or ends one
   stands for a piece of the common boundary, counted along the axis the
   triangle faces most. A line that meets a crack between two faces is left out.
   The volumes the three axes give count by the boundary their lines run into:
   lines along a slab thinner than the way between them pass it by, and a plain
   mean would make it a third.
   Where it would take more than 4096 cubes they are made twice as wide.
3. **Each common volume by itself.** Its thickness is judged by the rules above,
   and the deepest one decides. (The exact way does the same: of several
   separate pieces a wide thin one must not hide a small thick one.)
4. **What the lines could miss,** the way across a cell between them, is added
   to the accuracy whenever triangles cross.
5. **Nothing shared:** the least distance of the triangles
   (`clash_mesh::meet`).
6. **Near a limit** (the band, the clearance) by less than the accuracy, or with
   an accuracy worse than the band: the same with 128, then 256 segments per
   turn, each four times nearer to the faces. At a radius of 130 mm the bound
   goes from 0.3 mm a part to 0.02. After that the answer stands, with its
   accuracy.
7. **In doubt it is a clash,** when the accuracy is finer than the band: what may
   be a clash within it is called one. **With a coarser accuracy, or where parts
   seen apart by more than the band may only be a contact, nothing is told**
   (`Judged::told`): the pair is open and goes on. Two wheels 1 mm apart were
   "Contact 0 ± 2.16". The accuracy is that of the lengths; the volume is as good
   as the lines (within some percent, less for a sliver).

The row says so (`-2.35 ± 0.04`), the window has a row "Measured on triangles,
accurate to", the table and the XML have it too, and the product keeps it. In
place of the common solid the longest line through it is shown.

Distance Analysis and Distance in Motion take the same way when the kernel
refuses a pair, and state the accuracy in the same words.

## Many pairs

`clash::compute` leaves out the pairs step 1 settles, then checks the rest
side by side on the threads of the machine (`kangal_kernel::parallel`), the
pairs with the most faces and triangles first. The rows come in the order of
the pairs and do not depend on the number of threads.

First every pair is asked by radius and height ("Parts round one axis"), which is
quick. What that leaves is the slow part, and it begins with the pairs that have
the most triangles where the other part is near (`pair::work_of`): so no long one
is begun last and waited for alone.

Each pair has a time limit (`Options::pair_limit`, 10 s), which stops inside the
kernel (`kangal_kernel::interrupt::run`: the first loop that learns of it leaves
at once, also one that has no way to say it was cut short). The two ways take
turns (`pair::meet`):

1. the exact way for 3 s, in which most pairs are done (their distance is kept
   for step 3);
2. the triangles for a third of the limit. Where their accuracy cannot change
   what the pair does, their answer stands: the many teeth of a gear set cost
   some seconds a pair;
3. the exact way for the whole limit, however long the triangles took;
4. the triangles until they know something: closer looks for the limit, the
   first one for 20 s.

A pair still open goes on when all others are done, with six times the limit;
one checked alone (Between two selections) has that from the start. Only then is
it "Not decided in time", and the row says how far apart the two are at most, when
that is known (`≤ 0.02`: kept as the accuracy of the row). A limit inside a longer operation also obeys the check
of that one (`run::within`), so Cancel is heard at any depth. Whether a pair is
told exactly or by its triangles is the only thing in a result that depends on
the machine. The web build has no threads and no limit.

Apply is a long operation ([long-operations.md](long-operations.md)): the
progress dialog names the pair that has run longest and how many are done (a pair
that is to go on is not), shows how
many were found and the last six of them (`Progress::found`; agents read them in
`running_work`), and
Cancel stops inside the pairs; those not finished are rows "Not decided", the
others stay.

A check lends the triangles of a part that stands elsewhere than its form and
gives them back (`Placed::lent`): taken from the shape they stayed for good, for
every part of the product.

## Dialog

`asm_clash` on the Assembly ribbon, group Space Analysis. Rows: Type, Clearance
(for the clearance type), Between, Selection 1 / 2 (as the scope needs; what
is selected at the start fills the first), Apply, the count, then the results
list "By conflict": one row per pair, `Type: A.1 - B.1, value` with a mark for
the status. Choosing a row selects both components (the view highlights
them), shows the common solid as the preview and marks the closest points of a
contact or clearance; the rows Status (Not inspected, Relevant, Irrelevant),
Penetration depth and Interference volume (clash) or Minimum distance
(clearance) follow.

By component (More, Rows) lists every conflict below each of its two parts, in
the order of the tree. The list shown can be saved as a table (CSV) or as XML.

## What was not checked

A component that is not loaded or has no body cannot clash with anything, and
the result says so: "Not included" lists each with its reason (assembly.md,
"What is not here"), and without a conflict the result reads "No interference
among the parts checked; not every part was". Only the components the scope
concerns count. The files name them (`Not checked`, `not_checked`), and the kept
check keeps them (`KeptCheck::not_checked`).

## Kept results

OK keeps the checks with the product (`Product::clash` the first, `Product::more_checks` the others, `clash/kept.rs`), each with its name: which pairs were checked, by which rules, each conflict with its
values, status and comment, and the components that could not be looked at. The window opens with it and says that it is of an
earlier check; pairs of which a part is gone are left out. The common solids
and the closest points are not in the file: they are worked out for the row
that is chosen, and shown while the pair still does what was kept. Apply
checks anew and compares ("New and known"). The checks are rows in the tree.

## While dragging

Manipulation's **Clash detection** row (Off, Show clash, Stop on clash) is kept in the session
(`asm_constraint::Live::watch`) so compass drags follow it as well. Each drag
step tests the moved parts, at their new placements (`Solid::transformed` of
the shown solids), against all other parts (`clash::clashes_after`, clashes
only: touching is allowed):

- Show clash: the parts that clash are highlighted (`Session::clashing`,
  added to `Cx::held`) while the drag goes on.
- Stop on clash: the step is bisected between the last clear placements and
  the wanted ones (12 halvings, the rotation along the shortest arc) and the
  furthest clear one is kept; the compass stays with what it moves. Pairs that
  already clashed before the step do not stop it, so clashing parts can be
  taken apart.

## Not built

- A flat window with a section beside the 3D view. Sectioning (Space Analysis) cuts the product by a plane
  normal to an axis, lists each component's section area and draws the outlines
  on the plane ([assembly.md](assembly.md)); the 3D view can be cut open at the
  plane. Where two parts overlap in the cut is painted red and listed.
- A report with pictures, a date and a name for what was said of a conflict,
  and a check that runs by itself after a change.
- Penetration depth along directions outside the candidate list (see above).
- An exact first touch while dragging: the stop is a bisection.
