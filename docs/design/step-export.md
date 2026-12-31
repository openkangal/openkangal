# STEP export, Save All, analytic faces on import

- **Code:** `crates/kangal-exchange/src/export/step/` (`mod.rs`: the model,
  header, units, product structure and colours; `brep.rs`: bodies to
  B-rep entities; `text.rs`: numbers, strings, the entity list),
  `kangal-cmd-general/src/commands/export.rs` (File > Export, STEP formats),
  `kangal-core/src/workspace_step.rs` (a product as one assembly file),
  `kangal-core/src/workspace_assembly*.rs` (`Workspace::save_all`), and in
  `kangal-exchange/src/`: `import/step/analytic.rs`,
  `import/step/parse.rs` (string escapes), `import/step/mod.rs` (colours
  of breps painted differently); `modules/general.rs`, `help/general.rs`,
  `modules/inspect.rs`; `crates/kangal-app/src/icons/general.rs`; MCP
  `export_file` (formats `step`, `step_ap242`) and `run_command`
  (`save_all`).
- **Tests:** `kangal-commands/tests/step_export.rs` (round trips of realistic parts
  and of files of a reference program), `kangal-exchange/src/export/step/tests.rs` (primitives,
  voids, colours, assemblies, meshes, analytic faces, the Part 21 syntax check),
  `session_save_all_tests.rs` (Save All, part and product export through
  the workspace), `session_export_and_measure_tests.rs` (the Export dialog), MCP
  `tests/tools.rs`.
- **Behaviour source:** the usual way (File > Save As STEP, File > Save All; AP214 by default,
  colours written, an assembly as one file). Entity definitions read from
  ISO 10303-21, -42, -43, -203, -214 and -242 for their attributes only.

## What the user sees

| Action | Result |
|---|---|
| File > Export, format STEP AP214 or STEP AP242 | the part (or the one body picked) as a `.stp` file: every visible solid, sheet, wire and point body, and the mesh bodies as faceted B-rep; the part number names the product, the description goes with it; colours of bodies and faces |
| the same in a product | one assembly file: each part document once, each product document and each component of the product's own an assembly, every instance placed |
| mesh bodies past the budget (100 000 triangles a file) | left out; the status bar names them |
| File > Save All | every open document with unsaved changes is stored where it was opened from or last saved; a product stores the new documents below it next to itself (as its Save); documents never saved are left alone and named in the status bar |
| File > Open / Import of a STEP file whose faces are B-splines | faces that are exactly planes, cylinders or spheres become those surfaces |

The linear tolerance of the Export dialog bounds the fitting of curves
that have no exact STEP form (intersection curves), at most 0.001 mm for
STEP: everything else is written exactly.

## The file

- Part 21 text, `FILE_SCHEMA` `AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }`
  or `AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }`;
  `FILE_NAME` with the time (UTC) and `OpenKangal <version>` as the
  originating system.
- Units: millimetre, radian, steradian, uncertainty 1e-6 mm (the kernel's
  linear tolerance) in one geometric context every representation shares.
- Product structure: `PRODUCT` (id and name the part
  number, description), `PRODUCT_DEFINITION_FORMATION` (AP214: `_WITH_
  SPECIFIED_SOURCE`, `.NOT_KNOWN.`), `PRODUCT_DEFINITION` `'design'`,
  `PRODUCT_DEFINITION_SHAPE`, `SHAPE_DEFINITION_REPRESENTATION` of a
  `SHAPE_REPRESENTATION` holding the origin axis and the placements of
  the children; `SHAPE_REPRESENTATION_RELATIONSHIP` to an
  `ADVANCED_BREP_SHAPE_REPRESENTATION` (solids), a
  `MANIFOLD_SURFACE_SHAPE_REPRESENTATION` (sheets) and a
  `GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION` (wires, points).
  One `PRODUCT_RELATED_PRODUCT_CATEGORY` `'part'` lists every product.
