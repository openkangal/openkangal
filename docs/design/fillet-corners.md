# Design note: fillets that end at concave corners and on earlier fillets

- **Code:** `crates/kangal-kernel/src/fillet/ends.rs` (how an edge ends at a
  vertex that is not three planes), `fillet/mod.rs` (`vertices`, `Corner`,
  `corner_tool`, the arc tool), tests in `fillet/tests_corners.rs` and
  `crates/kangal-commands/tests/fillet/session_fillet_corner_tests.rs`.
- **Frame:** [fillet.md](fillet.md): tool solids, booleans, the fit check.
  Nothing here changes the method; it widens which vertices the tools can
  end at.
- **Rule:** every result passes `check_solid` (and `check_solid_deep` in the
  kernel tests), or the fillet is refused with an error naming the vertex, its
  faces and why. No value comes from the display mesh: all points, planes and
  radii are taken from the exact B-rep.

## 1. The cases

| Case | What happens |
|---|---|
| All 8 inner edges of a pocket (floor + vertical) at once | real corners of three concave edges, sphere blends |
| Vertical pocket edges after the floor was filleted | virtual corner, sphere blend (§2) |
| Floor edges after the vertical edges | the floor arcs of the vertical fillets are part of the chain (sphere arcs, §4) |
| Rib roots that end at a cylindrical boss | the tool runs into the boss and is trimmed (§3) |
| Convex flange edges that end on a cylindrical boss | the tool runs into the boss and the boss's cylinder is cut out of it (§3) |
| Sloped stiffener top edge that ends on a hub | runs out on the hub like the rib top edge (§3) |
| Closed concave loop around a block boss foot | runs round the sharp corners as a horn torus (§5) |
| Corner blends in a housing whose walls or floor are thinner than `2r` | the corner cell reaches only `r` behind the faces |

On the last row: the corner tool's cell (fillet.md §2.3) must not reach far
past each face on the side the fillet does not change. For a concave corner
that is the material, and a cell reaching `2r` cuts through a 5 mm wall at
radius 3, so that the union adds material outside the housing. The cell reaches
`r`. That is still deeper than the edge tools' sections reach (at most
`0.75·r`), so no tool faces coincide. Kernel regression test:
`corner_blends_in_walls_thinner_than_twice_the_radius`.

## 2. Virtual corners (an edge ending on earlier fillets)

After the floor of a pocket is filleted, a vertical edge no longer ends at
the corner of three planes: its lower vertex lies on two fillet cylinders
(the floor fillets of its two wall planes). The reference rolls the ball down the
vertical edge into the earlier fillets and blends the corner with a sphere:
the same body as filleting all eight edges together. We build exactly that
body.

`ends::end` recognises the case when every other face at the vertex is a
plane or a cylinder that:

- has the convexity of the edge (a reversed cylinder for a concave edge),
  else "meets an earlier fillet of the other convexity";
- has the fillet's radius (a smaller earlier radius is led round the new
  fillet, §2a; on larger ones the corner is rebuilt, §2b);
- is tangent along its straight edges to one of the edge's own two planes
  and to exactly one other plane `E`, else "ends on a curved face that is
  not an earlier fillet beside it".

All such `E` must be one plane ("do not meet in one plane"). The corner the
earlier fillets cut away is `meet(A, B, E)`, the point of the edge's two
planes and `E`; it must lie on the edge's line beyond the vertex ("do not
meet its line"). The edge tool then runs to `E` as if the corner were still
there, and the corner is added to the list of vertex blends as a `Corner`
with the planes `A`, `B`, `E`, its point and the outgoing directions (the
edge's own and the axes of the earlier fillet cylinders, pointed away from
the corner). `corner_tool` builds the cell minus the ball exactly as for a
real corner of three filleted edges (fillet.md §2.3). The union with the
earlier fillet's material gives one sphere patch tangent to the three
cylinders; the patch is named by the edge's end vertex
(`FilletFace::Corner { vertex }`, role `FilletCorner` in `kangal-core`).

Volumes: the floor first gives `A·2(a + b) − 4·r³(5/3 − π/2)` (each mitre
counted once, A = `r²(1 − π/4)`), and after the vertical edges the body
equals the all-at-once body `A·(2(a − 2r) + 2(b − 2r) + 4(h − r)) +
4·r³(1 − π/6)`, to 1e-4 in the kernel test and in the session test.

## 3. An edge running into a cylindrical boss (rib roots, flange run-outs)

