# Design note: Freeform Shape core

- **Entry point:** [freeform.md](freeform.md).
- **Behaviour:** [freeform.md](freeform.md).
  Its section for the OpenKangal core gives the modes, laws, match options and
  the tolerance defaults. Numbers marked "(ours)" are our own choice, because
  there was no reference for the defaults.
- **One deliberate departure from the usual way**, in which Control Points edits the surface in place, as a datum, and makes an unlinked copy of a feature result.
  We keep the same modes and laws but store the edit as a feature that
  re-applies on update. This is the point of the core.

## 1. What the core is for

A user can **shape NURBS control points inside the parametric tree and keep the
result when the inputs change**. In some programs the history breaks once a child
is edited; here control-point edits are kept as features. Around that, the core has the structure tools that make it possible
(Rebuild) and the continuity tools a surfacing user needs first (Match, comb,
zebra, connect checker).

## 2. Kernel (`kangal-geom`, `bspline/shape.rs`)

Built on (see [bspline.md](bspline.md), [surface-fitting.md](surface-fitting.md)):
- knot insertion, refinement and degree elevation on curves;
- `insert_knot`, `split`, `ders2`, `curvatures` on surfaces;
- interpolation, approximation and least-squares surface fit.

Routines. Each one returns a result within its stated tolerance or a typed
error, and never panics on bad input (NaN, empty, degenerate):

1. **Knot removal** on curves and surfaces, per direction (Tiller), with a
   distance bound. It reports how many knots were removed.
2. **Degree reduction** on curves (and surfaces per direction) within a bound.
   It refuses when the bound cannot be met.
3. **Rebuild / constrained refit.** A curve or surface is refit to a given
   control-point count and degree. It can pin:
   - end positions;
   - end tangents;
   - optionally end curvature (curves) and boundary positions (surfaces).

   It returns the result and the maximum deviation: approximation with fewer
   control points than samples.
4. **Curve match.** `match_curve_end(curve, end, target, order)` makes a curve's
   end meet a target curve at a parameter, with order 0..=3 (G0–G3). Steps:
   - elevate the degree and insert knots when there are too few control points;
   - move the first order+1 control points;
   - keep the other end unless that is asked for too.
5. **Surface match.** `match_surface_edge(surface, side, target, target_side,
   order)` (`match_surface.rs`) works on untrimmed iso-boundaries, with order 0..=3. Steps:
   - make the two edges compatible (degree and knots along the edge);
   - move the first order+1 rows;
   - optionally keep the opposite edge fixed.

   With the third order the third cross derivatives are the target's too, to the
   same scale: the sections of both surfaces square to the edge then bend at one
   rate (four rows, eight with the opposite edge fixed).
6. **Edge continuity query** (`continuity.rs`). It samples a shared edge between two faces (or two
   curve ends) and returns the maximum G0 gap, G1 angle and G2 relative
   curvature deviation, with the parameter of each, and the G3 one: the rates at
   which the curvature of the section square to the edge changes with its length,
   their difference over the largest of the two and of the squares of the
   curvatures. The squares are there because a tube has no rate to compare with.
7. **Curve curvature comb data.** It returns samples (point, normal direction,
   curvature) along a curve or an edge.

Tests cover:
- match derivatives equal to their targets within 1e-9 relative;
- knot removal within its bound, and nothing removed when the bound is 0;
- refit meeting its tolerance or reporting the best deviation;
- every routine refusing NaN and degenerate input with an error.

## 3. Features (`kangal-model`, `kangal-cmd-surface`, module `freeform`)

Four feature kinds, each with a dialog with selection boxes. An empty
selection waits; it is never an error.

- **Rebuild** (`Rebuild.N`):
  - input: a curve, a surface or a face;
  - settings: control-point count and degree per direction, and pinned ends;
  - output: a curve or surface body, with its deviation shown in the dialog and
    the tree.
