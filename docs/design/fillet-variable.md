# Design note: Variable Radius Fillet

- **Code:**
  `crates/kangal-kernel/src/fillet/law.rs` (the radius law),
  `fillet/variable.rs` (entry point `fillet_variable`), `fillet/open.rs`
  (surgery for an open chain), `fillet/general.rs` (`sweep_chain_law`, the
  closed-chain surgery with a law). Model: `doc::VariableRadii`,
  `dress_up::fillet_edges`, `commands/variable_fillet.rs`. Tests:
  `fillet/tests_variable.rs`, `fillet/law.rs`,
  `crates/kangal-commands/tests/fillet/session_variable_fillet_tests.rs`.
- **Frame:** [fillet-general.md](fillet-general.md). A face of variable
  radius is tangent to both faces along a curve. The booleans refuse
  surfaces that touch along a curve, so the fillet is built by B-rep
  surgery, as for general edges, and never with tool solids.
- **Stored:** `EdgeFillet.variable: Option<VariableRadii>`. The feature is named `EdgeFillet.N` too, so there is no kind of its own.

## 1. Behaviour (measured)

The cases live in `crates/kangal-commands/tests/reference_values/cases/du1_variable_*.json`. Each is a
block 60 x 40 x 20 with the vertical edge at x = 60, y = 0, radius 3 at
z = 0 and 8 at z = 20, built by automation (`variable_fillet`
op). The law was read off the boundary curves of STEP exports of the results.

| Case | Volume | OpenKangal |
|---|---|---|
| linear 3 -> 8 | 47861.2229589546 | exact formula, rel. 2e-7 |
| cubic 3 -> 8 | 47854.9520881756 | removed volume within 8e-6 |
| cubic, 4 at z = 10 | 47885.551905143 | removed volume within 1.4e-4 |
| linear, 4 at z = 10 | 47899.6576614001 | removed volume within 1.5e-3 |
| cubic, 6 at z = 5 | 47799.0270982659 | removed volume within 2.9e-3 |

What the measurements show:

- The parameter is arc length along the chain.
- **Linear** between two radii is a straight line.
- **Cubic** between two radii is the quintic smoothstep
  6t^5 - 15t^4 + 10t^3. It has no slope and no second derivative at the
  ends.
- With points in between, both laws are C2 and quintic in each span. The
  slope at an inner point is twice the harmonic mean of the neighbouring
  chord slopes for Cubic. For Linear it is the plain harmonic mean.
- At the chain ends, Cubic has zero slope and Linear takes the span's chord
  slope.
- The second derivative at a point is OpenKangal's choice: the harmonic mean
  of the one-sided cubic Hermite values (Linear ends: 0.75 of the
  one-sided value). The exact rule of the reference is not known. The table above shows
  how close this gets.
- On a closed edge (the rim of a boss), the reference refused a
  point that is not a vertex of the edge. The rim stayed at the constant
  radius (`du1_variable_boss_rim`). OpenKangal's Points box refuses such a
  point the same way (`err_fillet_point_closed`) and the fillet is made
  without it. A closed chain with points at its vertices (a rim made of
  several edges) uses a periodic law.
- On an open edge a point between the vertices is a point on the edge
  (made where the edge is clicked). It is
  stored as `RadiusAt.at`: the edge's name in `vertex` and the
  picked spot. Every update projects the spot onto the edge (the nearest
  piece when a cut split it), so the point follows the edge when it moves
  sideways. A longer edge does not carry the point along, as a ratio
  would; the point keeps its ratio. This is the open
  difference.

The reference runner (`crates/kangal-commands/tests/reference_values.rs`, op
`variable_fillet`) builds all five cases through the dialog: the edge in
Object(s), its vertices and the case's points in Points, the radii in
their rows. Two cases differ in volume beyond the runner's 1e-6: the
second derivative at an inner point is OpenKangal's guess (above).

## 2. The law (`law.rs`)

