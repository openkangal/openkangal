# Depth of Surface Design

The deeper options of Multi-sections Surface, Fill, Sweep, Healing, Connect
Curve and Points Repetition. The base of these commands is in surfaces.md §4, join.md and curve-laws.md.

## 1. Multi-sections surface

`gsd_surface::multi_sections_with` takes the way along a spine when the
options ask for a spine, an open end or a coupling by hand
(`gsd_surface/multi_spine.rs`); all other surfaces are built by
`multi_sections`.

- **Spine.** Run by arc length with its rotation-minimizing frame
  (`track.rs`). Every section is written in the frame where its plane crosses
  the spine; the coordinates between follow the cubic spline through them
  (`cardinal.rs`), so a row of the surface lies in the plane square to the
  spine. The spine must cross every section's plane, in the order of the
  sections, and be open.
- **Guides** are met where they cross the row's plane; the gap is spread over
  the row from guide to guide.
- **Relimitation.** With an end not relimited the surface runs on to the end
  of the spine, or of the shortest guide. Without either there is nothing to
  run along and the command says so.
- **Coupling by hand.** A coupling is a point on every section, in their
  order. The parameter of each section is run by a smooth increasing map
  (`coupled.rs`), so no crease and no extra face appears along a coupling.
- **Tangent supports** at the end sections turn the leaving direction into
  the support's tangent plane.

The finished patches are fitted row by row (`fitted.rs`): each is the cubic
through a grid of the target, doubled where it strays between its nodes.
Neighbours share their nodes and so their side. The knots lie on the nodes,
and the sections' knots are among them, so cubic sections are met exactly.

**Curvature at the ends** (`multi_sections_curved`). An end
that is curved leaves its support with the same curvature, not only tangent.
Two surfaces tangent to each other all along a curve have the same curvature
there as soon as one direction across the curve bends alike (Pegna and Wolter
1992). So the bend across is read off the tangent surface at the end, and what
it lacks is added along the support's normal, by a term that is gone at the next
section (`multi_ends.rs`). A guide that bends otherwise than the support keeps
its way; the curvature then differs beside it, over a seventh of the section to
each side. The dialog offers it for an end as soon as that end has a support.

**Tangent along the guides** (`guide_sides.rs`). A guide may lie on surfaces of
its own. The surface holds the guide, so it is tangent there as soon as the row
across the guide leaves it in the support's tangent plane, and has the curvature
as soon as that row bends like the support. What a row lacks of either is added
by a term that starts at the guide and is gone at the next one, first the slope,
then on the row so bent the curvature. The sections must have it themselves: the
sine of the angle at a section may be 0.0087 (half a degree), its curvature may
differ by 2 % or 1e-4 per mm; the little that is left there is spread off the
rows between, so every section is still met. A section that does not is named.
At a corner of closed sections each side is judged by itself and the one that is
tangent is held. Where the support of an end and that of a guide have different
tangent planes at their common corner, the guide's is kept.

**Tension at the ends.** The direction in which the surface leaves an end support
is multiplied by it: 1 is the surface's own speed. Between 0.1 and 2.5 the rows
stay in order; other values are refused.

**Closing point.** A closed section may start at any point: its curve is cut there.

Not built: tangent supports at inner sections, different numbers of vertices coupled by the rule "tangency then curvature".

## 2. Fill

`gsd_surface::fill_sides`: every boundary curve has a continuity (point,
tangent, curvature) and the faces it may lie on.

| Boundary | Faces | Map |
|---|---|---|
| Three corners, five or more | one per corner, meeting in the middle | regular polygon (`fill_polygon.rs`) |
| Four corners | one | square (`fill_polygon.rs`) |
| Smooth | five: a middle one and four round it | unit disc (`fill_disc.rs`) |
| One or two corners | one | a single patch; curvature refused |

A smooth boundary gets no corner of a face, because a corner on a smooth
curve has no tangent plane of its own. The polygon mixes the corner surfaces
with weights that vanish on the far sides (Charrot and Gregory). The disc
runs each Fourier mode inwards by the solution of the triharmonic equation.

Where two supports meet at a corner in different planes, no surface is
tangent to both there; the fill eases from one to the other and the angle
left is reported. The dialog shows the largest gap and angle, read off the
finished faces.

Between its sides the shape is the fill's own: tangent openings of a ball of
radius 30 with a sagitta of 4.5 mm come back to 0.25 mm with three corners,
0.4 with four; with five the middle stays 1.6 mm flatter.

The passing point adds a bump that vanishes at the boundary to the order the
continuity asks for.

