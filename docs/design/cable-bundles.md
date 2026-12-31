# Design note: cable bundles

- **Code:** `crates/kangal-cable` (line, thickness, ways, flat layout),
  `crates/kangal-model/src/cable_bundle/`,
  `crates/kangal-cmd-part/src/commands/cable_bundle/`.
- **Builds on:** [tubes.md](tubes.md), [rib_slot.md](rib_slot.md).
- **Rule:** the feature keeps points, runs and wires. Lines, thicknesses and
  lengths are worked out at every update, so a bundle follows what its points
  lie on. Only the mechanical side: room, bends, lengths, mass.

## 1. Tables

A point is typed or picked, with an optional direction. At an end the direction
leads out of the plug and the bundle may go straight on for a length. A passed
point without a direction takes that of the line between its neighbours, so
runs go through it smoothly. At a branch every run turns freely, or goes along
the given direction, one way or the other. Points are named in runs and wires by
their names; a point called by another name is renamed there too.

A run is tight, has a slack (a part of the tight length) or a length from point
to point, its straight pieces included. Tight is the cubic with the end
directions, each as long as the chord.

## 2. The line of a run with slack

A bar of n equal pieces h = L/n that keep their length, with the stiffness B
and the weight w of a length:

```
E = B/(2 h³) Σ |x(i-1) - 2 x(i) + x(i+1)|²
  + B/h³ (|x1 - x0 - h t0|² + |xn - x(n-1) - h t1|²)      ends with a direction
  - w h Σ x · g
held: (|x(i+1) - x(i)|² - h²) / 2h = 0
```

Newton on the points and the pulls in the pieces together. While a step is
longer than L/1000 pressed pieces count as not pressed. Done below 1e-10 L; after
60 rounds it starts anew with 100 times B and comes down in steps. A length below the
chord is refused with what is missing. 40 pieces; 80 where a piece is longer
than a tenth of the least radius. A bar whose ends and weight all lie along its
chord could rest in any plane through it, so the rounds would not end: it gets a
pull of 0.01 B/L³ downwards, which moves the least radius by less than a thousandth.

Without the masses of the wires there is no weight, and B falls out of the
shape. With them B is the typed value, or the sum over the wires of `E A²/4π`: each as
one round copper core of its mass. Real bundles lie between that and all wires
stuck together, often a hundred times apart, and keep old bends: the shape is a
proposal.

A stiff bundle with level ends bends most at the clamp, not in the middle. The
curvature at a held end is `2 |x1 - x0 - h t0| / h²`; with 40 pieces it can read
a few per cent low there.

## 3. Thickness, ways, lengths

One wire: d. Two: d1 + d2. More: the larger of the sum of the two largest and
`k √Σd²`, k = 1.25. That holds every bundle of 3 to 20 equal circles laid as
tightly as can be; how much looser a bundle made by hand is has no source, so k is
typed. A sleeve adds its wall all round. Tape of the width b with the overlap o goes
on by a = b (1 - o) a turn, N = l/a turns of `√((π (D + t))² + a²)`; it lies in
1/(1 - o) layers and makes the run thicker by them. It goes round all runs.

A wire takes the shortest way by length; runs closed to its group are left out.
One without a way is named, never dropped. Its length to cut has the allowance
at both ends and goes up to the next step.

## 4. The solid

Runs of one thickness that pass a point are one sweep; a ring is cut in two.
Where runs branch, a ball 1.2 times as thick as the thickest holds their ends.
Names: `Side`, `StartCap`, `EndCap` with the id of the run, `OtherSide` with
the id of the point for the ball.

## 5. Checks

Bend: the least radius of every run against a typed multiple of its thickness,
preset 10. NASA-STD-8739.4A gives 3, 6 and 10 for kinds of cables, but
its table was read from extracted text only and is to be compared by eye before
it becomes a list to choose from; its table of ties likewise. Further: wires
that need more room than a typed diameter, points without a run, more than four
side arms at a point. They are warnings; a run that would go into itself is
refused.

## 6. Laid flat

Every run gets a part of the angle at its point as large as the part of the
ends behind it, at most 170 degrees. It and all behind it stay in there, so
nothing crosses. A bundle with a ring is refused.

Corners are sharp, or round with a typed radius r (`round.rs`). An arm leaves its
point in the direction of the run before it, on an arc that is a part of its own
length: so the way of every wire keeps its length, also from arm to arm. Where the
straight parts would meet at the angle q, the arc saves `2 r tan(q/2) - r q`, and
all behind it lies that much further out. An arc leaves the part of the angle of
its arm, so crossings are looked for and refused; so is a run shorter than its arc.
At the point the drawing starts from nothing comes before, and nothing is rounded.

## 7. Known answers

| Case | Value |
|---|---|
| Hanging, span 1000, length 1010 | radius 2044.2962, sag 61.4512 |
| Hanging, length 1100 | 654.9639, 200.3008 |
| Bar of points, hardly stiff, 1100, n 20 and 40 | sag 200.5485, 200.3626 |
| U, ends 200 apart, length 400 | least radius 84.2335; n 20, 40, 80: 83.9317, 84.1592, 84.2150 |
| Free ends 150 apart, no weight, 151.5 and 165 long | least radius 241.8715, 85.5813 |
| Level ends, 1000 / 1010, B 5000, w 0.0015, n 40 | sag 63.0236, least radius 169.486 |
| Tree of five runs, four wires | 480, 710, 640, 460 to cut |
| 12 wires of 1.0 and 3 of 2.5 | 6.9316 |
| Corner of 90 degrees, radius 50 | 21.460 further out |
| Tape 19 wide, half over, on 300 of 12 | 31.579 turns, 1275.87 |

The values come from a script of its own beside the program and from closed
formulas for the hanging line and the bent bar.

## 8. Open

A way found by itself round obstacles; a run at a distance along a face; flat
ribbons; clamps that let the bundle slide; entry points on library items and
clamps set in a row; tape and sleeves along part of a run, their mass;
slack and twist while a mechanism moves; turned branches and runs folded to a
board of a size.
