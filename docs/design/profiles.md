# Design note: the areas a sketch bounds

**State:** built (`kangal-geom/src/profile/areas.rs`, `part.rs`, `sound.rs`).

`profile::find_loops` puts lines, arcs and splines together to closed outlines,
and `profile::regions` says which places between them are material. Every
feature made of a closed profile takes the areas from there: Pad, Pocket,
Shaft, Groove, Rib, Slot, Stiffener, Multi-Pad and the sheet metal cutout.

## What is material

- An outline in an outline is a hole, one in the hole an island (nesting).
- Outlines that **cross** do not lie in each other, so neither is a hole of the
  other. They stand at the same depth and count together: two blocks laid over
  each other are one block, two holes one hole, a slot over the border of a
  plate drawn as a second block widens the plate.
- In general a place is what the deepest outline round it says. A hole in a
  block stays a hole where another block crosses it.
- Outlines that share a side or a part of one: beside each other they are one
  block, one in the other opens the border (a notch).
- Outlines that only **touch** in a point keep their edges. A solid of them has
  two edges along the same line there, as the booleans leave it
  ([booleans.md](booleans.md) §8).
- An outline that crosses *itself* has no inside and is refused before
  (`sketch_analysis::crossing`).

## How it is found

1. Every edge is cut where another one meets it: crossings, touches, and ends
   that lie on it (so also where two begin to run on each other). A tree of
   boxes leaves out the pairs that are clear of each other. When none meet, the
   answer is the nesting alone and the loops stay as they came.
2. Points nearer than 4 `LINEAR` are one corner. Of pieces that lie on each
   other one is kept.
3. A piece is a border when there is material on one side of it only: asked at
   a point close to its middle on either side, by how often each outline winds
   round it.
4. The borders are put together with the material on their left. Where more than
   two end at a corner each wedge of material is gone round by itself, so the
   outlines made cross nowhere and touch at most. Pieces of one line, arc or
   circle that follow each other become one edge again.

An edge of an area knows the curve it comes from. A curve cut in pieces gives
several faces of one name, which are numbered like the pieces a cut makes
(`body::number_pieces`).

## Areas from elsewhere

`regions` makes only areas that bound a solid. Areas put together by hand may
be anything, so `profile::check` (`sound.rs`) looks at them: outlines that
cross themselves or each other, holes outside or in one another, an outline the
wrong way round. `prism::checked` asks it, and for a height and a direction off
the plane, before it sweeps; Artisan's profiles go through it. `prism` itself
takes sound areas for granted.

## Text

The hook of a letter such as Ş lies over the letter in the font. The two cross,
so the letter is one area.

## Not built

Picking single areas (the common part of two circles alone, one field of a
grid). The Outlines box takes whole outlines.
