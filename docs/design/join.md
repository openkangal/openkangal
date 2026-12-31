# Join and the sheet operations

The operations on surfaces and
curves ([surfaces.md](surfaces.md)), in the OPERATIONS group of the SURFACE tab:

| Button (family) | Tools |
|---|---|
| Join-Healing | Join, Disassemble |
| Extracts | Boundary, Extract |
| Transformations | Translate, Rotate, Symmetry, Scaling |
| Invert Orientation | Invert Orientation |

Every tool is a geometry feature in a geometrical set whose result is a
sheet or a wire of its own ([open-bodies.md](open-bodies.md) §6). Their inputs are whole
surface or curve features (`Reference::Plane(id)`); a face or edge clicked
in the view stands for its surface or curve. When a feature is made, its inputs are hidden (one undo step); a redefinition leaves visibility alone.

## Sewing (kernel, `kangal_kernel::sew`)

`sew::join(parts, options)` joins sheets along the boundary edges they
share, or wires end to end. Sheets are sewn in five steps:

1. **Vertices.** The vertices of free edges closer than the merging
   distance are merged; the first stays where it is.
2. **Splits.** A free edge with another free edge's vertex on its interior
   is split there. Edges that meet over part of their length then end at
   the same vertices: a revolved tube's circle (its vertex on the seam of
   the profile) and an extruded circle (its vertex where the sketch circle
   starts) become two arcs each; a long edge along two short ones becomes
   two.
3. **Matches.** Two free edges with the same ends that run together
   (samples of each within the merging distance of the other) become one
   edge; the uses of the second move to the first, turned when they run the
   other way. An edge used twice by one face after this is a seam.
4. **Shells and orientation.** Shells are the connected pieces
   (`body::assign_shells`); each is oriented like its first face
   (`body::orient_sheet`), so the result faces the way the first element
   does.
5. **Checks.** Check connexity: more than one piece is refused with the
   widest gap (for every piece the smallest distance to another, sampled on
   the free edges; the largest of these). Check tangency: the faces on
   either side of every sewn edge within 0.5 degree (the tolerance of
   tangent propagation, `wireframe::TANGENT_ANGLE`); for curves, the
   tangents at every vertex joining two curves. Validity: `check_sheet`; a
   closed result (no free edge) is also checked as a solid's skin
   (`check_solid` on a copy with a lump, turned over if it faces inward).
   Making it a solid is Close Surface.

Wires: the vertices of all curves closer than the merging distance are
merged; two curves with the same ends running together are refused
(overlap); pieces and tangency as for sheets; `check_wire`.

`sew::disassemble(body, cells)` takes a sheet or wire apart: its connected
pieces (Domains only, `assign_shells` / vertex union) or every face or
edge (All cells), each made with `body::extract_faces` or `body::wire`.

## Simplify and list modes

**Simplify the result** (`Join::simplify`,
`kangal_kernel::simplify::simplify`) runs on a joined sheet. Two faces on one
plane that face the same side and share an edge become one face: their
loops are spliced at the edge, and an edge left with both uses in one
loop is taken out, which splits the loop (the largest is the outer one).
Then two straight edges that meet end to end on one line become one
edge, when nothing else meets at their vertex and the same faces use
both. The merged face keeps the name of the first of its faces. With
**Curved faces too** (`Join::simplify_curved`) faces on one curved surface are merged across
an edge of both outer loops; where they close round the surface the last
edge between them becomes its seam. Joined curves are left as they are. A result that would not
pass `check_sheet` is given back unsimplified.

