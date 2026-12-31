# Design note: topological naming

How a feature finds the same face, edge or vertex again after the model is rebuilt.
The types are in `kangal-sketch` (`naming.rs`, `seen.rs`); resolution is in `kangal-model`
(`body.rs`, `picked.rs`).

## 1. Problem

A feature that points at a face, edge or vertex of an earlier result — a sketch on a
face, a fillet on an edge, a pocket "up to" a face — must find **the same** element
again after anything upstream is edited and the model is rebuilt. The kernel
rebuilds solids from scratch, and nothing guarantees that face 7 before the edit is
face 7 after it. If references are stored as indices, models break silently when
the user changes a dimension or adds a sketch element: the fillet moves to another
edge, the sketch jumps to another face.

This is the classic weak point of history-based CAD. Sketch supports, projections,
limits, dress-ups and studies all refer to sub-elements through the one mechanism
described here.

## 2. Requirements

1. A reference survives edits that do not remove the referenced element: changed
   dimensions, added or removed unrelated sketch elements, reordered unrelated
   features.
2. When the element really disappears, or becomes ambiguous, the referencing feature
   **fails with a clear message** in the tree. It never silently picks another element.
3. Names are deterministic: the same document always produces the same names, on any
   machine.
4. Names are stored in the document file and survive save / load.
5. Cost is proportional to the model, not quadratic in it.

## 3. Approach: names from creation history

Every topological element a kernel operation creates gets a **name** that describes
*how it was made*, not *where it sits in a list*:

```text
FaceName   { feature, role, element, piece, instance, seen }
Meet       { faces, k, ends, seen }          // an edge or a vertex
SubName    = Face(FaceName) | Edge(Meet) | Vertex(Meet)
```

- `feature`: the `FeatureId` of the operation.
- `role`: what the face is for that operation: for a prism `StartCap`, `EndCap`,
  `Side`; also `Chamfer`, `Fillet`, `Imported`, `Facet` and others.
- `element`: the input the face comes from, such as the **stable id of the sketch
  element** that sweeps out a side face. Sketch element ids come from a per-sketch
  counter, are never reused and are stored in the file. For a cap it is the smallest
  element id of the outer boundary of its region.
- `piece`: which piece of a face that booleans split.
- `instance`: for a face of a copy made by a pattern or a mirror, the feature that
  made the original and the number of the copy.
- `faces`: the faces that meet at the edge or vertex, sorted; `k` and `ends` tell
  apart elements between the same faces.
- `seen`: what a picked element was when it was picked ("Picks that rest on a number").
  Names compare and hash without it.

Edges and vertices are named by the faces that bound them, because faces are what
users and features most often mean, and adjacency survives most edits.

### Example: Pad

A pad of a sketch with elements `e1..e4` (a rectangle) and `e5` (a circle):

| Element | Name |
|---------|------|
| bottom face | `feature: pad, role: StartCap` |
| top face | `feature: pad, role: EndCap` |
| side swept by `e2` | `feature: pad, role: Side, element: e2` |
| cylinder swept by `e5` | `feature: pad, role: Side, element: e5` |
| top edge of the `e2` side | the two faces `Side e2` and `EndCap` |

Changing the rectangle's width or adding a sixth element leaves every name above
unchanged. Deleting `e2` removes the side face; a fillet on its edge then fails and
says why.

## 4. Making and resolving names

- **Kernel operations return names.** Each operation returns, next to the `Solid`, the
  names of its faces, edges and vertices. The kernel stays ignorant of features: the
  caller passes the feature id and the element ids in.
- **References hold names.** A feature stores the name, not an index. On update the
  name is looked up in the names of the feature's current input: one match is the
  element, none is `err_ref_missing`, several are `err_ref_ambiguous`.

### Pieces of split faces

The pieces of one face that booleans split are numbered in a geometric order
(`body::number_pieces`). That number is an order, not an identity: it changes
when the face is cut into more or fewer pieces (a pattern's instance count
changes, the feature that split the face is deactivated). By number alone a sketch on one piece of
a plate top cut by fins would lose its support or move to another piece.

