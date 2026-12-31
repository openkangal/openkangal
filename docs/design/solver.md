# Design note: the 2D sketch constraint solver

- **Code:** the numerical core is `crates/kangal-solve`; the sketch mapping is
  `crates/kangal-sketch/src/constrain/`.

## 1. Problem

A sketch is a set of elements (points, lines, circles, arcs,
ellipses and splines) plus **constraints**: geometric ones (coincident,
horizontal, parallel, tangent …) and dimensional ones (length 40, radius 5,
angle 30°). The user edits a dimension or drags an element and the sketch must
move to a new position that satisfies every constraint, changing as little as
possible. The sketch also tells the user how far it is defined: it colours
under-constrained elements white, iso-constrained green, over-constrained
purple and inconsistent ones red.

Everything downstream depends on it: a pad built on a sketch follows its
dimensions, and features take their sizes from sketches. A solver that
jumps to the wrong solution, fails silently or freezes during a drag makes the
whole program unusable. It is our own code (no external solver, see ADR-0001's
reasoning and the licence policy).

## 2. Requirements

1. **Correct:** a returned solution satisfies every equation to 1e-9 mm (or
   1e-9 rad).
2. **Stable:** a small change (a dimension edited by a little, a drag step)
   gives a small move. The solver never flips a sketch into its mirror image
   when a nearby solution exists.
3. **Honest diagnosis:** degrees of freedom, redundant and conflicting
   constraints are reported. An over-constrained sketch is never "solved" by
   ignoring a constraint.
4. **Interactive:** dragging stays fluid (one solve well under 16 ms) at 300
   constraints.
5. **Deterministic:** the same input gives the same output on every machine.
6. **Reusable:** the numerical core knows nothing about sketches, so other
   solvers (assembly, kinematics) can use it too.

## 3. Structure

```text
kangal-solve   (no dependency on the rest)
  params     a vector of f64 unknowns
  equations  residual f(x) and its gradient, each over a few unknowns
  system     equations + params; components; solve; diagnose
  linalg     dense QR with column pivoting (our own; small, tested)

kangal-sketch
  sketch     elements + constraints (ids, stored in the file)
  constrain  sketch constraints -> solver equations; results -> element
             coordinates and per-element status
```

`kangal-solve` sees only unknowns and equations. `kangal-sketch` owns the meaning: which
element owns which unknowns, what a "tangent" is, which status colour an element
gets.

## 4. Unknowns and equations

- **Unknowns (parameters).** A point is (x, y). A line is two points. A circle is
  a centre point and a radius. An arc is a centre and two end points, with an
  equation keeping both ends equally far from the centre, so constraints attach
  to arc ends exactly as to line ends. The radius is a further unknown and both
  ends lie on the circle; tangency at a joint is written first-order, and arcs never flip
  to their complement ([sketch-arcs.md](sketch-arcs.md) §2).
  Every element has its own end points; two lines meet
  because a *coincidence* constraint says so, not because they share a point.
- **Fixed parameters.** Absolute axes, the sketch origin and projected 3D
  geometry are parameters marked fixed: they appear in equations but are
  never moved.
- **Equations** are residuals `f(x) = 0` with analytic gradients, each touching a
  handful of parameters. The core set (everything else is built from these):

