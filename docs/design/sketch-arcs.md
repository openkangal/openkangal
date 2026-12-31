# Design note: arcs and points in sketches

- **Code:** `kangal-geom/src/profile.rs`, `prism.rs`; `kangal-sketch/src/constrain/`,
  `sketch.rs`; `kangal-cmd-sketch/src/commands/{profile,sketch_shapes}.rs`.

## 1. Data model

`Curve2` (the kernel's 2D curve, which is also the sketch's `SketchEntity`) has,
beside lines, circles, splines and ellipses:

| Variant | Fields | Meaning |
|---------|--------|---------|
| `Arc` | `center`, `start`, `end` | The arc running **counter-clockwise** from `start` to `end` around `center`. Radius = `|start − center|`; sweep in `(0, 2π)` (`arc_sweep`). |
| `Point` | `p` | A sketch point. Never part of a profile; `find_loops` ignores it. |

Why points rather than angles: constraints attach to an arc's ends exactly as to
a line's ends (coincidences with line ends must hold to rounding, so profiles
close with `SKETCH_TOL`), and the solver works on point unknowns anyway.

Why always counter-clockwise: one canonical form. A tool that wants a clockwise
arc stores it with `start` and `end` swapped and remembers which **reference**
(`Ref::start` / `Ref::end`) lies at which of its clicks. Profile does the same for
the chain direction (`Segment::{start, end}`).

`Part`s: an arc has `Start`, `End`, `Center` and `Curve`; a point element is a
point whichever part names it (tools use `Start`, like the origin).
`Element::points()` lists every element's points with their references (snap
targets, drawing, picking). `Sketch::point(&Ref)` gives a point's position.

## 2. Solver mapping (`constrain.rs`)

- Unknowns of an arc: `(cx, cy, r, sx, sy, ex, ey)`, with two equations of its
  own (`|s − c| = r`, `|e − c| = r`), tagged `OWN = 0` (constraint ids start at
  1). They are added before any constraint so the diagnosis blames constraints;
  `OWN` is filtered out of the redundant / conflicting lists. A free arc has 5
  degrees of freedom; a point 2.
- The unknown count tells the kind (line 4, circle 3, arc 7, point 2).
- Everything that works on a circle works on an arc's curve (its supporting
  circle): point on curve, tangency (line, circle, arc), concentricity, equal
  radius, radius and diameter. Arc ends and centre are points for coincidence,
  distance, midpoint, symmetry and fix.
- **Fix** of an arc fixes its 5 freedoms: centre, start, and the end on its old
  ray from the centre (fixing all 7 values would be redundant with `OWN`).
- **Tangency at a joint.** When a coincidence joins an end of one curve to an end
  of the other (`joint`), the tangency is written first-order at that point:
  the radius to the joint is perpendicular to the line (`Angle` ±π/2), or the two
  centres and the joint are in line (`Angle` 0 or π). The general equation
  (distance of the centre from the line = r) holds only to second order there:
  a line through a point of a circle is at distance r cos θ from its centre, so
  the Jacobian loses rank at the solution, Newton converges linearly (1e-7 after
  50 iterations) and the rank-based diagnosis is wrong. The branch (`side`) is
  the same as for the general form, taken at creation.
- **No flipping.** A solution in which an arc's sweep changes by more than π in
  one solve (its end passed through its start: the complementary arc) is refused
  like a collapse: nothing moves, the arc and its constraints are reported
  `Inconsistent`. A continuous change through π (the centre crossing the chord)
  is allowed. Collapsed arcs (radius or chord ≤ `DEGENERATE_TOL`) are refused as
  well.

## 3. Profiles and prisms (`profile.rs`, `prism.rs`)