Resolution (`body::resolve_named`, used by `Body` and `build::Shape`) therefore
matches a name first **without piece numbers**:

- one candidate: that one, whatever its piece numbers. A face that is no
  longer split resolves to the whole face; an edge or vertex whose faces
  differ only in piece numbers resolves when it is the only one.
- several candidates: when the caller knows where the reference is expected
  (`body::Near`), the candidate that contains, or lies nearest to, those
  points; the exactly named one on a tie. Without `Near`, the exactly named
  one.

`Near` comes from what the reference already stores, so nothing is written to
files for it:

- a sketch's support face: the points of the sketch's own elements, placed on
  the plane each candidate face would give it (`build::sketch_near`);
- a projected or intersected sketch element: its last position
  (`projection::compute`).

References without a position (dress-up edges and faces, transformation
references, measures) get the piece-insensitive fallback only.

### Edges between the same faces

Two different edges can lie between the same two faces: a boss's root circle
cut in two arcs by a groove across its foot, a circle split at its seam, the rim
of a boss whose side merged with a coincident cylinder. Their faces alone do not
tell them apart.

So such an edge (or vertex) name carries a number,
`Meet::k` (`naming.rs`): the edges between exactly the same faces are put in
the geometric order of `body::geometric_order` (the order that numbers the
pieces of a split face: along the world axis on which their midpoints spread
the most, then the next axes), and each gets its place, 1, 2, ... An edge
that is the only one between its faces has `k` 0, and its name is written
as the plain list of faces; a numbered name is written as
`{"faces": [...], "k": n}`.

Resolution compares the number only when it has to: when several edges carry
the name exactly, the one numbered `k` is taken; when only one edge is left
between those faces it is taken whatever its number; with `Near` the
position decides first, as for split faces. Like a piece number, `k` is an
order and not an identity: it holds while dimensions change as long as the
edges do not pass each other along that axis, and it can move to another
edge when an edit adds or removes edges between the same faces.

MCP shows a numbered name with its number: `Edge(EndCap.1,Side.2)#2`.

### Merged faces

A boolean merges a face of its tool with a coplanar face of the body when
they touch (a Pad's front face flush with a face of the base, or a housing
padded to the same length as the base). The merged face keeps one name, the
earliest feature's. The other names are kept beside it, so that a sketch on the
Pad's front face keeps its support while the lengths match.

`Body::merged` now lists, for every face of a boolean result, the names of
the input faces merged into it (from `boolean::History`, `FaceOrigin::merged`,
and inherited through later features, patterns and transformations). It is
computed at every update and never stored. A name that no face carries
resolves to the face it was merged into, by the same rules as above; a face
that carries the name itself always wins. When the faces part again (the
lengths differ once more), the name is carried by its own face and resolves
there: the sketch moves back with it.

An edge of a face that merged keeps the names of its own faces: the top
circle of a boss whose top merged with a web's is
`Edge(Pad.1:EndCap, Pad.1:Side)` with the web and without it, since the
merged face carries the boss's name. Deleting the web only closes the arc
the web had cut into a whole circle; a projection of it follows that change
(sketch-projection.md §3), so the hole positioned on it keeps resolving.

An edge on a face that merged with a face of another feature is named by
the face that relates to it: when one of an
edge's faces carries a merged name of the same feature and pattern copy as
the edge's other face, that name is written instead of the carrier's. The
fin end edge of a heat sink, on the plate's side face that the fin's end
merged into, is `Edge(RectPattern.1:EndCap[3], RectPattern.1:Side.1[3])`
and not the plate's side: it keeps resolving when the fin count (the
pattern's count) changes, and the edges of copies that are gone are named
as lost.

### Edges that split

A later edit can split an edge a dress-up refers to (a longer plate makes a
hole's notch cut through a fin's end edge). So an edge's name carries its ends: at each end vertex, the other faces that
meet there (`Meet::ends`, written as `ends` beside `faces`). The name then
stands for every piece of the edge (`Body::resolve_edge_pieces`): the edges
between the same faces that lie on one line or circle and run, piece after
piece, between a vertex matching one end and a vertex matching the other.
Fillets and chamfers dress every piece; when the cut moves
back the edge is whole again and resolves as one. A dress-up on a piece of
an edge that is already split names that piece by its own ends (the faces
of the cut), so it stays on that piece when the cut changes.

