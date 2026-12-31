# Tool paths over free forms

Three axes, from one side. Command `make_form_program`; the mathematics are in
`kangal-paths/src/form`. What a program is, how it is written and read back stands in
[tool-paths.md](tool-paths.md).

A path is told by the tip of the cutter. The cutter is a disc of the radius r1 whose rim is
rounded with r2: a ball (0, r), a flat cutter (r, 0), one with corners between them.

## On the machine

`lying.rs`: a flat face looks up, or the part lies on it. The part is its triangles, within
0.01 mm, in the axes of the program; Z 0 is its highest point.

## Where the tool rests

`skin.rs`: the lowest height of the tip at which the cutter touches the part from above.
Everything else asks only this.

* Face with the unit normal n turned up: it touches at `x - n_xy / |n_xy| (r1 + r2 |n_xy|)`,
  which counts if that lies in the triangle seen from above.
* Edge: `height along the edge - rise of the cutter there` is concave along the edge. For a
  ball its top is at `foot + sqrt(r^2 - d^2) sin g`, for a flat cutter at the end of the
  stretch, else it is found by 50 halvings.
* Corners are ends of edges. Upright faces say nothing; their edges do.

Metal left on all sides: the same with r2 larger by it, the tip raised by it. Faces to keep
away from: the same for those faces alone, and the higher of both. A grid of tips is only used
to find borders; every point of a path comes from the triangles.

## Layers

Heights from the top of the raw piece, no farther apart than told, one more on every flat
floor larger than the end of the cutter. At each height rows through what is free, then along
its border. No strip stays as long as the rows lie closer than the cutter is wide: a free
place has a free row within half a row, or the border lies between, and the cutter goes along
that. So `0 <= rest over what this cutter can reach < one layer`.

Down: beside the raw piece straight, in the free; else on a ramp to and fro along the way
itself. A way so short that the ramp would go over it more than 100 times is entered straight.

## By lines

Rows over the box of the part, points by halving until the middle of each piece is within half
the tolerance of the skin.

## By height

`contour.rs`: the borders of the free places at a height. The grid says where one runs, each
of its points is found by halving on the skin, and points are added until the line is within
half the tolerance.

## Ridge

Between two lines of a ball r whose places of touch lie s apart along a skin of the bend radius
R across them, f = s / 2R:

```
flat     h = r - sqrt(r^2 - s^2/4)
raised   h = (R + r) cos f - sqrt(r^2 - (R + r)^2 sin^2 f) - R
hollow   h = R - (R - r) cos f - sqrt(r^2 - (R - r)^2 sin^2 f)
```

Lines p apart in plan on a slope b across them lie `p / cos b` apart, heights dz apart
`dz / sin b`. The window takes the flat form up to a slope that is told (heights: from it on)
and says that a raised round has more.

## Flat and steep

`split.rs`, alone in its file: the slope of the way of the tip, from its height 0.02 r to each side. Lines
stay where it is below the limit, heights where it is above, both carried on by two steps. Then the
way along the skin between two lines is never more than 1 / cos of the limit times the pitch. There are these two paths and no third one over
the seam (tool-paths.md, "Never to be added").

## What a larger cutter left

`leftover.rs`, alone in its file: on a grid of r / 8 the skins both cutters would leave when they go
everywhere, `min over all places of (tip + rise)`. Where they differ by more than told, the smaller one
meets metal; its ways are kept as far as it reaches such a place. The grid may let it go a cell too far,
never too short by more than one.

## Inner corners

`traced.rs`, alone in its file: a rounded cutter that crosses an inner corner touches first one face,
then the other; the normal at the touch jumps by more than 20 degrees, however near the two places
are. On a raised edge it turns evenly. The jumps are looked for on rows a quarter of the radius apart, once
along X and once along Y, and joined from row to row.

## Out of the holder

`reach.rs`, alone in its file: the largest of `rest of a flat disc of the holder's radius and 1 mm more +
1 mm - tip` along the cutting moves is the least the cutter must stand out.

## Into the part

`check.rs` looks at the cutter at every move, rapid ones too, each 0.25 mm or a tenth of the radius. It asks the skin anew and knows nothing of how
the path was made. The cutter is taken thinner by the error of the triangles, the
tolerance and 0.02 mm. What is still in the part stops the file.

## The holder

`holder.rs`, alone in its file, when its size is told: at places along the path, how low a disc of its radius
may stand over the finished part, against how low it stands. It is a distance at a place, nothing else: no
volume is swept or taken away for it, and it does not look at the raw piece.

## Watching the cut

`stock.rs`: the raw piece, a box, as heights on a grid of at most 320 cells a side, cut by the
form of the cutter. It gives the volume and finds rapid moves through metal, for layers only:
what stood there before a last cut is not known.

## Sides

`sides.rs`: the part stands on a plate that turns about Z (C) on a cradle that tilts about X (A). A side
w of the part looks at the tool when `Rx(A) Rz(C) w = z`:

```
A = acos w_z,  C = atan2(w_x, w_y)      or      -A,  C + 180
place of p     P = qa + Rx(A) (Rz(C)(p - qc) + qc - qa)      qc on the axis of C, qa on that of A
```

Of the two the one within the travel of A with the shorter turn from C 0 is taken; a row takes the
other. X of the program is X of the machine then, not that of a sketch on the face. Each side is a
program with a zero of its own: the window tells its place on the machine. The program begins with
`G53 G0 Z0` and only then `G0 A.. C..`; its reader refuses a turn without the first.

Only this kind of table. The machine and the clamps are not looked at while it turns: the window tells how
far the part reaches round the tilting axis. What another side cut away is not known to the stock.
Nothing is wrapped round a cylinder.

## What is not built

* **Anything that steers the path by how far the cutter is in the metal** (see tool-paths.md).
* A ridge that is even over the whole skin: the step by the bend is there (`ridge.rs`), a field
  of lines by it has no answer to hold it against yet.
* Rings and lines from a centre, between two curves; rings instead of rows in a layer; one
  pocket to its end before the next.
* Undercuts, leaned tools, the side of the cutter, all axes at once.
* Arcs in the path: it is written in short lines.
