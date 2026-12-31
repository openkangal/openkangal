# Import: meshes, points, STEP and IGES shapes

- **Code:** `crates/kangal-exchange/src/import/` (`points.rs`, `stl.rs`, `ply.rs`, `obj.rs`, `mesh.rs`, `taken.rs`,
  `step/parse.rs`, `step/brep.rs`, `step/spline.rs`, `step/gaps.rs`,
  `step/loose.rs`, `step/free_curves.rs`, `step/style.rs`, `step/damage.rs`, `step/remark.rs`, `step/mod.rs`, `bounds.rs`,
  `legacy.rs` (text in old code pages), `iges/parse.rs`, `iges/geom.rs`, `iges/brep.rs`,
  `iges/mod.rs`), `crates/kangal-exchange/src/export/iges.rs` (IGES writing),
  `crates/kangal-core/src/session_import.rs` (File > Import into a part),
  `crates/kangal-core/src/workspace_import.rs` (File > Open of a foreign file),
  `crates/kangal-core/src/import_loose.rs` (surfaces, curves and points),
  `crates/kangal-cmd-general/src/commands/mesh_import.rs` (the Import Mesh dialog),
  `crates/kangal-model/src/clash_mesh.rs` (meshes in a clash); MCP `import_file` and
  `open_file`. STEP writing is in [step-export.md](step-export.md).
- **Tests:** `crates/kangal-commands/tests/step_import.rs` (files and measures of a reference program),
  `session_import_tests.rs`, unit tests in the `import/` files and in `clash_mesh.rs`.
- **Behaviour source:** a reference program. The STEP files in `crates/kangal-core/tests/step/`
  were made by a reference program from parts and a product of our own built there (reference cases `q10_step_block_hole`, `q10_step_revolved`,
  and the product `two_part_product`); the reference measures are its own.

## What the user sees

| Action | A mesh or points | STEP |
|---|---|---|
| File > Open | a new part named after the file, with the Import Mesh dialog open on the mesh | one part: a new part named after the product, holding `Solid.1`; an assembly: a new product with one new part per product definition, each holding `Solid.1`, one instance per occurrence where the file places it |
| File > Import (in a part) | the Import Mesh dialog; OK adds `Mesh.n` to the geometrical set in work (else the last set, else a new one) | one `Solid.n` per solid, added to the body in work as one undo step; the solids of an assembly come in placed |

File > Import is refused in a product (`err_import_product`): a product is
made by File > Open. The import of a file with solids while a geometrical set is
the In Work Object is refused like any solid feature (`err_in_work_set`); one
with surfaces or curves alone goes into that set.

### Surfaces, curves and points

What is no solid becomes `Surface.n`, `Curve.n` or `Point.n`
(`FeatureKind::DatumShape`) in a geometrical set named after its product, and
after its layer when the file gives one, in the same undo step. Faces of
surfaces, else edges, else vertices are named `Imported` like those of
`Solid.n`. Replace from File works on them, body for body of the same kind.

| File | Body |
|---|---|
| STEP `SHELL_BASED_SURFACE_MODEL`, `FACE_BASED_SURFACE_MODEL` | one sheet, its shells the file's |
| STEP `GEOMETRIC_CURVE_SET`, `GEOMETRIC_SET` | one wire of its curves, its points, a sheet of its B-spline surfaces |
| STEP `EDGE_BASED_WIREFRAME_MODEL` | one wire of its edges |
| IGES sheets; free curves | one sheet each; curves that meet end to end one wire |

- Bodies of one name and layer are one, as with solids; so are those without a
  name when there are more than a hundred.
