# Changelog

How versions are counted: [ADR-0008](docs/adr/0008-versioning.md). The last number rises with
repairs and small features, the middle one with a new field of work or another file format, the
first one with a great change of the whole program.

## 0.1.2 - unreleased

**Results that change: compute these again.** A housing that stands still, cut into cells beside moving blades, struck the fluid like small
paddles. In *Blade Passage* with a gas and a curved housing, as in radial and mixed-flow wheels, cells at the tips of the blades became
thousands of degrees hot, and efficiency and pressure were wrong or the flow blew up. Liquids were braked too much. Both are repaired.

- In a browser the view turns with two mouse buttons, as on the desktop.
- Dividing a room or a passage of blades into cells takes a third to half of the time: the walls are asked for on all cores.
- The known faults tell in a part of their own what is repaired but not yet in the version one can download.

## 0.1.1 - 2026-12-31

The first public version. OpenKangal is a program for designing parts and products and for computing
how they behave: one model from the sketch to the drawing and the study. This list says what it can do,
by area. Every command with its steps and limits stands in [docs/TOOLS.md](docs/TOOLS.md), the way in is the
[guide](docs/guide/README.md), and what comes next is the [roadmap](docs/ROADMAP.md).

Formats at this point: part 1, product 1, drawing 1, analysis 1, graph 1. They are described in
[docs/format](docs/format/).

### Sketch

- Lines, arcs, circles, rectangles, slots, polygons, ellipses, conics, splines, text, and curves from tables or formulas.
  Constraints come by themselves while you draw, and values can be typed at once.
- Dimensions and geometric constraints, solved by our own solver. When some of them clash, the program names each
  clash with ways out; a size too many becomes read-only.
- Trim, break, corner, chamfer, offset, mirror, pattern; edges of the solid taken into the sketch.
- DXF and SVG files come into a sketch; a sketch or a flat face goes out as DXF.

### Solids

- Pad, Pocket, Shaft, Groove, Rib, Slot, Stiffener and Multi-sections Solid, with limits up to other faces.
- Holes with threads, counterbores and countersinks, several at once; one list of all holes and threads of a part.
- Fillets with one radius, a changing one, between faces or over a third face; chamfers, drafts, shells and thickness.
- Patterns along lines, round an axis, at points or over a face; several bodies that are added, removed or intersected.
- Move Face, Remove Face and Find Features change solids that came from a file.
- A step that cannot be made is refused with the reason; it does not leave a broken solid.
- Standard parts by size: screws, nuts, washers, bearings, pins, seals, springs, gears, steel profiles.
- Tubes, pipe runs with bends and flanges, hoses, cable bundles, frames of bars with a saw list.
- Bladed wheels and volutes for pumps, fans, compressors and turbines, from their duty to the shape.

### Surfaces

- Curves in space, extruded, revolved and swept surfaces, surfaces through sections or a net of curves, fills, blends and offsets.
- Trim, split, join, heal and thicken; close a skin to a solid.
- Free-form shapes by control points, or by pulling a coarse cage (Cage Skin). Match Surface joins neighbours smoothly.
- Checks of a skin: gaps and angles at joins, curvature, light lines, section combs, lines of equal height.

### Sheet metal and composites

- Walls, flanges, hems, joggles, rolled walls and transitions between two outlines; cutouts also across bends; stamps such as
  dimples, beads, louvres and collars.
- The flat pattern with its bend lines, as a file for the cutter; a table and an order of bends. Bends measured in your own shop
  can take the place of the formula.
- Sheet from Solid turns a thin solid, also an imported one, into walls and bends.
- Layups of plies with zones, draping, core samples, a ply book and patterns laid on the roll. A study can take the plies.

### Assemblies

- Products of parts and sub-products, held by constraints or joints; parts drawn in place that follow their neighbours.
- Patterns, mirrored parts, holes through several parts, welds with their metal and a weld list, versions of one product.
- Clash checks that say how exact they are and name what they could not decide; sections, distances, tolerance chains, bills of material.
- Mechanisms with joints, gears, belts and curves; graphs, traces, swept volume and clashes along the motion.
- Exploded views in steps; the program can look for the order, or for a way out of a tight place.
- Parts of a large product can stay unloaded.

### Drawings

- Front, projected, section, detail, auxiliary, broken and unfolded views that follow the model.
- Dimensions by hand or generated, checks for missing ones, tolerances, datums, roughness, welding signs, hole notes.
- Tables of holes and bends, bills of material with balloons, title blocks from a file, a list of changes.
- Print, PDF, DXF and SVG.

### Making

- A part is looked at for machining, printing, sheet metal, moulding and casting, with a rough time and a rough cost from your own prices.
- Printing: best way up, supports, several parts on a plate.
- Moulds: two halves around a part, cooling and ejector holes. Sheets: parts laid closely on a plate.
- Programs for drilling, milling and turning. Each is read back and compared with the part before it is saved. A finished milling
  program can be followed against table, clamps and raw piece.

