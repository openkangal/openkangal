# Tool paths

From a part to a program for a milling machine with an upright spindle: holes, outlines,
pockets. Commands `make_drill_program`, `make_mill_program`, `make_path_list`; the mathematics are in the
crate `kangal-paths`, which knows no window and no document.

A program written here is never called proved. Its head says so, and so does the window:
run it in air first.

## The path

One list of moves (`moves.rs`): tool, rapid, line, arc, hole, note. The program, its
reader, the picture and the check for collisions all read that list. A hole stays one move
with its cycle; `plain` turns it into single moves.

## On the machine

`clamped.rs`: the face picked looks up. X and Y are those of a sketch on it, the zero is a
corner or the middle of the part's box or the origin of that sketch, Z is 0 on the highest
point of the part. Borders come from `flat_outline::borders` as lines and arcs; other
curves become short lines, 256 a turn. Outer borders run against the clock, islands with
it, by what they are and not by how they were drawn. A border inside a floor is an island
only when a face behind it rises above the floor; else it is an opening and the cutter goes
over it.

## Holes

Hole features that go straight down, one drill for each diameter.

```
tip             h = (d/2) / tan(angle/2)
depth to drive  to the full width H + h;  through H + h + b;  to the tip H
```

Order: from the hole nearest to the zero always the nearest one left; then stretches are
turned round while that shortens the way (2-opt). Between holes the tool stays low (G99)
only when the straight way there is free of the part for all of them; else high. The feed
begins above the top of the part unless one says that the metal over a hole is gone.

## After the drill

`hole_stages.rs`. All drills come first, then the tops, then the taps, one tool for each
size, as the Hole feature tells them:

| Made | Tool | Its end goes below the top of the hole by |
|---|---|---|
| Counterbore | flat, as wide as the top | its depth |
| Countersink `D`, angle `a` | cone of `a` | `(D/2) / tan(a/2)` |
| Counterdrill | cone of `a` | its depth and that height |
| Thread, blind | tap | the depth of the thread |
| Thread, through | tap | the hole and as much as the drill goes out |

Tops wait 0.2 s at the bottom. A tap goes down by its pitch with every turn (G84), so the
turns the machine allows set the feed. It needs a holder that gives way along its axis:
the window says so. The part is drawn with the core of a thread, so a tap is held against
it with the diameter of the core. The word for left-hand threads is not among those of the
open interpreter: they are left out and counted, as are threads told on a face by
Thread/Tap and tapered holes.

## Own steps

The row Own Steps takes lists for kinds of holes (`hole_steps.rs`; the works are made in
`drill_program/own_steps.rs`). Empty, the program is as above.

`Bolts = M8: centre 4, drill, tap; 8-10 plain: centre 3, drill 5, drill`

- A list has a name (without one its rule is the name), a rule and steps. The words of a rule
  hold together: a diameter or a range in mm, `M8`, `thread`, `plain`, `through`, `blind`,
  `counterbore`, `countersink`, `all`. The first list that fits a hole is taken. Holes that
  fit none are counted in the window and made the usual way.
- Steps: `centre 4` (90 degrees, as deep as half its width), `drill 5` (narrower than the
  hole), `drill`, `ream`, `top`, `tap`. A reamer goes as deep as the drill before it is wide.
- Refused with the reason: a centre that is not first, a reamer or a tap without its drill, a
  list that leaves the hole too narrow, a tool wider than the hole, a tap without a thread.
- Tools come in the order of the lists. A tool is shared by several kinds where every hole
  keeps the order of its steps, otherwise it comes twice under one number. Nothing is put
  in another order by a time worked out.
- The text is kept for the next time and, as a copy, with a kept path: a later change of the
  lists changes no path that was kept.

## Offset

`offset.rs` moves rings of lines and arcs by `d` to their left:

1. every piece moved; an arc past its centre runs the other way;
2. a corner that turns away is closed by an arc about it, one that turns in by a line;
3. all pieces are cut where they cross, and a part stays when its middle is no nearer to
   any given piece than `d - 1e-7`;
4. what stays is chained by its ends (1e-5).

That is the set of points at the distance `d`: arcs stay arcs, a room with a narrow door
falls into two rings, an island and a wall grow together by themselves.

## Outline

The middle of the cutter goes at `r + extra` beside the border, with the clock round the
part for climb milling. Equal steps down, no deeper than told.

## Down

