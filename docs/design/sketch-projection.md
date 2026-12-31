# Design note: projected and intersected sketch elements

- **Code:** `crates/kangal-model/src/projection.rs` and `projection/`,
  `crates/kangal-core/src/session_projection.rs`,
  `crates/kangal-cmd-sketch/src/commands/project_3d.rs`,
  `crates/kangal-app/src/viewport/`.
- **Tests:** `session_projection_tests.rs`, `session_offset_3d_tests.rs`,
  `app_projection_tests.rs`.

The 3D Geometry tools of the Sketcher: **Project 3D Elements** and
**Intersect 3D Elements**, and
snapping to the solid's edges and corners, which makes the
projections on its own.

## 1. Storage

A sketch holds `links: Vec<Link>` (absent when empty):

```text
Link { element: ElementId, kind: Projection | Intersection | Silhouette, source: Reference }
```

- `element` is an ordinary element of the sketch (line, circle, arc, point);
  its curve is stored like any other, and is the **last curve the update
  computed**. A file therefore opens with the geometry of its last update,
  and an element whose source is lost keeps it.
- `source` is a `doc::Reference`, the stable reference every feature uses
  (naming.md): an edge, vertex or face of a body by topological name, or a
  reference point, line or plane, or an origin plane, by id.
- A face picked for Project is stored as its boundary edges, one link each
  (seams and edges whose name is not unique are left out).
- Isolate removes the link; the element stays. Deleting the element removes
  its link.
- `Document::check` refuses a link naming an element the sketch does not
  have, or two links on one element (`chk_bad_link`).

## 2. Resolution

`projection::compute(doc, built, bodies, plane, kind, source)`:

| Kind | Source | Result | Refused |
|---|---|---|---|
| Projection | straight edge, reference line | line (a point when along the normal) | |
| Projection | vertex, reference point | point | |
| Projection | circular edge parallel to the plane | circle (closed edge) or arc (counter-clockwise in the sketch) | not parallel: an ellipse (§6b) |
| Projection | ellipse or spline edge, intersection curve | ellipse or elliptic arc; spline, or the line it is seen as edge-on (§6c) | |
| Projection | another sketch, or one of its elements | the same element, projected as an edge of its kind | made after the sketch or from it: `err_p3d_after` |
| Intersection | planar face | the line between the two points where the plane crosses its boundary; a line for each part where it crosses it more often | parallel `err_x3d_parallel`, no crossing `err_x3d_none`, one point `err_x3d_touch` |
| Intersection | origin or reference plane | an infinite line through its point nearest the sketch origin | parallel |
| Intersection | cylindrical face, axis normal to the plane | circle or arc (the extent of a circular edge of the face), when the plane cuts it between its ends | |
| Intersection | any other face | every curve of the kernel's trimmed section (`projection/cut.rs`): lines, arcs, ellipses, and splines within 0.001 mm | |
| Intersection | straight edge (within it), reference line (extended) | point | parallel, outside the edge |
| Intersection | curved edge, element of another sketch | its points in the plane; the whole edge when it lies in it | |

`bodies` is the lookup of a feature's body **as it is at the sketch's place
in the update order**: during the update the body states so far; while the
sketch is edited `projection::at_sketch(built, sketch)`, the states the
update recorded for the sketch (`Build::sketch_inputs`). So a sketch can only
use what exists before it. A pick is also refused when its source depends on
the sketch (`doc.descendants`): `err_p3d_after`.

### Intersections

A face that is not one of the plain cases of the table is cut by the kernel's
trimmed section (`projection/cut.rs`), so every curve of any face comes out.

### Several elements of one source

A plane may cut one face several times (the skin of a bore cut along its
axis: two lines), so several links may name one source and kind. The update
computes such a group once and gives each element the curve nearest to where
it was (`projection/pieces.rs::assign`): the pairs with the smallest distance
first. An element left without a curve is broken (`err_x3d_none`); a cut that
is new is not added by itself, since that would change the profile unasked.

### Other sketches

The source `Reference::Element` names one element of another sketch. A whole
sketch picked is stored as one link per element (construction elements left
out), like the edges of a face. It has to come before this sketch in the
update order.

## 3. Update

`FeatureKind::depends_on` of a sketch is its support plus every feature its
links' sources name, so the update order puts the sources first,
Parents/Children list them, Delete offers the sketch as a child, Reorder and
Paste see the dependency, and the content key (features.md §14) covers the
sources' bodies.

