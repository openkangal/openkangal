# Open bodies: sheets, wires and points

Code: `kangal-geom` `brep.rs` (kinds), `check.rs` (checkers), `body/` (constructors, shells,
orientation), `measure/` (sheet area). Results in documents: §6 and §7.

## 1. Body kinds

One struct, `brep::Solid` (alias `brep::Body`), holds every kind of body.
The kind is **derived** from what it holds, `Solid::kind()`:

| Kind | Holds |
|---|---|
| `Solid` | lumps (each an outer shell and void shells) |
| `Sheet` | shells of faces, no lumps |
| `Wire` | edges, no faces |
| `Point` | vertices only |

An empty body has no kind (`None`).

Why derived and not a field: the B-rep is built by pushing vertices, edges,
faces, shells and lumps (`add_*`, struct literals in about thirty files); a
stored kind could disagree with the contents, and every builder would have to
set it. Lumps are exactly what makes material, so "no lumps" is "no volume".
A solid turns into its closed skin by dropping its lumps
(`Solid::into_sheet`). Documents
store features, not the B-rep.

The kind is what a body claims to be; its checker says whether it is valid.
`check_body` picks the checker by kind. `check_solid` refuses any other kind
with `Defect::Kind { expected, found }`, so every solid operation refuses a
sheet with a clear defect instead of failing deep inside.

## 2. The sheet checker (`check_sheet`)

Stages 1 to 4 of `check_solid` (kernel.md §8) with these rules in stage 2:

- **Edge uses:** every edge is used by one face (a **free edge**, the
  boundary; never a seam) or by two uses in opposite senses (an inner edge,
  or a seam of one face). An edge used three times, never, or twice in the
  same sense is `EdgeUse` (the last means the faces are not consistently
  oriented; `orient_sheet` repairs that).
- **Shells:** every face in exactly one shell, shells connected through
  shared edges, no edge across two shells. No lumps.
- **Manifold vertices:** the faces around a vertex form one fan, closed
  (inside the sheet) or open (on its boundary, from free edge to free edge).
  Two fans at one vertex (a bow tie, two shells touching at a point) is
  `NonManifoldVertex`.
- **Euler–Poincaré:** per shell `χ + b` is even and at most 2, `b` the number
  of boundary curves (connected pieces of free edges): a disc 1 + 1, an open
  tube 0 + 2, a closed skin 2 + 0.
- Loops, vertices on curves, edges on surfaces, parameter-plane loops: as for
  a solid.

No stage 5: a sheet bounds no volume, so a closed sheet (a box's or a
sphere's skin) is valid in either orientation.

**Wire bodies** (`check_wire`): valid curves and ranges, no seam flags,
vertices on their curves, no zero-length edge, no unused vertex. A wire may
be disconnected and may branch (three edges at a vertex); operations that
need a chain check that themselves.

**Point bodies** (`check_point`): finite vertices, nothing else.

## 3. Orientation

A face's outward normal is its side (as for solids: the surface normal, or
its opposite when `reversed`). A sheet is consistently oriented when every
inner edge is used once in each sense; the checker requires it.

- `Face::invert` turns a face over: `reversed` toggles and every loop runs
  the other way with its first co-edge kept first (stable names).
- `Solid::invert_faces` turns every face over: Invert Orientation.
- `body::orient_sheet` orients each connected piece like its lowest face,
  turning faces over as needed, and returns the faces it turned. It refuses
  an edge with more than two uses (`NonManifoldEdge`) and a piece that cannot
  be oriented (`NonOrientable`, a Möbius band) and leaves the body unchanged.
- `body::assign_shells` sets the shells to the connected pieces of the faces.

## 4. Constructors

- `planar_sheet(plane, regions)`: trimmed planar faces from profile regions.
- `surface_patch(surface, u, v)`: the `u × v` rectangle of a plane, cylinder
  or B-spline surface bounded by its iso curves; a whole period wraps around
  with a seam (an open tube). Cones, spheres and tori are refused
  (poles, closed in both directions).
- `extract_faces(body, faces)`: faces of a solid or sheet with the edges they
  share, plus where every face, edge and vertex came from.
- `Solid::into_sheet`: the closed skin of a solid.
- `wire(curves)`: edges on curve ranges, joined where their ends meet.
- `point_body(points)`.

Each returns a body that passes its checker, or an error.

## 5. What works on open bodies

- Tessellation per face and edge lines (`tess`): no closed solid needed;
  every non-seam edge of a sheet or wire is in `Mesh::edges`. Points are not
  in the mesh.
- Transforms (`Solid::transformed`), mirrors included: a valid sheet, wire or
  point body stays valid.
- `Solid::free_edges` (boundary edges, for drawing in their own colour),
  `Solid::edge_use_counts`.
- `measure::sheet_properties`: area, centre of area and boundary length of
  any body's faces. `measure::solid_properties` returns `None` for every body
  that is not a solid (no volume of a sheet).
- `kangal-core::body::bounds` reads vertices, edges and faces only, so it works
  on every kind.

Booleans and dress-ups refuse sheets through `check_solid`. Sewing and splitting
are commands of their own ([sew-surface.md](sew-surface.md), [surfaces.md](surfaces.md)).

## 6. Results in the core

Code: `kangal-model` `extract.rs` and `measure.rs` (`open_body_item`), `kangal-core`
`session_geometry.rs`. Tests: `session_geometry_tests.rs`, MCP
`a_part_with_extracts_lists_its_sheet_wire_and_points_apart_from_the_solids`.

- **Extract** (`FeatureKind::Extract`) copies faces, edges or vertices of one result into
  a sheet, a wire or a point body. `Session::extract(names)` is the core call (one undo
  step); the command and its propagation are in [wireframe.md](wireframe.md).
