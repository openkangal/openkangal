# Arrows in the view that set a value

Built. The code: `crates/kangal-model/src/grip.rs` (the mathematics), `grip/places.rs`,
`extrude/grip.rs`, `dress_up/corner.rs` (where they stand), `Command::grips`,
`crates/kangal-core/src/session/grips.rs` (the drag), `crates/kangal-app/src/viewport/grips.rs`
(drawing and picking).

A grip is an arrow that belongs to one row of the running command's dialog. Pulling it and
typing in the row are the same act: both go through `Session::set_field`.

## Who does what

- **The command** says which grips it has (`Command::grips`): the row, and a line, a circle or an
  arrow to click (`Way`), with the value 0 at a known place and `per`, the value per millimetre or
  radian. It asks the code of the update for the place, so the arrow stands where the shape ends.
  It names every grip it knows; the session leaves out rows the dialog does not show or greys out.
- **The session** makes values of the cursor, rounds them, catches on geometry and sets the row.
- **The window** draws, picks and reports: `grip_start`, `grip_move`, `grip_end`, `grip_cancel`,
  `click_grip`. It asks again only when `Session::generation` has changed.
- **A script** uses `move_grip` with a value or a point, and reads `grips` in `get_state`.

## From the cursor to the value

The place on a line is the one nearest to the ray through the cursor; on a circle the ray meets
its plane and the turns are counted. The value goes from what it was at the press by as much as
the place has moved, so nothing jumps. A line within 10 degrees of the view, or a circle seen as
nearly a line, says too little: then a pixel up is a pixel more, or the tangent of the circle is
used. The rule is chosen at the press and kept.

Then, in this order:

1. The value of a catch no more than 8 pixels away: faces square to the line, axes across it,
   vertices, middles of edges of what is shown. The body of a feature being redefined counts as it
   was before the feature: an arrow never catches on its own face.
2. The nearest step: the smallest 1, 2 or 5 times a power of ten, in the unit shown, that moves
   the arrow by 8 pixels, or the step of the Options (lengths).
3. The range of the grip.

Shift leaves out 1 and rounds to the last digit shown. Rounding divides by whole powers of ten,
so 24.6 is the number typing 24.6 gives.

## A click on an arrow

It opens the box for a value. Where an edge or a vertex the command waits for lies under the
cursor, the click goes there instead: the arrow of a round stands at the first edge, and the next
edge to pick is often under it. Pulling takes the arrow in either case.

## Drag, journal, undo

While the button is down the row is set without a record; the preview follows as it does for the
dialog. The release records one `set`. Esc, or a number typed, puts the value of the press back;
the number goes into a box at the arrow. OK is the undo step, as always. A row a formula gives has a
grey arrow that is not pulled.

## Which commands have them

| Command | Rows |
|---|---|
| Pad, Pocket | both lengths, Reverse Direction |
| Shaft, Groove | both angles, Reverse Direction |
| Hole | depth, diameter |
| Edge Fillet | radius (not the width) |
| Chamfer | length 1 and 2 (not chord, height and angle) |
| Thickness | thickness, the last other thickness |
| Point, Line, Plane | coordinates; both ends; offset, angle, Reverse |
| Wall On Edge | height, angle, Reverse Position |

A round in the middle of its arc stands `r (1 / sin(a / 2) - 1)` from an edge with the angle `a`
between its faces, so its `per` is `1 / (1 / sin(a / 2) - 1)`: 2.414 at 90 degrees.

Not made: grips of up-to offsets, of the points of a 3D spline (they are references to points,
which have grips of their own) and of its tensions; an arrow on every edge or wall (only the
first one has the arrow).
