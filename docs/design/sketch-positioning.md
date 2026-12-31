<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
# Design note: Positioned sketches

- **Code:** `kangal-model/src/sketch_positioning.rs` (data and frame),
  `reference/sketch_position.rs` (what the references give),
  `kangal-cmd-base/src/commands/sketch_positioning.rs` (dialog rows),
  `kangal-cmd-base/src/commands/sketch_support.rs` (Positioned Sketch and Change Sketch Support).
- **Builds on:** [sketch-support.md](sketch-support.md),
  [sketch-frame.md](sketch-frame.md).

## Behaviour

Type **Sliding** takes the implicit positioning of the support. Type
**Positioned** starts from that frame and changes it:

| Row | Effect |
|---|---|
| Origin | a point: its foot on the support; a circular edge or sphere: its centre; a line: where it pierces it |
| Origin is | the point above, the middle of an edge or line, or where two lines cross seen square to the support , or the centre of area of a face |
| Orientation | H runs along the line, edge, axis or plane normal, projected onto the support, or towards a point; "Along the plane" takes the line a plane cuts the support in; a curved face gives its axis, or its normal nearest the origin; "Reference gives V" puts V there instead |
| Swap H and V | exchanges them |
| Reverse H / Reverse V | turns one axis; reversing one of the two also turns the sketch normal |

Type **Isolated** stores the frame itself (`Positioning::fixed`) and
puts the sketch on the part's first plane, which cannot be deleted, so nothing it
stood on is needed any more. Choosing another type ties it again.

The references are stored and resolved at every update, so the sketch follows
them. They count as dependencies (update order, delete, copy). Elements and
constraints stay in sketch coordinates.

## Refused

A parallel origin line (`err_pos_parallel`), a direction square to the
support (`err_pos_direction`), an origin that is neither point nor line
(`err_pos_origin`), and references built from the sketch or after it (as for
the support).