The sketch step (`build_in`, `Step::Sketch(plane, links)`):

1. the plane of its support;
2. `projection::update`: every link is computed again. A changed curve of the
   same kind replaces the stored one (a line keeps its start at the old
   start); then the sketch is solved, so geometry constrained to it follows.
   A lost source (or one that now gives another kind of curve) leaves the
   element as stored and lists it in `Build::broken_links`. A circle and an
   arc count as one kind while nothing in the sketch holds the arc's ends
   (`projection::may_turn`: constraints on the element use only its centre
   or its curve, and no Fix holds it): the edge of a boss's top circle is a
   whole circle or an arc as the faces round it cut it, so a web joining the
   boss opens it and deleting the web closes it again (a hole's positioning sketch, concentric to the edge, follows
   either way). An arc whose end is constrained stays refused
   (`err_p3d_changed`), since a circle has no ends to hold;
3. any broken link fails the sketch with `err_p3d_lost` (tree, Update
   Diagnosis), **but its plane is still given**, so the pads on it keep the
   last geometry;
4. when a curve moved, the rest of the update reads a patched copy of the
   document (made only then), and `Build::sketch_updates` carries the moved
   sketches. `Session::rebuild` writes them back into the document without an
   undo step of their own: they are part of the change that moved them, so
   Undo of that change brings the old curves back with it.

The solver (`constrain::Model::new`) gives a linked element fixed values
instead of unknowns (an arc gets no equations of its own); its status is
fully defined. It cannot be dragged.

## 4. Dialog

`project_3d` and `intersect_3d` are one tool with two modes
(`fam_3d_geometry`, a mode family like Measure): the dialog opens at once
with the mode row, one selection box that takes several elements (a picked
element again leaves it) and a note row (what to select, or why the last pick
gave nothing). Pre-selection fills the box; switching mode carries what the
box holds. The preview is the curves OK will add (`Command::rubber`). OK
adds them, of the element type in use, in one undo step; an empty box is not
an error. In the window the Sketcher picks in the model while one of these
filters is asked (`SelFilter::picks_model`).

### Offset of edges of the solid

Offset in the Sketcher takes 3D elements and projects them. Here the
Offset dialog (`commands/transform.rs`, filter `SelFilter::SketchGeometryOrEdge`)
takes sketch elements and edges of the solid alike:

- A clicked edge is projected (`projection::make`) and held in the dialog as
  an element of its own, with an id from `SOLID_EDGE_IDS` up, until OK. The
  first edge gathers the edges of the solid lying in the sketch plane
  (`projection::snap_candidates`): Tangent and Point propagation follow
  them, as they follow sketch elements, so one edge of the support face
  offsets the face's whole loop. Another edge clicked joins the box, a held
  one clicked again leaves it, a click beside the edges gives the side.
- OK adds each edge the plan uses as a construction element linked to it
  (`Sketch::add_linked`, kind Projection), or uses the sketch's projection
  of that edge when there is one, then makes the copies (standard elements)
  and the Offset constraint on them, in one undo step. The copies follow the
  solid through the update like any geometry constrained to a projection.
- In the view an edge under the cursor wins over the sketch's axes, which
  run across the whole view.
- An offset narrower than 40 points on screen draws its value beyond the copy
  on a 14-point leader (`viewport/sketcher.rs`), so it can be clicked and
  double-clicked; a value the user dragged stays where it was
  put.
- Pad and Pocket show a Hint row when projected elements of the profile
  close a loop around another one (`sketch_analysis::projected_loops`): the
  ring between the loops is extruded.

## 4b. The modify tools on linked elements

The curve of a linked element belongs to its source, so Trim, Quick Trim,
Break, Corner, Chamfer, Close and Complement cannot change it in place: the
next update would undo that. `modify::replace` releases it instead
(`modify/linked.rs`): the projection stays whole, as a construction element
that keeps the link, and the pieces are ordinary elements tied to it: a line
by its two ends on it, an arc by a common centre and its ends, an original end
by a coincidence. After the tool, `linked::settle` leaves out the ties the
solver finds redundant. So the trimmed profile still follows the part.

- A piece of a projected ellipse is concentric with it and parallel, and has
  its semi-axes or its two ends; every point of a piece of a projected spline
  lies on the projection, so the piece follows it as closely as it was cut.
