# What the shop reads

Hole notes, tables of holes, the check of the dimensions, and how a dimension
runs and reads. The rest of drawings is in [drafting.md](drafting.md) and
[drawing-sheets.md](drawing-sheets.md).

## Notes of holes

A hole note (`AnnotKind::HoleNote`) keeps the data of its hole (`HoleSpec`),
not a text. The words are made from the data each time they are drawn, so a
note cannot say something else than its hole.

The data come from the hole features of the part
(`drawing_generate::holes_of`): diameter, tolerance, thread (its own or that
of a Thread/Tap feature on the same axis), head, and depth. A hole goes
through when the built part has no bottom face of it. Its copies in patterns
and mirrors are counted by the round walls they made. In a product every
instance of a part gives its holes where it stands, and each feature is
named after its part (`Plate\Hole.1`).

A click finds the hole by the circle of a view that looks along it, or by the
outline of its wall in a view square to it. On Update the hole of the same
feature is looked for first. A hole no feature made, in an imported part,
gives a diameter and a count; the dialog says that nothing else is known.

Class of thread, `THRU`, order of lines and an own line belong to the note
(`HoleNoteLook`). The signs for counterbore, countersink and depth are drawn
as lines, since not every font has them; a text of the note, as in the tree,
uses the characters.

A hole table lists places and diameters as before, all data of each hole, or
one row for each kind with its number. Threads come first, then by size.

## What has no size

`drawing_check::check` treats every place of a part as an unknown. Places are
told by their distance along a direction of the model, so all views of a
part that show it square count together. An edge square to a direction, the
centre of a round and the axis of a cylinder seen from the side are places;
the ends of slanted lines are, unless an angle or a slope tells the line. The
centre of a fillet is none.

A length is the equation "this place less that one"; an axis lies in the
middle of its two outlines. The equations are eliminated one after the other,
and each row remembers which sizes it was made of:

- a new row that keeps an unknown fixes something;
- one that comes out empty follows from others: those are too many, and what
  is left on the right is by how much they disagree;
- a place not tied to the rest at the end has no size. It is tied after it is
  named, so that one missing size is one row.

A dimension in brackets makes no equation. A typed value counts as typed, so a
chain with a wrong number is off by the error. Holes told by a note or by a
table with their data need no further size. The holes' places still do.

What is given elsewhere is ticked (`Drawing::given`) by place or radius, not
by edge, so it holds in every view.

Not looked at: curves, slanted views, and lengths that follow from angles.

## Changed and typed values

When Update gives a dimension or note another text, the old one stays in
`was` until somebody confirms it or the value comes back. On the screen the
old text stands beside the new one, and a typed value that differs from the
measure by more than half its last place has a dotted line under it
(`Session::drawing_screen_marks`). Neither is printed. Export says how many
typed values differ and goes on.

## Lines and words

`DrawingWords` holds for all dimensions of a drawing: decimals, zeros, decimal
sign, inches too, arrow, ends of extension lines. Heights and widths are those
of `DrawingStyle`. The order is: the dimension's own look, the words of the
drawing, the units, what is built in.

Limits in a second unit are rounded inwards, the upper down and the lower up,
with a decimal more until the lower is not above the upper. Whatever is good
in inches is then good in millimetres.

Extension lines may lean: the foot of point `p` on the dimension line through
`a` along `d` is `p + s ((a - p) x d) / (s x d)` with `s` the leaning
direction. The measure does not change. Below about 17 degrees between `s` and
`d` they stay square.

A length can go to the side of a round (`RefPoint::Left` and so on) or to the
corner a round took away: the reference then has a second line (`crossing`),
and the point is where both meet.

A radius with a kink runs 25 mm of paper back from the arc, 12 aside and 25
back again, parallel to the true radius.
