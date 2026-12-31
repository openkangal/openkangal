# Judging skins

Eight analyses of surfaces share one feature, `SurfaceCheck`, and one group of
the ribbon: Draft Analysis, Curvature Analysis and Connect Checker
([their note](gsd-offset-extrapolate-blend.md), section 5), and the five below. A
kept one stores what is looked at and how, never a result.

## Checks that live

A kept check with `shown` is drawn while no dialog is open. The surface module
registers who draws it (`Registrar::standing`); `session/standing.rs` holds the
drawings and `Session::overlay` puts them under that of the running command.

- A drawing is made anew when the settings of the check, or the shape of
  something it refers to, is another one. It never starts an update.
- Hide/Show hides the drawing and keeps it.
- Several checks: line pictures add up; of colour maps the first in the tree is
  shown, or that of the running command.
- While the preview of a command waits, a drawing that takes longer than what is
  left of 30 ms is grey until it follows. When something it looks at has lost its
  shape, the last picture stays grey, without numbers; the feature is marked as
  failed as before. It never goes over to other elements.

## The mathematics (`kangal_kernel::judge`)

All values are read from the exact surfaces. The triangles of the display say
where to look: their corners are taken back onto the surface, a zero on an edge is
closed in on, and a triangle over which a value changes by more than half a step
is cut in four, three times at the most.

- **Same angle to the light**: `n . l = cos(k step)`.
- **Straight lamps**: a lamp through L along a (unit) is met by the normal at p
  where `(a x n) . (L - p) / |a x n| = 0`. A row of lamps moves L. For mirrored
  lamps n gives way to the mirrored view `v - 2 (n . v) n`, and only the half line
  away from the skin counts.
- **Cuts**: with n the normal of the skin, m that of the plane and t their unit
  cross product, the curvature of the cut is `II(t, t) / (n . (m x t))`. Where the
  sine of the angle between plane and skin is under 0.05 there is no value. The
  teeth stand evenly by length and have one scale for all cuts.
- **Heights**: cuts by planes `zero + k step` along the way up; a mesh has no exact
  surface, so its triangles are cut themselves. A corner in a plane counts as
  above it, so no piece comes twice. Zero is a picked plane or the part origin.
- **Distance**: from p to the nearest place q of the other skin, with the sign of
  `(p - q) . n(q)`. Where q lies on the border and p is not square above it
  (1 %), p is past the edge and has no value. The largest distance is closed in on
  by throwing cells away: over a cell of radius r about c the distance is at most
  `s(c) + r min(1, sin f + K r)`, f the angle between both normals and K the sum of
  the largest bends met, times 1.5. After 8000 cells the search stops; what is left
  open is told as "nowhere above".
- **List**: each rule has a limit, a worst value and its places. It is passed when
  no place breaks it and none was left unread; the list is passed when all its
  rules are. The width of a face is twice its area over the length of its border.

K comes from bends met at corners of the triangles: a sharper wave between them
can hide from the bound.

## Not offered

Height lines in a drawing; joints named as meant to be sharp; distance along a direction; cuts kept as
curves (Intersection makes them); a mirrored second half; a view that goes to a
fault by itself; coarse numbers during a drag; the inner lines of a patch shown
before a rebuild.