### Textures, lattices and meshes

- Bodies filled with lattices, walls such as the gyroid, cells or printer patterns; surfaces with a texture or a picture.
- Voxel grids, also from the open mesh of a scan; back from there to a solid of flat facets.
- Shapes fitted to a scan, the scan turned to the axes, and its distance from a body in colours.

### Blocks

- **Artisan**: a canvas of blocks and wires that builds curves, bodies and textures of a part, with your own blocks beside those that are there.
- **Design graph**: blocks that change a design, have it analysed and go on from the result.
- **Blocks over time**: machines, circuits and controls put together from blocks, or from equations of your own.
- Parameters, formulas, design tables, rules and checks. Find Sizes searches sizes for the least mass within limits.

### Analysis

One document holds all studies of a part or product, and a map shows which takes results from which. Bodies share their mesh settings
between strength, heat and flow. Before a run you are told about how many elements it has and, after the first of its kind on your
computer, about how long it will take.

- **Strength:** static, nonlinear, contact, load steps, buckling, thin parts, frames, bolts and welds, plies, pressure and warmth.
- **Vibration and motion:** natural frequencies, harmonic and random shaking, shock, rotors, bladed wheels, mechanisms with parts that bend.
- **Blows:** drop, impact, containment, tubes and sheets that fold.
- **Life:** fatigue, weld fatigue, creep, cracks and their growth.
- **Heat:** steady and over time, radiation, contact, cooling streams, controlled heaters.
- **Flow:** through and around parts, with heat, gases, sprays, grains, turning wheels, moving parts, a free surface, cavitation; parts
  that bend in the flow; networks of pipes, pumps and valves.
- **Sound, electricity, waves and light:** rooms and sent sound, electric and magnetic fields, electric machines, antennas, lenses and lamps.
- **Batteries, circuit boards, bearings and flames.**
- **Making parts:** printing with warping, sheet forming, mould filling, curing and winding.
- **Better designs:** parameter studies, shape optimisation, which places and sizes matter for a result, scatter of loads and sizes.
- Pictures, sections, graphs, values at points and along paths, and a report. Results tell their doubts, such as a mesh too coarse at the
  place that counts. Problems with known answers are computed by the program and published with their errors in
  [docs/verification.md](docs/verification.md).

### Files

- Opens and imports STEP and IGES (solids, surfaces, curves), STL, OBJ, PLY and lists of points. Exports STEP, IGES, STL, OBJ, 3MF and
  glTF, and a page that turns in a browser.
- Documents can keep units of their own; a part in inches keeps its size in a product in millimetres.
- Saving keeps a backup copy, unsaved work comes back after a crash, and you are asked when somebody else changed the file.
- A vault in a folder: revisions, check-out, release, change requests, where used. Documents can be compared.

### Agents, macros and plugins

- The commands, the state and the help of the program are offered to AI agents and scripts: in the window (`--mcp-port`) or without
  ever opening one (`openkangal --mcp`).
- Macros are recorded or written as readable scripts. Plugins are folders of scripts that add commands and blocks; you turn each
  of them on yourself.
- What agents and scripts can do on their own has bounds: they cannot turn plugins on, change where the program connects, or update it.

### Window

- One ribbon that shows what belongs to the work at hand, a tree, search for every command (Ctrl+K), and an explanation of every tool (F2).
- Ribbon, toolbars and shortcuts can be changed; shortcuts may be two keys, and they go to another computer as a file.
- Light, dark and high-contrast themes; decimal point or comma, whatever the computer is set to.
- When something takes long the window stays alive and says what it is doing, with Stop where the work can be stopped.
- The program asks the project's site once a day for a newer version, says so before it does it for the first time, and can be told not to.
  It fetches nothing without a click. An account is not needed.

### Known limits

- **The interface is English only,** and the programs are not signed, so Windows warns before the first start. Linux and macOS are not
  tested regularly.
- **Faults we know of,** wrong numbers first, each with a way round it: [known faults](docs/KNOWN-FAULTS.md). The weightiest are
  stresses in walls with two elements across, blows at narrow gaps of round faces, pressure losses in branched pipes, and refused fillets and shells.
- **New kinds of study:** many of them are held against known answers but have hardly been used on parts from daily work. No result replaces a
  test or the judgement of an engineer.
- **Other Computers** (a study computed on another computer of your house) is in the menu, but no system computes for others in this version.
- **Values to check:** part of the built-in materials and of the sizes of standard parts are typical ones and marked so.
- **Milling and turning programs** know nothing of your machine but what you type. Run a new one in the air first.
- **The version for the browser** can be built, but opening and saving files there has hardly been tried.
- The interface for agents and plugins may still change before version 1.0; such changes will be listed here.

The full list of what is open is the [backlog](docs/BACKLOG.md).
