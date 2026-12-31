# Design in context

- **Code:** `crates/kangal-model/src/in_context.rs` (the link, its state, the
  scene, the element geometry), `in_context/copied.rs` (what is copied),
  `in_context/offers.rs` (offered elements), `in_context/cut.rs` (isolate),
  `workspace_link_rings.rs` (rings), `external_links.rs` and
  `offered_elements.rs` in `crates/kangal-cmd-part/src/commands` (the two
  dialogs), `session_in_context.rs` (the context on a part's
  session, adopting a pick, following and isolating links),
  `workspace_in_context.rs` (entering and leaving, building the scene,
  syncing links), `reference.rs` (the `Explicit` point, line and plane),
  `build.rs` and `doc.rs` (`lost_links`), `session_update.rs` (Isolate),
  `workspace_assembly.rs` (`open_component`), and in the GUI
  `kangal-app/src/product_tree.rs` (`context_row`).
- **Tests:** `session_in_context_tests.rs`, `session_links_tests.rs`; the all-features test document
  (`kangal-model/src/test_support/all_features/`) holds the explicit elements.
- **Behaviour source:** a reference program measured through its automation
  interface; described in our own words.

## Edit in place

A double-click on an instance of a part document in a product (in the tree
or the view) edits that part inside the product:

- In the view the double-click means the part under the cursor, also one of
  the dimmed parts around the edited one, and does nothing while a command
  waits for picks (`Workspace::open_shown`).
- The part's document becomes the active one, with its own tree and Part
  Design, so every part tool works as when the part is open alone.
- The part is shown in its own frame; the other parts of the product are
  shown in that frame too, moved by their placement composed with the
  inverse of the edited instance's placement, dimmed (opacity 35 %), and
  cannot be edited. Instances of the edited part itself are shown as
  context as well, apart from the one being edited.
- On top of the part's tree is the product's row (its icon and name, bold).
  A double-click on it goes back to the product and Assembly Design.
- Edits change the part document, which then needs saving. Every instance
  of the part in every open product follows on the next product sync, as for
  a part opened alone.
- Closing the product ends the context; the part stays open on its own.

What the other components show besides solids is there too: their planes,
lines, points and sketches as their own window shows them
(`Scene::elements`, `Scene::sketches`), hidden ones not.

The context is runtime state on the part's session (`Session::context`, a
`Scene`): it is never saved and has no undo step. The scene is built again
only when a part or product it reads has changed (`SceneKey`), so most edits
do not rebuild it.

## External references

While a part is edited in context, a pick on another component for a command
that takes a reference (a sketch support, a limit, a projection, a direction,
any input that takes a plane, a line or a point) makes an external
reference:

- A geometrical set **External References** is made in the part when it is
  not there. The element goes into it; the body or set in
  work does not change.
- What is copied, in the part's frame:
  - a planar face: an explicit **Plane**, its normal out of the source's
    material, its origin the face's plane origin;
  - a straight edge: an explicit **Line** between its ends; the axis of a
    cylindrical or conical face: a Line one unit long on the axis;
  - a vertex or the centre of a spherical face: an explicit **Point**.
  - a plane, line or point of the other component, whole, and the plane a
    sketch of it lies on: the link then names the feature and no element of
    it (`Link::element` is `None`), and the copy takes the source's name when
    no feature of the part has it.
- A command that takes none of these is offered the same pick as **curves**
  (the edge, or the outline of the face with its holes), then as a **skin** (the
  face with its border), stored as `DatumShape` with the link. So a round edge or
  the outline of a cover is a profile, and a curved face is a limit or a tool.
  They are moved exactly; curves count as moved when a point of nine on an edge
  is more than 1e-6 mm from where it was, skins when any number of them differs.
- The command receives the new element, as if it had been picked in the
  part. If the command does not take it, nothing is added. Adding the
  element is an undo step of its own.
- The same source picked again gives the element already there.
- With no command running, a pick on another component only selects it.

The element stores where its source is (`in_context::Link`): the product's
permanent id, the edited instance's path and the source's path (component
ids down through product documents), the source part's permanent id, the
feature whose result holds the element and the element's topological name.
They are stored as `PointDef`, `LineDef` and `PlaneDef::Explicit`, with
`ExternalLink`. An element with no link (`link: null`) is isolated: it
stays where it is.

An explicit element has no definition to redefine. It is read like any
reference element: a sketch on it, a limit up to it, a projection of it.

