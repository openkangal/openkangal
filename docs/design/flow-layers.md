# Flat cells along the walls of a flow

Friction, the heat a wall gives off and the place where a flow leaves the wall hang on the
first cells above it. Cubes small enough for them would be millions. So columns of flat cells
stand between the wall and the cubes (`kangal-flow/src/grid/layers/`).

## How they are made

The cubes stay the ground of all. The builder cuts them where the distance to the wall is
zero; with layers it cuts them where a level above the wall is passed instead
(`Rims::raise`), so everything it does for thin walls, rims and unequal cubes holds for that
cut too. The gap below is filled downwards:

1. `reach.rs` says how high the level is over each point of the wall: as high as asked for,
   but no higher than half of the largest ball of fluid that touches the wall there. Each point
   nearer to the wall than that ball is large has one nearest point only, so columns never
   cross. Along the wall the height changes by no more than 0.3 per length. It is zero within
   three cells of an inlet or opening, on walls thinner than the cells and on faces without layers.
   Facets of one smooth wall (less than 20 degrees apart) do not count as another wall.
2. Each corner of a piece of the cut has a foot, its nearest point of the wall. The foot belongs
   to the corner, so neighbours share the sides of their columns. At a side of the room it stays
   in that plane; where a flow repeats, both ends have the same feet.
3. Corners of small cubes on the edge of a large one become corners of the piece of the large
   one. An edge that finds no partner after that gets its own ends as feet: the side below has
   no height, and nothing is left open.
4. The area of a face is that of its closed line, whatever way it is bent, so the areas of a
   cell add up to zero to rounding. Volumes come from triangles about the mean of the line.
5. The pieces of one cube are one column; small ones join a neighbour that looks the same way.
   Where a column is low its lowest cells are joined until they are half as high as the first
   layer. A column lower than that, or with a cell that would be turned over, becomes a part of
   the cube above it.

If the cells do not close all the same, the region is built without layers and says so.
Without layers nothing of all this runs, and the cells are those of before to the last digit.

## What the solver does on them

- **Length of a cell.** The third root of the volume says nothing of a cell a thousand times as
  long as high. `Mesh::flat` knows the way across each flat cell; pauses, traces and grains take
  the length along the way of the flow (`Flat::along`).
- **Columns** are solved at once in every sweep (`linear/solver.rs`): most of what is bound
  between flat cells goes up and down.
- **In the film**, up to 2.5 wall units, there are no fluctuations, and the rate they die away
  with is given, 6 nu / (0.075 y²), in every flat cell and not only in the first. It rises too
  steeply towards the wall to be solved for.
- The law of the wall stays as it is: it goes over into the film by itself.
- The gradient weighs a neighbour by one over the third power of its distance. With equal
  weights the slope round a bend would be lost in flat cells (a test holds it).

## Which heights

In the mesh step Thin Layers say first height, growth and number, for all studies alike. A flow
study may put layers on all walls by itself: the middle of the first is then to lie at 1 or 40
wall units. The friction for it is estimated: of a smooth bore as wide as the narrowest opening,
with layers up to an eighth of it; or of a plate as long as the body, at a tenth of its length,
with layers 1.2 times as high as the slowed fluid at its end. After the run the result tells the
wall units it came to, and the height that would give what is wanted.

## Not covered

- A part of a ring, gas that is pressed together, flames, and heat that runs through the bodies:
  the study says that it has none there. The heat in bodies needs the solid cut at the wall
  while the fluid is cut above it, and both joined by area.
- Hollow rooms in space (`layers.rs::why_none`): with layers that run out before the openings of a
  round bore the flow did not come to rest. Bodies in a stream and flat slices have them.
- Moving walls, and how a result changes with the walls.
- Heights of their own for single faces: neighbours share corners, so all have one set of heights.
- Beside inlets and openings the layers run out instead of ending in the plane.
