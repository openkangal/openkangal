# Wireframe of Surface Design

The base of the wireframe and of the two operations Boundary and Extract of surface design. They stand in Part Design's SURFACE ribbon
(Surface Design in the workbench switcher). Further tools and options
are in [surface-options.md](surface-options.md) and
[surfaces.md](surfaces.md).

| Group | Tools described here |
|---|---|
| SKETCH | Sketch (the SOLID tab's group, shared) |
| REFERENCE | Point, Line, Plane, Axis System (shared) |
| WIREFRAME | Circle, Polyline, Intersection, Projection |
| SURFACES | Extrude, Revolve (S1) |
| OPERATIONS | Boundary, Extract |

## Shared groups

A group belongs to one module and one tab (`Group::place`). A second tab
shows it too through `Registrar::share_group(wb, tab, group, order)`: one
group, one set of pins and one menu, listed once by `Workbench::groups`
and shown in every tab that holds it (`Session::in_shown_tab`). Point, Line
and Plane are therefore the Part Design commands themselves, not copies.

## Results

Circle, Polyline, Intersection, Projection and Boundary are geometry
features (`FeatureKind::is_geometry_feature`), like Extract: their result is
a body of its own (a wire or points), in the geometrical set in work, else
the last set, else a new one (open-bodies.md §6). Every edge or point of a
result is element `i` of the feature (`extract::element_name`, role
`Extracted`), so later features name it as they name an Extract's.

## Inputs

Every box holds `Reference`s. A whole feature is `Reference::Plane(id)`
(the name is historical: it stands for any feature) and means:

- a plane or reference plane: an unbounded plane;
- a reference point or line: a point, a segment;
- a sketch: its curves lifted onto its plane (`wireframe::lift`; lines,
  arcs, circles, splines) and its points;
- a body or a geometry feature: its faces (solid, sheet), its edges (wire)
  or its points.

`Reference::Sub` names one face, edge or vertex; sketch elements and axis
system parts work as elsewhere. `wireframe::gather` turns references into
faces, planes, curve pieces and points. The selection filter
`SelFilter::Wireframe` takes anything `gather` can read; each box checks
what it needs on the pick (one point, a plane or planar face, any element,
points or curves, faces/edges/vertices for Extract), so a wrong pick leaves
the box as it was.

## Kernel (`kangal_kernel::wireframe`)

- **Trimmed sections.** `section(a, b)` intersects every pair of surfaces
  (`intersect::surface_surface` inside a box around the faces) and keeps the
  parts of each curve that lie in both faces. A face is classified with the
  boolean code's face chart; a point within the tolerance of a boundary edge
  (seams included) is on it, whatever the chart's corner tests say. Piece
  ends are bisected to the middle of the tolerance band and snapped onto a
  face vertex they are next to, so curves along edges end exactly at the
  corners. An end elsewhere on an edge is put where the curve and the edge
  come nearest: a curve that leaves a face at a small angle is within the
  tolerance for long. A line is looked at between its crossings with the
  edges too, so that a corner it cuts off is not missed between two samples.
  Pieces met twice (an edge two faces share) are kept once.
  A plane that lies in a face of a solid cuts it in the outline of all it
  holds: where the body goes on beyond the rim of that face (below the step of
  an L), the rim is left out, as it would divide the outline
  (`wireframe/in_face.rs`). When only some faces of the body are cut, every
  piece is given.
  Coincident surfaces with nothing else are refused (the intersection is a
  surface); two planes are refused (no ends).
- **Curve / surface.** `curve_section` gives the crossing points, and the
  parts of a curve that lie in a face.
- **Projection.** Onto one plane the image is exact: lines stay lines, a
  circle parallel to the plane stays a circle, everything else is the
  affine image of its NURBS form. Onto other faces the feet of the points
  (normal: the nearest foot inside a face; along a direction: the nearest
  hit on either side) are interpolated by a cubic B-spline, refined until
  the feet halfway between the samples are within `FIT_TOL` = 0.0001 mm.
  Stretches that fall on no face are left out.
- **Polyline.** Lines between the points and, at each corner with a
  radius, the arc tangent to both runs; a radius that does not fit between
  its neighbours names the point.
- **Boundary.** `Solid::free_edges`, or the chain from one free edge
  through shared vertices (`chain`, tangent continuity optional).
- **Propagation.** `chain` (edges: connected or tangent within 0.5°) and
  `tangent_faces` (faces whose normals agree across the edge within 0.5°).
- **Lengths.** `length` (Gauss-Legendre) and `at_length` (bisection) for
  any curve.

## Reference elements on general curves

Point on curve, Line tangent / normal to curve and Plane normal to curve
take any curve: an edge that is not a line or circle, and a whole wire
feature whose edges form one chain (a polyline, an intersection). Point on
curve measures along the whole chain; the others use the nearest point of
the chain and its tangent. A Line at an angle to a general curve needs a
support plane (as a straight curve does).

## Extract

The Extract feature has a dialog and a stored `propagation`: `None`, `Point` (everything connected) or `Tangent`. The
propagation runs at every update from the picked elements, so the copy
follows the result.

## Tests

- Kernel: `crates/kangal-kernel/src/base_tests/wireframe.rs` (bottle sections,
  sheets crossing, projections, polylines, boundary, tangency, lengths).
- Session: `crates/kangal-commands/tests/surface/session_wireframe_tests.rs` (every tool,
  edits that move inputs, lost inputs, undo/redo, save/open, redefinition).
- MCP: `crates/kangal-mcp/tests/tools/surfaces.rs`,
  `an_agent_draws_a_duct_path_and_cuts_a_bottle`.
- GUI: `crates/kangal-app/src/app_wireframe_tests.rs`; snapshot
  `surface_tab_polyline_dialog`.

## Behaviour

- Extract's Propagation type lists Point continuity, Tangent continuity and No
  propagation, in this order. Curvature continuity is not offered.
- Boundary greys Propagation type until the box holds an edge: a whole surface
  or a face gives the complete boundary.
- A new Projection or Extract of several elements makes one feature per element
  (Project.1, Project.2, ...) in one undo step; each must work
  on its own, so a point and a curve can be projected together. A redefinition
  keeps the feature's own list.