- **A result is a body keyed by its own feature.** The update puts the
  Extract's body in the same `bodies` list as the bodies' solids, with
  `Build::home(extract) == extract` and `members` holding
  `(extract, extract)`; `Build::geometry` lists the features whose result is
  not a solid. So `cx.build.shapes` holds it as a `Shape` like any other,
  and everything that reads shapes works on it: `Shape::name_of` /
  `resolve`, picking (`Session::sub_item`, `Shape::owner` is the Extract),
  references (`Reference::Sub` on a sheet face resolves; a sketch on a sheet
  face takes its plane through `update_support`), Measure, the visible list.
  `Resolved` (reference geometry) is unchanged: it stays the analytic
  answer of a reference element.
- **Where it lives.** A geometry feature (`FeatureKind::is_geometry_feature`)
  lies in a geometrical set, never in a body: `Document::add` puts it in the
  set in work (a nested one included), else the last set, else a new set (in
  the same undo step), through `Document::home_of`, the one placement rule of
  every command. In a hybrid design it would go into the body in work; OpenKangal bodies stay solid-only;
  `check` refuses a file with one in a body (`chk_geometry_in_body`);
  Reorder (`err_reorder_geometry_into_body`) and Paste
  (`err_paste_geometry_into_body`) refuse moving one into a body. Hiding the
  set hides it.
- **The cache.** `Step::Geometry` caches the result by the hash of the
  feature and of what its elements name, like any step.
- **What only solids get.** `solids` in MCP `get_state`, Properties' solid
  count, Export's part bodies count solids only. MCP lists `sheets` (area, boundary length, centre of
  area, bounding box, face, edge, free edge and vertex counts, face names),
  `wires` (length, bounding box, edge names) and `points` beside them; the
  tree row of an Extract carries its elements and result kind.
- **Measure.** A sheet gives its area, boundary length and centre of area;
  a wire its length; a point body its point (one) or its kind (several);
  the volume row says why there is none (`m_no_volume_sheet`,
  `m_no_volume_wire`). The bounding box (`body::bounds`) is tested on all
  three.

## 7. Names in the core

- A **sheet face** is a face name like any other: the Extract's face `i`
  (the `i`-th element) is `Extract.N\Extracted.(i+1)`
  (`Role::Extracted`). It does not keep the name of the face it
  copies, so a later feature that names it stays stable when the source
  face is renamed by an upstream edit; the extract follows the source face
  through the source name stored in its element.
- **Sheet edges and vertices** are named by the faces around them, as on a
  solid: an interior edge by its two faces, a free edge by its one face
  (`k` numbers several between the same faces in geometric order).
- **Wire edges and points** lie on no face. `Body::lone` gives them names:
  `(SubRef, FaceName)` pairs, the edge or vertex and the name of what it
  copies (`Extracted.(i+1)` again). The naming walk (`Named::carrier`)
  treats a lone name as a face index past the faces, so a wire edge is
  `Meet[Extracted.i]` and its ends are named by the lone edges that meet
  there, with no special case in resolution.
- Every face, edge and vertex of a sheet, wire or point body has a name that
  resolves to it, and the names survive an update that moves the geometry
  (tested).


## 8. Display and picking

The GUI reads `solid.kind()` of every shown body (`Session::visible().solids`):

- **Sheets** shade on both sides. Their opaque faces go to a buffer of
  their own drawn without back-face culling; the face shader turns the
  normal to the viewer where `front_facing` is false, so a back face is lit
  as seen (solids still cull back faces, so they are unchanged). A
  transparent sheet face is pushed with both windings, as the transparent
  pipeline culls. The painter fallback does the same per triangle.
- **Free edges** (used by one face: `Solid::free_edges`) of a sheet are
  drawn in their own colour (green, `FREE_EDGE`); edges shared by two faces
  keep the view mode's edge colour; a selected sheet is all in the
  selection colour.
- **Wires**: their curves (the edge samples of the tessellation) go to a
  line buffer drawn in every view mode, Shading included (a wire has no
  faces to show it), in the open-body colour (`WIRE`); behind faces in
  Hidden Edges mode they are drawn faintly as edges are.
- **Points**: a cross (an X, a reference point's is a +) at each point,
  painted over the scene and hidden where a face lies in front, like a
  reference point.
- **Picking**: curves and points are picked as edges and vertices are
  (candidates within the pick radius, front-most first, hidden behind the
  face under the cursor). Of candidates on the same pixels, open bodies win
  over what they lie on, the thinnest first (points, wires, sheets,
  solids: counted 3, 2, 1, 0 pixels nearer), so a wire of a solid's edges
  or a sheet of its face is picked before the solid. A trap takes a point
  body by its points. Hidden bodies are neither drawn nor picked.
- **User Selection Filter**: an Extract (any feature whose result is an
  open body) counts as the kind of its result: Surface for a sheet, Curve
  for a wire, Point for points. Two filters join the four:
  **Feature Element Filter** (`filter_feature`: whole features) and
  **Geometrical Element Filter** (`filter_geometry`: faces, edges,
  vertices). With the second off, a click on a sheet's face, a wire's curve
  or a point takes the feature that made it.
- **MCP**: `list_subs` gives `kind` (solid, sheet, wire, points) and
  `free` on every edge; `click_sub` takes a sheet's faces, a wire's edges
  and points by kind and index or name, as on solids.

Limits: a sheet that lies on a face of a solid shows both faces at the same depth; the colour of open bodies is not a graphic property
of its own; curves are drawn one pixel wide on the GPU.