- Moving a linked element (Translate, Rotate, Scale, Mirror without a copy)
  is refused with `err_linked_move`: it would no longer be the projection. A
  copy is made as from any element.

## 5. Snapping

`projection::snap_candidates(doc, built, sketch)` gathers, once per update
or change of the edited sketch (`Session::gather_snap_candidates` from
`refresh`, never per frame), the edges of the bodies at the sketch's place
that lie in the sketch plane, with their corners: for a sketch on a face
these include the face's edges; at most 4000 edges.

`Session::snap_hit(p, tol)`: a point of the sketch first, then the nearest
line, circle or arc of the sketch (`SnapTarget::Curve`), then (Snap to 3D
on, `GridSettings::snap_3d`, the palette toggle `snap_3d`, default from
`Options::snap_3d`, off: then only the sketch's own elements are found) the nearest corner, then the nearest middle of a straight
edge or an arc or centre of a round edge (`SnapTarget::Middle`), then the
nearest point on an edge, then the grid. A click of a drawing tool on a sketch point or curve hands
the tool its reference as `cx.snapped` (`Session::snap_ref`), and the tool
adds the coincidence through `auto_constraint::add`
([auto-constraints.md](auto-constraints.md)). A click on a corner or an edge of the
solid only places the point there: no projected element is made and no
constraint is added. To tie a sketch to the solid
the user projects the edges (Project 3D Elements) and constrains to them.

## 6. Display, ribbon, MCP

The 3D Geometry family is the fourth large button of MODIFY by default; its tick in the MODIFY menu hides and shows it. In a narrow window the
ribbon takes large buttons back from the fullest group first, so MODIFY's
last one (3D Geometry) is the first to go to the menu.

Linked elements are drawn yellow (`sketcher::PROJECTED`), broken ones
orange; the snap marker shows a yellow square on a corner of the solid,
a yellow triangle on a middle or a centre, a yellow dot in a ring on an edge and a small dot on a sketch curve. The
Sketcher's contextual menu of the view
(right click, no tool running) offers Isolate; it is also in the SKETCH
PALETTE group menu (every Sketcher command belongs to one group), beside the
Snap to 3D toggle of the palette. MCP `get_state` sketch rows give a linked element's `link`
(`kind`, `source` in words, `broken` and its reason).

## 6b. Tilted circles

A circular edge whose plane is not parallel to the sketch projects to an
ellipse (an arc to an elliptic arc): the principal axes come
from the projected circle's two in-plane directions (the eigenvectors of
M Mᵀ, M the 2x2 projection of the circle's frame), the semi-axes from its
radius times the singular values. Arc ends stay the projected ends, put
counter-clockwise by the sign of the edge normal against the sketch normal.
A circle seen edge-on (minor semi-axis below 1e-9 of the radius) gives a line
over its extremes. See [sketch-ellipse.md](sketch-ellipse.md).

## 6c. Free edges

An ellipse edge projects like a tilted circle (§6b), from its two semi-axes.
A projection is an affine map, so a B-spline edge (the edge of a pad of a
sketch spline, the rim of a swept fillet) projects to the B-spline through
the projected control points; the element is a sketch spline fitted to it
within 0.001 mm (`curve_offset::FreeCurve::copy`). The edge of a closed
sketch spline seen square on gives back the points that were drawn.
An intersection curve has no closed form: a spline through points of it, as
many as it takes to stay within 0.001 mm (`projection/fit.rs`); a curve seen
edge-on gives the line it covers. Code:
`projection/free_edge.rs`. Offset of a solid's edge and snapping use the same
projections.

### Silhouettes

Project 3D Silhouette Edges links a curved face and gives its outlines seen
along the sketch normal, hidden or not (`projection/silhouette.rs`, over the
kernel's `hlr::outlines`, which the drawing views use too). Side lines of
cylinders and cones, circles of balls and tori are exact; every other face gives
a spline within 0.001 mm. Several outlines of one face are several links with one
source; at an update each element takes the outline nearest to where it was, as
sections do. An outline along an edge of the face is left out, since it is that
edge. Refused with a reason: a flat face, a face without an outline from here.

## 7. Chosen differences from the usual way

- A face is projected as separate edge links (not as one projection per face). Removing one edge's element is possible.
- A snap to a corner or an edge of the solid places the point only when no projection exists; nothing follows the solid afterwards.
- The geometry of the in-work state is not shown while a sketch in the middle
  of a body is edited: picks are checked against the sketch's place instead.
