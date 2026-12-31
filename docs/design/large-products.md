# Large products

Code: `crates/kangal-core/src/workspace_same_document.rs`,
`workspace_unloaded.rs`, `workspace_stand_in.rs`;
`crates/kangal-model/src/unloaded.rs` (cards and the rule), `stand_in.rs`,
`mesh_tools/coarser.rs`, `build/{form, packed}.rs`; `crates/kangal-mesh/src/levels.rs`;
`crates/kangal-voxel/src/skin.rs`; the dialogs in
`crates/kangal-cmd-assembly/src/commands/component_state/loading.rs` and
`stand_in.rs`. Tests: beside the code,
`tests/assembly/session_loading_tests.rs` and
`tests/general/session_same_document_tests.rs` in `crates/kangal-commands`.
How long things take: [large-documents.md](large-documents.md).

## One file, one document

A document is known by its permanent id, and a file copied outside the program
keeps it. So the id alone does not say whether two places hold one file, and two
documents under one id must not be open: a product could not say which it shows.

| The file opened | What happens |
|---|---|
| Same place as an open document | That one is made active ([workspace.md](workspace.md)) |
| Same id, other place, same state | The open document is made active, and the other place is told. After the next save that place is read again (`FileRequest::LookAt`): unchanged, it is a copy, and the status line says that it is older now; changed along, it is the same file under another name |
| Same id, other place, other state | Asked: open the other file, open it as a new document (a new id that remembers its origin), or keep the open one |

Opening the other file over unsaved changes keeps these as a document of their
own without a file. A place on another computer of a network is not read again
([linked-files.md](linked-files.md)). A document that was never saved is no
partner: no file can be it. A file that is inserted into a product while its
document is open in another state goes in as the open one, and that is said.

The system is not asked whether two names lead to one file: a drive letter and
the path of its server need not give the same answer everywhere. The second row
finds out by what a save changes.

## Not loaded

A component can be left unloaded (`Component::unloaded`), by Loaded Components
or by a rule. Its document is not opened. In its place the product has a card
(`Product::cards`), written when the product is saved, from every document that
is open then: the box of what it shows, its mass, and what lists say of it. A
card of a document that is not open is stored again as it was.

| Asks for | With the card |
|---|---|
| View | The box, turned with the part |
| Bill of material, table on a drawing, mass | The part as any other; a sub-product is one row, and its parts are named as not known |
| Clash, distance, section, inertia, STEP and light copies | Without it; it is named as not included ([assembly.md](assembly.md), "What is not here") |
| Constraints | One to its faces rests: neither solved nor failed. Fix and Fix Together need no faces and hold |

The document closes when no other product, drawing or analysis uses it, and if
the product had opened it. These stay loaded and are named: a document that was
changed or never saved, the active one, a flexible sub-assembly, and one without
a card. Loading again looks for the file as opening the product does. All of it
is one undo step.

The rule keeps what meets every condition given: a name, a smallest size, near
some components, so many at the most. Boxes stand for the parts:

- Moved by a rotation R, the half sides of a box become |R| times them, entry by
  entry: the new box holds the old one and is never too small.
- Two boxes are √Σ max(0, gap)² apart, the gap along each axis.
- The size is the longest side in the part's own axes, so turning it changes
  nothing.

A component without a card is loaded, not left out: nothing is dropped because
it is not known.

## Pictures

An exact shape is drawn as finely as it is looked at
([view-display.md](view-display.md) §7), coarser from far away too. A mesh from
a file had only its own triangles; now it has fewer from far away, by the same
rule and made beside the window. Edges are contracted by summed squared plane
distances (Garland and Heckbert 1997). That sum is no distance, so how far the
result is off is measured: from every corner and triangle middle of the mesh to
the coarser one. It is taken when it is within what the screen can show and
saves half of the triangles.

## Stand-in

Stand-In makes a new part of what can be seen from outside:

1. Cubes over the product; those a triangle touches are marked. A triangle is
   first taken back by a thousandth of a cube into its body, so that a face on
   the border of two cubes marks the one behind it.
2. All within half the width of the holes to be shut counts as marked.
3. The rest is flooded from the border of the grid.
4. What is not reached, less what the second step added, is the body.

*Outer faces* keeps the triangles that a flooded cube touches, as they are: it is
exact where it stands and no body. *Closed body* is the border of the cubes,
smoothed within half a cube; its border lies within √3 cubes of a real surface,
at a shut hole within √2 half widths more.

The part says what it stands for, when that was saved and what it weighs, in its
own properties: the mesh is not weighed. It does not follow the product.

## Memory

A jet engine of 36 different parts, most of them bladed wheels, took 5.9 GB
without a window: 3.0 GB for the parts, opened one by one, and as much again for
their components. Of the parts, measured by the blocks of memory:

| | |
|---|---|
| Triangles (14.4 million, 104 bytes each) | 1.4 GB |
| Trees to pick on | 0.8 GB |
| The rest: solids with the seeds of the closest-point search, edges | 0.8 GB |

What is the same is therefore held once:

- **Triangles and trees** (`build/form.rs`). A component has the form of its part
  and the way to its place. The pointer, the box, the volume and the edges are
  read through that way. The mesh as a whole is made at the place when a command
  asks for it, and then kept.
- **A large mesh is packed** (`build/packed.rs`): every point once, triangles by
  the numbers of their points, no normals. It comes back to the last bit. What
  goes over it once (writing the file, a picture) borrows it whole for that time.
- **Trees** (`bvh.rs` of `kangal-geom`) have boxes of single numbers, rounded
  outwards, and eight items a leaf.
- **Seeds** (`bspline/surf/near.rs`) stay where the surface was made. A moved
  surface takes a point back to them.

The view never needs the own mesh of a heavy body: it draws one made for the
screen ([view-display.md](view-display.md) §7). In a scene of more than 3.6 million
own triangles such a body stands as a grey block until that mesh is there, and the
meshes of all bodies in sight share the budget.

## Not there yet

- A component shown by its kept triangles without its exact shape: the kept
  geometry has one checksum over all of it, so the triangles cannot be read
  alone.
- Loading by itself what a check needs, and unloading by itself when memory runs
  low.
- Drawing by size within a time while the view turns. What is smaller than two
  pixels can be left out until the view rests (`Moving::NoSmall`): the scene is
  one buffer, of which only the stretches of the other bodies are drawn. The
  view without a graphics card draws everything.
- A question on opening above a number of components.
