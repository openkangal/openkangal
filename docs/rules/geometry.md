# Geometry: the root

**Belongs here:** curves, surfaces, bodies, intersections, booleans, dress-ups, measuring, triangles, the solver of
sketches. **Not here:** documents, features, names of faces, words for people.

**Where:** `kangal-geom` (what several operations stand on), `kangal-kernel` (the operations), `kangal-solve`.
Patterns: [kernel](../patterns/kernel.md), [solve](../patterns/solve.md). Notes: [design](../design/README.md#geometry-kernel).

## The standard

| Of | What holds |
|---|---|
| Result | Every solid that is returned passes `check_solid`; otherwise an error. The checker is never made softer to let a shape through |
| Exact | No value comes from triangles. Triangles may say *where to look*; the answer is measured on the surfaces |
| Tolerances | Only those of `tol.rs`. A bound taken from triangles is rounded to the safe side |
| Refusal | An error that carries the ids of the faces or edges in the way, so that the layer above can name them |
| Order | The same input gives the same faces in the same order, with one thread or twenty. A tie is broken by number |
| Work | What repeats has a bound counted in steps, not in seconds, and says when it is reached |
| Platform | No clock, files or threads that a browser has not |

## With every change

1. A test of topology (closed, counted faces) and of measure against a value worked out by hand.
2. The siblings: plane, cylinder, cone, ball, ring, free form; touching and nearly touching; mirrored, turned and moved;
   very large and very small.
3. The place every face came from (provenance) is still told, or names of picks above break.
4. The design note says what is refused and why.
5. A changed tolerance or a changed order of faces is a change for **all** branches: the whole test of commands runs.

## Tests

| Guard | What it finds |
|---|---|
| `tests.rs` of each operation, with `valid(..)` | a broken solid, a wrong volume |
| `kangal-kernel/src/base_tests` | operations one after another on real shapes |
| `boolean/fuzz.rs` and other random runs (by hand) | rare positions |
| `xtask` `lost_nan_tests` | a loop over numbers that lets "no number" pass as small |

## Who else is touched

Everybody. First: names of picks ([documents](documents.md)), kept geometry of saved files, clash and measures of an
[assembly](assembly.md), views of a [drawing](drawing.md), meshes of an [analysis](analysis.md).

## Judged here

- A face looks torn in the view but the volume is right: a fault of the triangles, weight 5. The volume is wrong too: weight 1.
- A refusal the help names as a limit is a wish for depth, and a strong one when real parts have the shape. One it does not name is a fault, weight 3.
- A shortcut for one caller gets a name of its own; the function others use keeps its promise ([lesson 3](lessons.md)).
