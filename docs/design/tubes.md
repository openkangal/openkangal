# Design note: tubes and bars along a path

- **Code:** `crates/kangal-kernel/src/rib/{corner,mitre,grow}.rs`,
  `crates/kangal-model/src/doc/tube.rs` (`RibMore`),
  `crates/kangal-model/src/rib/{section,open,template}.rs`,
  `crates/kangal-cmd-part/src/commands/{tube,tube_section,sweep_rows}.rs`.
- **Builds on:** [rib_slot.md](rib_slot.md).
- **Rule:** a tube is a Rib whose section is given by numbers. Everything about
  corners and size works for a drawn profile and for a Slot as well.

## 1. Path and section

The path is a center curve, or points typed as a table. Points nearer than
0.001 mm to the one before, and points where the path turns less than 0.1 degree,
are left out and counted in the dialog.

A round section takes the wall or the inner diameter; the file holds the inner
one. A rectangle has inner corners with the outer radius less the wall. A size
from stock is the section of a steel profile of the standard library, stored
by family and size. At the start of the path the section stands square to it
with its height upward; `turn` turns it about the path.

## 2. Corners

Between two lines with the directions t1 and t2 the mitre plane goes through
the corner with the normal (t1 + t2) / |t1 + t2|. The frame goes over the
corner by the smallest turn that takes t1 to t2, so both legs meet the plane
in one outline: the volume is the area times the way of its middle. Each leg is
a prism made longer and cut with the two planes by one boolean; the legs are
glued at the cut like other pieces of a sweep, so a leg keeps planes and
cylinders. A leg is too short when an outline point would come out behind
where it went in. Above 150 degrees the tip would be longer than 3.7 widths, and
the corner is refused.

A bend takes R tan(angle / 2) from both legs. k cuts are k mitres of angle / k
on the polygon that touches the arc: the middle pieces are
2 R tan(angle / 2k) long.

On a closed path the hollow is a shell inside. In space the outline can come
back turned; then the sweep is refused (`Twisted`), since no twist can be
spread over mitred legs.

A mitre needs two lines, Keep angle (or a direction that gives the same frame),
no twist and no change of size.

## 3. Size

The size f goes evenly with the length from 1 to `end_size`: a straight sweep
has A L (1 + f + f^2) / 3. With a guide, f is the distance to the guide in the
plane of the section against that at the start, and the frame looks at the
guide. Where the guide meets the plane several times the place next to the last
one counts. Such faces are B-spline surfaces within the tolerance of the sweep.

## 4. The hollow at the body

The tube goes in as a full bar, then its hollow is cut, run on through the wall
ahead. The walls ahead are found by the run-on hollow within the body before the
feature; the first one is opened when the end touches it, or when the tube was
carried on to it. The cut stops half way to the next wall, at most 1 mm
behind the opened one. A pattern of such a tube copies the tube, not the
opening.

## 5. Templates

For a round tube and a corner of the angle 2b the edge of the paper is
y = r tan(b) cos(phi) over x = phi (r + paper / 2), phi = 0 at the longest line.
The drawing is an SVG in millimetres with a 100 mm line to check the print. It
holds for the outer edge of the cut.

## 6. Tests

`crates/kangal-kernel/src/rib/tests_corners.rs`,
`crates/kangal-commands/tests/part/session_tube_tests.rs`, and those in the files
above. The numbers are worked out by hand.

## 7. Not built

- A corner of its own kind or radius for each corner; a bought elbow; square
  cuts where one piece runs through.
- An end with a gap to a body, and the template of a branch on a tube.
- Mitred legs of a profile that changes its size, two factors for width and
  height, and a closed path in space whose profile comes back turned.
- The name of the stock size in the parts list.