**List mode** (`f_gsd_list_mode`, the dialog's own state, not stored):
Standard adds a new element and takes out a listed one, Add mode only
adds, Remove mode only takes out. The choice stays until it is changed.

## Tolerances

- **Merging distance:** default 0.001 mm, at most 0.1 mm
  (`MERGE_DISTANCE`, `MAX_MERGE_DISTANCE`); elements closer than it are
  candidates to be joined.
- **Kernel tolerance:** one global `tol::LINEAR` = 1e-6 mm (kernel.md §4).
  A valid result has its vertices on its curves and its edges on its faces
  within it. Elements that come within the merging distance but are more
  than `tol::LINEAR` apart cannot be sewn into a valid body without moving
  geometry: Join refuses them with the gap found (`JoinError::Inexact`,
  "within the merging distance but do not meet exactly (use Healing): gap
  ..."). Surfaces built by the surface tools meet exactly, so this shows only
  for elements placed apart by hand. Healing (below) closes such gaps.

**Free-form elements move onto their neighbours** (`sew_snap.rs`): before refusing a gap within the merging distance,
Join moves the free edges of untrimmed clamped B-spline patches (Fill,
Multi-sections Surface, Blend, Sweep, Rebuild ...) onto the free edges of
the other elements they lie within the distance of, when those are rigid
(analytic or trimmed faces) or come from an earlier element. Their
vertices go to the other element's vertex within the distance, else to
the nearest point of its edge; the patch's corner control points follow,
the side row is fitted onto the edge by least squares
(`BsplineSurface::snap_side`, knots refined until it follows within a
tenth of `tol::LINEAR`), and every edge of the patch becomes the new
iso-curve. Then the exact sew runs again; when an element cannot move
this way the gap is refused as before. Healing tries this Join first.

Fill (with a passing point or supports) and Blend fit their surfaces, which
meet the boundary curves only at the fitted points (about 1e-6 mm off
between them): both snap the fitted sides onto the input curves, so
a cap built on a loft's rim circle meets the loft exactly.

So, with the default distance: a gap up to 1e-6 mm is sewn; a gap between
1e-6 and 0.001 mm is closed by moving a free-form element, else refused as
inexact; a larger gap leaves the elements apart and Check connexity
reports it. With a merging distance below 1e-6
mm (the kernel test uses 1e-7), a gap just under it is sewn and one just
over it is reported.

## Refusals

| Case | Kernel | Message key |
|---|---|---|
| Nothing selected | `Empty` | `err_gsd_missing` |
| A solid, a point body, or a body not made in a set (a sketch, a reference line or point is taken, below) | `NotJoinable` | `err_gsd_op_input` |
| Surfaces with curves | `Mixed` | `err_gsd_join_mixed` |
| Distance not in (0, 0.1] | `BadDistance` | `err_gsd_join_distance` |
| Three faces on one edge (a T-junction, also a wall on an inner edge) | `NonManifold` | `err_gsd_join_manifold` |
| Faces that cannot be oriented alike | `NonOrientable` | `err_gsd_join_orientation` |
| Gap within the merging distance above 1e-6 mm | `Inexact { gap }` | `err_gsd_join_inexact` + gap |
| Pieces apart, connexity checked | `Gap { gap }` | `err_gsd_join_gap` + gap |
| A sharp edge, tangency checked | `NotTangent { angle }` | `err_gsd_join_tangency` + angle |
| Two curves on top of each other | `Overlap` | `err_gsd_join_overlap` |
| The same element twice | (core) | `err_gsd_join_twice` |

A non-manifold option of Join (and Sew) is not offered: the kernel's
sheets are manifold (open-bodies.md), so three faces on an edge are always
refused.

**Sketches, lines and points.** A sketch, a reference Line or a reference
Point is an input of Join, Disassemble, Invert and the transformations: its
curves become a wire, its points a point body, named for it
(`wireframe::element_body`), and the operation goes on as for a curve made
in a set. A solid body is still refused.

## Names

A face of a Join, Inverse, Disassemble or moved result is the face it comes
from, copied by the feature (`FaceName::copied(feature, n)`, `n` the
element's place in the Join, 1 otherwise); names that would be equal
(joining the faces of an earlier Join) are told apart by their piece
number. A wire's edges keep their curves' names the same way. So a face
keeps its name while the inputs change, and a reference to a face of the
result looks it up in the result (its name's feature is the result's).

## The other operations

- **Invert Orientation** (`Invert`): the sheet with `Solid::invert_faces`;
  a curve with `Solid::invert_wire`: every edge run backwards
  (`Curve::reversed_over`, its vertices swapped) and the edges in the
  opposite order, so the wire starts where it ended and the pieces in
  order (`wireframe::wire_pieces`) follow the new direction; each edge
  keeps its name. Points and solids are refused (`err_gsd_invert_curve`).
- **Disassemble** (`Disassemble { element, cells, index }`): one piece. The
  command makes one feature per piece (Disassemble.1, .2, ...) in one undo
  step; they follow the input, and a piece the
  input no longer has is reported (`err_gsd_disassemble_lost`).
- **Translate, Rotate, Symmetry, Scaling** (`Moved { element, motion }`):
  the Part Design transformations' data (`Translation`, `Rotation`,
  `Symmetry`, `Scaling`) and code (`transformation::transform_of`,
  `scaling_of`, `scale_body`), the references picked as for Part Design
  (a face or edge reference looked up in its own result). The kernel keeps
  every index, so the names copy over. `Solid::scaled` now checks the
  result with the checker of its kind, so sheets and wires scale too.
  A new transformation takes several elements (preselected or
  picked; a pick that is not a whole surface or curve goes on to the
  reference box) and makes one feature per element, in one undo step; a
  redefinition moves its one element. A sketch, a reference line or point
  is an element too; after the first element it goes to the reference box
  when that box takes it (a direction, an axis, a centre), otherwise to
  the list.

## Commands

The seven tools are more variants of the wireframe dialog
(`commands::wireframe::WireCommand`, `Tool::Join` ... `Tool::Scaling`):
boxes `f_gsd_join_elements` (several), `f_gsd_element`, and the Part Design
rows `f_tr_mode`, `f_tr_direction`, `f_tr_distance`, `f_tr_x/y/z`,
`f_rot_axis`, `f_rot_angle`, `f_sym_reference`, `f_scale_reference`,
`f_scale_ratio`; Join's `f_gsd_connexity`, `f_gsd_tangency`, `f_gsd_merge`
(parameter `MergingDistance`); Disassemble's `f_gsd_disassemble_mode`.

## Healing

`kangal_kernel::heal::heal`, the feature `Healing`, the command
`gsd_healing` in the Join-Healing family (`commands/healing.rs`:
box `f_gsd_heal_elements`, row `f_gsd_merge`). The kernel keeps one
tolerance, so a healed sheet is exact: the gaps are closed by moving
geometry, never by tolerant edges. Join with free-form elements moved
(above) is tried first; when it fails:

1. Vertices of free edges closer than the merging distance meet at the
   mean of their places.
2. Two free edges with the same ends whose samples (24 per edge, at the
   same parameter fractions) lie within the distance become one curve
   (a closed edge, a round rim, paired either way round),
   their mean: a line when both are lines, else the cubic through the mean
   points with the ends exact. Every other edge with a moved end follows
   it: a line is rebuilt through its ends, another curve is bent by the
   end displacements blended linearly along it.
3. A face that no longer holds all its edges within `tol::LINEAR` gets a
   new surface: the plane through them when it was planar and they still
   lie in one (parallel edges moved alike keep a face planar), else the
   surface of Fill (`gsd_surface::chain`, `gsd_surface::fill`, called
   as they are) of its one boundary, turned to face the way the old face
   did. The edges of its holes are laid onto the new surface
   (`heal/holes.rs`), their twins and the edges at their corners follow, and
   the faces beside them are looked at again, each at most four times. A
   frozen edge that would have to move is refused by name, and so is a face
   whose new surface is farther than the distance from the old one (sampled on both)
   (`JoinError::Unhealable`, `err_gsd_heal_failed`).
4. The healed sheets are sewn by `sew::join` with Check connexity; faces
   and edges keep their origins, so names follow the elements as a
   Join's do.

Before step 1, a free edge that another face's edge runs along only in part
is cut at that one's corners (`heal/splits.rs`): the corner lies within the
distance of the inside of the edge, off its ends, and its own edge stays
within the distance for ten distances more. A corner that only touches an
edge cuts nothing. Paired edges are compared at their nearest places, not at
the same share of their parameters, which would fail there.

The cuts are a choice (`partial`), on by itself. Off, they are made only if the elements cannot be healed otherwise.

Distance objective: gaps up to it are closed but not named in the report.
The kernel has no tolerant edges, so the healed sheet is exact and the other use of it (how much of a gap may stay) has nothing to act on.
Tangency, sharp edges and frozen elements: gsd-depth.md §4.

A trimmed free-form face whose edges move takes the surface of a
Fill, which is refused when it strays from the old one.

### Faults of a skin

`heal::faults::faults(parts, d)` looks at the elements as they are; the dialog
lists what it finds (`f_gsd_heal_faults`), draws the chosen one and offers a
distance. `d`, the merging distance, is the measure of everything.

- Every edge is looked at through nine points. The *gap* of two edges is the
  largest distance of any point of one from the other, both ways. Two free
  edges with a gap up to `d` are a pair. A free edge *meets* the others when
  each of its points lies within `d` of some free edge, so a long edge may meet
  several short ones.
- Doubled: the same kind of surface, equal boxes, outlines along each other and
  nine points inside, all within `d`. The later face counts as the double and
  is left out of what follows.
- Turned: two faces that agree run their common edge in opposite senses. A walk
  over shared edges and pairs gives each face a side; the fewer of a piece are
  the turned ones. A walk that contradicts itself is a one-sided piece.
- Tiny: a face whose width `2A/P` is below `5 d`, an edge shorter than `10 d`.
  A strip of 30 × 0.004 mm has the width 0.003999 mm.
- Free edges that meet nothing are chained at their ends. A chain nowhere
  farther than `20 d` from other free edges is a gap, else an opening.
- A piece without such edges is closed and has a volume; one with
  `|V| < d·A/2` is folded flat and has none. An open piece has the opening
  `Σ ½∮ r × dr`, area times direction.
- The offered distance: the largest distance of each free edge from the others,
  in order; where one is at least ten times the one before, 1.5 times the one
  before, never above a quarter of the shortest edge (those over 0.1 mm) nor
  above 0.1 mm. Without such a step nothing is offered.

`clean` leaves doubled faces and slivers no wider than `d` out before healing
(`heal/clean.rs`); faces and edges are traced to the elements as given.

## Not built

- Taking single faults out by hand: the choice is all doubled faces and slivers
  or none; tiny edges and edges off their face are only named.
- Simplify of curves.
- Healing of trimmed free-form faces by bending them instead of filling.
- Join's Federation, Ignore erroneous elements and sub-element removal.
- Non-manifold Join.
- Translate by Point to point; Affinity and Axis to Axis.
- The one-pick use of the Add and Remove mode buttons (OpenKangal's List mode stays
  until it is changed), Join's Angular threshold, Check manifold, Check Solution,
  Propagate and the clickable orientation arrow; Disassemble of several inputs; the
  transformations' Repeat object after OK.

The transformations leave their elements shown and offer Hide
initial element (`f_gsd_hide_initial`, a check box; checked, the elements are hidden on OK). Join, Invert and
Disassemble hide their inputs. The usual name of a Translate result is `Translat.n`; ours is
`Translate.n`.

## Tests

- Kernel (`sew_tests.rs`): sheets edge to edge; a sheet turned like the
  first; a gap just under and just over the merging distance; a gap inside
  the default distance but above the kernel tolerance; three sheets on one
  edge; the closed skin of a box of six squares; a revolved and an extruded
  tube sharing a circle; tangency; curves end to end, a corner, a gap, an
  overlap, mixed kinds; domains and cells.
- Session (`session_join_tests.rs`): a bottle of surfaces; refusals in both
  flows; Disassemble; Invert; the four motions and a moved curve; undo /
  redo, save / open, redefinition.
- MCP: `an_agent_joins_a_tube_and_its_bottom_into_a_cup`.
- GUI: `app_join_tests.rs`, snapshot `surface_tab_join_dialog`.