**Several points** (`fill_through`). Every point gets a bump
of its own, half the domain wide; their heights are found together, so that all
points are met at once, and what the fit leaves is pushed again. Points that fall
on one place of the fill are refused. With more than one point a frame without
supports is filled over the regular domain too, not by the single patch;
that patch (one or two corners, or `one_face`) still takes one point. The
Passing points box takes a list; a second click takes a point out.

**Tension** (`fill_pulled`). The direction into the fill is multiplied by it, per
boundary curve or for all. It comes up from 1 over 30 % of a side at a corner,
and where two curves of different tension meet on a smooth boundary, so the
corners stay as they are. The single patch has none and refuses one.

`one_face` makes a single patch, whose tangency fades out near the corners: a choice in
the dialog.

## 3. Sweeps, laws, wires

The profile is made anew in every plane square to the spine (guide 1 when
none is given), from the points where the guides cross it
(`subtypes.rs`). Where the guides do not all reach, the sheet covers the part
they share.

- **Line:** two limits; limit and middle; reference surface; reference curve;
  tangency surface; draft direction.
- **Circle:** three guides; two guides and radius; centre and two angles;
  centre and radius; two guides and tangency surface; one guide and tangency
  surface.
- **Conic** (`conic.rs`): two guides, two tangencies and a parameter; three
  guides and two tangencies; four guides and a tangency; five guides. The arc
  is a rational quadratic whose middle control point is kept homogeneous, so
  parallel end tangents (half an ellipse) are no special case.

The point where a line or a circle touches a surface is solved in the
surface's parameters from a grid of starts (`tangent_points.rs`).

**Relimited and smoothed paths** (`paths.rs`). A sweep may start and end at a point
(the place of the path nearest to it) or where the path crosses a plane. The path
is the spine, or the first guide without one. The implicit profiles run along the
part that is kept; an explicit profile is carried there from the start of the
whole path, where it is drawn, so it does not jump when a limit moves. A closed
path needs both limits and keeps the part from the one to the other in its own
direction. A path with corners or jumps of curvature is smoothed first, as Curve
Smooth does (curve-smooth.md), when a deviation is given; the surface leaves the
drawn guide by no more than that. The multi-sections surface smooths its guides
and spine the same way. A smoothed guide may then pass a section; what it misses
it by is taken off along the way, and the sections are met.

**Laws.** Angle, radius and the two lengths each take a Law from the tree.
Its `t` runs from its first to its last value over the sweep. A law of the
wrong kind is refused, and so is a place where the law gives no profile (a
radius under half the distance of the guides).

**Solution** picks among the possible sheets: bit 0 the other side, bit 1 the
rest of the circle.

**Connect Curve, Trim elements.** Both curves are cut at the connect and
joined with it into one wire.

**Points Repetition, Create normal planes.** Makes, with the repetition, a
hidden point on the curve by ratio and a plane square to the curve there, per
place, in one undo step. They are features of their own afterwards: a change
of the repetition's count does not change their number.

## 4. Healing

`heal::heal_with` closes the gaps as join.md describes and then, with
continuity Tangent, bends faces (`heal/smooth.rs`).

- An edge under the tangency angle and over the objective is smoothed. Both
  faces take one tangent plane along it: that of the face that cannot bend (a
  plane, a cylinder, a trimmed or a frozen face), else the mean.
- A face moves by `δ·t(1-t/w)³`: its side stays, the slope there changes, and
  `w` keeps the bulge under 0.1 mm.
- Where smoothed edges cross, the bends fade out towards the crossing: the
  small angle there stays and the edge is reported as not made tangent. No
  edge ends sharper than it was.
- Edges to keep sharp are left alone. Frozen elements do not move; when a gap
  cannot be closed without them the healing is refused.
- The report (`HealReport`): gaps closed and the widest, edges still apart,
  the largest move, edges made tangent, not made tangent and left sharp. The
  dialog shows it before OK; what is left is marked in the view.

Not built: distance objective, curvature, bending trimmed faces.

## 5. Dialogs

`commands/gsd_surface/form.rs`: a form gives its boxes and rows from the
feature's values; the shared command does the picking, the preview and OK. The
rows follow the choice of type and subtype. A coupling is edited by its
number, a boundary curve by its place in the list.

## 6. Test part

The housing of a hair dryer (`gsd_surface/tests_fill.rs`): five oval sections
along a bent spine, the rear filled tangent (then with curvature) to the
barrel, the nozzle filled flat, all joined and closed into a solid. The
continuity is measured on the finished faces along the whole shared edge.
