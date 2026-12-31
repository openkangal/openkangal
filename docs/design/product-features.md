# Patterns and mirrored components that follow

A product keeps, beside its constraints, a list of features: rows of copies and
mirrored components. Code: `crates/kangal-model/src/asm_follow/`,
`crates/kangal-core/src/workspace_asm_follow.rs`, `workspace_asm_mirror.rs`.
Format: `features` in [kproduct.md](../format/kproduct.md).

## A row

`Row` names its originals, where its places come from, the copies by place, and the
places left out. Several originals (bolt, washer, nut) go together. The places come
from numbers of its own (`Spaced`: line, grid, ring, along an axis of the product or an
element) or from the pattern of a feature in a part (`Pattern`).

A place has a key that never is its position in a list: the counts along and across, or
the number of the copy in the part's pattern. So a copy stays the same component, with
its colour and its constraints, when others come or go.

For a pattern, with P the place of the part, H_k the motion of copy k and h the copy the
original sits on, copy k of what stands at W stands at `P H_k H_h^-1 P^-1 W`. If h is
gone the row says so and moves nothing; it is not shifted by one.

## A mirrored component

`Twin` holds original, image, plane and way. With M the mirror of the product, L that of
the part in its own frame and W the original's place, the image stands at `M W L`, which
is no reflection. The way says what L is:

| Way | The image is | L |
|---|---|---|
| Mirrored | a part of its own | its yz plane |
| Turned | the same part | the plane it is its own image about, read again each time |
| Moved | the same part, not a mirror image | its xy plane |

A mirrored part holds the solids of the original with a link
([paste-special.md](paste-special.md)) and a Symmetry on them. A change of the original
comes through while both are open; features added to the mirrored part stay. A face of a
linked solid is named by its place in the solid: when a change of the original brings or
takes faces, constraints on the mirrored part may need a look.

With Follow the Originals off, the new part is a copy with all features, as before.

## Update

`settle` runs first in Update, then the constraints, then `settle` again, at most three
rounds. It makes the copies missing, places all, and takes away those whose place is
gone; the note names constraints that went with them. Until then the product counts as
not up to date. The workspace reads patterns and own planes at each sync into
`Live::followed`, so `settle` needs no other document.

For the solver a copy is one body with its original: a constraint on a copy moves the
original. An image is held. A copy has no joint of a mechanism until it is set free.

Example, the tests: a ring of 6 bolts at radius 50; as 8 the second stands at
(35.355339, 35.355339, 10); with place 3 left out 7 bolts, as 5 holes 4, as 8 again 7.

## Not here

- Copies with constraints of their own in a row: Reuse Pattern makes them as loose ones.
- Places along a curve, copies of mirrored holes, whole sub-products mirrored, and what
  replaces an original replacing its copies too: see the backlog.