`entry.rs`. A ramp of the angle `g` is `depth / tan g` long: forth along the ring on the
slope and back on the floor, or as whole turns when the ring is shorter. A helix of the
radius `q` goes `2 pi q tan g` deeper with each turn and makes one more turn on the floor;
`q` stays under the radius of the cutter, or a pin would stay standing. Without room for it
the ramp is taken. The preset is a ramp of 3 degrees.

## Leads

`leads.rs`: the way begins and ends in the free by quarter circles that touch it at the
middle of its longest piece, and a line back closes the ring; so every depth is one ring.
Where they come nearer to a border than the cutter may, smaller ones are taken, then none.

## Bridges

Evenly along the way, as many as told. Nearer to the middle of one than `width/2 + r` the
tool stays above the bridge, whichever move it is on. They stand clear of the place where
the tool goes down. An outline too short for so many gets as many as fit, and the window
says so.

## Inside before outside

`inside_first.rs`: outlines are ordered by how many others go round them, the deepest
first, among equals the nearest. A piece that is cut free may move; what lies in it is
done by then.

## Pocket

Rings at `r + extra + k s` until nothing is left, cut from the middle to the border. When
the last ring leaves a middle wider than the cutter reaches, one more follows it there.

```
no strip between rings   s <= r (1 + sin(b/2)),   b the sharpest corner
left in a corner         r^2 (1/tan(b/2) - (pi - b)/2)
```

A wider step is refused and the largest one told. Between two rings the cutter stays down
when the straight way keeps clear of the border; else it lifts.

The rings keep an even distance, **not** an even load. The window says so and gives the
power for the full width of the cutter.

## Flat

`facing.rs`: straight ways forth and back along the longer side of the part's box, evenly
apart and no more than told (at most the diameter), each until the cutter is 1 mm out of
the metal. It turns and goes down there, so nothing is entered from above; the next depth
begins where the last one ended. The raw piece above the part has to be told, or there is
nothing to cut. What rises above the face is met: the check of the part refuses it.

## Corners for a smaller tool

`rest.rs`: of the rings of the smaller cutter `r` only the stretches where it is farther
than `R - r` from every place the middle of the larger one `R` could be; there, and only
there, it still meets metal. So each stretch begins and ends where all is gone, and the
cutter goes straight down in the free. Corner after corner, from the inside to the border.
Both cutters leave the same at the walls.

## Speeds and forces

```
N = 1000 v / (pi D)    v_f = N z f_z    Q = a_e a_p v_f
phi = acos(1 - 2 a_e / D)    h = 2 a_e f_z / (D phi)    k_c = k_1 h^-m
P = Q k_c / 6e7 kW     M = 9549 P / N
```

`k_1` and `m` from an open table; 1.3 for a worn edge. The turns stay under those of the
machine, and the feed goes down with them. The speeds in the windows are only a careful
beginning, not a proposal by material.

## The program

`words.rs` writes the words the open interpreter of RS274 describes (NISTIR 6556): G0 to
G3, G20/G21, G43, G54 to G59, G80 to G85, G90, G94, G98/G99, M3, M5 to M9, M30. An arc's
centre is told from its start *as rounded*, the best of nine neighbours is taken, and an
arc of more than half a turn is written in two: with four decimals the two radii differ by
0.0003 mm at most, a control allows 0.002. With three it can fail, and nothing is written.
A cycle ends (G80) before one with other values begins, so that it is clear where G98
returns to. After each change of tool X, Y and Z are written again, also when they are the same
as before: the tool hangs at the height of the change, and a height left out would let the
first fast move run there.

## Read back

`reader.rs` reads the same words back to moves and refuses any other. Every program is
read back before it is saved and compared with the path. Lines of the shop at the beginning
and the end pass through it too.

## Into the part

`clear.rs`: at every move the part of each triangle above the end of the tool must stay
outside a cylinder of its radius. Triangles are within 0.01 mm of the part (or as told by
the mesher for a very large one), 0.02 more are allowed. A tool that goes in stops the
file.

## Watching the cut

`field.rs`: the raw piece, a box as large as the part and as high as told, as heights on a
grid of at most 320 cells a side. Along each move the heights under the cutter go down to
its end. That tells the volume cut away and finds a rapid move below what still stands.
The volume is right to about half a cell along the rim of a cut. A whole number of cells fills
each side (`grid.rs`, for every grid here): with square ones the last row stood out of the
piece and was counted. It is not looked at when a larger
cutter was there before, for what that one took is not known.

## Time

`time.rs`: the way of each move by its own feed, rapid moves by the speed typed for the
machine, and the waits. Speeding up, slowing down at corners and changes of tools are not
counted, and the window says so: the machine takes longer, most of all on paths of many
short moves.

