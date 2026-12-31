# Design note: Even Out Stress

A kind of study that moves chosen faces of a body until the stress along them
is even, and puts the body that comes out into the part. The method, `grow`:
[geometry-from-results.md](geometry-from-results.md). How the kind is described:
[../patterns/study-kinds.md](../patterns/study-kinds.md). Loads, supports and
voxels are those of [optimise-shape.md](optimise-shape.md)
(`forms/on_voxels.rs`).

## Use

The body is held and loaded on faces as in a static case. **Moving Faces** says
which faces may move: a fillet, a notch, the wall of an opening. Compute gives
the largest stress along them before and after, a curve of it, and a picture.
**Shape into Part** adds the body to the part.

## Decisions

* **Two wanted states.** Even, with the volume as it is: the best round counts.
  Or a stress, with the material that takes: the last round counts.
* **Two surfaces.** The distance to the body is the larger one of the distance to
  the faces that move and of that to the others (`MovingSurface`). Only the first
  one changes. Each goes on past the edges where the two meet: outside, only the
  nearer one is passed. So a bore grows through the edge of its plate, and what
  is added to its wall ends where the plate does.
* **Faces that go on smoothly** from the chosen ones move too, less and less up to
  twice the reach; no step is left. Faces that are held or loaded never move, and
  choosing one is refused.
* **A hollow needs both faces.** Where a face that moves meets one that stays
  smoothly or in a hollow, nothing moves close to the edge (`meeting::bound`):
  otherwise a gap would open there. At an inner corner both faces are chosen.
* **What is kept is the change**, a field that is 0 where nothing moved. The
  feature is `in0 + grid0`, so all other faces stay exact. It is cut by the body
  offset by the way that was gone, because a sum by itself has no known end.
* **The numbers after** are those of the finished body, computed once more on the
  same voxels, not those of the last round.

## Limits

* One body, in a part. No weight, turning or warming.
* Stresses are means over the least radius, on voxels: the case compares shapes.
  The finished part has to be checked in a static case.
* Material that is added beyond a sharp edge ends within half a voxel of the
  staying face there.
* The voxels must be smaller than the way the faces may go; without a size they
  are at most half of it, as far as two million voxels allow.
* No minimum wall to other faces is watched: inwards the reach says how much may
  go.

## Tests

`kangal-generate` `tests/results/growth.rs` (the ellipse of even stress, a shoulder),
`moving.rs` (the two distances, the fading), `forms/even/asked.rs` (settings),
`forms/even/meeting.rs` (hollows and rims), `commands/shape_to_part.rs` (the sum),
and in the window
`crates/kangal-commands/tests/analysis/session_even_out_tests.rs`: the corner of a
stepped bar, then into the part and back.
