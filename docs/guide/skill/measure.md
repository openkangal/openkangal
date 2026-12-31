<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Measure

Distances, angles, mass, inertia, bill of a part, comparison of two shapes.

**Begin.** Give the part its material first (apply_material): mass and inertia follow it. find_subs measures single faces and edges.

**Tools.** `tool_sets {"on": "select"}` lists those that are not in the first set.

**Limits.**

- Without a material a density of 1000 kg/m3 is taken.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › INSPECT**

- `measure_inertia`: Measures the mass properties of the part, one body, the product or one component: volume, area, mass, centre of gravity, the inertia matrix at the centre of gravity, and the principal moments and axes

**Part Design › INSPECT › Measure**

- `measure_between`: Measures the minimum distance between two elements, shows the two closest points in the view, and the angle between them where it is defined
- `measure_item`: Shows the measures of one element: a point's coordinates, an edge's length and radius, a face's area and defining values, a body's volume and centre of gravity

**Part Design › INSPECT › Material**

- `material_from_test`: Makes the law of a material from measured curves: yielding and hardening of a metal, its settled loops, rubber, relaxation and creep

**Part Design › ITEMS**

- `part_bill`: Lists what is bought for the part: the items its Catalogue and Standard Part blocks chose, with maker, order number, number, mass and price

**Menus**

- `compare_shapes`: Shows two open parts, products or drawings over each other and lists what differs

## Then

[Draw a part](part.md), [Drawing](drawing.md), [Strength](strength.md). More: [the chapter of the guide](../solids.md).