- An instance: `NEXT_ASSEMBLY_USAGE_OCCURRENCE` (id and name the instance
  name), its `PRODUCT_DEFINITION_SHAPE`, an `ITEM_DEFINED_TRANSFORMATION`
  from the child's origin axis to the placement axis in the parent, the
  complex `REPRESENTATION_RELATIONSHIP` /
  `REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION` /
  `SHAPE_REPRESENTATION_RELATIONSHIP`, and a
  `CONTEXT_DEPENDENT_SHAPE_REPRESENTATION`. Products are written children
  first; a part used several times is written once.
- Colours: `STYLED_ITEM` → `PRESENTATION_STYLE_ASSIGNMENT` →
  `SURFACE_STYLE_USAGE(.BOTH.)` → `SURFACE_SIDE_STYLE` →
  `SURFACE_STYLE_FILL_AREA` → `FILL_AREA_STYLE` →
  `FILL_AREA_STYLE_COLOUR` → `COLOUR_RGB` (and a `CURVE_STYLE` of the same
  colour), on each solid, sheet or wire of a body that has a colour, and on
  each face painted otherwise (its own colour or its feature's); all in one
  `MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION`. A body
  without a colour gets none (the reader's default).
- Strings: quotes doubled, a backslash doubled, other characters outside
  printable ASCII as `\X2\hhhh\X0\` (UTF-16). The reader decodes `\X2\`,
  `\X4\`, `\X\`, `\S\` and drops `\P?\`.

## Entity coverage

| Kernel | STEP |
|---|---|
| lump (outer shell) | `MANIFOLD_SOLID_BREP` of a `CLOSED_SHELL` |
| lump with voids | `BREP_WITH_VOIDS`; a void is an `ORIENTED_CLOSED_SHELL(.F.)` of its faces written turned over (`same_sense` and bounds flipped) |
| sheet | `SHELL_BASED_SURFACE_MODEL` of `OPEN_SHELL`s (`CLOSED_SHELL` when every edge is used twice) |
| wire, point | `GEOMETRIC_CURVE_SET` of `TRIMMED_CURVE`s (lines, circles, ellipses: by points and `PARAMETER_VALUE`s), B-spline curves cut to the edge, `CARTESIAN_POINT`s |
| face | `ADVANCED_FACE`, `same_sense` = not reversed; the first loop `FACE_OUTER_BOUND`, the others `FACE_BOUND`, `EDGE_LOOP` of `ORIENTED_EDGE`s |
| edge | `EDGE_CURVE` between `VERTEX_POINT`s, `same_sense` `.T.` |
| `Plane`, `Cylinder`, `Sphere`, `Torus` | `PLANE`, `CYLINDRICAL_SURFACE`, `SPHERICAL_SURFACE`, `TOROIDAL_SURFACE` on the kernel's frame (the same parametrisation and normal) |
| `Cone` | `CONICAL_SURFACE`; a cone narrowing along its axis about the opposite axis with a positive semi-angle |
| `Extrusion` (planar spline padded) | `SURFACE_OF_LINEAR_EXTRUSION` of the spline lifted into space |
| `Bspline` surface, `Sweep` | `B_SPLINE_SURFACE_WITH_KNOTS`; rational: the complex instance with `RATIONAL_B_SPLINE_SURFACE`; periodic directions written clamped |
| `Line`, `Circle`, `Ellipse` | `LINE` (+ `VECTOR`), `CIRCLE`, `ELLIPSE` |
| `Bspline` curve, planar `Spline` | `B_SPLINE_CURVE_WITH_KNOTS` cut exactly to the edge; rational: with `RATIONAL_B_SPLINE_CURVE` |
| `Intersection` | a cubic B-spline fitted within the tolerance |
| mesh body | faceted B-rep: a `PLANE` face per triangle, `LINE` edges shared; a closed manifold mesh a `MANIFOLD_SOLID_BREP`, else a `SHELL_BASED_SURFACE_MODEL` |

Not written: `SURFACE_OF_REVOLUTION` and `OFFSET_SURFACE` (the kernel has
no such surfaces; revolved and offset faces are analytic or B-spline),
`PCURVE`s and `SEAM_CURVE`s (3D curves only),
validation properties, PMI.

## Meshes

A mesh body (an imported STL, a Generative Texture result) is written as a
faceted B-rep rather than left out, so the file carries the whole part.
Each triangle costs about 1 kB of text, so one file takes at most 100 000
triangles of mesh bodies (about 100 MB): the bodies in order while they
fit; the rest are left out and named in the status bar.

## How fine a mesh file is

The segments per turn follow from the tolerances and the largest radius of a
body; of a free-form face the size of its control net stands for the radius. One
number serves the whole body, so long thin free-form tubes would get hundreds of
segments around. A body gets at most a million triangles (`export/budget.rs`):
the segments are doubled while the next step still fits, and where the budget
ends it the body is named with how far its triangles lie off (measured at some of
them), in the dialog, the status bar and the answer to an agent.

## Check values

Every part with solids states their volume, area and centre
(`export/step/check_values.rs`, in both schemas). On reading they are held
against the solids that were made (`import/step/stated.rs`): the volume may be
off by the area times the accuracy of the file, the centre by that times the
reach of the part over its volume, the area by a thousandth. A larger
difference is told in the notice of the import; nothing is refused for it. They
are not compared when a solid of the part was left out.

## Sizes and tolerances

AP242 holds the notes on the faces of a part ([part-notes.md](part-notes.md)).

## Left out

Nothing is missing from an exported file without a word (`commands/export/left_out.rs`).

| Format | Takes | Leaves out |
|---|---|---|
| STL, OBJ, 3MF, glTF ([light-copy.md](light-copy.md)) | solids, surfaces, meshes | curves and points: they have no faces |
| IGES | solids, surfaces, curves, points | meshes: they have no exact surfaces |
| STEP | all of these | meshes past the budget |

A visible body the format cannot hold, a body past the budget and, when no body is
picked, each hidden one is named with its reason: in the row "Left out" of the dialog
before, in the status bar and in the answer to an agent (`status_text`) after. With
nothing left to write the refusal says which of these it was. A body that was not
picked was not wanted and is not named. A surface goes into a mesh file as an open mesh;
3MF has a kind of object for it (`type="surface"`).

## Save All

A workspace command. Products with a location go first, with
`plan_save` (their new documents are stored next to them, their changed
ones where they are); then every other changed document that has a
location; each document once, at its first place in the save queue. The
queue is the one a product's Save uses (`take_assembly_request`), so the
front ends serve it as they serve Save. A document never saved is not
asked for; the status bar names them (`note_save_all_unsaved`), or
says that nothing had changes (`note_save_all_nothing`).

## Analytic faces on import

`import/step/analytic.rs`. For each B-spline face, candidates are guessed
from the surface: a plane (the normal at the middle), a cylinder (a
straight iso-line gives the axis, a circle through three points of the
other direction the radius) in either direction, a sphere (equal principal
curvatures at the middle). A candidate is kept only when all 81 points of a
9 × 9 grid over the B-spline's domain lie on it within 1e-8 mm with
parallel normals: exact NURBS forms pass, fitted surfaces do not. The seam
of a cylinder that closes goes where the B-spline's seam is, otherwise
opposite the middle of the face; a sphere's poles go a quarter turn from
the middle (no grid point near them, else the face stays a B-spline).
`reversed` turns when the analytic normal is the opposite one. The solid
must pass the kernel's check after the change, else it stays as read.
Cones and tori are recognised too (`cone`, `torus`): a straight iso-line
that is not parallel to the axis of the circles across it gives a cone
(apex and half angle from the circles through points 0, N/3 and 2N/3 of
two iso-lines); circles of one radius whose centres lie on a circle give
a torus. Curved candidates are tried first; when the kernel's check
refuses the solid with them, the faces are recognised again with planes
and cylinders only, and if that fails too the solid stays as read
(`exact_bspline_cones_and_tori_come_back_analytic`).

## Round trips

`tests/step_export.rs` prints `[step]` lines with the numbers. Every part
is exported in both schemas through File > Export and read back: volume,
area and centre of gravity within 1e-6 relative, the same numbers of
faces, edges and vertices. Measured (relative difference of
the volume and the area, faces / edges / vertices the same both ways):

| Part | Built from | Faces / edges / vertices | Volume | Area |
|---|---|---|---|---|
| flange: hole pattern, fillets | `support/complex.rs` `flange` (commands) | 18 / 37 / 24 | 0 | 0 |
| flanged tee: intersecting cylinders (fitted intersection edges) | `fixtures/flanged_tee.kpart` | 33 / 79 / 52 | 8.1e-12 | 1.3e-11 |
| gearbox housing: shell, draft, fillets | `fixtures/gearbox_housing.kpart` | 95 / 266 / 176 | 2.3e-16 | 0 |
| faucet body: rib (swept B-spline faces), shell, draft | `fixtures/faucet_body.kpart` | 32 / 74 / 46 | 4.4e-12 | 1.4e-11 |
| impeller: lofted blades (multi-sections), pattern | `fixtures/impeller.kpart` | 57 / 142 / 94 | 4.9e-11 | 5.1e-10 |
| two bodies, body and face colours | `mb_block`, `mb_cylinder` (commands) | 9 / 15 / 10 | 1.8e-16 | 1.3e-16 |
| The reference's block_hole, revolved, loft, sweep, variable_fillet, two_part_product read, written, read | `tests/step/*.stp` | same | ≤ 1e-13 | ≤ 1e-13 |

The differences that are not zero come from B-spline curves fitted
within the tolerance (intersection edges) and from closed edges on
clamped curves fitted again closed by the reader (below).

A closed edge on a clamped B-spline curve (STEP has no periodic curves;
an intersection edge that closes on itself is written so) is read by
fitting the curve again as a periodic one within 1e-7 mm, since the
kernel keeps closed edges on periodic curves. Other systems write such
edges as well, so this is a reader fix, not a writer workaround.

## Check in another program

With `KANGAL_STEP_OUT` set, `tests/step_export.rs` writes its STEP files. Each
was opened in a hidden reference program, which measured the part's main
body (volume, area, centre of gravity), or each part of a product. The
references are in `crates/kangal-commands/tests/reference_values/reference/step_export.json`;
`tests/step_export.rs` compares the parts with them within 2e-6
(its measuring is approximate). Measured:

| File | its volume | ours | rel. | its area | ours | rel. |
|---|---|---|---|---|---|---|
| flange (AP214) | 172055.0633 | 172055.0582 | 3.0e-8 | 35275.6614 | 35275.6630 | 4.4e-8 |
| flanged tee (AP242) | 433094.4971 | 433094.5079 | 2.5e-8 | 151828.4831 | 151828.5222 | 2.6e-7 |
| gearbox housing (AP214) | 495783.4384 | 495783.4597 | 4.3e-8 | 151976.0118 | 151976.0092 | 1.7e-8 |
| faucet body (AP242) | 71082.6755 | 71082.6174 | 8.2e-7 | 63826.0072 | 63826.0015 | 9.0e-8 |
| impeller (AP214) | 89719.0702 | 89719.0762 | 6.7e-8 | 17674.1432 | 17674.1369 | 3.5e-7 |

The reference program opened every file as a part (a product file as a product: the
two-part product written again gave Plate.1, Pin.1 and Pin.2 with their
volumes, 32000 and 2356.1945 mm3); the two-body file puts the first body
in the PartBody (72000 mm3, the block).