| Equation | Residual |
|----------|----------|
| equal | a − b |
| value | a − v |
| point distance | ‖p − q‖ − d |
| point–line distance | signed distance of p from line ab − d |
| cross (parallel) | (b − a) × (d − c) |
| dot (perpendicular) | (b − a) · (d − c) |
| angle | atan2 of the two directions − α (wrapped to (−π, π]) |
| on circle | ‖p − c‖ − r |
| directed distance | (p − q) · u − d, with u = x axis, y axis or the unit direction of a line ab |

  Sketch constraints map to one or more equations, for example *horizontal* is
  `equal(a.y, b.y)`, *tangent line–circle* is `point–line distance(c, ab) = r`
  with the sign chosen from the current geometry, *midpoint* is two `equal`
  equations on averages, a *distance between two lines* is both ends of the
  second line at that signed `point–line distance` from the first, so the
  distance holds them parallel by itself (checked: two lines that were not parallel are parallel after the update,
  with no Parallelism). The update counts a line distance as one equation
  (features.md §14).
  When explicit constraints already tie the two lines' directions (both
  horizontal, a Parallelism, through any chain of horizontal, vertical,
  fix, parallel, perpendicular or line-on-line constraints,
  `constrain::DirectionTies`), only the second line's start is held: the
  distance adds no repeated parallelism, so a rectangle with its width
  between two sides is not over-constrained (purple).
  With an axis as the second line only its origin is held, and the command
  adds the Parallelism.
- **Directed distances.** `Kind::DirectedDistance` is the distance between two
  points measured along the sketch x axis (the horizontal measure direction), the y axis, or the unit direction of a line (`Along::Line`, whose
  end points are unknowns and get Jacobian entries). Like *point–line distance*
  its value `d` is signed and the caller gives it the sign the geometry has when
  the constraint is created (`directed_value` returns that signed projection);
  the user's value is the magnitude, so a solve never flips the points to the
  other side. `d = 0` is allowed and means "aligned along the other axis": the
  Jacobian row is the unit direction, never zero. H, V and the full distance
  between the same two points are reported as redundant, a vertical constraint
  with a non-zero horizontal distance as conflicting. The distance of a point
  from a line measured along H or V is not provided (it is singular for lines
  parallel to the measure direction; use *point–line distance*).
  In the sketch the constraint is `DirectedDistance { a, b,
  value, side, dir }` with `dir` Horizontal or Vertical and `side` the sign of
  `a − b` along `dir` when it was made; the equation's value is
  `side · value`, so the stored value stays the magnitude the user types. The
  Constraint tool's settings window has a Measure direction row (True distance,
  Horizontal, Vertical) for two points, Constraints Defined in Dialog Box lists
  Horizontal and Vertical distance for two points, and Point by Using
  Coordinates keeps its H and V values as such dimensions from a picked
  reference point.
- **Offsets.** The Offset tool's copies are tied to their originals by one
  sketch constraint per chain, `Offset { links, value }`:
  each link names a source, its copy, the travel direction, the side
  (+1 left of a line or outside a circle) and how the copy meets the next one
  (`Open`, `Smooth`, `Corner`); `value` is the one distance of the chain, so a
  parameter driving it changes the thickness and keeps the shape. It maps to
  existing equation kinds, chosen so that no equation is met only to second
  order (a line through a point of a circle at its tangent point would be, and
  the solver would call it redundant): a line copy's end is on the carrier
  (`PointLine`, `side · value` from the source) and, where the copy places it
  fully (a free end, the end before a smooth joint), square to the source's
  end (`DirectedDistance` along the source, 0); an arc or circle copy is
  concentric (`equal`) with radius `r_source + side · value` (`Linear`), and
  an arc end placed fully lies on the ray from the centre through the
  source's end (`PointLine`, 0). At a smooth joint the copy before places the
  shared point and the copy after takes it through the joint's coincidence
  (an arc after it then takes its radius from that point instead of the
  value); at a corner each copy keeps the shared point on its own carrier
  and the coincidence makes it their crossing. No tangency is added between
  the copies: it follows. The copies of a fully defined chain are fully
  defined, with no redundancy (tests in `session_polygon_offset_tests.rs`).
- **Signs and branches.** Several constraints have two solutions (a tangent on
  either side, an angle measured either way, a distance on either side of a
  line). The branch is taken from the **current geometry when the constraint is
  created** and stored with it, so later solves stay on that branch. This is
  what keeps sketches from flipping.