- **No gap is sewn over.** The list of faults and the distance belong to
  Healing ([join.md](join.md#faults-of-a-skin)). Faces that look to different
  sides are turned to agree, and the notice says how many.
- A skin that does not hold together comes in shell by shell, and a shell that
  does not, face by face: unsewn, with the faces that cannot be built counted.
- A closed skin stays a surface; the notice names Close Surface.
- A trim is a parameter, a point or both (`free_curves.rs`). A line's parameter
  counts in lengths of its `VECTOR`; where a point is given too and the
  parameter misses it, the point counts.
- Left out and named: a line alone (it has no end), placements, surfaces in a
  set that do not end of themselves. Sets that only draw an annotation are not
  read. Colours of curves are not read.
- Options > Files > Exchange can leave surfaces, or curves and points, out
  (`import_surfaces`, `import_curves`); the notice counts them.

New documents made by File > Open are unsaved: Save of the product stores
its new parts beside it, as for New Part.

### The Import Mesh dialog

These files carry no unit. The dialog (`mesh_import`) has:

- **Unit**: Millimetre (default), Metre, Inch, Centimetre;
- **Triangles**, **Mesh** (Closed / Open) and **Size** (the box in mm) as
  information.

The preview follows the unit. A double-click on `Mesh.n` opens the same
dialog to change the unit later: the triangles are stored in the file's own
numbers and the unit only scales them.

### What can be done with them

`Solid.n` is a **dead solid**: it adds
material to its body as a tool and has no values to edit (a double-click
selects it). Pads, pockets, holes, fillets and the rest are built on it; its
faces are named `Imported` with element 1 + the face's index in the stored
solid, which never changes, so references to them survive updates.

`Mesh.n` is a **mesh**, not a solid. Nothing is modelled on it. It is

- shown, with its triangle corners as its points (it has no edges);
- picked as a whole: a click on it selects the feature (`Shape::is_mesh`);
  it has no faces, edges or vertices to name;
- measured by Measure Item: the area always; volume and centre of gravity
  when it is closed (every edge shared by two triangles in opposite
  senses); readings marked approximate;
- part of a clash (below);
- written again by File > Export with its own triangles.

## Clash with meshes

A body with no B-rep (an imported mesh) takes part in a clash by its
triangles, against the tessellation of the other side (`clash_mesh::meet`):

- only the triangles in the overlap of the two boxes (grown by the reach)
  are kept and put in a grid;
- the meshes **clash** when a triangle edge of one crosses a triangle of
  the other, or a corner of one lies inside the other (a ray parity test);
  there is no volume and no depth to report, so the value is 0;
- otherwise the least distance between corners and triangles gives
  **contact** (within the band) or **clearance**, as for solids.

## What a file may ask for (`import/bounds.rs`)

A file is refused, never followed, when it asks for more than it can hold: a
damaged or hostile one must not take the program's memory or its stack. The
rules hold for every reader:

- A **count** in a file is compared with what is there before anything is
  reserved for it. The knot multiplicities of a B-spline are at most the degree
  + 1 each and exactly poles + degree + 1 together; a net has as many points
  as its two counts say.
- **Depth** is at most `DEPTH` (100): brackets within brackets, shells of
  shells, curves on curves, blocks in blocks. A chain that comes back to itself
  ends there with a reason.
- **Uses** count: a record of one line may be used by thousands of others, and
  those again. A `Budget`, some multiple of what the file holds, is spent on
  each use. Placed instances (`MOST_INSTANCES`) and the pairs of a drawing's
  blocks (`MOST_PAIRS`) have a limit of their own.
- **Numbers** that are infinite, or too large for a grid cell or an index, are
  refused or held at the limit where they are read.

`asks_tests.rs` beside the STEP and IGES readers has a small file of each kind.
`random_tests.rs` damages small valid files at random (a fixed seed) and hands
them to every reader; ignored, it takes minutes:
`cargo test -p kangal-exchange damaged_ -- --ignored` (`DAMAGED_ROUNDS` for
more). `damaged_files_tests.rs` of `kangal-commands` does it with our own files.

**Size.** A shape whose points lie more than 1 km from the origin
(`tol::MODEL_SIZE`) is refused at the import with how far it reaches
(`err_import_too_large`; an STL in the unit chosen, at OK): the operations on
shapes do not hold their accuracy there and would fail later for a reason that
names something else.

The path file of a printer (`.gcode`, `.gco`) takes the same way: [bead-paths.md](bead-paths.md).

## STL reading (`import/stl.rs`)

- **Binary** when the size is exactly 84 + 50 n for the count n in the
  header (a binary file may start with `solid`); otherwise **ASCII**:
  `vertex` triples, a facet of more than three corners is a fan.
- Corners are welded on a grid of 1e-6 of the model's size; triangles that
  collapse are dropped.
- Refusals: `err_stl_not_stl`, `err_stl_empty`, `err_stl_bad_number` (with
  the triangle).

## PLY, OBJ and lists of points

`import/points.rs` sorts by the ending and gives triangles or bare points:

- **PLY**: the head names the elements and their numbers; text and bytes of
  either order. `vertex` (x y z, nx ny nz) and the corner list of `face` are
  taken, everything else is read over by its declared size.
- **OBJ**: `v`, `vn` and `f` in every spelling (`1`, `1/2`, `1//3`, `1/2/3`,
  counted back from the last with a minus); lines that end with a backslash go
  on.
- **Lists** (`.xyz`, `.asc`, `.pts`): three numbers a line. Three more at the
  end that are a unit vector are the direction; others (colours, a grey value)
  are left out. Words and a first line with the count are passed over.
- A face of more corners is cut into triangles ear by ear in the plane it lies
  about.
- Points without faces get a mesh (`mesh_tools/cloud`,
  [mesh-fit.md](mesh-fit.md#bare-points)).
- Refusals: `err_scan_head`, `err_scan_short` (the element it ends in),
  `err_scan_line`, `err_scan_corner`, `err_scan_number`, `err_scan_empty`,
  `err_scan_no_skin`.

## STEP reading

### Part 21 (`step/parse.rs`)

Our own tokenizer and entity graph (no dependency): the HEADER is read for
the schema; DATA holds simple instances `#1=NAME(...)` and complex ones
`#1=(A(...)B(...))`. Parameters are `$`, `*`, integers, reals, strings,
enumerations, references, lists and typed values. The exponents `1.D5` of
older writers are read, and names that are no UTF-8 as Windows code page 1252
(`legacy.rs`; a DXF file that names page 1254 in that one). A file that does not
start with `ISO-10303-21` is `err_step_not_step`.

**A damaged file** (`step/damage.rs`). A record that cannot be read is
skipped up to the next one (a `#`, a number and `=` after a `;` or at the start
of a line) and counted; a section without its end is a file that was cut off,
and what is whole before it counts. A solid that needs a lost record is left out
by name like any other that is refused, and so is a product whose shape lists the
lost record itself; an instance whose place is lost lies at
the origin and is named; a solid that belongs to no product is named. The notice
(`note_step_lacking`, `step/remark.rs`) says how many records are lost, at which
lines, and where the file ends. Only a file with nothing whole in it is
refused, with the line (`err_step_syntax`, `err_step_cut_off`).

### Units and placements (`step/mod.rs`)

- A file that names no unit of length is read in the one of **Unit of STEP
  files without one** (Tools > Options > Files, `import_unit`, mm by default),
  and the notice says so and where to change it.
- Length and angle units come from the representation context
  (`SI_UNIT` with its prefix, or a `CONVERSION_BASED_UNIT` such as inch);
  everything is converted to mm and radians. The uncertainty
  (`UNCERTAINTY_MEASURE_WITH_UNIT`) sets the merge tolerance.
- `AXIS2_PLACEMENT_3D` without directions takes Z and X.

### Product structure

- `PRODUCT_DEFINITION` → `PRODUCT_DEFINITION_SHAPE` →
  `SHAPE_DEFINITION_REPRESENTATION` → the shape representation, and the
  B-rep items below it through plain `SHAPE_REPRESENTATION_RELATIONSHIP`s.
- Occurrences are `NEXT_ASSEMBLY_USAGE_OCCURRENCE`s; the root product is
  relating but never related. Each occurrence's placement is the
  `ITEM_DEFINED_TRANSFORMATION` of its `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION`
  (the child frame's placement taken to the parent's: F(item 1)⁻¹ then
  F(item 2), the items swapped when `rep_1` belongs to the parent).
  `Model::instances` flattens sub-assemblies (instance names `a/b`);
  `Model::assemblies` keeps the nesting (the root first, then every
  product definition with children once, each child a part or one of
  them, placed in its parent). File > Open builds one product document
  per sub-product, inner ones first, and names each
  instance as the file does when the name is free among its siblings.
- A `MATERIAL_DESIGNATION` naming a product definition, or its
  `PRODUCT_DEFINITION_SHAPE`, gives the part its material when the
  library knows the name (OpenKangal writes one); the part's
  colour is then the material's and is not painted again.
- No product definition with geometry: the loose solids are read as one
  part.
- A product with a shape of its own beside its components holds that shape as a
  part placed where it is itself.

### B-rep mapping (`step/brep.rs`)

| STEP | Kernel |
|---|---|
| `PLANE`, `CYLINDRICAL_SURFACE`, `CONICAL_SURFACE`, `SPHERICAL_SURFACE`, `TOROIDAL_SURFACE` | Plane, Cylinder, Cone, Sphere, Torus |
| `LINE`, `CIRCLE`, `ELLIPSE`; `SURFACE_CURVE`, `SEAM_CURVE` and `INTERSECTION_CURVE` through their 3D curve (their `PCURVE`s are not read) | Line, Circle, Ellipse |
| B-spline geometry and the swept and offset surfaces | see "B-spline" |
| `VERTEX_POINT`, `EDGE_CURVE`, `ORIENTED_EDGE`, `EDGE_LOOP`, `FACE_BOUND`, `FACE_OUTER_BOUND`, `ADVANCED_FACE`, `CLOSED_SHELL`, `OPEN_SHELL` and their oriented forms, `CONNECTED_FACE_SET`, `MANIFOLD_SOLID_BREP`, `BREP_WITH_VOIDS` | vertices, edges, co-edges, loops, faces, shells, lumps |

`same_sense` false flips a face or an edge's curve; an `EDGE_LOOP` under a
`FACE_BOUND` with orientation false is reversed. The outer loop is the one
marked outer, else (a plane) the largest.

**Healing** (cheap only):

- vertices within the merge tolerance are one vertex (a grid);
- vertices are moved onto the mean of their projections on the curves of
  their edges (within ten times the tolerance): small gaps close;
- lines are rebuilt through their vertices; a line edge of zero length is
  dropped;
- periodic ranges are set from the vertices (a closed edge gets a full
  turn); an edge used twice by one face is its seam;
- B-spline surfaces closed in a direction are made periodic there, and
  B-spline edges off their faces are refitted onto them (see below);
- a solid of negative volume is turned inside out.

The result must pass `check_solid`, else `err_step_bad_solid` names the
number of defects and the first.

### Refusals

Anything not mapped is refused, **all at once**, by name and count: the
faces, surfaces, loops and edge curves are scanned first, and
`err_step_unmapped` lists `NAME (count)` for each kind
(`UNIFORM_SURFACE (2), PCURVE (4)`). A file
with only faceted or tessellated shapes is refused by the
same key with those names; one with no shape at all is `err_step_no_solid`; one
whose shapes the options leave out is `err_import_switched_off`.

## B-spline (`step/spline.rs`)

The kernel holds B-spline geometry (`Curve::Bspline`, `Surface::Bspline`,
[bspline.md](bspline.md), [nurbs-face.md](nurbs-face.md)); the import maps STEP's onto it and
keeps STEP's parametrisation order, so a surface's normal `S_u x S_v` is the
one `same_sense` refers to.

| STEP | Kernel |
|---|---|
| `B_SPLINE_CURVE_WITH_KNOTS`, `QUASI_UNIFORM_CURVE`, `BEZIER_CURVE`; simple, or in a complex instance with `RATIONAL_B_SPLINE_CURVE` | clamped `Curve::Bspline` (weights all equal: not rational) |
| `B_SPLINE_SURFACE_WITH_KNOTS`, `QUASI_UNIFORM_SURFACE`, `BEZIER_SURFACE`; with `RATIONAL_B_SPLINE_SURFACE` | `Surface::Bspline`, rows `i * n_v + j` with `i` along u |
| `SURFACE_OF_LINEAR_EXTRUSION` | a plane when the swept curve is a line; otherwise the curve's B-spline times a degree-1 direction along the sweep |
| `SURFACE_OF_REVOLUTION` | a rational B-spline: u the angle (the unit circle's rational form), v along the curve; periodic in u |
| `OFFSET_SURFACE` | a plane moved along its normal; a cylinder or sphere with `r + d`, a torus with `minor + d`, a cone with `r + d / cos(half angle)`; a B-spline's fitted offset (`BsplineSurface::offset`) |
| `TRIMMED_CURVE` | its basis curve, turned over when `sense_agreement` is false (the edge's vertices bound it) |

The quasi-uniform knots are `0` (p + 1 times), `1 .. n - p - 1`, then the
end (p + 1 times); the Bezier knots join pieces of degree `p` with
multiplicity `p`. The unclamped `UNIFORM_*` forms stay refused by name.

Lines swept or revolved have no range of their own: the face's loop
vertices bound them (`Reader::surface_near`), with a margin of the face's
size.

**Seams.** A direction of a B-spline surface whose first and last rows of
control points meet within the merge tolerance (and whose weights match)
is turned into the kernel's periodic full form: the `m = n - 1` distinct
rows, the first `p` repeated, the knot vector with the seam knot `p` times
and the period `b - a`. The surface is the same point for point; the face
then wraps and the edge it uses twice is its seam.

**Edge ranges.** A periodic B-spline edge runs from its start to its end,
adding the period when needed; a clamped one from the projection of its
start to that of its end, and a curve closed by its ends starts or ends at
its seam when its vertex is there; a closed edge takes the whole domain.

**Refit onto faces** (`step/gaps.rs`). A file's tolerance may be coarser than the kernel's
(1e-6 mm): a variable fillet of another program had edges up to 1.3e-5 off the fillet
surface. A B-spline edge more than half the kernel's tolerance off a face
it bounds is refitted (`Bspline::approximate`, degree 3, to a quarter of
the tolerance): each point goes onto the meeting curve of its two faces
(`refine_point`), or onto its one face for a seam, and the ends are held
at their vertices. This is tried only where such a curve exists: both ends
of the edge lie on both faces, and the faces cross at a sine over 0.01 all
along it.

**Gaps.** Faces that run into each other smoothly have no line of meeting
to look for, and at a corner off its faces no curve could end. Looking for
one all the same is slow and its result would be refused. Such an edge stays the file's, moved evenly to end in its
corners, and carries the distance that is left as its gap (`Edge::gap`,
kernel.md §4): a quarter more than the largest found at 33 places.

**How wide a gap may be** (`import/taken.rs`, `Limit`). The larger of 0.01 mm
and the accuracy the file states (STEP's uncertainty, IGES's resolution), never
over 0.05 mm. A file that states less than 0.01 is not held to it: many
programs write 1e-6 whatever their shapes are. A gap wider than what is stated
is said in the notice with both numbers. That ceiling
is above what modelling systems write (0.001 mm to a thousandth of an inch)
and is the finest class of the general tolerances for small sizes (ISO 2768-1,
f): a wider gap shows in the workpiece and is a fault of the shape. A wider
gap is refused. The notice and the refusal give the limit and where it is
from. Points are one within the stated accuracy (at most 0.01 mm); a solid that
does not hold together that way is read once more with 0.01 mm. Our own STEP and IGES files state the widest gap of what they hold
(`Solid::accuracy`), so that a body with gaps can be read back.

**Surfaces are not healed.** What the file gives as a surface comes in
control point for control point; healing touches edges, vertices and gaps.
Three things are less than that, and the notice always says them with their
count and greatest distance, below the modelling tolerance too (`Changes`):

- a surface closed but for a distance within the file's accuracy has its last
  control points laid onto its first;
- a B-spline that is a plane, a cylinder, a cone, a sphere or a torus within
  1e-8 mm becomes that surface (STEP);
- the offset of a free form (`OFFSET_SURFACE`) is fitted: it is no B-spline.

**Keep surfaces exactly as in the file** (Tools > Options > Files, stored
`import_exact`, `Taking::exact`; off by default) leaves all three out, for a
body whose mould exists already. A surface whose rows meet exactly is still
written in the kernel's periodic form, which has the same control points. One
that nearly closes stays open; if the solid does not hold together that way,
or needs a fitted offset, it is left out by name with that reason.

**One solid at a time.** Each solid is read, healed and checked by itself.
One that is refused is left out and the others open; the notice
(`note_step_left_out`) names it with the reason. `note_step_healed` says for
each part how many edges were laid onto their faces or kept a gap, and how
far they were off, and what became of the surfaces. An IGES file is healed as
one: its notice says the same for the whole file (`note_iges_left_out_healed`
when it also holds what is not imported), and one bad solid still refuses it. The reader tells every face it reaches
(`read_telling`), which the progress dialog shows, and Cancel stops it at
the next face or edge.

**Checked** against measured files (tests/step, `step_import` test): a
multi-sections solid between two circles (simple B-spline surfaces and
curves), a variable-radius fillet (3 to 8 mm) on a block, and a rib along a
spline (rational complex instances). Volume, area and centre of gravity
agree with GetMeasurable within 1e-4 (measured: 2e-5 at worst, the
sweep's volume). The loft has four STEP faces where the program that wrote it shows three: it splits the lateral face at its seam in the export.

The part file stores these as `StoredCurve::Bspline` and `StoredSurface::Bspline`
(degree, knots, points, optional weights, periodic directions), and a gap as
`StoredEdge.gap`.

## Opening into a fresh workspace

A file opened (File > Open of a .kpart, .kproduct, .stl or .stp, and
an MCP open) replaces the untouched start part: the part the workspace was
started with (`Workspace::start`), when it is the one document open, never
saved and never changed. Native and foreign opens share the rule
(`Workspace::untouched_start`, `retire_start`). A file that cannot be
read leaves it; a changed part stays beside the new documents; a part made
with New is never replaced. Restoring after a crash does not use the rule.

## Replace from File

The tree menu of a selected `Solid.n` has **Replace from File...**: the
user chooses a STEP file, the newer version of the one it came from, and
its solid becomes the stored solid of `Solid.n` in one undo step. The
feature keeps its id, name and place, so what was modelled on it follows.
The request reuses `FileRequest::Import`: `Session::replace_solid` holds the
target until the file comes (`import_file`), and Cancel or a failed read
forgets it. The file must hold one solid (a part, or an assembly with one
placed part); an STL file is refused.

Faces are named by their index in the stored solid, and another file may give
them in another order. So both versions are compared (`Document::replace_solid`,
[naming.md](naming.md), "Lost picks, mended"): a face that is there exactly
keeps what stands on it, under its new number. What stood on another one fails
and shows in Update Diagnosis; Mend Lost Picks proposes the new faces.

## Colours (`step/style.rs`)

`STYLED_ITEM` and `OVER_RIDING_STYLED_ITEM` name styles and the item they
paint. The styles are walked by reference to the first `COLOUR_RGB` or
`DRAUGHTING_PRE_DEFINED_COLOUR`, skipping curve, point, text and symbol
styles (edge colours). A colour on the solid (every brep of the part alike)
becomes the fill of `Solid.n`; a face painted otherwise becomes a face
override (`FaceName` `Imported`, element 1 + face index). The brep reader
keeps the STEP id of each face it adds, which is how a face's colour finds
it. Import, Open and Replace from File all paint. The graphic properties
table holds the colours.

## Circuit boards

`.emn` and `.idf` files (Intermediate Data Format 3.0) go the same way: a board
and its parts as solids, with the library file of the same name
(`import::with_companion`). See [boards.md](boards.md).

## IGES reading and writing (`import/iges/`, `export/iges.rs`)

Written from the IGES 5.3 specification (US PRO/IPO-100), in our own
words. The import goes through the STEP path: `import::read_brep(kind,
bytes, name)` gives a `step::Model` for either format, so File > Import,
File > Open and Replace from File treat an IGES solid like a STEP one
(`DatumSolid`, one part per solid, one undo step).

### File (`iges/parse.rs`)

- 80-column records with the section letter in column 73 (S, G, D, P, T);
  lines may end in CR LF or LF, or be fixed 80-byte records without line
  ends. The compressed form (a C section) is refused as `err_iges_not_iges`.
- The global section gives the delimiters (default `,` and `;`), the file
  name, the model scale, the unit flag and name (inch, mm, ft, mile, m,
  km, mil, micron, cm, microinch) and the resolution. Lengths are
  converted to millimetres and divided by the scale; the merge tolerance
  of the sewing is the resolution in mm, clamped to [`tol::LINEAR`,
  0.01 mm] (0.001 mm when the file gives none).
- Directory entries (two lines of ten 8-column fields) give the type,
  parameter pointer, transformation matrix, status (blank, subordinate,
  use, hierarchy) and form. Parameter lines are grouped by their
  back-pointer in columns 66 to 72; values are integers, reals (with `D`
  exponents), Hollerith strings and empty fields.

### Geometry (`iges/geom.rs`)

- Curves: line 110, circular arc 100, conic arc 104 (ellipses), copious
  data 106 (forms 11, 12, 63 as polylines), rational B-spline curve 126,
  composite curve 102 (a chain), curve on a parametric surface 142 (its
  model-space curve; without one, its parameter curve mapped through a
  128 surface).
- Surfaces: plane 108, the analytic surfaces 190 (plane), 192 (cylinder),
  194 (cone; its angle in degrees), 196 (sphere), 198 (torus), rational
  B-spline surface 128, ruled surface 118 (by parametric correspondence),
  surface of revolution 120 (a line or circle about the axis becomes a
  cylinder, cone, sphere or torus when it is one, else a B-spline), and
  tabulated cylinder 122.
- Unclamped (uniform) knot vectors are clamped exactly by knot insertion.
- A chain of transformation matrices 124 places an entity; one that
  scales is refused (`err_iges_unmapped`).

### Bodies (`iges/brep.rs`)

In order: manifold solid B-rep objects 186 (with their voids), then
shells 514 and faces 510 not used by one, then the free trimmed surfaces
144, bounded planes 108 (form 1) and whole B-spline surfaces 128, all
sewn together. "Free" means not subordinate, not blanked and not used by
another entity. Free curves become wires.

- Edges are shared by geometry, not by the file's pointers alone: two
  edges with the same ends whose samples and midpoints agree are one edge
  (for a closed edge the tangent decides). Vertices within the merge
  tolerance are one vertex. The shared healing of the STEP reader then
  lays vertices on their curves and edges on their faces
  (`step::brep::heal_edges`, `checked`).
- The material side comes from the geometry, not from the file's flags:
  each face's loops are turned so the outer one runs counter-clockwise in
  its surface's parameters, faces are turned to agree across their shared
  edges, and a closed shell of negative volume is turned inside out.
- Sewn faces that close up become solids; the rest are sheets. A face
  with several loops and none of them outer, and an analytic surface with
  no trimming, are refused.
- Sheets and wires are the loose bodies of the first part ("Surfaces, curves
  and points"). `err_iges_no_solid` is a file with none of the three.
- Colours: the directory entry's colour number, a standard colour (1 to
  8) or a pointer to a colour definition 314 (percent red, green, blue),
  is the solid's fill; sewn surfaces take the colour they all share.
  The writer puts each body's colour (and its material name as the 314's
  name) there, so colours survive the round trip.

Errors use the STEP reader's style with `err_iges_*` keys:
`err_iges_not_iges`, `err_iges_syntax` (section and line),
`err_iges_unmapped` (`TYPE name (count)` for every kind at once),
`err_iges_bad_entity`, `err_iges_bad_geometry`, `err_iges_bad_solid`,
`err_iges_no_solid`.

### IGES writing (`export/iges.rs`, `iges::write(bodies, style, file, tol)`)

File > Export offers two formats (`Format::Iges`, `Format::IgesBrep`,
`Format::is_brep`); the dialog then has only the body box and the linear
tolerance. The file is IGES 5.3 (version flag 11) in millimetres.

- **IGES (trimmed surfaces):** each face is a trimmed surface 144 over its
  surface, its loops curves on the surface 142 with the model-space curve
  and a degree-1 parameter-space polyline (preferred representation:
  model space). Reversed faces are written over a surface reversed in u,
  so the surface normal points out of the material.
- **IGES (B-rep solids):** each solid is a manifold solid B-rep object 186
  with a vertex list 502, an edge list 504, loops 508, faces 510 and
  shells 514 (voids too); reversed faces have their orientation flag off.
  Sheets and wires are written as trimmed surfaces and curves in both
  styles; points as points 116.
- Surfaces: planes, cylinders, cones, spheres and tori as their analytic
  entities (190 to 198, form 1, with a placement), everything else as a
  rational B-spline surface 128 (periodic ones clamped). Curves: lines
  110, circles and arcs as 100 under a matrix 124, everything else as a
  B-spline curve 126, exact where the kernel has a B-spline form and
  fitted to the linear tolerance otherwise.

Tests: `import/iges/tests.rs` (every primitive and a holed block written
in both styles and read back with its volume; units; refusals),
`session_import_tests.rs::an_iges_file_adds_dead_solids`, and the export
dialog test in `session_export_and_measure_tests.rs`.

## What is stored

`FeatureKind::DatumSolid` (`DatumSolid { source, solid: StoredSolid }`),
`FeatureKind::DatumShape` (`DatumShape { source, shape: StoredSolid }`, no lumps) and
`FeatureKind::Mesh` (`MeshBody { unit, source, mesh: MeshData }`), with the face
role `Imported`. See [kpart.md](../format/kpart.md). `source` keeps the file name
only, never its folders.

## Out of scope

Face names and validation properties of the
file; matching faces by geometry on Replace; cloud and mesh editing tools.

## Choosing before reading

A STEP file says which products it has in a few small records: reading those takes
a moment, building the shapes takes long. `open_parts` lists the products
(`step::outline`), each below the one that holds it, with how often it is there and
how many shapes it has itself. What is not ticked is passed over by
`step::read_without`: its solids are never built, and a product nothing of which is
wanted is left out of the structure. A product is known by its record, so one used
in several places is wanted or not wanted everywhere.
