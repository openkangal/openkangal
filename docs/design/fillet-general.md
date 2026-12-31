# Design note: fillet and chamfer along general edges

- **Code:** `crates/kangal-geom/src/sweep.rs` (the swept surface),
  `crates/kangal-kernel/src/fillet/general.rs` (the surgery), the edge tool
  for a line between a plane and a cylinder in `fillet/mod.rs`
  (`ball_on_cylinder`). Tests: `fillet/tests_general.rs` and
  `crates/kangal-commands/tests/fillet/session_fillet_general_tests.rs`. Root loops (§7)
  in `fillet/root.rs`, tested in `fillet/tests_root.rs` and
  `crates/kangal-commands/tests/fillet/session_fillet_root_tests.rs`.
- **Frame:** [fillet.md](fillet.md) and [chamfer.md](chamfer.md) build
  every result from exact tool solids and booleans. That works where the
  fillet or chamfer face is a plane, cylinder, torus or sphere. Along an
  ellipse or a marched intersection curve the face is free-form. The
  booleans do not intersect free-form faces, so these cases are built by
  surgery on the B-rep instead.
- **Rule:** every result passes `check_solid`. Anything outside the cases
  below is refused with an error that names the edge, its faces and why.
- **Stored:** no surfaces or curves; the features store the picks and values.

## 1. The cases

| Edge | Faces | What happens |
|---|---|---|
| root of a tilted boss: one closed ellipse edge | plane / tilted cylinder (concave) | fillet: a swept face |
| the two rims (circles) of a bore face and the saddle where a small hole meets the bore (one to three edges, split by seams) | cylinder / cylinder (convex) | chamfer: rims by the tool method, the saddle as a swept face |
| vertical corners of a web pocket beside a boss: lines | plane / boss cylinder along its axis (concave) | fillet: an exact cylinder from the edge tool (§4) |
| floor edges of that pocket with the corners still sharp | floor / walls, ending on the boss cylinders | refused by name; fillet the corners first |
| the floor loop after the corners | plane / planes and cylinders, tangent closed loop | built, except for the case in §6 |

## 2. The swept surface (`Surface::Sweep`)

`SweepSurface` is a rational B-spline surface:

- **u, along the chain:** periodic cubic, interpolating the sections at the
  sample parameters. The domain is `[0, period)` and it is periodic.
- **v, across the chain:** a quadratic in Bernstein form,
  `S(u, v) = Σ b_j(v) X_j(u) / Σ b_j(v) W_j(u)`.
- **Rows:** rows 0 and 2 carry weight 1 and are the contact curves on face
  A and face B. Row 1 is the arc's middle control point, with weight
  `cos(θ/2)` where θ is the arc's opening angle. A chamfer has weight 1
  and its middle point at the segment's middle.
- **Each section is exact:** a fillet section is a circular arc, a chamfer
  section a straight segment.
- **Between sections:** the interpolation error is held below
  `FIT = 2e-8` mm. Samples are added until every check section between two
  samples lies within FIT of the surface.

The contact curves become edges of kind `Curve::Bspline`, a 3D cubic
B-spline. Both kinds take part in:

- evaluation, projection (nearest seed, then Newton) and transforms
  (mirror swaps the rows: `v → 1 − v`);
- tessellation, measure and export;
- the inspector ("Swept fillet face", "Spline curve") and the MCP state.

The intersection code refuses both kinds by name. A boolean on a body that
already has a swept face therefore fails with a clear error (§6).

## 3. The surgery (`fillet/general.rs`)

1. **Chain.** The selected edges, after tangency propagation, must form
   one closed tangent loop between the same two faces A and B. A uses the
   edges forward, B uses them reversed. The only other edges that may end
   at chain vertices are seams of A or B, and only iso-parameter seams.
