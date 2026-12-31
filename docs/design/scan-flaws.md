# Flaws of a scan as a share of the volume

State: written, not run yet.

A scan of a cast or printed body shows its holes as closed skins inside. Bodies, below More, *Small holes, from a scan*, finds them
and lets the body be as much softer and lighter as they make it.

| Place | Holds |
|---|---|
| `kangal-voxel/src/scan/enclosed.rs` | `enclosed`: rooms of a grid that nothing leads into from outside, their middle and how slim they are |
| `kangal-analysis/src/structure/holed.rs` | `Holes`: their share of each element, and the stiffness that is left |
| `kangal-model/src/analysis/flaws.rs` | `Flaws`: the holes in the document, as rows of cubes |
| `kangal-cmd-analysis/src/commands/flaw_rows.rs` | the rows of the window |

## What is found

The mesh goes into a grid (`voxel-grid.md`). Its empty cubes fall into rooms; those that touch the border of the grid are outside.
Below 8 cubes a room is noise. A room whose thickness is less than a third of its length, by its second moments, acts like a
crack and not like a round hole: it is counted, told and left out. The rest is kept in the analysis, so the scan can go.

## What it does

The share `f` of an element is the volume of the cubes with their middle in it over its own. With `K` and `G` of the
material, the largest that a body with empty holes can keep (Hashin and Shtrikman) is

```
K(f) = K + f / (-1/K + 3 (1 - f) / (3 K + 4 G))
G(f) = G + f / (-1/G + 6 (1 - f) (K + 2 G) / (5 G (3 K + 4 G)))
```

For round holes far apart that is close to the truth. The lower bound is zero, so irregular holes can leave less. The mass is
that of the body less the holes, spread evenly over it. Expansion by heat does not change with holes.

The strength stays that of the material: beside a round hole the stress is about twice the one shown. The study says where the share is largest.

## What is refused or told

- Holes that fill an element, or lie outside the body by more than a half: refused. A smaller part outside is told.
- Elements less than two of the widest hole across are counted: a share says little there.
- A material with a grain, plies, a stress before the loads, a nonlinear study: refused.
- A body of a product: the scan lies in the axes of its part, so only the analysis of a part takes one.

## Tests

`kangal-voxel` `enclosed` (a ball, a slanted gap and an open pore in a block), `kangal-analysis` `holed` (a ball of 5 in a cube of
20: K 56857.36 of 68627.45, G 23256.24 of 26315.79, E 61397.6 of 70000), `kangal-analysis/tests/structure/spread.rs`
`a_bar_with_holes_gets_longer`, `kangal-commands/tests/analysis/session_values_by_place_tests.rs` `a_scan_shows_the_holes_of_a_body`.

## Not there yet

The mass by place; cracks from flat holes; the strength beside a hole; scans of several parts of a product.
