# Design note: the ends of Pad and Pocket

- **Code:** `crates/kangal-model/src/doc/extrude.rs` (`ExtrudeEnds`),
  `crates/kangal-model/src/extrude/{ends,outside}.rs`,
  `crates/kangal-kernel/src/up_to/` (`SurfaceLimit::leaning`, `stepped`),
  `crates/kangal-cmd-part/src/commands/pad_ends.rs`.
- **Builds on:** [up-to-limits.md](up-to-limits.md),
  [pad-direction.md](pad-direction.md), [part-options.md](part-options.md).

## 1. Whole length and beginning

A mirrored extent takes its length as that of each side, as before, or of both
together (`ends.whole`). The dialog says all three numbers in one row, so
neither reading is taken for the other. Each Side stays the start value:
files, macros and scripts mean it.

`ends.begin` moves the plane of the profile along the direction of the
extrusion before anything else is made. The length and the limits count from
the moved plane; the sketch stays where it is.

## 2. Up to a point

The end is parallel to the sketch plane at the height of the point plus the
offset. With the normal n, the way d (unit) and the point P the length along
d is ((P - O) . n) / (d . n). A point at or behind the beginning is refused.

## 3. Limits along a slanted direction

A profile extruded along d and stopped by a plane with the normal m has, over
the point q of its plane, the length ((A - q) . m) / (d . m). The kernel's
limits take the normal of the profile beside the direction, so depths are
measured along d and caps are recognised by the normal. Below 1 degree
between d and the plane the end runs too far away and is refused.

A stepped floor with an offset is the floor's solid moved by the offset along
the direction. When a pad ends short of the floor, a wall thinner than
the offset could let the bar slip through behind the moved copy: copies at a
half, a quarter, ... are added until the bar no longer runs into the body
(six at most, then the limit is refused).

## 4. What is outside

A pocket may take away the outside of its closed outline: the profile becomes
a square larger than the body with the outline as its hole. The faces of the
square lie outside the body; the walls carry the names of the outline.

## 5. More faces

When the profile is a face, more planar faces may be given. Each is extruded
by the same values along its own normal (or the one direction), and the tools
are united. The faces of the n-th further face are named as copies number n.

## 6. Tests

`crates/kangal-commands/tests/part/session_extrude_ends_tests.rs`.

## 7. Not built

- Rounded or drafted ends, and a draft of its own for each side of a mirrored
  extent.
- A profile twisted on its way.