A rib that ends on a boss leaves concave root edges whose end vertex has
three faces: the rib side, the floor and the boss's cylinder (not reversed,
not tangent to two planes, so not an earlier fillet). The added material
may overlap the boss, which is material already, so the tool simply runs on
into the boss. `ends::inside` finds how far: each corner `q` of the tool's
section (the tangent points and the three outer corners) moved back along
the edge by `s` must lie inside the cylinder by a margin `min(0.1·R, r/2)`:
`|w + d·s|² ≤ (R − margin)²` in the plane ⟂ the axis, a quadratic in `s`
per corner. The intervals are intersected; an empty one means the boss is
too thin to hold the section ("the fillet does not fit inside the
cylindrical face it runs into"). The tool ends on the plane ⟂ the edge at
the smallest such `s` (at least `10·LINEAR` past the vertex). The union
trims the fillet face by the boss; the boss's face is reported `modified`
and the fit check allows it (`Element::extra`).

Only edges into a non-reversed cylinder are taken. A convex edge (the
flange edges of a web that ends on a boss) runs out on the boss: `ends::inside` gives `End::Trimmed`, the tool runs on into the boss
as above, and `tool` then subtracts the boss's cylinder from it (a
cylinder on the boss's own surface, long enough to cover the tool), so
`solid − tool` removes material only up to the boss and the fillet face
ends on it. The boss's face is reported `modified`; the faces the trim
puts on the tool are `Aux`. A reversed cylinder (a bore) is refused ("only
an edge running into a cylindrical boss").

Where a face beside the edge is square to the boss axis (the web's side
on a boss along y), the fillet's curve on the boss touches that face's
circle tangentially at the run-out's end. The curves stay within `LINEAR` of
each other over about a millimetre there. Curve / curve intersection tells
this tangent touch from a shared piece and ends a shared run where the curves
are `LINEAR/2` apart (docs/design/intersections.md §4), so R0.5, R1 and R2
all run out at exactly 90 degrees, as at any tilt. A boolean failure there is
named ("the fillet's run-out on the cylindrical face could not be computed
exactly", `run_out_failed`).

Volume check (`tests_link.rs`, `flange_edges_run_out_on_the_boss`;
session `link_flange_edges_run_out_on_the_boss`): the section between the
corner and the arc, `u = r − r cos φ`, `h = r − r sin φ`, each point from
the web's start to the boss `x = 100 − √(25² − d²)`, `d` its distance from
the axis; Simpson in `φ` and in depth. Exact to 1e-4 (kernel: 90 degrees R2, R1, R0.5; 80
and 75 degrees R1) and to 1e-5 or 5e-4 mm³ (session, 90 degrees R2, R1,
R0.5, with the deep check). The rib's convex top edge
(`a_convex_edge_running_into_a_boss_runs_out_on_it`) is checked the same
way.

A sloped rib top (a stiffener from the flange up into a hub, the top edge at
45 degrees) runs out on the hub the same way. The boolean needs edge boxes
that hold the bulge of an arc, not only its two ends
(docs/design/booleans.md §2.2): the rib's short ellipse arc on the hub,
between the top and the side, is where the tool's edge crosses. Volume check
(`tests_corners.rs`, `a_sloped_rib_top_runs_out_on_the_hub`, R1 and R2;
session `the_top_edge_of_a_stiffener_at_a_hub_takes_a_fillet_and_a_chamfer`,
R2): the section `u = r − r cos φ` in from the side, `v = r − r sin φ` below
the top, each point from the hub `x = √(900 − (u − 2)²)` to the flange top
`x = 58 − √2·v`, `√2` per unit of x, Simpson in `φ`; exact volumes to 1e-8
of the part. A run-out that lands exactly on the boss cylinder's seam
builds the same way (the same test with the hub's seam in the rib's middle
plane, where the R2 contact on the 4 mm rib top ends): the booleans join
the boss's pieces on both sides of the seam line again and keep the seam
(booleans.md §8, face merging). The rib's edges on the hub (the
ellipse at the top, the rib side against the hub and the root round) are
refused with their reasons: the ellipse is part of a loop whose faces
change at corners (select the whole loop), and the whole loop has another
edge ending on it (not built).

Rib roots are checked by volume too (kernel and session tests): the section at distance `w` from
the rib wall is `g(w) = r − √(r² − (r − w)²)` high and runs from the boss
`x = x_c + √(R² − (t + w)²)` to the rib's end, integrated by Simpson's rule
with 4000 intervals.

### 2a. A larger radius over smaller earlier fillets (`over_smaller.rs`)

A pocket floor filleted at 2, then the vertical edges at 4: the larger ball
cannot run into the smaller floor fillet, the floor's fillet has to go round
the larger corner. The body should be the same in either order, so ours does
what a designer would do by hand:

1. the earlier rounds at the ends of the picked edges, with their tangent
   chains, are taken off (`defeature::remove_faces`), which gives the sharp
   edges back;
2. the picked edges are filleted;
3. the bare edges are filleted at their old radius: the propagation now
   takes them round the new corners.

Provenance goes back through all three steps, so an earlier round keeps its
face name. It runs only where the direct way is refused at a vertex, and its
own failure leaves that first refusal standing.

### 2b. A smaller radius onto larger earlier fillets (`onto_larger.rs`)

The top of a box filleted at 6, then an upright edge at 2: the smaller ball
touches the larger rounds along a curve that shrinks to a point, so no fillet
rolls there with tools and booleans. The wanted shape is the smaller ball
rolled down the crease of the two rounds until it runs out:

1. the earlier rounds, with their tangent chains, are taken off as in §2a;
2. the bare edges at their old radius and the picked ones at the new one are
   filleted together. The balls close the corners between them where they
   can, else patches and mitres do ([fillet-setback.md](fillet-setback.md)).

It is the body that all edges in one fillet, each with its own radius, give.
Earlier rounds, and corners no picked edge runs into, keep their faces. It
runs only where the direct way and §2a do not apply; when the corners do not
close, the first refusal stands.

### 3a. A convex edge cut by a hole

A hole (a reversed cylinder: the material outside it) that cuts a convex
edge splits it into pieces ending on the hole wall. `ends::end` tells a hole from an earlier concave fillet as it tells a
boss from a convex one (fewer than two tangent planes along it):

- **Deep notch:** the part of the section in the material (the triangle
  of the edge point and the two feet, which holds the ball's arc) fits
  inside the hole, less the margin. The tool runs on into the hole as at
  a boss (`End::Inside`): it removes air there, nothing more, and the
  boolean trims the fillet face by the hole wall. Not trimmed by the
  cylinder (that is for a boss's material).
- **Shallow notch** (the hole reaches less deep into the corner than the
  radius, as on fins on a 110 mm plate): the section never fits inside.
  The rolling ball would have to leave the side face and roll on the hole
  wall; instead the fillet runs straight across the notch, as one fillet
  over the gap, trimmed by the hole wall (`End::Across`). This needs the
  edge's piece on the other side of the hole, on the same line between
  the same planes, in the same fillet: the first of the two pieces' tools
  runs to the far piece's vertex, the other ends flush there. Without the
  other piece the end is refused with "the hole notches the edge less
  deeply than the radius; select the edge's piece on the other side of
  the hole too". Whether to run across such a notch or roll the ball along the hole wall is not decided by a measurement; running across
  keeps one straight fillet face along the fin, trimmed by the hole.

A concave edge that runs into a hole (a wall's root cut by a spotface, a
bearing seat) gets its tool cut by the hole's cylinder, so the added material
ends flush in the hole wall.
Kernel `a_fin_edge_notched_by_a_hole_is_filleted_across_the_notch`
(both depths, volumes by Simpson over the notch, one-piece refusal);
kangal-commands `tests/dress_up_after_edits.rs::a_longer_plate_finds_every_piece_of_a_split_edge`.

## 4. Sphere arcs (floor arcs of the radius of the fillet)

After the vertical edges of a pocket are filleted at radius `r`, the floor
has arcs of radius `r` at the corners. Tangency propagation from one floor
edge adds them (they are tangent to the floor lines). A ball of radius `r`
rolling along such an arc has its centre on the arc's axis: the arc's tool
revolves a section whose arc touches the axis, which `revolve` turns into a
sphere (radius snapped to 0 within `LINEAR`). Any other section reaching the axis
is refused; this case, with the ball's centre on the axis (`on_axis`), is
allowed. The result is the all-at-once body
again.

Chains are sorted by edge id before they are stitched, so the tool is the
same whichever edge of a chain was picked (the boolean was sensitive to the
order of the pieces).

## 5. Around the foot of a block boss (`foot_loop.rs`)

A closed concave loop around the foot of a block boss turns at the boss's
sharp vertical edges, which are convex. The same surgery serves the top of a
block with rounded corners and the foot of plates that cross (below). The ball rolls around that
edge: the blend is a **horn torus** (the ball pivoting about the sharp
edge, major radius equal to the minor radius) pieced to the two cylinders.
`Torus` is ring-only, and a boolean would have to intersect the patch with
the floor it only touches. So the loop is built by surgery:

- **When** (`foot_loop`): a loop on a planar floor, every edge of it picked
  and concave, its walls planes or cylinders square to the floor, one
  straight edge standing on each vertex, the walls there sharp and convex or
  smooth, and at least one sharp. Sharp corners whose standing edge is
  picked too go the usual way (three edges, one blend).
- **Along the walls** the exact cylinder or ring torus between the two
  contact lines.
- **At a sharp corner** `P`, the point of the standing edge at the height of
  the radius, is where all sections of the corner meet; the ball's foot runs
  round the corner on a circle of the fillet's radius. The face is the sector
  between the two walls' end sections of a fitted B-spline closed around the
  standing edge, with a collapsed row at `P` (`Surface::poles`).
- **Fit:** the contact lines must stay on their faces (`FaceGrid`), and the
  result passes `check_solid` (which finds the new loop of the floor crossing
  another feature's). The tests run the deep check too.

- **At a sharp hollow corner** between two flat walls (plates that cross) the
  two cylinders end on each other in a mitre.
- **Over a top** (a convex loop) the ball rolls inside. In a corner round wider
  than the ball it follows a torus; no wider than twice the ball that torus as a
  whole runs through itself, so its part is a sweep whose closed form is known
  (`tight.rs`, `revolved_sweep.rs`) and can be offset exactly for a shell. A
  corner as round as the ball gives a sphere. In a narrower one the ball cannot
  touch the round: the fillets of the two flat walls run on to their mitre, and
  the corner round ends on them.
- Walls that lean are not covered.

Added volume at each right-angled corner: the section `r²(1 − π/4)` turned a
quarter about the standing edge.

Elsewhere `vertices` refuses an element ending at a vertex where two
filleted edges meet and the two edges between the end face and the
element's faces have different convexity (`mixed_end`), with
`UnsupportedVertex`, for example where leaning walls meet other fillets.
Of a block boss foot, two edges that meet at a sharp corner end there in a
mitre, and a single edge ends flush with the boss's side walls. A chamfer around such a foot is refused: whether to mitre it or turn it around the corner is open.

### 5a. The odd edge first (`odd_first.rs`)

Three edges at a vertex, one of the other kind than the two others: the upright
hollow edge of an L and the two raised edges of its top. Neither the ball nor a
sphere turns there. With the odd edge filleted first (r1), the two others are
joined by an arc of radius r1 in their common face and are one tangent chain; the
ball (r2) goes round in a ring of major radius `r1 + r2` and minor `r2`, which
never folds. So the feature is made in two steps, both checked, and the faces are
told in terms of the body given: the ring is the corner's face.

Used where the two others have one radius; the odd edge may have its own (also
"Radius of hollow edges"). Not used: a vertex of more than three faces, an edge
that is odd at one end and not at the other, an odd edge that was not picked, a
patch asked for by name. There the patch of [fillet-setback.md](fillet-setback.md)
stays, and where no step can be made it is tried as before.

Removed by the top of an L with legs of 40: `(1 - pi/4) r2^2 (2 (40 - r1) + pi/2
(r1 + r2 (10 - 3 pi) / (12 - 3 pi)))`; 427.10223 for 5 and 5, 431.70763 for 3 and
5, 1119.62844 for 3 and 8 (`tests_cross.rs`).

## 6. Tests

Kernel (`fillet/tests_corners.rs`), every result through `valid`
(`check_solid`, `check_solid_deep`, naming, watertight, G1 along new edges):

- `all_inner_edges_of_an_open_box_at_once`: 8 fillets, 4 corners;
- `vertical_edges_after_the_floor_meet_it_in_vertex_blends`: the mitred
  floor, then the all-at-once volume, spheres at `z = floor + r`, corners
  named by the vertical edges' vertices;
- `floor_edges_after_the_vertical_edges`: one picked floor edge propagates
  to 8 edges with 4 sphere faces;
- `convex_top_edges_then_the_vertical_edges`;
- `a_smaller_radius_ends_on_larger_earlier_fillets`;
- `a_larger_radius_is_laid_over_smaller_earlier_fillets`;
- `fillet/tests_parts.rs`: a wall root running out into a spotface, the seat
  of a split bearing (its entry, and all its edges at once);
- `rib_roots_end_on_the_boss`, `a_convex_edge_running_into_a_boss_runs_out_on_it`;
- `one_foot_edge_of_a_boss_ends_flush_with_its_side_walls`,
  `the_foot_loop_of_a_block_boss_turns_around_its_corners`.

Session (`session_fillet_corner_tests.rs`), a housing built with Sketch,
Pad and Pocket and filleted through the Edge Fillet dialog:

- the floor (picked as a face) and the four wall edges at once, undo, redo,
  save and open;
- the floor, then the walls, then a boss and a rib on the floor and the rib
  roots at radius 2, with undo, redo, save and open;
- the foot of a block boss: two edges (a mitre), the whole loop, one edge.

## 7. Not built

- The ending on an earlier fillet or in a boss is worked out for line edges only
  (`ends::end` takes `Path::Line`): an arc or general curve needs its own
  section and end plane. `Corner` takes any three planes and directions, so a
  virtual corner of a curved edge can reuse `corner_tool` once its end planes
  are known.
- Chamfers around a sharp corner of a foot loop (§5).
