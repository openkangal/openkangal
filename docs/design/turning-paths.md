# Turning programs

A lathe with two axes, the outside of a round part, from one end. Command
`make_turning_program`; the mathematics are in `kangal-paths/src/lathe`. What holds for every
program stands in [tool-paths.md](tool-paths.md), also what is never to be added.

A place is (z, r). z is 0 at the front, the chuck lies at negative z. A path is told by the
point that is measured on the machine: the corner of the box round the nose, `middle - (e, e)`.

## The part

`outline.rs`: the largest radius at each z, from the triangles about the axis. Within a
triangle it is largest on an edge, so edges are enough. A flat or a keyway counts at its largest
radius; the lathe leaves it round.

## What the insert reaches

`insert.rs`: a nose of the radius e between two straight edges. The outline is filled up where it falls
faster than an edge can follow: towards the chuck by the trailing edge less 2 degrees, the other
way by the leading one when that is below 90. What is filled up is told, and is where
the tool for grooves goes.

```
ridge          h  = e - sqrt(e^2 - f^2 / 4)
mean height    Ra = f^2 / (18 sqrt(3) e)          for f small against e
```

## The way of the nose

The middle of the nose rests on the outline like a ball: the largest `r(s) + sqrt((e + a)^2 - (s - z)^2)`,
a the metal left. Points are added by halving until each piece is within the tolerance.

## Rough

Equal depths, `n = ceil((R - r_min) / most)`. At each depth the stretches where the nose is free, from the front
to the chuck; at its end the tool leaves at 45 degrees by 0.5. A stretch behind a wall is entered along what the
insert reaches there. Last, one way along the outline takes the stairs.

## Groove

`groove.rs`: straight cuts at steps of at most 0.8 of the width, each as deep as the part is
over the whole width. A place narrower than the tool stays and is told.

## Thread

`thread.rs`: outside, 60 degrees, depth `17/24 H`, `H = 0.866025 P`. Cut i of n reaches `depth sqrt(i / n)`, so all
take the same area, and goes in along a flank of 29.5 degrees. Three pitches before it the slide gets
to its speed, two behind it it stops; without that room there is no path. The turns stay the same.

## Even speed

`N = 1000 v / (pi d)`, at most what is typed for this chuck and part; there is no usual value for that.
The time is the way by the feed: from d1 to d2

```
t = pi (d1^2 - dc^2) / (4000 v f) + (dc - d2) / (2 f N_max)        dc = 1000 v / (pi N_max), within d2 .. d1
```

## Watching the cut

`bar.rs`: nose and edges against the part at every place of the way, rapid moves too. For the front and
the rough cut the bar is cut as a radius over z, which gives the volume and finds rapid moves through
metal. A straight tool is held against the part over its whole width.

## The program

`words.rs`: single moves, X as a diameter, feed by the turn, `G96` with its limit or `G97`,
threads by `G33`. It is read back; it has to be the same path as written, and is
held against the part once more before it is saved.

Kept with the part ([tool-paths.md](tool-paths.md)) are also the bar, the ends of a thread and the most turns,
which are not carried over to another part.

## What is not built

* Bores, threads inside, chamfers at parting off, cuts along the front as rough cut.
* Tailstock, steady, chuck and holder: none of them is known to the check.
* The second end is a program of its own from the other face.
* Driven tools; nose compensation of the control: the path has the nose in it already.