- **Control Points** (`Control Points.N`):
  - input: a curve or an untrimmed surface, normally the output of Rebuild;
  - stores a list of edits. Each edit holds:
    - an index key `(i)` or `(i, j)`;
    - a displacement vector, or a distance for "along normal" mode;
    - a falloff law (constant, linear, concave, convex, bell) with a radius in
      index units;
    - the mode: along the normal, in the compass plane, or along the mesh lines.
  - On update the edits are re-applied to the new upstream net. If its counts
    no longer match the stored keys, the feature is **stale with a warning**
    and passes its input through unchanged.
  - Every drag reaches the Session as one event (one undo step and one journal
    step), so MCP agents and macros get the same command.
- **Match Curve** (`Match Curve.N`): the curve end, the target, the order
  G0–G3, and keep the other end.
- **Match Surface** (`Match Surface.N`): the surface edge, the target edge, the
  order G0–G3, keep the opposite edge, and project on the target. A changed
  target re-matches.

Defaults, our own choice:

- **Rebuild:** 6 control points and degree 3 per direction, curve ends pinned in
  position, the border of a surface held.
- **Match Curve, Match Surface:** curvature (G2), the other end or the opposite
  edge kept.

The numbers are parameters: counts, degrees and edit displacements, plus the
distance in normal mode. Names are the usual ones. TEXT is English in both columns,
with ToolHelp and icons. The commands stand on a "FREEFORM" ribbon tab in Part
Design, in the groups Surfaces and Control.

## 4. App (`kangal-app`)

- **Pole overlay:** the control points and mesh lines of the selected Control
  Points input, with picking.
- **Dragging:** section 8. Dragging reports events to the Session; the GUI
  only reports.
- **Analyses:** view toggles that are not features; their tolerances live in
  Options.
  - **Curvature comb** on selected curves and edges, with an adjustable scale.
  - **Zebra:** stripes computed from exact per-vertex normals at tessellation
    time (wgpu shader), never from face normals.
  - **Connect checker:** shared edges coloured by their G0/G1/G2 deviation
    against the tolerances, using kernel query 6.

## 5. Tests

- **Kernel:** `bspline/tests_shape.rs`: match derivatives equal to their targets
  within 1e-9 relative, knot removal within its bound (nothing removed when the
  bound is 0), refit meeting its tolerance or reporting the best deviation, every
  routine refusing NaN and degenerate input with an error.
- **Through the session** (`session_freeform_tests.rs`), a computer-mouse top
  shell built the way a user would:
  1. Sketch three cross-sections and a spine, then make a Multi-sections
     surface.
  2. **Rebuild** it to 6 × 5 control points, degree 3.
  3. Raise the palm hump with **Control Points**: normal mode, bell law.
  4. Sweep or extrude a side band, then **Match Surface** the top to the side
     at G2. The connect checker query reports G2 within tolerance.
  5. Change a section dimension. The hump edit re-applies and the match
     re-runs.
  6. Change Rebuild's counts. Control Points goes stale with a warning, with no
     crash.
  7. Undo and redo, then save and reopen.

## 6. How it is put together

- **Features.** `Rebuild`, `ControlPoints`, `MatchCurve` and `MatchSurface`
  are geometry features in a geometrical set (crates/kangal-model/src/freeform.rs).
  Each result is a one-edge wire or a one-face sheet with its face named
  `Side.1`. The cache key covers the definition and the features it reads, so
  an upstream change re-fits, re-applies or re-matches the feature.
- **Readings.** The Rebuild deviation and the Match continuity (gap, angle,
  curvature, plus a connect check against 0.001 mm, 0.5° and 5 %) are
  computed on every update. They are kept in the `Build`, not in the file.
  The dialogs show them, and MCP's tree JSON carries them.
- **Stale.** When the input's net is no longer the stored `net`, or an index
  is out of range, Control Points passes its input through and records the
  note `warn_ff_cp_stale` with the result kept. The body does not stop.
