# Flat and round sections, closed gaps

`kangal-analysis/src/flow/{section,closes}.rs`, `kangal-flow/src/{region.rs, walls/plugged.rs}`.

## A flat section

A slab one cell thick between two mirrors (`Fineness::slab`): the cells, the walls and the solver
are those in space, so there is nothing of its own that could be wrong, and the digits are those
of a room one cube thick. Counted up to one metre.

## A round section

A slice of 5 degrees, two cells wide, whose ends fit each other: the part of a ring that passages
of wheels are computed in. Vectors stay those of space, so swirl, the pull outwards and the turbulence need no terms of their own. For the
straight sides a circle is too short by 3e-4, less than any cells do. The slice begins at a
hundredth of its radius, where the wall slides: that takes 1e-4 of the area.

The housing does not have to be round, only what the fluid touches: middles of cells and pieces of
walls are turned by twelve angles, others at each place, and have to find the walls as far away as
before, but for the straight pieces of a circle.

Of the force only that along the axis is left; amounts are those of all the way around. What the
walls know is put on all triangles of the bodies, so loads and heat of other studies get it from
everywhere.

Not on a section: heat inside the bodies, grains, zones that turn, fans by their curve (it speaks
of the whole amount), fans, plates and honeycombs that stand askew to it, moving walls, how a result
changes with the shape. Not on a round one either: a gas that is pressed together, an equation for
each stress, thin layers, ground and mirror.

## Closed gaps

A ball as wide as the gaps rolls through the room from a place in it, on a grid of a quarter of
its width; it does not pass the openings of the flow. What it covers is the room, with corners and
blind grooves given back. Where the room meets what is left and leads out, plugs of a step of the
grid are put in as solid walls. Each is told with its place and size, for a person has to see
whether it is a passage that is wanted. If the ball gets out the place of the neck is told.
