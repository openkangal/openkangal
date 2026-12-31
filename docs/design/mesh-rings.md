# Rings of elements round holes

The stress is highest at the rim of a hole and falls off within one radius. Rings of ordered
elements show that with few of them and are alike all round. Code:
`crates/kangal-volmesh/src/rings.rs` and `sweep/ringed.rs`; the setting: `HoleRings` in
`crates/kangal-model/src/analysis/mesh_controls.rs`.

## What the person says

**Hole Rings** (`ana_hole_rings`): the walls of the holes, the elements round each (8 to 360,
usually 24), and if wanted the width of all rings and their number. Without a width they are as
wide as the radius. Without a number there are so many that the elements are nearly square. The
wall must be a cylinder with the material outside.

## The radii

With `n` elements round the hole and `a = 2π/n`, an element between two circles is as wide as its
middle is long when the outer radius is `q = (2 + a)/(2 - a)` times the inner one. The same factor
holds for every ring, so all elements have one shape. Rings from `r` to `R` are then
`ln(R/r)/ln q`, rounded; the factor is set so that the last one ends at `R`. By hand: 24 round a
hole of radius 10, out to 20, gives `q = 1.30`, three rings.

## In a swept part

The hole is made as wide as its last ring, the start is meshed, and the room between is filled with
circles of squares: true rings of bricks. Where there is no room (an edge or another hole is
nearer), the outer rings are left out; with none left, or with a rim that is no circle square to
the axis, the notes of the mesh say so.

## With tetrahedra

The rings become thin layers along the wall ([layers](mesh-layers.md)) with the same radii, and the
rims get `n` divisions.

## Not done

Rings round shafts, conical holes and slots.

## Checked by

`crates/kangal-volmesh/tests/swept.rs` (three rings of 24, corners at 5, 6.3, 7.9 and 10; layers in
tetrahedra; a hole that is no hole), `rings.rs` (radii by hand).