- **Angle dimensions are never negative.** The
  sense an angle is measured in is the order of its two lines (from `a` to
  `b`, counter-clockwise), never the sign of its value: a measure that comes
  out negative swaps the lines (`ConstraintKind::set_value`, `normalize`,
  applied by `Sketch::constrain` and at every solve). The constraint list, the label, the parameter, a formula, MCP
  and the file all read the one stored value, so giving a dimension the
  value it shows never moves geometry. A negative value is refused with
  the angle's reason ("measured in the sense it was placed"); the other way
  round is 360 deg minus the angle.

## 5. Solving

0. **Substitute.** Equations that only say two unknowns are equal (horizontal,
   vertical, coincident: half of a typical sketch) merge those unknowns; an
   unknown equal to a fixed one becomes fixed. A merge that closes a cycle is a
   redundant constraint; a merge of two different fixed values is a conflict.
   It takes the 300-constraint drag benchmark from 18 ms to 1.2 ms per step.
1. **Decompose.** Build the graph unknown ↔ equation and split it into connected
   components; solve each component on its own. Sketches decompose well (each
   independent profile, each dimension chain), which keeps the matrices small
   and makes drag solves touch only the component being dragged.
2. **Iterate.** Damped Newton on the component: each step solves `J Δ = −F` in
   the **minimum-norm** sense from a QR factorisation of `Jᵀ` with column
   pivoting, and is halved until ‖F‖² drops (backtracking line search). Minimum
   norm matters: an under-constrained sketch moves only what the equations
   force, and moves it the least, which is what the user expects when editing
   or dragging. The same pivoting orders equations by independence, so weak
   drag equations that contradict constraints are simply left out.
3. **Converge** when ‖F‖∞ < 1e-9 (scaled by the sketch size for distances), or
   **fail** after 50 iterations or when the step stalls. On failure nothing is
   written back: the sketch keeps its last good geometry and the status says why.
4. **Scale.** Lengths are divided by a characteristic size of the component
   before solving so that tolerances and damping behave the same for a 1 mm and a
   10 m sketch.

### Dragging

A drag adds temporary, weighted equations "this point is at the cursor" with a
weight well below the real constraints, and solves as above from the current
geometry. The real constraints always win; the dragged element follows the
cursor as far as the constraints allow and everything else moves as little as
possible. Only the component that contains the dragged element is solved.

## 6. Diagnosis

At the solution, with the Jacobian J of the component (m equations, n free
unknowns) and its rank r from the pivoted QR:

- **Degrees of freedom** = n − r. Zero means the component is fully defined.
- **Redundant equations:** m − r > 0. If ‖F‖ is zero they are *consistent but
  redundant* (over-constrained, purple); if the solve failed they are
  *conflicting* (red).
- **Which constraints:** the constraints flagged redundant are the ones that
  add nothing to those made *before* them: a Gram-Schmidt pass over the
  equations in constraint order (`later_dependent`) keeps every equation
  that brings something new and flags the rest, so only the newest of a
  dependency is purple. Every element of the set could be purple, but only the extra dimension was seen marked in the reference; this is not
  settled. The pass runs only when the factorisation finds the rank
  short; at the very edge of its tolerance, where the pass finds nothing,
  every constraint of the dependencies is flagged.
- *At that edge:* a constraint is redundant when removing it leaves the
  rank unchanged, which is exactly when it takes part in a linear dependency.
  The pivoted QR gives every dependent equation as a combination of the
  independent ones (back substitution with R₁₁), so all redundant constraints
  come from the one factorisation (one factorisation per constraint would take
  seconds at 300 constraints). For conflicts, the solver tries removing each
  constraint of the failing component (largest residual first) and reports the
  ones whose removal makes the rest solvable. This is quadratic in the worst case
  but runs only on failure and only per component. With two separate clashes in
  one component no single removal helps: then the members of the smallest
  clashing sets are reported (`System::clashes`,
  [sketch-clashes.md](sketch-clashes.md)), and if none is found whatever does
  not hold.