### Following the source

On every product sync, for each part edited in context, each linked element
of that part is resolved again: the source part's result is looked up by
the stored feature and topological name, moved through the product into the
part's frame and written back when it moved. That write has no undo step; the
part is marked modified, and everything built on the element updates. The usual update does the same (the copy follows both the source's change and a
move of either instance).

A link is only followed while its product is open and the part is edited in
it. A part opened alone keeps the last place of its references.

### A source that is gone

When the product is open but the source cannot be found (the component was
deleted, the source document is closed, or the topological name no longer
resolves), the element fails with `err_ref_external_lost` and what is built
on it is not updated, as for any failed feature. Update Diagnosis lists it
with **Isolate**, which drops the link (one undo step): the element keeps
its last place, moves into an `Isolated External References` geometrical
set (made after External References when it is first needed) and the update goes on. The failure itself is runtime state
(`Document::lost_links`), not saved and not undone.

### Inside sub-products, and products in place

A double-click on a row inside a sub-product edits that part at its place
there: `Scene::instance` is the whole path from the top product
(`Workspace::open_inside`). An instance of a product document is edited in
place the same way: its own tree and Assembly Design, the other components of
the product dimmed around it, only seen (a constraint relates components of
the product being edited). The product's row above the tree goes back.

### How a copy stands to its source

`Document::link_states` (runtime only) says of each linked element what the last
look at its source gave: as the source is now; another now (only for one that
keeps its place, all others are written at once); source not open, so nobody can
tell; not found; or in a ring. `Link::taken` keeps the day the copy was last
taken, which is what is told of a part opened alone.

**External References** (Part Design, Reference) lists them. Per row: follow the
source; keep the place (`Link::frozen`: neither followed nor failed, whatever
becomes of the source); or forget the source, which is Isolate at any time and
not only for a failed one.

### Offered elements

A topological name belongs to one document, so a link to a face is lost when the
component is replaced by another part. **Offered Elements** gives faces, edges,
vertices and reference elements a name for others (`DocState::offers`). A link
made to an offered element keeps the offer (`Link::offer`), and is resolved so:

1. the offer of that name in the part that is now at the source's place;
2. in the very same document, the offer of that number (it was renamed);
3. otherwise the source is not found (`err_ref_external_offer`).

The number alone is not enough: a copy of a file keeps its numbers, so where the
name is held by another offer, the name counts. An offered element of another
kind than the copy (a point where a plane was) is an error,
`err_ref_external_other_kind`, never a silent change. With *Others may take only
these*, any other pick in that part is refused with `err_ref_external_only`.

### Rings

The ring people make is not seen on the features alone. A pad goes up to a face
of a cover, and the cover lies on that pad: each update raises the pad, which
raises the cover, which raises the pad. So `Workspace::link_rings` searches a
graph whose nodes are features and the places of components:

- a linked element that follows reads the features that made its source, and the
  place of every component on both paths of the link;
- any other feature reads what it depends on;
- a component that is not fixed reads, over each active constraint, the place and
  the features of the other component, if that one is fewer constraints away from
  a fixed component (without a fixed one: from the first).

A link from which the search comes back to itself is not followed and fails with
`err_ref_external_ring`; the dialog shows the way. To keep its place opens the
ring as well. The third rule is a choice: a constraint does not say which side
moves. Where two components are equally far from what is fixed, neither is said to
place the other, and a ring over them is not found.

## Not built

- Values (parameters) across documents, and looking at a source's file when it
  is not open.
- A picture of all links of a product, and pointing many links at another source
  at once.
- Constraints on offered elements: after Replace Component they still go by the
  topological name.
- Edges of a copied outline are numbered by their place in the outline, not by
  the edge of the source: when the source gets another edge, a pick on one edge of
  the outline can go to its neighbour.

- A copy of a face, an edge or a vertex is named Plane.n, Line.n, Point.n;
  one of a feature keeps its source's name.
- The origin planes and axis systems of other components are not shown; of a
  sketch the plane can be picked, not its curves.
- Of the External References options only the link is there (Tools > Options >
  Assembly, "Elements of other parts are followed"; off, a pick is copied into
  Isolated External References at once). Confirm and root context are not.
- Not yet measured: the "Selection In Context" question and the default
  of "Keep link with selected object"; what a face or an edge (not a plane) of
  another component becomes when picked; what its update shows when the source is
  deleted, and where Isolate puts the element.