2. **Sections.** At each sample point the section is computed in the plane
   normal to the edge:
   - **Fillet:** the ball centre is found by Newton (distance `r` from
     both faces, through the faces' own projections), and the feet are its
     projections.
   - **Chamfer:** on each face, the point at chord distance `d` from the
     edge point, within the normal plane. For length plus angle, the
     second point is where a ray at that angle meets face B.

   If no section exists at some point, the request is refused ("too large
   for the faces' curvature").
3. **Seams.** Each crossing of a seam of A or B with a contact row is a
   mandatory sample. The new face's own seam lies at the first crossing.
4. **Fit check.** No other edge of the solid may enter the region the
   sections sweep: the hull of each section (chain point `q`, contacts
   `pa`, `pb`, the arc's middle control point), widened by how far the
   faces bulge off the chords `q–pa`, `q–pb` and by half the gap to the
   next section. Otherwise the request is refused as not fitting, with the
   faces named. A ball of the section's reach (`max(|pa − q|, |pb − q|)`)
   around `q` is only the quick first test: it also holds material behind
   the faces, so alone it would refuse an outer root fillet of a shelled
   tee wider than the wall because of the branch's bore.
5. **Rewrite.**
   - The seams are shortened to their crossings.
   - The contact rows are split into edges at those crossings.
   - In A, the chain's co-edges are replaced by the row-0 pieces
     (forward). In B, they are replaced by the row-2 pieces (reversed, in
     reverse order).
   - The new face gets one loop: the A pieces reversed, its seam forward,
     the B pieces forward, its seam reversed. Its orientation comes from
     `n · (nA + nB)`.
   - The chain edges and unused vertices are dropped, then `check_solid`
     runs.
6. **Feature level.** Analytic edges in the same request are built first
   by the tool and boolean method. The chains are then located again in
   that result by geometry and swept one after the other. Naming:
   - A and B are reported as modified.
   - The swept face is `Fillet { edge, merged }` or
     `Chamfer { edge, merged }`, covering every edge of the chain.

## 4. A line between a plane and a cylinder

Here the edge is a ruling of the cylinder, so the fillet face is an exact
cylinder of radius `r`. In the plane normal to the edge, the ball's centre
lies on two curves:

- the plane's offset line, at distance `r` on the ball's side;
- the circle of radius `R ∓ r` about the axis. Which sign depends on which
  side the material is and on convexity.

The root nearer the planar estimate is taken. The feet are its projections
onto the plane and onto the circle. The rest of the edge tool (prism, caps,
booleans) is unchanged.

## 5. Tests

**Kernel (`fillet/tests_general.rs`).** Volumes are checked against an
independent integration over the exact geometry. None of it uses the
swept surface.

| Test | Geometry | Independent volume | Agreement |
|---|---|---|---|
| `fillet_around_a_tilted_boss` | plate and a Ø30 boss leaning 30°, R2 and R0.5 | tube formula around the exact spine (offset plane ∩ cylinder of radius R + r), polar in the normal plane, ρ from r to the first hit of plate or boss | about 3e-9 relative |
| `chamfer_where_a_hole_meets_a_bore` | Ø4 hole into a Ø40 bore, d = 1 and 0.5, the bore's seam away from the hole or through it | tube formula around the analytic saddle curve: chamfer points found by root search on the circle of radius d, re-entry roots of both cylinders as the lower bound | about 1e-7 relative |
| `fillet_between_a_plane_and_a_cylinder`, `fillet_the_straight_edges_of_a_d` | concave pocket corner and the convex edges of a D | Green's theorem on the section (segment, ball arc, wall arc), times the depth | 1e-9 |
| `pocket_corners_then_its_floor` | a pocket closed by two bosses: corners R2, then its floor loop R0.5 | validity only (`valid`: deep check, watertight, tangency) | n/a |

Refusals are checked in words: a radius too large, a chamfer reaching
past the hole's wall and an open chain.

Part of the saddle with Minimal propagation is checked edge by edge against
the same integral over the edge's own range (1e-6), and both rows of contacts
lie at the chamfer's distance from the edge.

**Session (`session_fillet_general_tests.rs`).** The parts are built step
by step through the dialogs, then dressed up:

- the bore face chamfer;
- the grease hole saddle alone;
- the pump cover boss root R2. The added 119.099 mm³ matches the kernel's
  independent integral; the ellipse does not depend on the plate height.
- the rod pocket corners.

Each case also checks undo, redo, save and open. Refusals are checked in
words.

In `measure`, the loop integral solves a 2 × 2 system for `dv/dt`: the
projection of the tangent on `S_v` is only right for orthogonal parameter
lines. The chamfer volume above checks this.

## 6. Limits

- **The floor loop of a web pocket whose long walls are not parallel, after
  its corners,** can fail in the boolean of the floor tools ("an intersection
  was missed"). With parallel walls the same order works
  (`pocket_corners_then_its_floor`). `rod_web_corners_then_its_floor` is an
  ignored kernel test that reproduces it.
- **Performance.** The kernel takes about 2.5 s for a tilted boss root
  (brute-force projection seeds; the fit is recomputed every refinement
  round).
- **The chamfer distance is a chord in the plane normal to the edge**, not
  a length along the face.
- **Cones.** A closed curve where a plane cuts a cone off its axis (the root
  of a tilted drafted boss) is a closed chain and is swept like a cylinder's
  (`fillet_around_a_tilted_cone_boss`); circles about the cone's axis are
  tori (fillet.md). Open curves on a cone are swept as open chains (§8). A
  generator's fillet is the same sweep (its spine, offset plane ∩ offset
  cone, is a conic, not a line), so the tool method cannot take it.
- **Not covered:**
  - chains with other edges ending on them;
  - chains that change convexity;
  - corner blends where a general chain meets other fillets.

## 7. Root loops

The root of a blade on a hub is a closed loop of edges. One face, the
hub `B`, is the same along the whole loop; the other face changes at
every corner of the blade: inner arc, end, outer arc, end. No closed
chain between two faces exists, so §3 does not apply. The whole loop is filleted; a single picked edge propagates only along smooth
continuations. Here every edge of the loop must be picked; a partial pick
is refused with "select every edge of the loop". When every edge is
picked, the loop's own reason wins over the reasons found walking around
the edges' other faces, so a whole pick is never told to select every
edge; a partial pick of a true loop is told to, ahead of those
other reasons (`NotRoot::found`).

**Webs on a boss.** The web of a link standing on a cylindrical
boss whose axis crosses it has the same kind of loop: two lines on the
web's top and bottom, two arcs on its sides, four convex corners at the
web's edges along x. These edges are lines and circles, but the
tool method cannot turn the corners ("would have to
turn around a sharp edge of the other convexity"). `fillet` sends a
loop of lines and circles to the root sweep too when `root::
sweeps_analytic` holds: every loop edge concave, every corner edge
convex and not square to `B` (a block boss's foot, whose corner edges
are square to the plate, keeps the tool method and its refusal).

**Recognition (`root::root_loop`).** Walk the edges of `B` from the picked
edge, through vertices where exactly one other edge `L` leaves `B`. The
loop is accepted when:

- it closes;
- every corner is convex;
- each `L` is a straight blade edge;
- no face repeats.

A loop with a concave corner, a curved `L`, or a `B` seam inside a corner
is refused, with that reason.

**Runs.** Between two corners the fillet runs on one face pair `(A_k, B)`.
Its sections are exact rolling balls (`general::ball`). They continue past
the run's ends by Newton on both surfaces, until the ball's contact on
`A_k` reaches `L`. That point is the junction, found by bisection.

**Corners.** At a corner the ball turns about `L` (as a tube of radius `r`)
from `A_prev`'s normal to `A_next`'s, staying on `B`'s offset. Each corner
section is a circular arc:

- tangent to `B` at the ball's foot;
- ending on the straight blend between the two junctions.

Where the corner allows it the pivot is exact (`CornerMode::Exact`): the
ball's centre lies at distance `r` from `L` and from `B`'s offset, its
contact on `L` is the centre's foot, and the section is the ball's arc
from that foot to its foot on `B` (Newton for the position along `L`).
This needs the contact to climb steadily along `L` from one junction to
the other (checked on 64 sections, `CornerGeo::works`). Where it does not
(some corners of a twisted blade dip a little), the simpler blend
(`CornerMode::Even`) is used: the contact on `L` moves evenly between the
junctions.

**Folding corners (`CornerMode::Hull`).** Where neither works, the true
fillet folds over `L`: the ball's contact runs back down the edge (a
web on a boss tilted to 75 degrees: at two corners the contact goes from
5.15 down to 0.57 and back up to the next junction at 0.83). The other way trims the folded part of the rolling-ball corner against the neighbouring run,
which leaves a crease that one swept face cannot carry. The corner is
blended instead, still as one piece of the sweep:

- the section's point on `L` is the ball's contact held between two
  lines, one leaving `xa` and one reaching `xb`, each taking 5 % of the
  climb, so it climbs steadily from junction to junction and equals the
  ball's contact wherever that climbs steadily too;
- the section is a conic (a rational quadratic) in the plane of that point,
  the ball's foot on `B` and the ball's centre: tangent to `B` at the foot,
  and leaving `L` square to the ball's direction about `L`, on the plane
  that touches the blade only along `L` (an arc tangent to `B` through the
  held point, as in `Even`, dips into the blade there);
- where the held point is the ball's contact the conic is the ball's arc,
  so the corner is the exact pivot wherever it can be and meets both runs
  tangentially.

Every section must exist and stay out of the blade (checked on 64
sections). Only if this fails too is the loop refused: "at a corner of
the loop the fillet would fold over the blade edge (the rolling ball's
contact runs back down the edge; not supported yet)".

The fillet face therefore touches `L` between the two contacts. There the
face climbs the blade edge: the climb is a piece of `L`, which belongs to
the face whose contact meets `L` lower. `L` is shortened to the higher
contact.

**Surface.** All sections form one periodic sweep
(`SweepSurface::interpolate_pieces`). The smooth pieces meet at C0 joints
(triple knots) at the junctions. Projection keeps its Newton steps between
two joints and retries on the neighbouring piece. Both rows are cut at the
same parameters, so the face tessellates on its grid. At an exact
pivot the contact pauses on `L` at the junctions, so the B-spline of the
climb barely moves there and its tangent is noise; edge sampling
(`uv::sample_edge`) leaves out B-spline samples closer than
`100·LINEAR` to the previous one or to the end, which keeps the mesh
watertight (both faces of an edge share its samples).

**Fit.** A radius the loop cannot take (a contact that leaves its face, a
corner wider than the blade end) is `DoesNotFit` with the faces of the
edge where it fails.

**Chamfer.** A root loop is refused with "a chamfer cannot run around a
loop whose faces change at corners yet (Edge Fillet can)".

**Arcs that end on a face not through their axis.** A bore arc
cut by a keyway ends on the keyway's walls, planes parallel to the axis
but not through it. The fillet or chamfer tool of such an arc now runs on
past the end face (`Cap::run_on`), and the boolean trims it flush in the
wall.

**Tests.**

- `tests_root.rs`, `blade_root_loop_is_filleted_around_its_corners`: a
  hub with one blade, R1.5. It checks:
  - the deep check, watertightness and closedness;
  - tangency along every fillet edge except the four climbs;
  - that no sharp root edge is left;
  - the added volume, bounded by an independent integration. The lower
    bound is the exact ball sections (Pappus: section area times the
    path of its centroid) along the two long sides, away from the
    corners. The upper bound adds the corners, the ends and the short
    sides at the largest section. Bounds 22.4 < 30.73 < 61.8.
- `blade_root_loop_refusals_say_why`.
- `tests_link.rs`: the web 30 x 40 on a Ø50 boss whose axis is
  turned about x.
  - `root_loop_on_a_square_boss_is_filleted_around_its_corners`: 90
    degrees, R3, with the boss's seam splitting the side arcs (six edges)
    and away from the web (four edges). Same checks as the blade test; the
    added volume lies between the exact ball volume along the runs (each
    kept 2r clear of the corners) and that plus a corner bound, both
    seams agree to 1e-6, and the display mesh (512) agrees with the exact
    volume to 1e-4. Added: 178.215 (the runs alone, by Pappus on the side
    arcs and section × length on the lines: about 176).
  - `root_loop_on_a_tilted_boss_is_filleted_around_its_corners`: 75
    degrees (boss 60 long), two folding corners blended; the same checks
    and volume bounds as at 90 degrees. Added: 169.411.
  - `partial_root_loop_pick_asks_for_the_whole_loop`: a partial pick at
    75 and at 90 degrees is told "select every edge of the loop".
- `bore_arcs_ending_on_keyway_walls_are_filleted` and `_are_chamfered`:
  exact removed volumes by polar integration.
- `port_root_fillet_that_does_not_fit_names_the_faces_it_would_cut`.
- Session (`session_fillet_root_tests.rs`), built step by step:
  - the hub;
  - the bore and the keyway;
  - the bore chamfer 0.5;
  - Plane.1 tangent to the hub;
  - the blade padded 70 with Up to next back onto the hub;
  - a crown of 7.

  Every step's volume is checked against a hand formula. The root
  fillets of two blades (one split by the hub's seam) together add
  2 × 30.7264, the kernel's value. A single edge names its own two faces.
  Each case also checks undo, redo, save and open. Port roots R4
  are checked against Pappus to 1e-9. The R4 fillet on an R31
  port names the four cube side faces.
- Session (`session_fillet_link_tests.rs`): boss Ø50 x 44 on the zx
  plane, web padded Up to next onto it (volumes by hand). The root loop
  R3 through the dialog (a partial pick asks for the rest) adds the
  kernel's 178.215; undo, redo, save and open. At 75 degrees (a Line through two Points, Plane.1 at 75 degrees about it,
  boss 60 long, web Up to next; volumes by hand), the root loop R3 adds
  the kernel's 169.411 (`link_web_root_loop_fillet_on_a_tilted_boss`).

**Limits.**

- **Performance.** `solid_properties` of a root fillet face takes a few
  seconds. The area moments converge slowly where the corner sections
  nearly lie along `L`; volume terms converge at once. A face trimmed by
  its whole parameter rectangle uses a direct area integral
  (`measure::sweep_rectangle`).
- Concave corners, curved blade edges at a corner, variable radius, and
  chamfers around root loops are refused.
- **Folding corners are blended, not trimmed.** Trimming the folded
  rolling-ball corner against the neighbouring run would leave a crease; here the
  corner is a smooth blend (`CornerMode::Hull`) that stays within the
  corner bound of the tests. The exact trimmed corner needs the corner to
  be cut by the runs' faces instead of one sweep.
- **Root loop after its corner edges are filleted** (the flange edges of
  a web filleted before its root loop) is refused: "the loop's faces
  meet smoothly at a corner (its corner edge was filleted before; not
  supported yet)" (`root_loop_after_flange_fillets_is_refused_clearly`).
  `check_loop` compares the outward normals of the two faces where the
  loop changes face. The `Hull` patch does not carry over: it pivots the
  ball about a corner line `L`, and here there is none. The loop runs
  straight from the web face onto the flange fillet's cylinder,
  tangentially (`xa == xb`, `phi = 0`). Supporting it needs three
  things. First, a sweep whose run junctions meet without a corner
  piece: a zero-length corner, with the section passed straight from
  one run to the next. Second, a run along each fillet cylinder: its
  ball rolls between the boss and a cylinder, not a plane. Third, the
  tiny edges the flange run-outs leave on the boss merged into the
  run. Each flange fillet meets the boss along three edges: a circle
  piece about 1.4e-3 long (the tangent touch), the marched curve, and a
  line about 7.7e-4 long. These meet at small kinks, so the loop is not
  smooth inside the run.
- **Junction loops over tangent faces:** the
  ring where a spout (a tube swept as two half faces) meets a body of a
  cylinder, an R8 corner round and a cone. Neither model fits: a chain
  (§3) lies between two faces, a root loop (§7) has one face `B` and
  changes its other face at sharp corners about a line `L`; here the
  faces change on both sides across smooth (tangent) edges, so the loop
  walked around any one face meets another face twice. `smooth_junction`
  recognises such a loop (closed, tangent-continuous, only edges whose
  two faces are tangent at the vertex, or seams, end on it, more than two
  faces) and the refusal says so: "the edge is part of a closed loop
  along which the faces change smoothly ..."
  (`fillet_of_a_junction_over_tangent_faces_says_why`, kangal-commands
  `tests/faucet_body.rs::the_spout_junction_fillet_says_why_it_is_refused`).
  Supporting it is the chain surgery of §3 with each side a set of
  tangent faces instead of one face: the ball between the two sides
  touches whichever face of a side is nearest (its foot found on each
  face, kept inside that face's bounds); each contact curve is split
  where the smooth edges of its side cross it, those edges shortened to
  the crossing as seams are now, and each face of a side gets its piece
  of the contact curve. The sections themselves are as now (the sides
  are G1, so the ball is unique).

## 8. Open chains, and rims no torus can follow

**Open general edges.** An edge that is not a line or a circle and ends at
vertices (the top edge of a wall with a styled outline, the vertical edge
where a spline wall meets a flat one) is swept along its open tangent chain
by `open::sweep_open` ([fillet-variable.md](fillet-variable.md) §3), as a
fillet or a chamfer (`general::Kind`). `routes::through` finds the chain,
closed or open. Only a loop that adds material around corners is still
asked for as a whole (`routes::adds_material`, §7). The edges round an
earlier fillet are a loop too, but its faces are tangent along two of them:
such an edge adds nothing, whatever sign the rounding of its normals gives.

**Rims round a corner of the same size as the ball.** The rolling ball on an
arc of radius `R` sweeps a torus of major radius `R - r`. From `r = R/2` on
that torus meets itself, and `Surface::Torus` is ring-only: a rim filleted 3
over corners of 5 is such a case. The wanted part of the torus is sound, so
`routes::swept_instead` sends the whole tangent chain of such an arc to the
sweep (`turns_over`: the ball's centre on the edge's side of the axis, off
it, no farther than `r`). Exactly on the axis the tool's sphere stays
(fillet-corners.md §4); past the axis the ball does not fit, and the refusal
says to stay below the round's radius.

**Not built:** another selected edge that ends where an open free-form edge
does (`routes::MET`). Rounding the edges standing there first joins the
selected ones into one smooth chain, which the message says.

Tests: `fillet/tests_open.rs` (volumes against the parallel curves' lengths
and Pappus), `fillet/tests_parts.rs` (a wall root cut by a spotface, a split
bearing seat).

## 9. Tight bends: the planes fold over

A section lies in the plane square to the edge at a chain point `q`. On the
inner side of a bend those planes meet at the edge's centre of curvature.
With the ball's centre `c` there or past it, `c` stands still or runs back
while `q` goes on, and the contacts with it: the surface folds although the
ball still fits between the faces. A flat rim reaches this only when the
ball is as large as the bend; under a free-form top it comes earlier.

`fillet/spine.rs` looks at 1024 places of every chain edge how fast `c`
goes on: `1 - (c - q)·dt/dσ` of the chain point's speed (`t` the tangent,
`σ` the arc length). Where that falls under 0.2, the edge is taken along
the centre's own path instead: `follow` marches the ball's centre from one
end of the edge to the other in steps that turn by less than `TURN`, and
the chain parameter runs along the path by length (`Spine::at`). The
sections are then cut square to that path, where planes do not fold. Past
the ends of an open chain the sections stay square to the edge. Chamfers
and variable radii do not use a spine.

**Sections** (`fillet/fit.rs`, `Sections`) are found once each and several
at a time: a section halfway between two samples is first the check and
then, where the fit is off, the new sample.

**Where the seam meets the rim**, a point is taken as the vertex within half
of `tol::LINEAR`; free-form faces cut by marching end there 1e-7 to 3e-7
apart.

Tests: `fillet/tests_freeform.rs` (an egg with a flat and a free-form rim,
up to 0.97 of its tightest bend).
