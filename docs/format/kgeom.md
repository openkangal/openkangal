# The `.kgeom` file format

Computed geometry of a part, kept beside it and in the user's cache folder,
**version 1**.
Code: `crates/kangal-model/src/kept_geometry/`, `crates/kangal-geom/src/stored/`. Why
and when: [design/kept-geometry.md](../design/kept-geometry.md).

It is what a part was saved with, not an exchange format: a version of the
program with another format does not read it, and it may be deleted at any time.

## 1. Basics

Little endian. **number**: seven bits to a byte, the lowest first, the high bit
set in all but the last. **real**: a 64-bit float with all its bits, finite.
**vector**: three reals. **flag**: a byte, 0 or 1. **text**: its length in bytes
as a number, then UTF-8. **list**: a number of items, then the items.
**records**: a number of records, the length of each, then the records; each is
read to its end on its own.

## 2. Layout

| What | |
|---|---|
| 8 bytes | `KANGEOM` and a zero |
| 32-bit unsigned | version: 1 |
| text | fingerprint of the kernel |
| flag, 64-bit unsigned | whether the saved state is known, and its digest |
| records | surfaces |
| records | curves; an intersection curve names its two surfaces |
| records | bodies: vertices, edges, faces, shells, lumps, face names. The byte after the ends of an edge is 1 for a seam; it is 2 more for an edge with a gap, a real that follows it: how far it may lie off its faces, mm |
| records | results: key (128 bits), milliseconds it took, the id of the feature plus one (0: not known) and a flag for an earlier kernel's, kind, then what the kind has |
| records | display meshes: key of the body's state, id of the body, mesh |
| 64-bit unsigned | checksum of everything before it, as in [kresults.md](kresults.md) §5 |

A curve, surface, plane or axis system whose numbers make none (axes that are not
unit and orthogonal, a radius that is not positive) is refused like a changed
byte.

A body whose topology does not hold together ([design](../design/kept-geometry.md),
"Checks on reading") is left out with the results that name it.

Surfaces, curves and bodies are named by their place in their list. A change of
any record is a new version; a file of another version is not read, and the part is
computed again.

The digest of the state is the checksum of the `document` of the part file without
its `name`, as compact JSON.

## 3. Results

| Kind | |
|---|---|
| 0 | a solid feature: its tool, the body after it or the failure, a note, the places of a pattern's copies |
| 1 | a surface, curve or point feature: the body or the failure, a note, what was measured on it (also the number of control points a Rebuild chose) |
| 2 | a sketch: its plane or the failure, lost links, constraints that cannot be met |
| 3 | a reference element: a point, line, plane or axis system, or the failure |
| 4 | as 1, then the texture |
| 5 | a solid feature on a texture: its tool, the texture or the failure, a note |
| 6 | an Artisan graph: what it published, then the result it gave the part, of another kind |
| 7 | as 6, with the items of catalogues it uses after what it published |

A **texture** is its box (two vectors), the vectors of its corners, its triangles (three
32-bit unsigned each), seven numbers (corners, triangles, open, non-manifold and
misoriented edges, non-manifold corners, triangles without area), the cell and the
deviation, a flag and the thinnest wall the cell is too coarse for, its parameters (name,
value), its warnings, and two flags: made by a feature on a texture; a mesh and nothing
else.

**What a graph published**: its numbers (path, value), its points (output, name, points),
the state of each block (0 good, 1 warnings, 2 an error, 3 not run), a flag and the error,
the previews (block, port, how many values, their texts, a flag and the box), the
parameters it drives (block, parameter, value) and the milliseconds its blocks took.
**An item it uses**: its name, maker, order number and kind, how many, a flag and the mass
of one in kg, and its price as compact JSON.