- **Dialogs.** `commands/freeform.rs` has one command type for all four tools.
  The selection boxes start empty and wait; OK says `err_ff_missing`.
  - A pick on an edge or face of a one-edge or one-face geometry feature is
    taken as the whole feature, except in Match Surface, which needs the edge.
  - Control Points draws the poles as overlay handles and the mesh lines as
    lines, and labels the current point. A click on a handle picks a point.
    A click beside one lands on the element, which stays in its box while
    the net is shown; a click on the box empties it.
  - The rows (mode, law, reach, Point U and V, distance or X, Y, Z) edit the
    last edit. New Edit, Remove Edit and Apply are buttons. Apply commits one
    undo step and keeps the dialog open; OK drops edits that move nothing.
- **Parameters.** `Count\U`, `Count\V`, `Degree\U` and `Degree\V` on
  Rebuild. `Edit.<n>\Distance`, `\X`, `\Y`, `\Z` and `\Radius` on Control
  Points.
- **Ribbon.** Part Design has a FREEFORM tab after SHEET METAL, with group
  SURFACES (Rebuild, Match Surface, Match Curve) and group CONTROL (Control
  Points).
- **Tests.** Beside the trial of §5, `session_freeform_tests.rs` covers the
  empty dialogs, a refusal on a trimmed (split) target and Match Curve at G2
  and G0.

Choices:

- The target end of Match Curve is the
  one nearer the moving end.
- Rebuild of a trimmed face refits the whole underlying surface.
- In Normal mode on a curve, points move along the curve's principal normal.
  On a straight curve they move along a fixed square direction.
- The trial matches the side band to the bumped top, not the other way round,
  so the top keeps its bump. Both sides are rebuilt to 6 × 5 first, because
  G2 with a kept opposite edge needs at least 4 rows.
- Match Surface and Match Curve fit a rational or periodic input to a plain
  B-spline first (see §7); `err_ff_rational` / `err_ff_periodic` remain for
  a fit that cannot be made.

## 7. Inputs, reach and warnings

- **Any face is an input.** `freeform::face_surface` gives the
  B-spline form of every face a tool is given: a B-spline face as it is; an
  extruded planar spline exactly (the spline in u, a line in v); a plane,
  cylinder, cone, sphere or torus as its exact rational NURBS over the
  parameter box of the face's loops; a swept surface by its B-spline form.
  A face with no such form is refused with `err_ff_not_bspline` and the
  reason. Rebuild and Control Points take the result as it is (a rational
  net keeps its weights); the matches, whose kernel calls move control
  points without weights, fit it first (`polynomial_surface`,
  `polynomial_curve`: a non-rational cubic within a millionth of the size).
  A face converted over its own box is untrimmed by construction, so an
  extruded or cylindrical face goes straight to Control Points and Match
  Surface.
- **Refusals in words.** A pick a box cannot take is refused with its
  reason in the dialog's note row (`err_ff_need_curve`, `err_ff_pick_edge`,
  the input's own failure) until the next pick or box change.
- **Reach.** `Edit.<n>\Radius` is the reach: the edited point moves in
  full, a point `d` rings away (`0 < d < reach`) by `law(d / reach)`, the
  ring at the reach and beyond do not move. Every law is exactly 0 at
  `s >= 1`. A reach that ends on an open boundary leaves the boundary in
  place.
- **Warnings.** A note under a `warn_` key is a warning: the result is
  kept, the body goes on, the tree shows it through `Session::tree_warning`
  (yellow) instead of `tree_failure` (red), `failed_features` leaves it out
  (`warned_features` lists it), Update Diagnosis lists it with
  `DiagnosisRow::warning` and does not open for it alone. Stale Control
  Points (`warn_ff_cp_stale`) and a Match Surface whose junction cannot be
  read (`warn_ff_no_normal`, the kernel's `UndefinedNormal`) are warnings.
- **Match Curve orientation.** `match_curve` calls the kernel's
  `match_curve_to` with the target and its end, so the target's tangent is
  the way it runs out of that end, also at turns of 90 degrees or more.
- **Dialog work.** The dialog makes and tessellates its preview only
  when the definition or an input feature's result changed (the shapes and
  bodies are compared by handle and held while compared). The pole label is
  drawn only for an index inside the net. Another element in the Control
  Points box keys the edits to its net and drops those past it.

