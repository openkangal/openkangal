<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
# Design note: Sketch frame

- There is one rule, and every sketch has it.
- **Code:** `crates/kangal-sketch/src/sketch.rs` (`Support::sketch_frame`,
  `made_axes`), `crates/kangal-model/src/build/mod.rs` (`made_face_frame`),
  `crates/kangal-model/src/build/sketch_place.rs`,
  `crates/kangal-model/src/reference/mod.rs` (`PlaneDef::axes_from`,
  `plane_axes_from_face`).
- **Tests:** `crates/kangal-commands/tests/sketch/session_sketch_frame_tests.rs`,
  `session_sketch_axes_tests.rs`.
- **Builds on:** [sketch-support.md](sketch-support.md) (implicit
  positioning).

## Problem

The obvious rule, H along the absolute axis closest to the support plane, depends on the
normal alone and jumps exactly at the axis-aligned positions, where two axes are equally
close. A plane at 90 degrees about x from xy would have H = Z, at 75 degrees H = X: an
edit of the angle would move the sketch far away from the part.

## Planes

The origin is the projection of the part origin onto the plane. H and V are chosen as follows:

| Support | H / V |
|---|---|
| Origin plane | its own axes: xy H = X, V = Y; yz H = Y, V = Z; zx H = Z, V = X |
| Reference plane | its own axes, as its definition builds them: Offset / Parallel through point keep the base plane's axes; Angle/Normal: H along the rotation axis, V = normal × H (the reference plane's frame turned about the axis); Through three points: H from the first to the second point; Through two lines, Point and line: H along the (first) line; Tangent to a curved face: H along the surface axis, else world z, y or x |
| Reference plane copied from a planar face (Offset / Parallel of a face, through any chain of copies) | the rule of any other face, below: the kernel's frame of a face carries no meaning |
| Axis system plane | the system's frame (unchanged) |

Every quantity the plane rule uses comes from the plane's definition, so H
and V vary continuously with its parameters: an angle edit only tilts the
sketch about the rotation axis.

## Faces: the rule

Measured through the automation layer (the sketch's absolute
axis data, on each face of blocks and wedges). Pads with clockwise and
counter-clockwise profiles, reversed pads and pads with two limits all
follow one rule. A face's frame comes from how the feature made it, not
from its normal. V is always the face normal (out of the material) × H.

| Face | Origin | H |
|---|---|---|
| Cap of a pad or pocket (top, bottom) | the profile sketch's origin, projected onto the face | the profile sketch's H |
| Side swept by a sketch line | the line's start, on the profile's plane (not the face's lowest corner) | along the line, from its start to its end |
| Any other planar face (and a reference plane copied from a face) | the projection of the part origin | the face normal within 45 degrees of z: x projected; else z × normal, level |

The block x 10..70, y 5..45, z 0..20 from a counter-clockwise profile on
xy, starting at (10, 5), measured as follows:

| Face | Origin | H | V |
|---|---|---|---|
| top | (0, 0, 20) | X | Y |
| bottom | (0, 0, 0) | X | −Y |
| −Y | (10, 5, 0) | X | Z |
| +X | (70, 5, 0) | Y | Z |
| −X | (10, 45, 0) | −Y | Z |
| +Y | (70, 45, 0) | −X | Z |

- **Clockwise profile:** the −Y face has H −X, V −Z, the origin at the
  line's start (70, 5, 0).
- **A cap of a pad on yz facing −x:** H +Y, V −Z.
- **A side tilted up, extruded along x:** H along the line, V +X.

`build::made_face_frame` gives the first two rows for the faces of an
extrusion that keep their names (not copies of a pattern).
`sketch::made_axes` gives the last row; it is the general side-face rule
"V = +z, H = V × normal", so a sketch on a side face stands upright.

A sketch that is to lie otherwise is positioned (`Positioning`): by an origin
and a direction it follows, or by a `fixed` frame of its own.

## Limits

- A Tangent plane on a planar face copies the face's kernel frame (rare:
  it is the face's own plane).
- The frame on faces other than an extrusion's (revolutions, fillets,
  chamfers, shells, drafts, imported solids) was not measured. They take
  the general rule.
