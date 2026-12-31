# Copies that are not all equal

What a pattern may do besides equal copies at even distances, and two small
additions beside it: a chamfer that ends on an edge, and bodies joined without
what they share. Every part of it is off by default and stored as optional
fields of the features (`rules`, `places`, `stretch`, `hold`,
`without_middle`), so files without them read as before.

## Sizes that change

`CopyRules.sizes` lists numbers of the objects, or of their sketches, with the
way they go from copy to copy: `v0 + k d`, `v0 q^k`, a list, or a formula of
`k`, `n`, `i`, `j` and `v0`. `k` is 0 at the original; with "Along the first
direction only" it is the place along that direction. The tool of such a copy
is made anew: the document is taken with the sizes of that copy set, the
sketch solved, and the feature built alone (`pattern/grow.rs`,
`build::tool_alone`). Copies with the same sizes share one tool. A copy whose
size cannot be made is left out and named with the reason
(`warn_pattern_sizes`); when none can be made the pattern fails.

Spacings can grow as well (`PatternDirection.stretch`): instance `m` lies at
`m s + d m (m - 1) / 2`, or at `s (q^m - 1) / (q - 1)`. A spacing that would
reach 0 is refused.

## A filled face

`Places::Fill`: squares, hexagon rows or rings a step apart on a flat face. A
place counts when it keeps the border, plus the reach of the object unless the
border is measured to its middle, from every edge of the face. The loops the
copied features made in the face themselves do not count. The grid goes
through the object, or lies evenly on the face. Places are numbered from the
middle outwards, so a copy keeps its number, and the names of its faces, when
the face grows. More than 1000 places are refused before they are worked out.

## Places from a table

`Places::Table` keeps the text of the table in the part; the file is only a
hint for Read again. The header names `x` and `y` (or `u`, `v`), and if wanted
`angle`, `name`, `on` and sizes by the names of their parameters. Row `n` makes
copy `n + 1` whatever happens to the rows before it. A row that cannot be read
is named and left out, of two rows at one place the first counts.

## Shells, drafts and joined bodies

A shell, a thickness, a draft or a boolean has no tool of its own. Its copy is
what it changed: the solid it took away and the solid it added, each subtracted
or united at the place of the copy (`pattern/changes.rs`). The feature it works
on belongs in the list of objects too. A copy adds nothing where another piece
of the same copy takes away.

## Copies that miss

A cut should take what it has in common with the part, a boss add what it has
beside it. The share of a copy is that change, against the same share of the
original, taken with the part before the pattern. The rule says how many change
nothing (the way it always was), names each with its share, leaves those that
miss out, or refuses. A boss that touches nothing counts as one that misses.
Only the first rule costs nothing: the others make one boolean for each copy.

## A chamfer that ends on an edge

`Chamfer.hold`: where a face is narrower than the length asked for, the chamfer
ends exactly on its far edge; the length on the other face stays, or the angle
does. It is taken only when the chamfer does not fit, for one straight convex
edge between two flat faces whose ends are square to it. Where the width
changes along the edge the chamfer is made in stretches
(`kangal-kernel/src/chamfer/held.rs`).

## Joined without what they share

`UnionTrim.without_middle`: the pieces of both bodies that stand out of each
other, without the piece they share. A crossing of two
bars without one of them leaves two pieces. Pieces that then touch only along an edge or at a point make no solid
and are refused: the union leaves such pieces as solids beside each other, each with a
vertex of its own at the same place, and that is what tells them
(`kangal-model/src/union_trim/touching.rs`).

## Not made

Copies along the outline of a face, sizes of fillets and chamfers that change
from copy to copy, curved faces for a fill, and a held chamfer round corners or
on curved faces.