- **What is still free:** `System::freedoms` gives the null space per component;
  the same note tells how the motions are named and held.
- **Which elements are fixed:** an unknown is determined when it has no component
  in the null space of J (the last n − r columns of the QR's permuted basis).
  An element is *iso-constrained* (green) when all its unknowns are determined,
  *under-constrained* (white) otherwise.

The sketch status (Sketch Solving Status) is the worst of its components:
inconsistent > over-constrained > under-constrained > iso-constrained.

**Solutions the equations allow but a sketch does not.** A converged solve
is written back only when no element collapses (`is_degenerate`), no arc
jumps to its complement (`flipped`), and no offset copy turns inside out
against its source (`inverted`): a line copy running against its
source's direction, or an arc copy with its ends on the far side of the
centre. The last one meets every Offset equation (concentric, ends on the
rays through the source's ends, radius from the joint) yet stands for a
negative radius, and the outline then crosses itself. Such a solve moves
nothing; the sketch is inconsistent with the copy red, and outside the
Sketcher the sketch fails by its constraints (`err_sketch_unsolved`). A
profile that crosses itself for any other reason (drawn so, a trim or
corner that left it so) is refused where it is used: Pad, Pocket, Shaft,
Groove, Rib and Multi-sections give `err_profile_crosses` with the two
elements and the point (`sketch_analysis::crossing`), and
`Analysis::usable` is false for it.

## 7. Linear algebra

A dense Householder QR with column pivoting, written and tested here (about 200
lines): it gives the least-squares / minimum-norm step and the numerical rank in
one factorisation. Rank tolerance: `max(m, n) · ε · |R₁₁|`. Components in real
sketches have tens of unknowns; a component of 600 unknowns (a 300-constraint
sketch that does not decompose) costs about 50 ms per factorisation, which is
why decomposition and drag-only-one-component matter. There is no sparse
factorisation.

No external linear algebra crate: the kernel stays dependency-light and fully
ours; the code is small enough to own.

## 8. Data model and file format

- `Sketch` gains `constraints: Vec<Constraint>`, each with a stable
  `ConstraintId`, a kind, the element references it acts on (element id plus
  which point: start, end, centre), an optional value (dimensions) and the
  branch it was created on.
- The document stores **solved** coordinates. Opening a file does not need a
  solve; editing does. Sketches with references to 3D geometry are
  re-solved during update because the projected geometry can move.
- Dimension values can be driven by parameters and formulas.

## 9. Tests

Families, each generated over many sizes, positions and orientations:

1. Single constraints on random geometry: each kind converges and satisfies its
   equation; the branch is preserved.
2. Reference sketches fully constrained (rectangle with dimensions, bracket,
   flange, slot plate): status iso, DOF 0, every element green.
3. Under-constrained: DOF counted exactly; minimum-norm moves (unconstrained
   elements do not move when another one is edited).
4. Redundant but consistent (a rectangle with four perpendiculars and two
   parallels): over-constrained reported, the redundant constraints named.
5. Conflicting (length 40 and 50 on the same line, a triangle violating the
   triangle inequality): failure reported, geometry unchanged, culprits named.
6. Degenerate (zero-length line, coincident points, parallel lines asked to
   intersect, tangent of a zero radius circle): no panic, no NaN, clear status.
7. Stability: a dimension changed in 1 % steps 100 times stays on its branch.
8. Drag: dragging a point of a fully constrained sketch moves nothing; of an
   under-constrained one follows the cursor; 300-constraint drag under 16 ms
   (benchmark recorded).
9. Determinism: the same solve twice gives bit-identical results.

## Not changed

When the solve finds no solution, the elements touched by a conflicting
constraint are red (`Inconsistent`). The elements tied to them by another
driving constraint could not follow and are reported `NotChanged`, brown. A solution that only collapses an element does not do this; its
neighbours keep their status.
