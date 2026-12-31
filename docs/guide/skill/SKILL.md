---
name: openkangal
description: Design and compute with OpenKangal, a CAD and analysis program, over the Model Context Protocol. Use it to draw parts, sheet metal, surfaces and assemblies, to make drawings, to compute strength, vibration, flow, heat, sound or fields, to find the best size, and to check how something can be made.
---

<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# OpenKangal

OpenKangal designs and computes. You drive it over the Model Context Protocol as a person drives the
window: the same commands, dialogs, checks and errors. Units are mm, degrees, N and MPa.

## Connect

See [Start it](../agents.md#start-it) for each system. When the program is not there, say so; do not
make up a result.

## Work

1. Find your aim below and read its page, or ask the program: `abilities {"aim": "your words"}`. The map in
   the program is made for the version you talk to, and tells what is possible with the open document.
2. Begin from the recipe of the page when it has one.
3. `run_command` starts a command, clicks fill its selection boxes, `set_field` its values, `ok` ends it. Read each
   reply: `changes`, `why_not`, `failed`, `volumes`.
4. Find faces and edges with `find_subs`. Never guess an index.
5. Look at `render_shaded` after each larger step, and save after each part that works.
6. Hold each result against a second look, and tell the person what you assumed, what failed, and how far it can be
   trusted: [trust a result, report a fault](../trust.md).

Leave to the person: turning on plugins, agreeing to macros that came with a part, releasing versions,
sending reports, discarding unsaved work.

## Aims

| Aim | What can be done |
|---|---|
| [Sketch](sketch.md) | Profiles from lines, arcs, splines and text, held by dimensions and constraints |
| [Draw a part](part.md) | Solids: pad, pocket, hole, shaft, rib, fillet, shell, pattern, booleans, wheels |
| [Measure](measure.md) | Distances, angles, mass, inertia, bill of a part, comparison of two shapes |
| [Surfaces](surface.md) | Free-form skins and curves in space: sweep, blend, fill, trim, control points |
| [Sheet metal](sheet_metal.md) | Walls, flanges, cutouts, the unfolded blank as DXF |
| [Composites](composite.md) | Plies on a surface, laminates, ply book, cutting patterns |
| [Lattices and textures](lattice.md) | Bodies filled with gyroids or struts, hollowed, patterned skins |
| [Shapes by blocks](blocks.md) | A graph of blocks that makes curves, points, bodies and textures by rule |
| [Parameters](sizes.md) | Named numbers, formulas, design tables, rules and checks that drive a part |
| [Assembly](assembly.md) | Parts put together with constraints, clash check, sections, bill of material |
| [Mechanisms](motion.md) | Joints, drives, simulation, graphs of speed, traces and swept volumes |
| [Standard parts and materials](standard_part.md) | Screws, nuts, bearings, keys, seals, profiles by size; frames of profiles; the material library |
| [Drawing](drawing.md) | Sheets with views, sections, dimensions, tolerances, tables; PDF and DXF |
| [Strength](strength.md) | Will it hold: stress, bending, yielding, buckling, impact, burst, bolts and welds, piles, wet ground |
| [Vibration and rotation](vibration.md) | Natural frequencies, shaking, shocks, rotors, bladed wheels, forces in mechanisms |
| [Life and cracks](life.md) | Fatigue, weld fatigue, crack growth, creep: how long it lasts |
| [Flow and heat](flow_heat.md) | Temperatures, cooling, flow through and around, pipe networks, flames, blades, sloshing tanks, cavitation |
| [Sound](sound.md) | Resonances of rooms, silencers, noise of parts, fans and pipes |
| [Fields and light](electric.md) | Electric and magnetic fields, waves, antennas; lenses and lamps |
| [Shape by computing](shape.md) | Where material must be: optimised shape, sensitivity, result to part |
| [Find the best size](best_size.md) | A loop that changes dimensions and keeps the best design within limits |
| [Forming, moulding and printing computed](process.md) | Deep drawing, blank size, filling of moulds, warping of printed parts |
| [Manufacturing check](manufacture.md) | Can it be milled, printed, bent or moulded, how long and for how much |
| [Files and exchange](files.md) | Open, save, STEP, IGES, STL, OBJ, 3MF, DXF; templates; recovery |
| [Versions and release](vault.md) | Check out, check in, revisions, states, baselines, where used |
| [Macros and plugins](automate.md) | Many steps in one call, asked values, commands of plugins |
| [Look, select, arrange](window.md) | Views, sections, show and hide, search, selection, undo, options |

When something does not work: [the table of reasons](../agents.md#when-it-does-not-work).
