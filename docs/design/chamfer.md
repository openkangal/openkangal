# Design note: chamfer (kernel)

- **Code:** `crates/kangal-kernel/src/chamfer/` (`mod.rs` operation, `poly.rs` convex
  polyhedra, `tests.rs`). The `kangal-core` feature, command and dialog:
  [features.md](features.md) §7.
- Builds on [booleans.md](booleans.md) (the result is two booleans) and
  [revolve.md](revolve.md) (circular tools).
- **Rule:** a chamfer returns a solid that passes `check_solid` (and, in every
  test, `check_solid_deep`) or a `ChamferError` naming the edge, vertex or
  faces involved. Never a broken solid, never a solid whose faces were
  silently consumed.

## 1. API

```rust
pub fn chamfer(solid: &Solid, edges: &[EdgeId], spec: &ChamferSpec)
    -> Result<Chamfered, ChamferError>;

pub struct ChamferSpec {
    pub mode: ChamferMode,
    pub reference: Option<FaceId>,
    pub propagation: Propagation,   // Tangency (default) | Minimal
    pub reversed: bool,             // length 1 on the other face of every chain
}
// ChamferSpec::lengths(l1, l2).with_reference(f).with_propagation(p).with_reversed(r)
pub enum ChamferMode {
    TwoLengths { length1: f64, length2: f64 },   // "Length1/Length2"
    LengthAngle { length: f64, angle: f64 },      // "Length1/Angle", radians
    ChordAngle { chord: f64, angle: f64 },        // width of the chamfer face
    HeightAngle { height: f64, angle: f64 },      // depth of that face under the edge
}
// The last two modes, ChamferSpec::limits and ChamferFace::Stop:
// fillet-options.md §9.
pub struct Chamfered { pub solid: Solid, pub faces: Vec<ChamferFace>, pub edges: Vec<EdgeId> }
pub enum ChamferFace {
    Input { face: FaceId, modified: bool },        // an input face, trimmed or not
    Chamfer { edge: EdgeId, merged: Vec<EdgeId> }, // the chamfer face of an input edge
    Corner { vertex: VertexId },                   // the triangle where three chamfers meet
    End { edge: EdgeId, vertex: VertexId },        // Minimal: the step where a chamfer stops
}
pub enum ChamferError {
    NoEdges, BadValue(..), UnknownEdge(e), InvalidInput(defects),
    Unsupported { edge, faces, what }, UnsupportedVertex { vertex, faces, what },
    ReferenceNotAdjacent { face, edge }, DoesNotFit { faces },
    Boolean(BooleanError), InvalidResult(defects),
}
```

- **Lengths and sides.** Length 1 lies on `reference` (it must be next to an
  edge of every chain unless both lengths are equal); without it, on the face
  that uses the first edge of the chain in the edge's own direction. Along a
  chain the side is kept across junctions (same face, or the face on the same
  side). `reversed` puts length 1 on the other face of every chain (the
  face opposite the one the reference or the default picks); with equal
  lengths it changes nothing. The angle is measured between the chamfer face and the face carrying
  length 1; length 2 follows from the law of sines in the section triangle
  (`l2 = l1·sin θ / sin(ψ + θ)`, `ψ` the angle between the faces), so 45° on a
  right-angled edge is symmetric. `ψ + θ ≥ 180°` is refused.
- **Tangency propagation**: edges that continue a selected
  edge tangentially (within 1e-7 rad) and share a face with it are added;
  `Chamfered::edges` lists the requested edges first, then the added ones.