- Loops are chains of edges (`LoopKind::Chain`): `points` are the corners,
  `segs[i]` says whether edge `i` (corner `i` → `i + 1`) is a line or an arc
  (`Seg::Arc { center, radius, ccw }`, `ccw` in the chain's direction).
  `outline()` samples arcs for containment and orientation; `exact_area()`
  adds the circular segments to the corner polygon (used to orient loops: a D
  has only two corners). Full circles stay `LoopKind::Circle`.
- Prism side face of an arc edge: a partial cylinder. Material lies left of the
  ring direction, so a counter-clockwise edge has the material inside the circle
  (`reversed = false`) and a clockwise one (a hole, or a concave fillet) outside
  (`reversed = true`). The face loop is the same as a planar side's: bottom edge,
  vertical at the far corner, top edge back, vertical down.
- The circle frame of every arc edge (curve and cylinder) is turned so the arc is
  centred on parameter π. Edge ranges then lie in `(0, 2π)` and never wrap, and
  the cylinder face is an iso-parametric rectangle (structured grid
  tessellation).
- Every input curve sweeps exactly one face (`FaceTag::Side { curve }`), so face
  names (`Role::Side`, element) are stable when dimensions change.

## 4. Tools

| Id | Clicks | Made | Constraints added |
|----|--------|------|-------------------|
| `profile` | start, then one per segment | lines, tangent arcs, three point arcs | coincidence per joint, tangency at every smooth joint (tangent arc, line along an arc's end, smooth three point arc, smooth closing joint), snapped H/V within the snapping distance, typed length / angle; closing on the first point ends it |
| `arc` | centre, start, end | arc running the way the cursor turned (`turned`), or by the sign of a typed sweep | typed radius |
| `arc_3pt` | start, on arc, end | arc through them | snaps (the middle one on the curve) |
| `arc_3pt_limits` | start, end, on arc | arc through them | snaps |
| `circle_3pt` | three on the circle | circle | snaps on the curve |
| `rectangle_centered` | centre, corner | 4 lines, construction diagonal, construction centre point | closing, H/V, midpoint, typed width / height |
| `rectangle_oriented` | corner, corner, width | 4 lines | closing, perpendicular, 2 parallel, typed length / angle / height |
| `elongated_hole` | centre, centre, radius | 2 lines, 2 arcs, construction axis | closing, 4 tangencies, centres on the axis ends, equal radii, typed length / angle / radius (5 DOF: two centres and the radius) |
| `cylindrical_elongated_hole` | centre, start (radius and start angle), end (signed sweep: the way the cursor turned, or a typed sweep; may pass half a turn), radius of the ends | outer and inner arcs, 2 end arcs, construction centre-line arc and its start radius (line) | closing (the inner arc runs against the chain), 4 tangencies, end centres on the centre line's ends, outer arc concentric with it, inner arc's centre on the start radius, typed radius of the centre line and of the ends (6 DOF: centre, radius, start angle, sweep, radius of the ends) |
| `polygon` | centre, corner or side middle | n lines (3 to 64, default 6), construction circle | closing, corners on the circle, n - 1 equal sides, typed radius |
| `point` | one | point | snap |
| `axis` | two | line with the Axis role | snapped H/V |

Profile options (`workbench::TOOL_OPTIONS`: `profile_line`,
`profile_tangent_arc`, `profile_arc_3pt`) are commands of the Sketch Tools group:
enabled only while a command offers them (`Command::option`), and running one
changes the running command (`Command::set_option`) instead of ending it. A
double-click in the view (`Session::double_click` → `Command::finish`) ends a
Profile open; Esc ends it too and keeps what was drawn. The chain is one undo
step (checkpoint before its first segment).

Cylindrical Elongated Hole. Around a closed chain of tangent arcs
the radii add up (outer - end = inner + end = centre line, for both ends), so
with both end centres on the centre line and both arcs concentric with it one
equation is said twice: the solver shows the sketch over-defined. Leaving out
a tangency does not help: the joint's coincidence of two points on tangent
circles then fixes only radii, and the joint can slide (one false freedom,
still redundant). Only the inner arc's centre needs one equation less: the
tangencies already put it on the bisector of the end centres, so it lies on a
construction radius from the centre to the start of the centre line, which
crosses that bisector at the centre. A radius of the ends that reaches the
centre line's radius (no inner arc) or ends that meet across the gap of an arc
of nearly a full turn (`R sin(gap / 2) <= r`) is refused at the click, the
prompt naming why (`err_cyl_hole_width`, `err_cyl_hole_ends`); a dimension
edit that collapses the inner arc is refused by the solver (nothing moves).

Dragging from the last point of a Profile draws a tangent arc, an arc has length
and angle dimensions (sketch-inference.md §3), and a line drawn on from an arc
is tangent to it.
