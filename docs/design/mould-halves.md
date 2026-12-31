# Two halves of a mould

**Mould Halves** (`mould_halves`) makes the cavity and the core around a body.
The name is not `kangal-mould`: that crate reckons how a mould fills.

## Bodies

The feature `MouldHalves` begins the body *Cavity*; *Core* begins with a `Piece`
of it with the key `[0]`, "behind the parting face" ([ADR-0013](../adr/0013-several-bodies.md)).
Unlike a Split it uses no body up: the part stays. The core is given once, at
OK of a new mould; deleted by hand it stays away.

## Shrinkage

`S` is the length lost over the length in the mould, so the mould is
`1/(1 - S)` times the part; `1 + S` can be chosen. By direction it is a scaling
along x, y and z about the zero of the part (`affinity_steps`), exact or
refused: a cylinder takes unequal values only along its axis.

## The line

With `d` the pull and `n` the normal of the part, a face with `n.d > 0` belongs to
the cavity, with `n.d < 0` to the core, and one along the pull to either. A flat line
can run from the highest end of what looks down to the lowest end of what looks
up. Where a face looks both ways (a ball), its silhouette `n.d = 0` is the end
of both (`reflect_lines`). The choice for upright walls takes the upper end, the
lower end or a typed height. Openings along the pull are shut by the same face.

A line that is not flat needs a surface drawn by hand (Fill, Extrude, Sweep, Join)
through the whole block. It is scaled with the part.

## Making

The block is parted first, then the scaled part is taken out of each half. So a
wall that ends at the line gives no cut along a face. After that:

1. Each half is one lump.
2. Each half comes off: no face of the cavity but its back looks along the pull,
   no face of the core but its back looks against it (sine 1e-4). A place that
   does is refused with the name of the face. When the way out on the other
   side is free, the line is at the wrong height (`err_mould_line`), else it is an
   undercut (`err_mould_undercut`).
3. `cavity + core + part = block`, 1e-6 of the volume and of the area.

The second test is made at the corners and middles of the triangles with the true
normals: an undercut smaller than a triangle of a bent face is not seen.

## Known answers

- 100 with 2 %: 102.0408, or 102.0000. Box 100 x 50 x 20 with 2, 1, 2 %: volume
  times 1.051750.
- That box unscaled, border 30, 40 above and below: 704 000 and 956 000, walls in the
  core.
- Ball R 10 in a cube of 40: 29 905.6049 each.
- Step 0..30 filled 0..10, 30..60 filled 5..25, 10 deep, line at 5, block
  100 x 50 x 60: 192 500 + 98 500 + 9 000.

## Not there

A parting face led out by itself from a line that is not flat (the rule for hollow
outlines is not proved); round faces under uneven shrinkage; slides and lifters;
interlocks; several cavities; the halves as parts of a product; shrinkage from the
material, which the material library does not hold; allowances, cores and
feeders of castings.
