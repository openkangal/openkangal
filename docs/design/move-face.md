# Design note: Move Face

- **Code:** `crates/kangal-kernel/src/move_faces/` (`mod.rs` the way and its
  events, `rebuild.rs` the solid on its new surfaces, `round.rs` rounds and
  contacts), `crates/kangal-model/src/move_face.rs`,
  `crates/kangal-cmd-part/src/commands/move_face.rs`.
- **Behaviour:** faces of any solid move along a direction, turn about an axis,
  or take another radius. The feature is a step in the tree and its value a
  parameter.
- **Rule:** a result passes the check of solids, or the message says how far the
  way goes.

## 1. Who does what

| Face | What becomes of it |
|---|---|
| asked for | its surface moves; the pieces of one cylinder or plane go together |
| neighbour at an angle | its surface stays, it is run on or cut back |
| round beside a moved face | laid anew with its radius |
| smooth neighbour that the moved face slides along | stays (the walls of a slot whose end moves along it) |
| other smooth neighbour | moves too, or refuses the feature (`smooth` off) |
| all others | the same to the last bit |

Of a shift only the part square to flat faces acts; with none the feature is
refused.

## 2. Rounds and contacts

A round of radius r between two planes has its axis where the planes moved by r
to its side cut; a ring between a plane and a cylinder square to it has the
cylinder's axis. A ball lies where the axes of its rounds meet. Rounds between
other pairs of faces are refused.

Two smooth faces only touch, so cutting them finds their edge badly. The edge is
taken from a surface that crosses them there: the plane through a round's axis
square to the flat face, the cylinder of a ring's middle line, and so on
(`contact`). A seam lies in a plane through the axis in the same way.

## 3. The same build

Corners are solved from their surfaces and contacts (Gauss-Newton with least
steps, from the moved and the old place), edges as straight lines or circles
where these fit, else as the cut of the two surfaces nearest to the old edge.

The way is tried at 16 places, not only at its end: edges that have passed through
each other can look right again. An edge that turns round, a loop that crosses
itself or another, or faces that cross stop it; 30 halvings find the place. In
solids of more than 200 faces crossing faces are looked for at every fourth
place.

## 4. Where the build changes

Flat faces without rounds beside them go on: from a hair before the place (1 % of
the way, 0.01 to 0.5 mm) to a hair behind it by the volume between the face and
its new plane inside the neighbours (`replace_faces`), then on by §3. At most 16
such places. When nothing of the face is left it is used up and the feature is
refused with the distance. Curved faces and faces with rounds stop at the first
place.

## 5. Names

Every face keeps its name. After a change of the build, faces of one name are
numbered as pieces.

## 6. Tests

`crates/kangal-kernel/src/move_faces/tests.rs`,
`crates/kangal-commands/tests/part/session_move_face_tests.rs`: volumes worked out
by hand. The change of the volume is the integral of the face's area along its
way, so a roof 40 wide with sides at 45 degrees gains 18000 mm³ over 10 mm and is
used up at 20 mm.

## 7. Not built

- A boss or bore carried over an edge of the face it stands on.
- A round that swallows a neighbour or meets another round when it grows (remove
  it and round the edge again).
- Rounds between cones, slanted cylinders or free-form faces.
- Holes that stay blind when a face moves outwards: their walls are run on.
- Symmetric faces that move together, and a note at a thread whose bore was
  resized.
