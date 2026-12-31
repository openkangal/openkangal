# Swept meshes

Bricks and wedges in layers, from one face of a body to the one across from it. Code:
`crates/kangal-volmesh/src/sweep/`; the settings: `Filling` and `SweptLayers` in
`crates/kangal-model/src/analysis/`.

## What the person says

- **Mesh**, row *How to mesh*: Tetrahedra (as before), Swept where possible, Swept.
- **Swept Layers** (`ana_swept_layers`): the face to start from, the number of layers and which
  are thin. It is kept below the mesh like the other local settings, so each body of a structure
  can have its own. A body with it is swept, or refused with the reason; with *Swept where
  possible* it falls back to tetrahedra and the notes of the mesh say why.

## Which parts

One start, one end. Every edge of the start leads to a face with four sides that reaches the
end; no face is left over. A wall that closes on itself (a cylinder) has its seam twice, which
counts as two sides. Without a face given the flat faces are tried first, the largest first.
The reason of a refusal names the face in the way.

Not done: several starts or ends, chains of faces between them, and tetrahedra beside a sweep in
the same body, which need pyramids between.

## Steps

1. **Start.** With four corners (a turn of 90 degrees, to the nearest quarter) and one loop it gets
   a regular grid: opposite sides get the same number, the smaller one is raised on its longest
   edge that nobody has divided. That edge alone gets new points: its shorter pieces are no size
   wanted there, and the sides beside it keep theirs. The inner points are blended
   from the four sides (transfinite interpolation). Any other start gets the triangles of the mesher; two and two become squares,
   the best first, when no corner is more than 50 degrees off a right angle. The rest stay
   triangles and become wedges.
2. **Walls.** The points of the start stand at the same shares of the length on the end and on the
   edges between. Inside a wall they are blended in the parameters of the surface when these run
   without a jump, else in space and put on the surface.
3. **Inside.** The outline of the start is taken to that of each layer by the even map that fits
   best. Its direction across a flat outline is not given by the points; the normals fill it, so an
   elbow turns as it should. What the outline is off that map is spread inwards by one over the
   square of the distance. This is done from both ends and mixed by the share of the way.
4. **Middle nodes** of the outside go on the exact edges and faces. Where that would turn an
   element over they go back to the straight middle, and the notes say how many.

An element with a scaled Jacobian of 0.02 or less refuses the sweep; below 0.2 the notes say so.
A layer more than 3 times as thick as the next is refused, more than 1.5 times is noted.

## Few across a wall

Two elements across a wall under pressure or bending leave the stresses about 4 % off. A direction in which the
body is at most half as long as in its longest one counts as across a wall (a bent wall is as long as the mean of its two sides); fewer than three layers there, or
fewer than three elements on a start with four sides, are told by name (`sweep/across.rs`). On other starts, such
as a closed ring, the elements across are not counted.

## Which elements

Always the ones with middle nodes. Bricks with eight nodes and inner modes bend well only with
right angles (`element-shapes.md`), so *Linear* is taken only when every corner of every element is
within 1 degree of a right angle. Otherwise the middle nodes stay and the notes say why.

## Limits

Thin layers, joined and left out details and the two alike cuts of a sector are made with
tetrahedra only; together with a sweep they are a reason against it. Meshes of walls and of plies
refuse *Swept*. Refinement by the error keeps a swept body as it is.

## Tests

`crates/kangal-volmesh/tests/swept.rs`: the grid of a box, a plate with a hole, a cylinder, a
quarter ring and its widening under pressure (Lame), refusals. `src/sweep/carry_tests.rs`: an
elbow and an even change of the outline are carried without error.

Sources: Gordon and Hall 1973 (transfinite interpolation); Staten and others 2011 (carrying of
inner nodes by a fitted map); White and Tautges 2000 (what can be swept).