Limits: spans are found on straight and circular edges; a split edge named
without ends may be ambiguous (pick it again).

### Picks that rest on a number

A name says which face it is by the feature, the role and the element. Where
that is the same for several faces, only an order number is left, and it is
given anew at every update:

| What only a number tells apart | Where the number comes from |
|---|---|
| all faces a graph gives the part (`Side`, element `0x4000_0000` + node) | `artisan_part::face_name` |
| the pieces of a face that a boolean, a hole, a shell, a draft or a pattern cut | `body::number_pieces` |
| the corners of fillets and chamfers, and edges added by propagation | element 0, `piece` |
| the facets of a converted mesh | `Role::Facet`, `element` |
| edges and corners between the same faces, or between faces of these kinds | `Meet::k` |

An imported solid is stored and never cut anew, and the faces of a bladed
wheel are named by what they are: their elements are no such numbers (their
pieces are).

A number alone can hold another face after a change of a parameter, without a
word: a clamp of an analysis would move, and with it the frequencies. So a pick on such
an element carries what it was (`Seen`, written as `seen`, `kangal-sketch`'s
`seen.rs`): its kind, place, direction, radius and size in the coordinates of
the part, how many shared the name, and how many of these looked alike.
`Named::name_of` adds it to every picked face, edge and corner: supports of an analysis,
fillets and other features, sketch supports, constraints. Names compare
without it, but a support of an analysis does not (`Support`'s `eq`): OK on an
item that was to be checked changes nothing else, and it must be written.
The place is the middle of the outline by length (`picked::outline`), which does
not depend on the way the edges run.

`picked::follow` finds the element again:

1. The one that is just as it was. Its number does not matter.
2. Of a face that was cut in pieces: the number, while there are as many
   pieces and all lie on one surface.
3. The one of its kind and direction, in its plane or on its line first, that
   is near: the next one at least twice as far away, the distance at most a
   quarter of its size, neither more than twice as large as the other.
4. The only one of its kind and direction, when it was that before too.
   Two in the very place (within a thousandth of a millimetre) are never told
   apart: none is taken, whichever comes first or has the number.
5. Else the pick is lost, as any lost reference is; a feature names it, and a
   study is incomplete and says which item lost which face and where it lay.
   Compute stops, and a design of a search that loses a face does not count.

An element without a place or size that is a number (a broken shape) is given
no description, and is never the near one. A body of many facets is looked
through by kind, direction and radius (`Form`); outlines are measured only of
those that agree, each once.

For all names but those of graphs and facets, number and nearest place agreeing
is enough in step 3. A caller that knows the place (`Near`) is asked when the
description finds nothing. A support found under another number is told in the
notes of the study (`Warning::Followed`); opening the item and pressing OK
takes over the new number.

A pick that says nothing of what it was (a name typed by hand or by a script) is found by
its name alone. In an analysis, where a face is told apart by its number alone, such a pick
is "to be checked": the study is incomplete until its item is opened and accepted, or
picked anew.

Dimensions of drawings know the edges of a view by number and by their
geometry. The number counts while the view shows as many edges as before
(`GeomRef::among`); else the one edge like it nearby is taken, or the
dimension is lost.

**A whole face that is cut later** is known as one (`of` 1). A feature that
works on the area of faces (Shell, Thickness, Draft Angle, Remove Face, Chamfer
of a face, a trim, a texture) takes all its pieces (`Body::resolve_faces`); one
that needs its surface or plane takes the first; a study asks for it to be
checked.

**Faces named by their place in a list** (`gsd_surface`, `freeform`,
`Extracted`): the number holds while the feature makes as many faces with that
role (`made`). When it makes more or fewer, and one face is just as the picked
one was while the numbered one is not, that one is meant (`renumbered`). When
its shape changed as well, the number still decides: the sides of a pad are
numbered in the same way, and there the number is the line of the sketch.

**Colours of faces** and the faces a graph or a texture reads are such picks
too (`face_paint.rs`, `links/graphs.rs`). A graph keeps what it reads as text.

### Lost references

A feature with several references is made with those that resolve; one
that no longer resolves (or is ambiguous now) is left out and named in the
feature's note (`body::Lost`, `err_ref_left_out`, the feature shown with a
warning, its result kept). Only when every reference is lost does the
feature fail. This holds for fillets and chamfers (edges and faces), Shell
(faces to remove, other thickness faces), Thickness and Draft Angle
(picked faces). Single references (a hole's face, a thread's face, a
sketch support, a neutral element) still fail the feature when lost. The
message names the faces of a feature that was deactivated by its name
(the update does not see such a feature; `build::name_skipped`).