## Kept with the part

`ShopNotes.paths` (`shop_notes.rs`), one entry for each path: its name, its command, the
face, the rows of the window as they were, the holes left out, the faces to keep away from, the
most turns on a lathe, and a print of the part. The
path itself is not kept, for it is made anew from these. The print is made of the corners
and surfaces of the body to 1e-5 and of all holes told in the part. When it is another, the
path is out of date, also where it does not go: whether that matters is seen by opening it.

`make_path_list` shows them in the order of the work. Open sets the rows as the window's
own memory of its last run does, selects the face and starts the command; OK there puts the
path back in its place. A path that cannot be made is not kept, so an old one is not lost
by it. One over a form or on a lathe is kept when it is worked out and stays out of the part. A lathe path
without its bar or its most turns is not opened, and the list says why; a face to keep away from that is
gone stops the path until they are selected anew.

## The program followed

`follow.rs`, command `make_follow_program`: the finished file, also one that was changed by hand.

- **Read.** By the same reader as "Read back". Every line with a word it does not know is named,
  and then nothing is followed: half a program would tell half the truth. A table that turns
  and a second zero (G54 to G59) are refused with their line.
- **Unknown places.** After a change of tool the tool hangs at the height of the change until
  the program tells a height. Programs written here tell it at once; in others fast moves until
  the next Z word are not looked at, and their number is told. A
  cut before X, Y and Z were ever told is refused.
- **Looked at from place to place.** At most 0.5 mm or half a cell of the raw piece apart, more
  only in programs of over 100 m of way; the window tells the distance. At each place: the ends
  of X and Y for the tip and of Z for the end of the spindle (tip, plus length out of the
  holder, plus holder); the table as a height; tool and holder as upright cylinders against
  each clamp, a box. The depth told is the way out of the box to the side or up, the less.
- **Raw piece.** A box with the heights of "Watching the cut". The cutter lowers them; a fast
  move under what still stands is a clash, and so is a holder whose disc is lower than what
  stands under it at that place. The holder only reads. One cell at the rim is left out, for a
  cell may stand for metal beside it: a graze of less than a cell is not told.
- **Sizes.** The diameter comes from the remark of a program that was written here, else it is
  asked for. Nothing is guessed; what was not told is listed as not looked at.
## One program of several paths
`make_joined_program` (`joined_program.rs`) makes the kept paths of Drill Program and Mill
Program anew (`kept_work.rs`) and writes them one after the other, in the order of the kept
list. The person gives that order; nothing here proposes or changes it. All must be up to
date, of one body, with one face direction up and one zero: the place of four points in the
program is compared, not the face, so the floor of a pocket goes with the top of a plate. A
tool of the same name, radius and tip keeps one number.
`steps.rs` holds the raw piece as heights on an even grid of at most 320 cells a side: a box
as large as the part, or the triangles of a body, seen from above. Every step cuts what the
steps before left, the tip of a drill as a cone. The window tells for each what it took; a
rapid move through what still stands stops the file, also the way from the end of one step
to the beginning of the next. So a path that is refused by itself, for it goes low through
metal that is gone by then, is fine here. More metal above the part
than a path was made for is told and not refused: its first cut goes so much deeper. What lies below the lowest place of the raw piece
is not counted.

## Never to be added

Others hold rights on these. They stay out, also as a preset, a rule for the feed or a
known answer:

- anything that steers the path or the feed by how far the cutter is in the metal, or keeps
  that even or under a limit: adaptive clearing, circles along a slot, feed raised for a
  thin chip, slower in corners. The corners of the rings are not to be mended that way
  either;
- bridges placed by forces foretold for the cut: here they lie evenly, as many as typed;
- a start hole of two widths one below the other: here one round helix of one width;
- a third path over the seam where flat and steep places are cut apart: here each of the two
  goes a little beyond the limit;
- a time that counts speeding up and slowing down along the path.

## What is not built

- In the program that is followed: tables and heads that turn, the shape of the machine's head,
  a shank thicker than the cutter, clamps other than boxes, a picture that moves.
- In that program raw pieces other than a box.
- Paths over a form or on a lathe in a program with others; the raw piece of one clamping
  in the next.
- Clamps, holder, axes of the machine; several clampings.
- Left-hand threads, threads that are milled or tapped in a stiff holder; milled holes and
  tops; engraving; broken edges.
- Open sides of a pocket are not left by the cutter: a strip stays, and the window says so.
- Correction in the control (G41/G42), other dialects, a table of tools of the shop.
