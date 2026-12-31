# Design note: edge fillet, constant radius (kernel part)

- **Code:** `crates/kangal-kernel/src/fillet/` (`mod.rs` operation, `poly.rs`
  convex polyhedra, a copy of the chamfer's, `tests.rs`). The feature,
  command and dialog: features.md §10.
- **Frame:** the chamfer's ([chamfer.md](chamfer.md) §7): tool solids and two
  booleans, the same vertex handling, propagation, naming and fit check.
- **Rule:** a fillet returns a solid that passes `check_solid` (and, in every
  test, `check_solid_deep`) or a `FilletError` naming the edge, vertex or
  faces involved. Never a broken solid, never a solid whose faces were
  silently consumed.

## 1. API

```rust
pub fn fillet(solid: &Solid, edges: &[EdgeId], radius: f64)
    -> Result<Filleted, FilletError>;
pub fn fillet_with(solid: &Solid, edges: &[EdgeId], radius: f64, options: &FilletOptions)
    -> Result<Filleted, FilletError>;
pub struct FilletOptions { pub minimal: bool }

pub struct Filleted { pub solid: Solid, pub faces: Vec<FilletFace>, pub edges: Vec<EdgeId> }
pub enum FilletFace {
    Input { face: FaceId, modified: bool },        // an input face, trimmed or not
    Fillet { edge: EdgeId, merged: Vec<EdgeId> },  // the cylinder / torus of an input edge
    Corner { vertex: VertexId },                   // the sphere patch where three fillets meet
}
pub enum FilletError {
    NoEdges, BadRadius, UnknownEdge(e), InvalidInput(defects),
    Unsupported { edge, faces, what }, UnsupportedVertex { vertex, faces, what },
    DoesNotFit { faces }, Boolean(BooleanError), InvalidResult(defects),
}
```

- **Propagation** as for the chamfer: tangent
  continuations (within 1e-7 rad, sharing a face) are added;
  `Filleted::edges` lists the requested edges first.
- **Minimal propagation** (`FilletOptions::minimal`):
  only the requested edges. Where a straight edge goes on tangentially into
  an edge left sharp, its tool stops on the plane ⟂ the edge at the vertex
  (`Cap::stop`, the cap on the continuation's other face), leaving a step
  face (`FilletFace::End`, named as a fillet corner), as the chamfer's
  Minimal does. A filleted arc that ends where its edge goes on
  tangentially is refused with the reason (not supported yet).
- **The reference differs** (measured; cases
  `fillet_minimal_tangent_end`, `_r4`): a 40 long top edge of a 10 high
  plate going on into a quarter circle of radius 10, radius 2 removes
  36.615 and radius 4 150.025, i.e. the prism along the line (34.336,
  137.35) plus a straight run-on over the arc until the section has left
  the material (2.279, 12.679 computed: matches to 1e-3), with no step
  face (8 faces, not 9). A run-on tool was tried: its fillet cylinder
  meets the arc's cylinder at a point where both are tangent to the side
  face (a singular intersection), and the booleans refuse it. The run-on
  needs booleans that handle such a tangent point.
- **Edges to keep and Limiting element(s)** (under More) are built
  by the other engine: [fillet-options.md](fillet-options.md) §4 and §5.
  Measured: radius 12 on the top edge of a 10 high block is refused;
  with the bottom edge of that side kept, the reference makes a round tangent to the
  top that passes through the kept edge (the side face is consumed; 6 faces,
  section area 29.113 matches that circle). That is a fillet of another
  construction: one face tangent, one through a kept edge.
- **Naming** as for the chamfer: `kangal-core` names an `Input` face by its old
  name, a `Fillet { edge }` face by the input edge, a `Corner { vertex }`
  face by the vertex. Collinear pieces of a chain give one fillet face
  (`merged`).

## 2. Method

The rolling ball of radius `r` touches both faces of an edge. In the section
at an edge point `O` (outward normals `nA`, `nB`, directions into the faces
`uA`, `uB`, angle `α` between them — the material of a convex edge, the air
of a concave one) the ball's centre is `C = O + b·r / sin(α/2)` (`b` the unit
bisector of `uA`, `uB`) and it touches the faces at `TA,B = O + uA,B·r·cot(α/2)`.

1. **Edge tool**: the section `TA → arc about C → TB → TB ± nB·h → O − b·1.5h →
   TA ± nA·h → TA` (`h = r/2`; `+` outside the material for a convex edge,
   `−` inside it for a concave one) swept along the edge. Its only face
   inside the material is the fillet face; the sides at `TA`, `TB` are ⟂ the
   faces, so the tool touches each face only along the tangent line.
   - line between planes: `prism` of the section (the arc becomes a
     cylinder); ends ⟂ the edge are the prism's caps, oblique ends clip a
     longer prism by the end faces' half-spaces (`poly::convex_polyhedron`
     and one `intersect`);
   - circle or arc between a plane ⟂ the axis, a coaxial cylinder or a
     coaxial cone (any two of them but two cylinders; two cones too):
     `revolve` of the section in the meridian plane (the arc becomes a ring
     torus; a full turn for a closed edge, the arc's angle otherwise). In
     the meridian plane each of these faces is a straight line, so the
     section of the ball between the local normals is exact and the ball
     touches a cone along the whole circle.
2. **Ends**: on the plane of the third face at each end vertex (as for the
   chamfer; exactly on that face, handled as coincident faces).
3. **Corner tool** where three filleted straight edges between three planes
   meet: the ball touching the three planes (`C` at distance `r` from each)
   is the vertex blend. The tool is the cell bounded by the three planes
   through `C` ⟂ the edges (vertex side) and the three face planes moved by
   `r` (at the first depth, see 5) outward (convex) or inward (concave),
   minus the ball (a cell
   reaching `2r` would cut through walls thinner than `2r`:
   fillet-corners.md §1). The edge tools
   still run to their end faces; inside the cell the corner tool covers them
   (each cylinder contains the ball, so the cell minus the ball contains the
   part of every edge tool there). The sphere is tangent to each edge's
   cylinder along the circle in the cut plane. The ball's poles and seam are
   placed outside the cell.
4. **Tangent chains**: the tools of a chain are **stitched**, not united. At a
   junction the line's cylinder and the arc's torus are tangent along the
   whole section arc, a contact the general surface intersection refuses
   ("surfaces tangent along a curve"). Both pieces end in the identical
   section on the junction plane (the arc's meridian, ⟂ the line), so the two
   caps are dropped and their vertices and edges welded (`stitch`), then
   checked by `check_solid`. One tool per chain goes into the booleans.

5. **Depth.** `h = r/2` is the first try. In a thin wall such a tool comes out
   on the other side, two tools on opposite sides of a web cross in it (a
   turbine disc with a web of 8.5 mm took 12 mm on both sides, 13 mm on one
   only), and at the foot of a slender pin it passes the axis. So a refusal
   that may be due to the depth (it does not fit, a boolean failed, the result
   is not valid, the tool could not be built) is followed by `h = r/10` and
   `h = r/50` (`fillet/depth.rs`, `tool_reach.rs`); the corner cell of 3
   scales along, reaching `2h` past the faces. The fillet face is the same at every depth.
   Where none fits, the refusal that names the faces in the way is told. An
   operation the user stopped is not tried again.

Then `result = (solid − ∪ convex tools) ∪ (∪ concave tools)`, the face history
composed, and the fit check of chamfer.md §4 applied unchanged: every face
not next to a filleted edge or an end cap unchanged, every face next to one
still one face, every fillet and corner face one face, no auxiliary tool face
left. Otherwise `DoesNotFit { faces }`.

The booleans meet the tangent contacts exactly: plane / cylinder along a
line, plane ⟂ axis, coaxial cylinder or coaxial cone / torus along a
circle, sphere /
cylinder (centre on the axis) along a circle, and isolated tangent points
(torus / side plane at a chain junction) with a non-flat Hessian.

## 3. Cases

| Edge | Faces | Fillet face | Tested |
|------|-------|-------------|--------|
| line | plane / plane, convex or concave, any angle (30°–150° tested) | cylinder | box edge, L inside edge, wedge prisms, oblique end faces |
| circle, arc | plane ⟂ axis / coaxial cylinder, convex or concave | ring torus | cylinder top, hole rim, boss foot and top |
| circle, arc | coaxial cone / plane ⟂ axis, cylinder or cone, convex or concave | ring torus | frustum rims, drafted boss foot and top, cylinder with a conical tip, pin in a funnel (`tests_cone.rs`); the drafted stadium lever top (lines and cone arcs, kangal-commands `tests/faucet_body.rs`) |
| three lines at a vertex of three planes, same convexity | — | sphere | box corner, all edges of a cube, concave corner of a stepped cube |
| two lines at a vertex of three planes | — | (two cylinders meeting in an ellipse: a mitre) | box top corner |
| tangent chain of lines and arcs | as above | cylinders and tori, G1 | rim of a rounded pad (convex) and of a rounded pocket floor (concave), open chain line–arc–line ending on side faces |

The tool method does not build the following. Some go to other ways (the sweep
of [fillet-general.md](fillet-general.md), the corners of
[fillet-corners.md](fillet-corners.md) and
[fillet-setback.md](fillet-setback.md)); the others are refused with
`Unsupported` / `UnsupportedVertex`, never built as a broken solid:

- edges on spheres or tori, seams, faces tangent along the edge: refused;
- straight edges on cones (a generator), ellipses and intersection curves:
  swept (fillet-general.md); a straight edge between a plane and a cylinder
  has its own tool (fillet-general.md §4);
- a fillet on a **spindle torus**: the ball's centre is not farther from the
  axis than `r` (a boss of radius `R` filleted with `r ≥ R/2`; the floor edge
  of a pocket corner of radius `R` with `r ≥ R/2`). The kernel's torus is
  ring-only, so these rims are swept (fillet-general.md §8);
- convex and concave filleted edges meeting at a vertex, and more than three
  filleted edges at a vertex: a corner patch (fillet-setback.md) or a refusal;
- a filleted edge ending at a vertex of more than three faces or on a curved
  face (except on earlier fillets and edges running into a cylindrical boss:
  [fillet-corners.md](fillet-corners.md)), corners of three edges where one is
  an arc, an arc ending on a plane that does not contain its axis, an end face
  nearly parallel to the edge, a corner whose ball does not fit between the
  edges.

## 4. Limits

- Tools are local (as for the chamfer): other material within the reach of
  even the shallowest tool (§2, "Depth") makes the fit check refuse the
  fillet rather than cut it.
- Fillets that run into each other along a face are refused when they overlap,
  unless a ridge is asked for (§8). Two parallel edges exactly `2r` apart
  are made: the rounds meet along a line, tangent to each other, and the face
  between them is used up (`run_into_each_other`); so are both rims of a rod
  as long as its diameter. Two parallel edges of a flat face less than `2r`
  apart (the top edges of a 4 mm rib at R2) give "does not fit"
  naming the face, with the reason that the fillets meet across it
  (`w_fillet_full_round`, kangal-model `dress_up.rs`, `full_round`). The Edge
  Fillet does not remove the face; a full round over a rib is the Tritangent
  Fillet ([fillet-tritangent.md](fillet-tritangent.md)). Two edges at a vertex
  give the mitre of the two cylinders, not a vertex blend.
- Each fillet is two or three booleans per kind (plus one `intersect` per
  oblique-ended line, one `subtract` per corner).

## 5. What the kernel lacks

- **General torus / cylinder (and torus / torus) tangency along a curve**:
  the intersection layer refuses surfaces tangent along a non-analytic
  curve. `stitch` avoids it inside a chain; a chain meeting another fillet
  across a junction would need it.
- **Spindle and horn tori** (`R ≤ r`): the torus is ring-only. Large fillets on
  small bosses and pocket corners are swept or built by surgery instead.

## 6. Tests (`fillet/tests.rs`)

Every result goes through `valid`: `check_solid`, `check_solid_deep`, one
naming entry per face, closed, watertight tessellation, and **G1 along every
new edge**: the outward normals of a fillet face and each face of its input
edge, of two chained fillet faces and of a corner face and its neighbours
agree (to 1e-9) at five points of each common edge. Volumes against closed
forms by tessellation at 512 segments (1e-4):

- section area `r²(1 − π/4)` (right angle), `r²(cot(ψ/2) − (π − ψ)/2)` at
  angle ψ; centroid `r(5/6 − π/4)/(1 − π/4)` from each face; tori by Pappus;
- box edge (`V − r²(1 − π/4)L`, 7 faces, cylinder axis and radius, which
  faces are modified), concave L edge (reversed cylinder at the ball's
  centre), oblique end faces of a trapezoid pad, wedges at 30°, 60°, 120°,
  150°;
- box corner (`A(a + b + c − 3r) + r³(1 − π/6)` removed, 10 faces, a sphere
  patch with three edges at the ball's centre, named by the vertex); every
  edge of a cube (26 faces, 8 corners); concave corner; mitre of two edges
  (`A(a + b) − r³(5/3 − π/2)`, an ellipse edge);
- cylinder top (torus major `R − r`), hole rim, boss foot and top together;
- cones (`tests_cone.rs`): frustum top and bottom rims, the concave foot and
  convex top of a conical boss, a cylinder with a conical tip (convex) and a
  pin in a funnel (concave), each against Pappus on the section between the
  two meridian lines and the arc;
- chains: rounded pad rim from one straight edge (8 edges, 4 tori), rounded
  pocket floor (concave), open line–arc–line chain ending on side faces;
- chains of operations: fillet, fillet again, drill through the fillet;
- refusals: radius equal to and beyond a face's width and overlapping fillets
  on a thin face (`DoesNotFit`), a spindle torus, a sphere cut flat, seam, plane /
  cylinder line, mixed convexity at a vertex (`UnsupportedVertex` naming the
  vertex and its three faces), bad radius, unknown edge, no edges;
- little room behind the edge (`tests_reach.rs`): both sides of a thin web, the
  foot of a slender pin, the inside of a thin tray;
- 8 random rotated boxes (one edge or a corner, random sizes and radii).

## 7. As many as go, and the largest that fits

One edge without room must not take the other rounds with it. `leave_out.rs`
makes as many of several rounds or chamfers as go together. The unit is a
tangent chain (with Minimal propagation an edge): it is made whole or not.

1. All together are tried first; mostly that is the end.
2. Up to three times the chain the refusal names is left out: the one with the
   edge, the last one at the vertex, or the only one whose faces are among
   those that do not fit. Of chains that meet, the one picked first stays.
3. Where that does not help, halves are tried, each together with what was made
   before. One bad chain of 10 takes 7 tries, of 40 takes 11.
4. Each one left out is tried once more with all that were made; the order in
   which they were tried does not decide.

The tries are bounded by number (80), not by time, so that a part gives the
same result on every machine; what was not tried is named as such. When none
can be made, the refusal is that of all together, as before.

**Who uses it.** The update of an Edge Fillet, a Variable Radius Fillet and a
Chamfer (`dress_up/partly.rs`): the feature is made with a warning
(`warn_dress_left_out`) that names every chain left out. The picks are kept,
so the round returns with the room for it. In the dialog nothing is left out
unasked: the refusal stands, with the button "Go on without the failed edges".
Copies by a pattern are made whole or refused.

**Kept by the feature.** `ChamferObject::Except` is an edge left out, with its
tangent chain; `ChamferObject::All` every edge with a crease of more than half
a degree, found anew at each update, hollow ones first, without the edges of
faces earlier rounds and chamfers made. Both stand behind the picked objects,
whose places number the faces.

**How much room there is** (`fillet/largest.rs`). On a flat face a ball of
radius r touches at `r / tan(a/2)` from an edge with the angle a between its
faces. With w the way square to the edge to the next one, `r = w tan(a/2)`; when
that edge is rounded too, `r = w / (1/tan(a/2) + 1/tan(b/2))`: half of 20 at a
cube. Inside a hollow cylinder or sphere the ball is smaller than the hollow.
Sixteen places on each edge are looked at. This is an upper bound told beside
"does not fit", not a promise. "Largest that fits" starts there and makes the
round: the largest found by seven halvings, rounded down to two digits and
made once more. A radius is never changed unasked.

**Hollow edges** may have a radius of their own (`FilletOptions::hollow`),
given to the kernel as the size of each such chain.

## 8. Fillets that run over something

A convex tool takes only what lies outside its ball, so what else it meets
decides whether the result is a fillet (`fillet/verify.rs`):

- **A hole, a slot, a side** that the contact line runs over is cut shorter and
  may part the face or the fillet: the body is the one of a fillet made before
  the hole. Accepted when no side of a tool is left in the result (it would stand
  in a boss that is in the way), every face is still there, and each fillet still
  touches both faces of its edge smoothly somewhere. A fillet that has eaten the
  face all along its edge is refused as before. Chamfers follow the same rule
  (`chamfer/verify.rs`), their line on each face taken for the contact.
- **A round hole beside a concave edge** would be closed by the fill. Its
  cylinder is cut out of the tool (`fillet/holes.rs`), as that of a boss is, and
  its wall goes on through the fillet. Only holes in flat faces with a whole
  round rim, not one whose rim is filleted in the same step.
- **Two fillets wider than the face between them** cross in a ridge. With web w
  and radius r it lies `r - sqrt(r^2 - (r - w/2)^2)` below the face and bends by
  `2 asin((r - w/2) / r)`. A sharp edge is not what a fillet promises, so it has
  to be asked for (`FilletOptions::ridge`), and only fillets of one radius made
  by tools have it.

Tests: `fillet/tests_cross.rs`. Web 10: radius 6 takes 15.395543 of the section,
radius 8 takes 26.319024. Holes against the integral over the bore.

A fillet made before on the other side of the face counts the same, so two radii
cross when made one after the other: 8 and 5 over a web of 10 at 0.177949.

Not done: ridges between fillets of different radii in one step, of other
sections, between fills and between chamfers; slots beside a concave edge.