`RadiusLaw::new(points, kind, period)` takes (arc length, radius) pairs,
sorted. It stores the slope and second derivative at each node, and
evaluates a quintic Hermite span between nodes. When `period` is given, the
law wraps around. One point alone gives a constant radius.

## 3. Open chains (`open.rs`)

A chain of tangent edges is open when it ends at vertices. The same sweep
makes the constant fillets and chamfers of open free-form edges and of rims
that no torus can follow (fillet-general.md §8). An end face E that is a
plane square to the chain, like the ends of a block edge or the floor and
top of a housing corner, holds the last section; any other end face (a wall
the edge runs into at an angle, a round one) trims the sweep:

- the sections go on past the end, over the surfaces of A and B, until a
  whole one lies beyond E;
- each contact row and the lines between them are cut by E (bisection on
  the signed distance), and the curve through the cuts is E's new edge.

A side may change face at smooth junctions along the chain: its contact row
is split where it crosses the seam between the two faces, and the seam is
shortened to the crossing. The surgery works in four steps:

1. The two contact curves are sampled along the chain with the law's
   radius. The sections are rows of a rational B-spline surface (degree
   3 along, a quadratic rational arc across).
2. The edges A∩E and B∩E are shortened to the contacts.
3. The end edge, the section's arc (the chamfer's segment) or the cut above,
   closes E's loop.
4. The chain edges are removed, and faces A and B are trimmed to the
   contact curves.

Every result passes `check_solid`.

## 4. Closed chains

`general::sweep_chain_law` is `sweep_chain` with the law installed in the
context (`Ctx::set_law`). Each section, and the seam circle, takes
`ctx.radius(s, r)`.

## 5. Limits (refused with the reason)

- Chains that share a vertex, like three edges at a block corner, are not
  filleted by the sweeps of §3 and §4: `fillet_spec` then hands them to the
  engine of [fillet-options.md](fillet-options.md) §3, which closes the corner
  with a patch ([fillet-setback.md](fillet-setback.md)) or refuses it.
- A point that is not on the selected edges is refused.
- With Minimal propagation, a chain that runs on into an unselected edge is
  refused.
- A radius that does not fit the faces is refused as DoesNotFit.
- The dialog holds eight points per feature (`f_fillet_point_1..8`).

## 6. Dialog

The dialog is `DressUpCommand<VariableFillet>`. `VariableFillet` is a
newtype over `EdgeFillet`. The dialog has these rows:

- Radius
- Variation (Cubic, Linear)
- Object(s) to fillet
- Points, a second selection box that takes vertices, and points on an
  edge where the edge is clicked (its middle when the click carries no
  spot, as from MCP `click_sub`). A click within 0.5 mm of a point takes
  it out. A click on the inactive box activates it, and a click on the
  active box empties it.
- One radius row per point
- Propagation

A new point starts at the current Radius. Double-clicking a fillet whose
`variable` is set opens this dialog. The command sits as a small button
next to Edge Fillet in the MODIFY group.

## 7. Kernel only: Tritangent Fillet and per-chain chamfer reverse

- `fillet::fillet_tritangent(solid, keep, removed)`: the full round over a
  rib top. The three faces are planes that run in one direction: the sides
  parallel or drafted, the top square to them or not. The round is a
  cylinder about the centre of the circle that touches all three. It is
  built as a prism tool (what lies between the sides above the round) and a
  subtraction. Free rib ends (also ends that lean out under the top: the
  tool runs on over them) and a rib that runs into a wall both work. Other
  faces are refused with the reason, and a rib
  lower than the radius does not fit. The command is described in
  [fillet-tritangent.md](fillet-tritangent.md).
- Chamfer `flipped`: edges whose chain swaps its two lengths
  on its own, on top of Reverse. The kernel field is `ChamferSpec.flipped`.
  The dialog's second box is Reversed edges, the same box hook as the
  points of a variable fillet.
