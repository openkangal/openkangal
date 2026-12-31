# Design note: Frames of profiles

A machine stand, a rack or a gate from one drawn skeleton: a profile on every
line, cut where bars meet, each bar a body of its own. The feature is `Frame`
(`kangal_model::frame`), the dialog `bar_frame`, the list `make_saw_list`.

## Lines

* A frame takes sketches, curves in space, reference lines, lines of a sketch and
  straight edges. Of a sketch or curve it takes every straight line, also those
  drawn later; what is bent is left out and told.
* Ends within 1e-4 mm are one node. Two lines on each other are refused.
* Lines that go on straight through a node with the same section are one bar,
  which then passes the node; "A bar for every line" switches this off. One pair
  at a node is joined: of two lines that cross at a node, one passes and the
  other becomes two bars.
* Lines that cross without a common point are told: nothing cuts them there.
* A bar has a key: the number of its line in the frame and the number of the curve in
  the sketch. Keys stay when lines come and go, so the bodies stay
  ([ADR-0013](../adr/0013-several-bodies.md)).

## Section

* The height of the section points along `up`, made square to the line: Z, for a bar
  within 0.06 degrees of Z it is X. The width is height x direction. Then the
  section is turned.
* The point of the section on the line is one of nine of its box or the centre of
  mass, moved by an offset. Mirroring comes before everything else.
* The profile is one of the library (`kangal_standard::section`) or the one closed
  outline of a sketch, with holes.

## Corners

Every cut follows from the drawn lines and sections, never from a bar that is cut
already. The order in which bars are made changes nothing.

* **Mitre of two.** The plane goes through the corner of the inner sides and that of
  the outer sides. For equal sections on their middle lines that is the plane
  halving the angle. Bars of different width fit too; of different depth they
  would leave a step, so they end one after the other, with a warning. From 175
  degrees on both are cut square; under 15 degrees it is refused.
* **Mitre of three or more.** Every bar keeps the points nearer to its own direction
  than to any other's: one plane for each other bar.
* **One after the other.** The first runs to the far side of the others. Each other
  one ends on the near side of those before it, a passing bar being before all.
  Where the side is flat over at least half of the width, the cut is flat, else the
  filled outline of the other is taken off (a cope). "Flat cuts only" is for a
  saw. Bars within 5 degrees of each other are refused.
* The gap is half on each side of a mitre and whole before a bar that ends on
  another.

The known answers: a bar 40 deep reaches 20 / tan(g/2) beyond the node, and
the saw stands at 90 - g/2 from the square cut.

## Plates

Cap on the end and foot stand on a free end; the bar gets shorter by them, so the
drawn length is the length over all. A cap inside needs a profile with one closed
room. A gusset starts at the corner of the inner sides, lies in the middle of its
first bar and has its inner corner cut off.

## Bodies

The body of the feature has the first bar. Every other bar and plate begins a body
with a `Piece`. When the frame is made while a solid is in work, it gets a body of
its own: a bar does not grow together with something else. If the line of the bar
in the feature's own body goes, the frame is in error until OK gives it another.

## Saw list

* Length from longest point to longest point, read from the solid. Angles from the
  square cut, twist between the ways both ends lean.
* Two bars are one row when a turn that leaves the profile as it is lays every cut
  of the one on a cut of the other: quarter turns, and half turns about an axis
  across the bar, which change the ends. Round bars are turned by the angle
  between two cuts. Within 0.05 mm and 0.05 degrees. A mirror image is another
  row. A pair that cannot be laid on each other in these ways stays two rows: that
  costs a line of paper, the other error a wrong bar.

## Stock

A piece takes its length and one cut, a stock gives its length less the trim and
one cut more. First the longest into the first stock with room (never above 11/9 of
the best and 6/9 more). Above the bound a search goes through full stocks, up to
400 000 of them. If that does not end, columns are made as they are needed; their
bound is valid at any time (Farley 1990). The window says "less is not possible"
only when the plan meets the bound. Several stock lengths are weighed by their
length.

## In the frame study

A bar of a frame is known: the study takes axis and section from the uncut bar and
faces from the real one, so a cope or three mitres do not matter. Bars that meet
are joined at the node without a connection. This holds for the frames of an
analysed part and for bodies whose only solid feature is the bar (sketches and planes beside it do not count); a bar that was
drilled is looked at as any body, and so are frames in a product. Plates are left
out of the study by hand.

## Not made

Bent bars; drain holes, cleats and a beam let into another; steps along a rail;
a file for a tube laser; the list as a table on a drawing; dragging ends in the
view.

## Tests

`crates/kangal-model/src/frame/tests.rs` (tips, angles, volumes, copes, plates),
`crates/kangal-make/src/tests/stock.rs` (stock by hand and from the literature),
sessions: `crates/kangal-commands/tests/part/session_bar_frame_tests.rs`,
`tests/making/session_saw_list_tests.rs`, `tests/analysis/session_frame_tests.rs`.