## 8. Dragging control points

- A primary drag in the view that starts on a handle of a command whose
  `Command::drags_handles` is true (Control Points with a net) moves that
  handle: the viewport draws the handle's new place while the button is
  held and at the release reports `Session::drag_handle(index, by)`, `by`
  the move in the plane through the handle square to the view (the two
  view rays cut by that plane, so the point stays under the cursor in
  parallel and perspective views). Turning the view drags in another
  direction.
- Control Points takes the move as a Compass plane (X, Y, Z) edit of that
  pole: added to the last edit when it is the same pole in that mode, else
  a new edit (the last one's law and reach), as a click would make it. The
  rows show the result; Apply and OK keep it as before.
- The journal records `DragHandle { index, by }`; MCP has `drag_handle`.
  A drag that no command takes is discarded from the journal.
- Test: `session_freeform_tests.rs::control_points_dragged_in_the_view_move_by_the_drag`.

## 9. Zebra in perspective and the connect colouring

- The zebra shader reflects the true ray from the eye to each point in a
  perspective view (`Uniforms::eye`: the eye in world space, w = 1), so
  stripes on a large surface seen close up bend as the reflection of real
  bars would; a parallel view keeps the single view direction. The eye is
  the origin of the camera's pick ray
  (`viewport/tests/mod.rs::the_perspective_zebra_reflects_the_ray_from_the_eye`).
- The stripes are the bars of one coordinate of the reflected ray (Klass 1980).
  In a parallel view that coordinate runs from -1 to 1 along a diameter of a half
  ball, so the ball shows as many dark stripes as the option says. How much of a
  stripe is dark, and whether the lamps go with the viewer or stand in space, is
  set under *Lighting*. Lamps in space: the ray is turned back into the world and
  its y and z are taken, which from the front are the right and the up of the
  view; from there both kinds give one picture. The shader gets both settings in
  the one number that was free: the dark share, and 1 more for lamps in space.
- Edge colouring by connection quality in the viewport is the Connect
  Checker of Surface Design (`gsd_connect_checker`):
  each shared edge is drawn in the ramp of its gap against the largest
  allowed gap, with the worst gap labelled. Match Surface's own reading
  stays in its dialog and the tree JSON.

## 10. Match on part of a target, and Project ends

- **Kernel.** `bspline::match_surface_edge_on(surface, side, target,
  target_side, on, order, keep_opposite)`: with `on = Some([a, b])` the two
  points are projected onto the target's boundary curve and the target's
  cross-derivative curves are cut to the stretch between the projections
  (`BsplineCurve::segment`) before the edge is made compatible and matched,
  so the changed edge runs exactly over that stretch. Projections that meet
  in one point are refused (`DegenerateTarget`). `match_surface_edge` is the
  same with `None` (the whole side).
- **Trimmed targets.** `freeform::target_boundary` takes the target edge as
  before when it is a whole side of an untrimmed face; else any edge lying
  on an iso-boundary of its face's (whole) surface: a face trimmed
  elsewhere, or an edge that is only part of a side. The edge's own ends
  bound the stretch met. The surface that changes must still be untrimmed
  with its edge a whole side (`err_ff_not_iso` says to rebuild it first).
- **Project ends** (`MatchSurface.project_ends`, row "Project ends",
  default off): the changed edge's own corners are projected onto the
  target's side instead; a narrower surface then
  meets only the middle of a longer target rather than being stretched to
  its ends.
- **Reading.** A match on a stretch is read along the changed edge (the
  target's side runs on past it); a whole-side match reads along the
  target's side as before.
- Not built: Match Curve's projection, a rational or periodic changed
  surface kept rational, Rebuild of a trimmed face refitting only the face.
- Tests: `bspline::tests_shape::a_surface_edge_matches_a_stretch_of_a_longer_target`;
  `session_freeform_tests.rs::{a_trimmed_target_is_met_along_its_edge,
  match_surface_projects_its_ends_onto_a_longer_target}`.

## 11. Symmetry, and Rebuild until close enough

- Control Points takes a plane of symmetry (`ControlPoints::symmetry`). Every
  point of the net gets the one nearest its image, within a hundredth of the
  net's size; a net where that is not one to one is refused by name. The moves of
  an edit and of its image are mixed by their shares of the law, as far as the
  stronger of the two reaches: a point both reach does not go twice as far, and
  points on the plane stay on it (`freeform_points.rs`).
- Straighten row (`CpMode::StraightU`, `StraightV`) lays the row of points through
  the picked one onto the line between its ends, square to it, so the spacing
  stays. The reach counts rows and the law fades them in.
- Rebuild "until close enough" (`Rebuild::within`) lets the counts grow by a
  quarter at a time from the typed ones until the measured deviation is small
  enough, at most 60 per direction. When it is not reached the result stays, with
  a warning.

## 12. Many points at once, held borders, how far it moved

- **An edit** (`freeform_edits.rs`) picks boxes of the net: one point, a row and a
  column are boxes. The share of the move a point gets is the largest any picked
  point gives, not their sum. In a new edit the two directions fade each by its own
  law and reach and the shares are multiplied (`apart`); an edit without that word
  keeps the one law of the larger distance. A point with no share is not written.
- **Moves** (`freeform_moves.rs`): the three of before, straighten, and turn, scale,
  the mean plane, smoothing and the patch between the rows around a box. Smoothing
  goes in two half steps (0.6307, -0.6732), so that waves of more than about
  fourteen points stay and nothing shrinks; neighbours weigh by one over their
  distance. The patch takes the mean knots of the rows for the shares, which makes
  it the bilinear blend of its four borders exactly.
- **Held rows.** At a clamped border the derivative of order k across it needs the
  rows 0 to k only. Holding one, two or three rows therefore keeps the place, the
  tangent plane and the bend exactly. A plane of symmetry holds the image too.
- **Joints** (`commands/freeform/joints.rs`). When an element is picked the dialog
  looks for shown skins with an edge along a whole border and reads the joint with
  the limits of the connection check. After every edit it reads again and says which
  joint got worse, from what to what, and how many rows to hold. A new edit holds
  them by itself unless its point lies in these rows. It is a matter of the dialog:
  a feature does not depend on its neighbours. Neighbours are skins, not faces of
  bodies.
- **How far it moved** (`freeform_moved.rs`): by the nearest point on the surface as
  it was, with a sign, on at most eight places per knot field, the best one climbed
  to. The largest move of a point of the net bounds it.
- **A half** (`CpHalf`): after the edits the border nearest the plane is laid onto
  it, and with `smooth` the next row square over it. The mirror itself makes the
  bend equal then. The other half is drawn in the preview only.
- **Small steps.** Shift during a drag makes it ten times slower from where it was
  pressed; an arrow key is a `drag_handle` of one step along the model axis nearest
  to that way on the screen (`Session::step_handle`). Drags are rounded to 1e-9 mm,
  so ten steps of 0.1 are 1.
- Not built: a move along a picked line or in a picked plane, weights, pulling a
  point of the skin instead of one of the net.

## 13. A light patch to start with

Fill has *Light patch* (`GsdFill::light`, `gsd_surface/light_patch.rs`): two, three
or four curves in any order, or four points, become one free-form face with a net of
the size typed. The missing sides are straight lines. Ends up to 0.1 mm apart are
drawn to their middle; further apart is refused with the gap. The four sides are
blended exactly (`coons`) and the result is refitted with its border pinned; the
deviation is read as the largest gap. Three sides that close are refused: a side
without a length has no net to pull at; the plain fill takes them.
