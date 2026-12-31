# Fields between meshes, and exchange files

Crate `kangal-field`; the mesh itself is described in [simulation-core.md](simulation-core.md). Nothing here knows a physics:
a field has a name, a unit, a location and a kind. Units are mm, N, MPa, s, K, kg.

| File | Holds |
|---|---|
| `shape.rs` | tetrahedra: shape functions, position and inverse, integration points; volumes of all shapes |
| `solid/` | the same for elements of every shape ([element-shapes.md](element-shapes.md)) |
| `check.rs` | checks of a mesh: ids, orientation, order of middle nodes |
| `nearest.rs`, `box_tree.rs`, `search.rs` | nearest point on a face; tree of boxes; element at a point |
| `mapping/` | `FieldMap`, `LoadMap`, reports |
| `series.rs` | `FieldSeries`, a field over steps |
| `exchange/` | grid files, collection, mesh text |

## Mapping

| Quantity | Use | Kept |
|---|---|---|
| Value at a point (temperature, displacement, stress) | `FieldMap::apply` | the value; totals are only compared |
| Density (heat or force per volume) | `FieldMap::apply_keeping_total` | the volume integral |
| Total per node (force N, heat W) | `LoadMap` | the sum, and in straight elements the moment |

`FieldMap` finds the source element that holds each target node and applies its shape functions, so a linear field is exact
on linear elements and a quadratic one on straight parabolic elements. Curved elements are inverted by Newton steps. An
element of the target takes the mean over its integration points. An element field of the source counts with the value of the
element that holds the point; on a common boundary with the mean of all elements there. The map is built once per pair of
meshes and serves every field and step.

**Outside the source.** A point within `tolerance` of the skin takes the value of the nearest point of the skin; curved faces
are followed. Farther away it has no value: NaN, listed in the report, and `Mapped::complete` refuses. The caller can state a
value instead (`Outside::Value`), for example no heat outside a heated region. Nothing is extrapolated.

**Keeping a total.** After mapping, each value `f` becomes `f + c·|f|`, with one `c` per component that makes the integral
that of the source. For a field of one sign this is a scale factor; zero stays zero, and fields with both signs work as long
as they are not zero throughout. `c` is in the report. Above `max_correction` (10 % by default) the map refuses, because the
meshes then do not describe the same thing.

**Report.** Points inside, on the nearest skin point, and beyond the tolerance; the nodes or elements concerned; the largest
distance used and the largest at all; totals before and after with their relative change.

### On a skin

`SkinValues` holds values at the nodes of a triangle skin and gives the value, the distance
and the direction at the nearest point of it. The pressure of a flow goes this way onto the
faces of a part with a mesh of its own (`kangal_analysis::structure::Pressed`,
docs/design/design-loop.md, "Results that travel").

## Fields over steps

`FieldSeries` holds one field over times (s), load steps, modes (Hz or buckling factor) or cases, each step with a value and a
name. Times and load steps must rise and can be read in between, linear, never beyond the ends. `Precision::Single` halves
the memory; a step that does not fit single precision stays double. A step with the same item everywhere is stored once, and
a step equal to the one before shares its memory.

## Grid files (`.vtu`, `.pvd`)

Written from the public description of the VTK XML format: unstructured grid, version 1.0, little-endian, 64-bit lengths;
arrays as text or as appended raw binary, whose offsets count from the byte after the underscore.

- Tet4 is cell type 10, Tet10 type 24. The format puts middle nodes on edges 01, 12, 20, 03, 13, 23, which is our order.
- Symmetric tensors are written `XX YY ZZ XY YZ XZ`, the order viewers expect; ours is `xx yy zz yz xz xy`.
- The unit stands in the array name, `stress [MPa]`; the reader splits it off.
- Sets are arrays of 0 and 1 named `node_set:<name>` and `element_set:<name>`, on request. Side sets have no place in the
  format; the mesh text keeps them.
- `StepValue` in the field data is the value of the step. `write_series` writes `<stem>_0001.vtu`, ... and `<stem>.pvd`. The
  collection shows the time or load factor; for modes and cases the step number, since two modes can share a frequency.

The reader takes what the writer gives and close relatives (32-bit lengths, other number types). Compressed, base64,
big-endian or multi-piece files and other cell types are refused by name.

## Mesh text

For meshes from other programs. UTF-8, one record per line, `#` starts a comment, empty lines are skipped.

```
kangal-mesh 1
unit m            # mm, cm, m or in
nodes 5
10  0 0 0
20  0.1 0 0
30  0 0.1 0
40  0 0 0.1
50  0.1 0.1 0.1
elements tet4 2
1  10 20 30 40
2  20 50 30 40
node_set "fixed # end" 3
10 20
30
element_set "steel" 1
2
side_set "loaded" 1
1 4               # the face opposite corner 4: 10 20 30
end
```

- The header and the unit come first, `end` last; a file without it counts as cut off.
- Numbers of nodes and elements are any distinct whole numbers and must be defined above their use.
- `tet4`: the fourth corner lies on the side the normal of the first three points to. `tet10` adds the middle nodes of
  corners 1-2, 2-3, 3-1, 1-4, 2-4, 3-4. Each `elements` section is a block.
- Sets give their count and then the members over any number of lines. Names stand in quotes, with `\"` and `\\`.
- A member of a side set is an element of the first block and a face 1 to 4; face k is opposite corner k.
- Turned elements and middle nodes in another order are refused with the element, never repaired. The Jacobian alone does
  not find every wrong order, so a middle node that sits at the middle of another edge is
  refused too.

## Not built

- Bricks, wedges and pyramids: maps and the search take them ([element-shapes.md](element-shapes.md)), the files do not.
- Element fields stand on one block, as in `Mesh`.
- Mapping between surfaces only (pressure from another program) and across parts that touch is not covered. At a gap or
  a shared position a point belongs to whichever element holds it.