- **Minimal propagation:** only the requested edges. Where a requested edge
  is continued tangentially by an edge that is not requested (a line of a
  rounded pad's rim, one of its arcs), its tool stops on the plane
  perpendicular to the edge at that vertex (the junction plane of §2, for an
  arc its meridian): the material beyond has the same section there, so the
  tool's cap becomes a triangular **step face** in that plane
  (`ChamferFace::End`; `kangal-core` names it `Role::Corner`).
  Requested edges that are joined tangentially still form one chain.
  Part of a chain that has to be swept (one edge of the saddle where a hole
  meets a bore) is made too, by the engine of fillet-options.md §9, with a step
  in the plane normal to the edge at each end.
  Refused (`UnsupportedVertex`): such a stop at a vertex where another
  chamfered edge ends too, or at a vertex of more than three faces.
- **Naming.** Every result face says where it comes from (like the boolean
  `History` and the prism / revolve `FaceTag`s). `kangal-core` can name an
  `Input` face by its old name (`Split` when it was cut apart is impossible:
  §4 forbids it), a `Chamfer { edge }` face by the name of the input edge, a
  `Corner { vertex }` face by the vertex's name (the faces around it), an
  `End { edge, vertex }` step like a corner.
  Collinear pieces of one chain give one chamfer face: `merged` lists the
  other edges.

## 2. Method: tool solids and booleans

**Decision: build exact tool solids and apply the kernel booleans**, rather
than editing the topology directly.

| | Tools + booleans (chosen) | Direct topology editing |
|---|---|---|
| Geometry | the tool's chamfer face is exact (plane, cone); all intersections are the booleans' exact curves | same, but every face trim and new vertex is new code |
| Corners, chains, ends on any face | fall out of the booleans (a cap on the end face, unions of tools) | one case table per vertex configuration |
| Validity | the booleans' assembly and `check_solid`; one extra check that the chamfer fits (§4) | a new topology editor to make robust |
| Cost | two or three booleans per chamfer (milliseconds for planar parts) | cheaper |
| Fillet | the same frame with a rolling-ball tool (§7) | — |

The removed (convex edge) or added (concave edge) material is described as
the union of convex pieces:

1. **Edge tool** for every chamfered edge: the section triangle swept along
   the edge. The section at an edge point `O` (faces A and B, outward
   normals `nA`, `nB`, directions into the faces across the edge `uA`, `uB`):
   chamfer ends `QA = O + l1·uA`, `QB = O + l2·uB`; the tool triangle is
   `QA − e·c`, `QB + e·c` (the chamfer line extended by `e = 0.2·min(l)` past
   both faces, `c` its direction) and an apex `O ± 0.5·min(l)·(nA + nB)/|…|`
   — outside the material for a convex edge, inside it for a concave one. The
   tool's only face inside the material is the chamfer face; its sides run
   outside the faces (convex) or inside the material (concave), never along a
   face, so the booleans meet no near-coincident faces.
2. **Ends.** A tool ends on the plane of the third face at each end vertex
   (keeping the edge's side); this cap lies exactly on that face, which the
   booleans handle as coincident faces (a pocket flush with a face). At a
   junction inside a tangent chain both tools end on the same plane (the
   meridian plane of the arc, else the plane ⟂ the lines), so their union
   glues them.
3. **Corner tool** where three chamfered edges meet at a vertex of three
   planar faces: on each face the two chamfer lines meet at a face corner
   `Pi`; the tool is the tetrahedron beyond the plane through `P1 P2 P3`,
   bounded by the three face planes moved outward (convex) or inward
   (concave) by `0.5·min(l)`. This gives the triangular corner face and
   trapezoidal chamfer faces. Two chamfered edges at a vertex need no corner
   tool: their tools meet in the mitre line.

**Reach.** The lengths `0.2·min(l)` and `0.5·min(l)` are the first try. Where a
wall is too thin for them, or the tools of two edges on opposite sides of a web
cross in it, the same chamfer is made with tools that reach a fifth and then a
twenty-fifth as far (`chamfer/reach.rs`, `tool_reach.rs`, as the fillet's depth);
the chamfer face is the same.

Then `result = (solid ∪ (∪ concave tools)) − ∪ convex tools` (concave first:
at a vertex of mixed convexity the convex chamfers cut through the concave
one, §3). Tools of one kind
are united first (their faces are tagged `Chamfer(edge)`, `Corner(vertex)` or
auxiliary; the union history carries the tags), so the part itself goes
through at most two booleans, and its face history composes in one step.

**Tool solids.** Straight edges: `poly::convex_polyhedron`, the intersection
of half-spaces (each plane's large square clipped by all others, collinear
corners removed, shared corners welded within `LINEAR`, checked by
`check_solid`); this allows caps at any angle. Circular edges: `revolve` of
the section triangle about the circle's axis (full turn for a closed edge,
the arc's angle otherwise, starting in the meridian plane of the arc's start).

## 3. Cases

| Edge | Faces | Chamfer face | Tool |
|------|-------|--------------|------|
| line | plane / plane, convex or concave, any angle | plane | polyhedron |
| line | plane / cylinder along the edge | plane | polyhedron (see below) |
| circle, arc | plane ⟂ axis / coaxial cylinder or cone (any pair of the three, any angle) | cone, or plane / cylinder | revolution |
| circle, arc | plane, cylinder or cone / coaxial sphere or torus | cone, or plane / cylinder | revolution (see below) |
| line ending on a curved face it leaves through | as the lines above | plane | polyhedron run on past the face |
| line running into a cylindrical boss (a rib's top edge at a hub) | as the lines above | plane | polyhedron run into the boss, the boss's cylinder cut out of it |
| three lines at a vertex of three planes | — | triangle | tetrahedron |
| two convex lines at a reflex corner of their face (third edge concave), and that concave edge if chamfered | three planes | planes meeting in a mitre line / one point | polyhedra capped on each other's chamfer plane, one corner polyhedron |
| tangent chain of lines and arcs (rim of a rounded pad or pocket) | as above | planes and cones, tangent | one tool per edge, glued |
| any other smooth edge or tangent chain, closed or open (ellipses, spline and intersection curves; a line or arc beside a face of another kind), its ends on any faces | any | ruled B-spline surface | swept, no tool: [fillet-general.md](fillet-general.md) §8 |

**Plane / cylinder along the edge.** The chamfer end on the cylinder is the
point of the section circle at chord distance `l` (`φ = 2 asin(l / 2R)`), so
the chamfer face is a plane through two lines. The material between the
chamfer line and the cylinder is not a triangle: where the cylinder bulges
towards the tool's outside (a D-shaped pad, convex edge) the tool's side on
that face is the line through the extended chamfer end **parallel to the
cylinder's tangent there**, which clears the whole circle; where it bulges
the other way (a half-round notch) the extended end and the apex are kept
inside the circle (halved until they are). With an angle, length 1 must lie
on the plane; length 2 is where the chamfer line at that angle meets the
section circle.

**Circles on a sphere or torus.** In the meridian plane a sphere or torus is
a circle (the sphere's great circle, the torus' tube), so a circle about the
axis between such a face and a plane, cylinder or cone is the 2D case above
turned about the axis: the chamfer end on the round face is at chord
distance `l` on the meridian circle, the section's side there clears the
circle or stays inside it, and the revolved chamfer line is a cone (or a
plane / cylinder). With an angle, length 1 lies on the other face. Two round
faces at one circle (a sphere on a torus) are refused.

**Straight edges ending on a curved face** (the flat top edge of a half disc
on its round side; a front edge cut by a hole). When the edge is convex and
leaves the material through the end face (its outward normal within 84° of
the edge's direction beyond the vertex), the region beyond the face is air,
so the tool runs on past it: its cap is the plane ⟂ the edge moved until the
section triangle clears the face's surface (sampled on a 16 × 16 grid of the
triangle, marched in steps of 1/256 of the reach `4·max(l) + min(l)`), plus
`0.2·min(l)`. The booleans then trim the end face exactly along the chamfer
plane; the cap only positions an auxiliary face in the air, and §4 refuses
the result if the run-on tool reaches other material.

**Straight edges running into a cylindrical boss** (the top edge of a rib
ending on a hub). When the end face is a convex cylinder and the
edge's direction beyond the vertex points into it (`n·t ≤ −0.1`), the tool
runs on *into* the boss: its cap is the plane ⟂ the edge moved until every
corner of the section triangle lies inside the cylinder by
`min(0.1·R, 0.5·min(l))` (a quadratic per corner in the distance along the
edge; no such place, e.g. a boss thinner than the chamfer, is refused with
"the chamfer does not fit inside the cylindrical face it runs into"). Then
the boss's cylinder (a `make_cylinder` carrying the face's own surface, so
the booleans meet it exactly) is subtracted from the tool, and its faces are
auxiliary: the chamfer face runs out on the boss along an ellipse-like curve
and nothing of the boss is cut. A concave edge, an arc ending on a curved
face, an edge into a hole's wall or another curved surface, and several
chamfered edges meeting on a curved face are refused: their tool would have
to end exactly on the curved face.

**Vertices of mixed convexity.** At a vertex of three planes where two convex
chamfered edges `e1`, `e2` share a face `F` with a reflex corner there (the
third edge, between their other faces, is concave), the ideal removal near
the vertex is the material beyond *both* chamfer planes `H1 ∩ H2` (this is
one convex set). So the tool of `e1` ends on `H2` instead of the end face,
and that cap face is tagged `Chamfer(e2)` (it lies on `e2`'s chamfer plane);
`e2` likewise; the two chamfer faces meet in their mitre line, running from
`F` to the concave corner. When the concave edge `e3` is chamfered too, its
fill tool (capped on `F`) is united first, and a corner polyhedron
`H1 ∩ H2 ∩ {F + 0.1·min(l)} ∩ {fill side of H3 + 0.1·min(l)}` cuts the fill
where the convex chamfers pass through it: the three chamfer faces meet in
one point (on the L of the tests at `(2.5, 1.5, 2.5)` for `d = 1`). The cap
of `e1` on `H2` requires `e1`'s middle beyond `H2` (else `Unsupported`).
Other mixes (one convex with concave chamfered edges, two concave with one
convex) are refused; they need the opposite boolean order at that vertex.

Refused with `Unsupported` / `UnsupportedVertex` (never a broken solid):
seams, faces tangent along the edge (or becoming tangent at its end),
loops whose faces change at sharp corners around a boss (Edge Fillet turns
there; a chamfer does not), a chamfered edge ending at a vertex of more
than three faces, curved end faces other than the case above (e.g. the flat
edge of a D-shape chamfered together with the arc it meets), an arc ending
on a plane that does not contain its axis, mixes of convexity other than
two convex and one concave edge, corners with arcs, more than three
chamfered edges at a vertex, an end face nearly parallel to the edge.

## 4. Does it fit? (the check after the booleans)

The tools reach only a little beyond the chamfer, but a chamfer longer than
a neighbouring face would still cut through the far side of that face and
give a valid, wrong solid. So after the booleans the face history is checked:

- every input face that is not next to a chamfered edge or an end cap is
  unchanged (one result face, not trimmed);
- every face next to a chamfered edge or a cap is still exactly one face;
- every chamfer face, every corner face and every step face is exactly
  one face (the face beyond a step, touched along its boundary, may be
  modified);
- no auxiliary tool face is a result face of its own (merged into an input
  face, as the end triangle of a concave chamfer merges into the end face,
  is fine).

Otherwise `DoesNotFit { faces }` names the faces that would be consumed,
split or reached. A length equal to a face's width consumes it: refused.

A swept chamfer is looked at before it is laid (`fillet/turns_back.rs`): where
it is wider than its edge is bent, its line on the inner face runs back over
itself. The pace of both lines against the edge is followed along the chain,
closer about every dip; where one runs back, `DoesNotFit`. On the rim of an
elliptic post that is from the length `b^2 / a` on.

## 5. Limits (honest)

- Tools are local: material of the part within the tool's reach that is not
  next to the edge (another feature closer than `0.02·min(l)` outside the
  chamfer) makes the check of §4 refuse the chamfer rather than cut it.
- Chamfers that run into each other along a face are refused by §4 when they overlap; chamfers of edges sharing a
  vertex are only supported as described in §3.
- Edges no tool covers are swept (last row of §3). A swept chamfer with
  other chamfers at its ends needs them made one after the other.
- Straight edges end on curved faces where they leave the material through
  them (convex) or run into a cylindrical boss; ending on other curved
  surfaces (a cone, sphere or torus boss) and concave edges ending on curved
  faces are refused: they would need a tool trimmed by that surface.
- Corners of more than three faces, "setback" vertex blends and
  mixed convexity other than two convex edges with one concave are refused.
- Each chamfer is two or three booleans; a part with hundreds of chamfered
  edges is quadratic in faces like the booleans themselves.

## 6. Tests (`chamfer/tests.rs`, `chamfer/poly.rs`)

Every result goes through `valid`: `check_solid`, `check_solid_deep`, one
naming entry per face, closed, watertight tessellation; volumes against
closed forms (planar exact to 1e-9, curved by Pappus at 512 segments to
1e-4):

- box edge (V − l1·l2·L/2), counts 10/15/7, Euler 2, which faces are
  modified; two lengths with each reference face and a reference away from
  the edge; length / angle (`l2 = l1·tan θ` at 90°, law of sines at 60°);
  `θ = 90°` refused;
- three edges at a corner (`d²(a+b+c)/2 − 2d³/3`, a triangle face at the face
  corners), two edges mitred (`d²(a+b)/2 − d³/3`), every edge of a cube
  (`L³ − 6d²L + 16d³/3`, 26 faces, 8 triangles), a concave corner (inside a
  stepped block, `+ 15d²/2 − 2d³/3`);
- concave edge of an L (material added), convex edge ending at a concave
  vertex (the end triangle merges into the wall face);
- hole rim (cone face), boss rim and foot (convex and concave circles, both
  at once asymmetric), top of a truncated cone, half disc (arc ending on a
  plane through its axis);
- swept: the oblique end of a cylinder (an ellipse all around) and, in
  `fillet/tests_open.rs`, the open spline edge of a styled wall between ends
  it meets at an angle, against the parallel curves' areas;
- tangent chains: rim of a rounded pad from one selected edge (8 edges
  propagated) and of a rounded pocket (concave);
- options: Minimal on a box (the same as Tangency); Minimal on the rounded
  pad's rim with a line, an arc and both (removed volume, two step faces
  perpendicular to the edge at its ends), all eight edges (the same as
  Tangency), the pocket's concave rim, a stepped pad chamfered again;
  Reverse with each reference face, with an angle, on two separate edges
  without a reference (both flip), with equal lengths (no change), on a
  cylinder rim with both propagations (Pappus on either side) and on the
  rounded pad's rim (the side flips along the whole chain);
- plane / cylinder lines: half disc (bulge outward) and half-round notch
  (bulge inward) at three lengths, with the closed-form segment areas;
- turned part: cylinder / cone and cone / plane rims (non-right angles, two
  lengths, length / angle on the cone by the law of sines, both at once); a
  countersunk hole's rim (plane / cone) and foot (cone / bore), a chamfer
  longer than the countersink refused; Pappus on the section triangle;
- lines ending on a cylinder: the half disc's flat top edge at four length
  pairs (the triangle clipped by the disc, closed form), a front edge cut by
  a hole, one and both pieces (Simpson in the hole's angle); removed volume
  to 1e-3 at 512 segments;
- lines running into a cylindrical boss: a rib along a cylinder (chamfer
  0.5) and a sloped rib top at a hub (chamfer 1), the
  section triangle run along the edge from the hub to the far end by
  Simpson, exact volumes to 1e-8 of the part;
- mixed convexity: the reflex corner of an L's front face in the world and
  five random frames at `d = 1`, the two convex edges (`360 − 25/3`, 10
  faces) and all three (`365 − 25/3 − 7/12`, 11 faces, the point where the
  three chamfer planes meet), two lengths; one convex with the concave edge
  refused;
- spheres and tori: hemisphere equator at three lengths and in three random
  frames, with an angle from the flat (length 1 on the sphere refused), the
  concave foot of a ball sunk into a block, outer and inner rim of a half
  torus alone and together, a chord wider than the tube refused; Pappus on
  the triangle plus or minus the circular segment, removed volume to 1e-3 at
  512 segments (converging quadratically: 4e-6 at 4096);
- chains: a chamfered solid chamfered again, drilled through the chamfer,
  cut and united; a chamfered hole rim cut through its cone;
- refusals: lengths at and beyond a face's width (`DoesNotFit`), overlapping
  chamfers on a thin face, a boss chamfer wider than the boss, a chord wider
  than the cylinder, seams (`Unsupported`),
  bad values, unknown edges, no edges;
- sweeps: a plate edge from 1e-3 to 4 by ×1.7 and around the face height at
  ±1e-4, ±1e-6; 12 random rotated boxes with every edge chamfered (closed
  form or `DoesNotFit` past half the smallest side); 20 random rotated
  single edges with random lengths.

## 7. The frame shared with Fillet

The constant-radius fillet uses the same frame: `vertices` (caps at end faces,
junction planes in tangent chains, corner detection), `sides` and propagation,
the tool union with tags, the two booleans, the history composition and the fit
check of §4 are independent of the tool's cross-section. A fillet replaces the
section triangle by the region between the two faces and the rolling ball's arc:
the tool's surface is a cylinder (line between planes), a torus (circle between
a plane and a coaxial cylinder or cone, by `revolve` of the section with an arc)
and, at corners, a sphere or a vertex blend instead of the triangle plane
([fillet.md](fillet.md)).