### Lost picks, mended

A lost reference is not guessed at by the update. What it could be is worked
out when it is asked for (`lost_picks`), shown, and written on OK by the
command Mend Lost Picks (`mend_picks`).

**Two versions of a body.** `matching::matched` compares all faces of the old
body with all of the new one. A pair costs the sum of squares of its
deviations, each at most 9:

| Property | One deviation |
|---|---|
| place (middle of the outline) | an eighth of the larger outline |
| size (length of the outline) | a factor of the root of 2 |
| direction | 5 degrees |
| radius | a tenth |
| neighbours whose partners do not touch it | a quarter of them |

Another kind, or hollow against full, is never a pair. A face may stay alone
for 8. The choice with the least sum is taken (`matching/assign.rs`), once by
looks alone and once more with the neighbours it gave. The margin of a face is
how much worse the best sum without its partner is. From 9 on the partner is
proposed (12 and 5 are the careful and the bold setting), below that the
person is asked, and with no pair of at most 16 the face is gone. Faces that
are there exactly, each the only one, are taken out first. The numbers are
choices, not measured. More than 160 faces that hang together through likely
pairs are not weighed, they are asked about.

**An edge or a corner** follows its faces: the partners of the faces around it
say which it is. Only when several lie between them, or a face has no sure
partner, do the looks decide.

**The old body** is the one the feature was made on when it last went well.
`Build::last_good` keeps it while the document is open. In a file only the
name is left, with what the pick was (`seen`). For this every picked edge and
corner carries `seen` too; it is found by it only when a number tells it apart
(`Meet::seen_by_number`), as before.

**Mending** gives every feature all new names in one pass (`Document::mend_picks`),
so that a new name that is also an old one is not taken for it. It is refused
when a feature would refer to what it makes itself, or in a circle.

**A newer version of an imported solid** (`Document::replace_solid`): the number
of a face is its place in the stored solid, and another file may give another
order. A face that is there exactly keeps its readers, under the new number.
All others get a number no face has: they are lost, and never another face
without a word. Studies, products and drawings that name such a face follow an
exactly equal one (`picked::renumbered`).

Not done: a solid that came back moved as a whole is not recognised; picks of
analyses, products and drawings are mended in their own dialogs.

### What is refused

- A name whose element is gone, and that no face was merged into:
  `err_ref_missing` ("the referenced element no longer exists").
- Several elements that answer to a name equally well, without a number or a
  position to choose between them (for example a name without a number for
  one of two edges between the same faces): `err_ref_ambiguous`. Picking
  the edge again writes the numbered name.
- Edges between the same faces that swap places along the ordering axis
  after an edit keep their numbers by place, not by history: the reference
  follows the place.

## 6. Tests that guard it

For every operation that produces names:

- **Edit upstream, reference survives:** build, reference a face, change a dimension,
  add an unrelated sketch element, rebuild; the same face is found (checked
  geometrically: same plane / same surface).
- **Remove upstream, reference fails cleanly:** delete the source element; the
  dependent feature reports `err_ref_missing`, the rest of the model still builds.
- **Determinism:** two independent builds of the same document give identical naming
  tables.
- **Save / load:** names round-trip through the file.

## Not built

- **Names from a graph.** All faces a graph gives a part are `Side` with the number of
  the node, so only the number tells them apart. A name for each face that says which
  block made it and in what role is not built.
- A choice by the user between "which of the two edges".
- Imported solids have no history: their faces are `Imported` with the index in the
  stored solid, and references have to be picked again after a re-import.
