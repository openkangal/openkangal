# Design note: pipes and hoses

- **Code:** `crates/kangal-pipe` (the walk along a run, fall, bars, twist),
  `crates/kangal-model/src/{pipe_run,hose}/`,
  `crates/kangal-cmd-part/src/commands/{pipe_run,hose}/`,
  `crates/kangal-handcalc/src/pipe.rs`.
- **Builds on:** [tubes.md](tubes.md) for elbows as bent tubes,
  [cable-bundles.md](cable-bundles.md) for the line at rest.
- **Rule:** the features keep points, a class and items. Elbows, cut lengths,
  lists, bends and twist are worked out at every update.

## 1. Class

A table with a row for each size: diameter and wall, the radius of a long and a
short elbow, flange, gasket, weld gap, bolts, longest piece. Such tables are
standards that are bought; the program has the form and no numbers. Every part
is looked up by size when the run is worked out, so another class or size
changes all of them, and what the new one lacks is refused by name. The table
is kept in the feature: two runs of one class each have their own.

## 2. The walk

Corner points `P0..Pm`, the turn `f` at a corner, the radius `A` of an elbow:

```
takes  T = A tan(f/2) from both legs
cut    |P(i+1) - P(i)| - T(i) - T(i+1) - gaps - what stands in the leg
middle = sum |legs| - sum (2 T - A f)
```

`Run::walk` goes along once and counts every elbow, flange, gasket, bolt set and
weld as it passes: the list of parts is that walk. A flange length holds the gap
of its weld. A piece longer than the stock is welded from several, and if what
is left is too short the last two share it. An elbow without room and an item
over the end of its leg are refused with what is missing; pieces shorter than
the diameter or 50 mm have a warning.

Bars are cut with the longest piece first, each from the first bar with room.

## 3. Fall

The drop is counted over the level length, not over the sloping one. Legs that
are drawn level fall from the first point on; a leg that is not keeps its own
height and goes down with those before it. Elbows are then not 90 degrees: in
plan `cos a = f² / (1 + f²)`, to a pipe straight down `90° - atan f`. A turn that
is more than the typed give away from 45 and 90 degrees has a warning. How much
a weld may take up is a matter of the piping code; 1 degree is only a preset. A
picked point the falling run misses is named.

## 4. The solid

Every stretch between two flanged or welded items is one tube with bends at the
elbows, so its volume is the ring times the middle line. A flange is a ring whose bore lies
in the wall of the pipe, so that no two faces lie on each other. The room of a
valve stays open.

A size with a height is a duct, or open above a cable tray (`section.rs`): a
rectangle or a channel in the place of the ring. The height begins upwards and
is carried through the corners like the direction of a hose, so all elbows
turn about the width or the height. An elbow has to be wider than half of what
lies across it there: half the width in a level corner, half the height in one
that goes up. One that turns about neither has a warning, and so has a leg on
which a tray does not lie with its open side up. A conduit is a round size with
bent corners.

## 4a. Holders

`holders.rs`: places along the middle of the run, none farther from the next
than the typed spacing `s`, the first and last within `s/2` of the ends, 50 mm
clear of elbows, flanges and items (a shorter piece is held in its middle). Each
is put as far on as it may go, which takes the fewest; then the spacing is made
as small as the same number allows, by halving, so that they stand evenly.
Where an elbow or a valve is longer than the spacing the gap is told. The spacing
is the owner's: weight and bending of the run are not looked at. Holders are
listed, not drawn, for they are parts of their own.

## 5. Hose

The line at rest of a cable, with a length that is the same in every place of the
second coupling. Each place starts from the shape before, so of several shapes
the hose keeps the one it can reach. Without a mass the stiffness falls out; with
one it must be typed.

Twist: a direction `u` across the hose is carried from piece to piece without
turning about it,

```
v = a x b ;  c = a . b ;  u' = c u + v x u + v (v . u)/(1 + c)
```

and held against the mark of the other coupling. What is told is the change
against the hose as drawn, within half a turn. It is zero while the hose moves in
its own plane.

## 6. Hand calculations

*Bend of a pipe under pressure*: `p r / t' (2R + s r) / (2 (R + s r))`, `s` 1
outside and -1 inside. Bent from a straight pipe it keeps its volume, `t' = t R /
(R + s r)`, and is worst outside, by `1 + r/(2R)`; with an even wall it is worst
inside. Only the skin forces: a flattened section, bending of the run, heat and
fatigue are not in it, and above a twentieth of the diameter the formula says so.

*Hose in a U*: `k² = c - 2 f sin z`, up to a length of 2.18844 times the distance.

## 7. Known answers

| Case | Value |
|---|---|
| Legs 1000, 600, 800, elbows 76, gap 2, flange 50 | cut 872, 444, 722; middle 2334.7610 |
| Elbow 76 by 45° | takes 31.4802 |
| Fall 1, 2, 5 % | in plan 89.9943°, 89.9771°, 89.8571°; to straight down 89.4271°, 88.8542°, 87.1376° |
| 4200 3100 2600 1900 1500 1200 900 from 6000, cut 3 | [4200 1500] [3100 2600] [1900 1200 900] |
| U hose 400 long, 200 apart | 84.2335 at the bottom, 600.6038 at the ends |
| Hose 500, ends 260, 200, 200 with one 100 higher; 60 pieces | 110.645, 84.730, 88.314 |
| Direction carried x, y, z, x by quarter circles | turned by 90° |
| Duct 400 x 200 of 1 mm, legs 2000, 1500, 1200, elbows 500 | 1196 mm² along 2700 + 500 pi |
| Tray 300 x 60 of 1.5 mm | 625.5 mm² |
| 10 m held every 3 m at most | 1250, 3750, 6250, 8750 |
| D 20, t 2, R 40, p 10 bent | walls 1.6327, 2.5806; hoop 50.0625, 39.9375 |
| The same with an even wall | 40.8673, 51.5323 |

The values come from a script of its own beside the program.

## 8. Open

- Branches: a tee and its hole. A branch is a run of its own that begins at the pipe.
- One class table for several runs; a run that follows the ports of parts put in.
- Places of a hose taken from a mechanism; they are typed.
- Ducts that change their size, tees of ducts, twisted elbows, holders as solids or by what
  the run weighs, and how far a conduit is bent between two boxes.
- A way found by itself round what stands in the room, a slanted drawing with typed lengths, loads on supports,
  and the rules of piping codes.
