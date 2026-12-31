# Sheet metal

Use these tools for parts bent from sheet of a single thickness, such as brackets, boxes and covers.
The program keeps track of the bends and gives you the flat pattern for cutting.

Switch to the **Sheet Metal** workbench at the upper left.

## Example: a bracket with two flanges

1. Click **Sheet Metal Parameters**. Set Thickness to `2`, keep the suggested bend radius and click OK.
   The values appear in the tree and apply to the whole part.
2. Click **Sketch**, then the xy plane. Draw a rectangle of 80 by 50 and click **Finish Sketch**.
3. Click **Wall**, then OK. This is the base plate.
4. Click **Wall On Edge**, then the two short upper edges. Enter a Height of `30` and an Angle of `90`, and
   click OK. Both flanges are added, complete with bends and reliefs.
5. Click **Sketch**, then the plate. Draw a circle in the middle and click **Finish Sketch**, then
   **Cutout** and OK.
6. Click **Fold/Unfold** to see the flat pattern with its bend lines. Click it again to fold the part.
7. Click **Flat Pattern as DXF**. The dialog shows the size of the blank. Click OK to save the file for the
   laser cutter.

**Sheet Metal Check** in the Manufacturing workbench tells you whether the part can be bent. It finds
holes too close to a bend and flanges that are too short, for example.

## Tips

- Make openings with **Cutout** and repeat them with the patterns and **Mirror**. Holes and pockets of other tools are taken
  into the flat pattern as well when they go square through a wall, and so are rounds and bevels on corners. Other later
  features, and the head of a countersunk hole, are not: the check and the DXF dialog name them.
- Draw a channel as its section: one open line of lines and arcs, then **Wall** and its Length. Every corner becomes a bend.
- Add a tab: draw it on the face of a wall as a closed line that touches the wall, and click **Wall** again. A closed line in
  another plane is joined to the nearest edge by a bend.
- Let a wall end at another face: tick **Up to a Face** in Wall On Edge or Flange. **Bend Place** says whether the outer size, the
  inner size or the wall it stands on is held.
- Close the corners of a box with **Close Corner**, all at once, walls that lean too.
- **Hem** takes the gap from your drawing: open, pressed shut or rolled round a wire. **Joggle** sets a wall off by one thickness.
- Press dimples, beads, louvres, bridges, tabs and collars out of a wall with **Stamp**: one point in a sketch for every place.
  A bead can follow a line, an embossed field any rounded outline. Patterns copy stamps. The blank keeps its size.
- Engrave a line or put a part number on the blank with **Sheet Mark**. In the DXF marks and the outlines of stamps are on the
  layer `MARK`; tell the laser cutter not to cut it. **Files for the Cutter** keeps them apart: marks to engrave on `MARK`,
  signs of stamps on `STAMP`. It names the pieces that are not only to be cut.
- Round all outer corners at once with **Sheet Corners**. Slanted ends: draw the wall's outline and use **Wall Outline**.
- Model half of a symmetric part and double it with **Mirror**, **As one sheet** ticked. It has one flat pattern.
- To cut something exactly where it is on the blank, unfold the part, draw on the plane of the first wall, and tick
  **Drawn in the flat** in Cutout.
- An opening that runs from one wall into the next: draw it on one wall as it lies in the flat sheet, and tick
  **Over bends** in Cutout.
- The size of the blank depends on the K factor. The suggested value follows DIN. Better are bends that were measured:
  list them in **Shop Values** under **Measured bends** (length, deduction or K factor), then tick **K Factor by Measured
  Bends** in **Sheet Metal Parameters**. The part keeps a copy, so its blank does not change behind your back.
- A hem pressed shut has no length by the DIN rule. The window says so; measure one, and type it under More in Hem, or enter it
  in the shop's values as a bend of radius 0 and 180 degrees.
- Brushed or coated on one side? Set **Good Side** in the Wall under More. The DXF is then laid with that side up or down.
- Roll a tube, a half pipe or a cone with **Rolled Wall**: draw one circle or arc and give the length. Set a **Slit** if the seam
  stays open. A tube takes openings like any sheet; a cone is finished as it is.
- Connect a square duct to a round one with **Transition**: one sketch for each end, on parallel planes. The flat pattern has the
  fold lines and their angles, and **Bend Table** lists them from the seam on.
- Turn a thin solid, your own shelled block or a part from a STEP file, into sheet metal with **Sheet from Solid**. Sharp edges
  are bent or cut open; pick those you want open. Set the thickness in Sheet Metal Parameters first.
- To bend a sheet that you drew flat, use **Bend From Flat**.

## Troubleshooting

| Problem | What to do |
|---|---|
| Wall On Edge refuses an edge | It needs a straight outer edge of a wall, on its upper or lower face |
| Sheet from Solid says the thickness is another | Type the value it names into Sheet Metal Parameters |
| Sheet from Solid names faces that do not fit | Remove rounds, bevels and pockets that do not go through, and add them again afterwards |
| "Runs into a wall made before" | Shorten the wall: set a distance from the start or end of the edge under More |
| "The cutout reaches a bend" | Tick **Over bends** in Cutout, or keep the sketch clear of the bend |
| "This bend lies beyond the bends the shop measured" | Add a row for it in **Shop Values**, or set **Without a Row** to the K factor of the part under More in Sheet Metal Parameters |
| "a round of the stamp's outline is too tight for its height and radii" | Make the stamp lower or wider, or its radii under More smaller |
| An opening is missing from the DXF | It does not go square through one wall. The note in the dialog names it; make it with Cutout |
| "Corner takes more than its edge has" | Make it smaller, or tick **Take what fits on short edges** |

## Limits

A part has one thickness throughout. Deep-drawn shapes are not covered here; model them as
[surfaces](surfaces.md) and thicken them.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › WALLS**

| Command | What it does |
|---|---|
| [Sheet Metal Parameters](../TOOLS.md#sheet-metal-parameters-sm_parameters) `sm_parameters` | Sets the part's sheet metal values: thickness, bend radius, K factor, reliefs and the corner relief. |
| [Wall](../TOOLS.md#wall-sm_wall) `sm_wall` | Makes walls from a sketch: a plate from a closed line, or a bent section from an open one. |
| [Wall On Edge](../TOOLS.md#wall-on-edge-sm_wall_on_edge) `sm_wall_on_edge` | Bends new walls up from straight edges of walls, each with a bend of the part's radius. |
| [Flange](../TOOLS.md#flange-sm_flange) `sm_flange` | Sweeps a flange (a bend and a straight part) along edges of walls. |
| [Hem](../TOOLS.md#hem-sm_hem) `sm_hem` | Folds a hem back by 180 degrees along edges of walls. |
| [Tear Drop](../TOOLS.md#tear-drop-sm_tear_drop) `sm_tear_drop` | Rolls the edge of a wall into a tear drop that comes down to the sheet. |
| [Rolled Wall](../TOOLS.md#rolled-wall-sm_rolled) `sm_rolled` | Rolls a sheet to a tube, a part of a tube or a cone. |
| [Transition](../TOOLS.md#transition-sm_transition) `sm_transition` | Makes the sheet between two closed outlines on parallel planes, such as square to round. |
| [Sheet from Solid](../TOOLS.md#sheet-from-solid-sm_from_solid) `sm_from_solid` | Reads a thin solid as sheet metal: walls, bends and a flat pattern. |

**Part Design › CUTS AND BENDS**

| Command | What it does |
|---|---|
| [Cutout](../TOOLS.md#cutout-sm_cutout) `sm_cutout` | Cuts the closed areas of a sketch through a wall, normal to it, and over its bends when asked. |
| [Sheet Corners](../TOOLS.md#sheet-corners-sm_corners) `sm_corners` | Rounds or cuts the free corners of a sheet: all of them by a rule, or picked ones. |
| [Close Corner](../TOOLS.md#close-corner-sm_close) `sm_close` | Closes the corners between walls that stand beside each other: edge to edge, or one wall over the other. |
| [Wall Outline](../TOOLS.md#wall-outline-sm_outline) `sm_outline` | Gives a wall of the sheet the outline of a sketch. |
| [Stamp](../TOOLS.md#stamp-sm_stamp) `sm_stamp` | Presses a shape out of a wall: dimple, embossed field, bead, louvre, bridge, bent tab, drawn collar, or a pin pressed part way through. |
| [Sheet Mark](../TOOLS.md#sheet-mark-sm_mark) `sm_mark` | Puts lines, areas and a text on one face of a wall, engraved or only drawn. |
| [Bend From Flat](../TOOLS.md#bend-from-flat-sm_bend_from_flat) `sm_bend_from_flat` | Bends a wall along lines drawn on it. |
| [Joggle](../TOOLS.md#joggle-sm_joggle) `sm_joggle` | Sets a wall off by a small step along a line, with two bends side by side. |
| [Fold/Unfold](../TOOLS.md#foldunfold-sm_fold_unfold) `sm_fold_unfold` | Shows the sheet metal bodies flat, or folded again. |
| [Flat Pattern as DXF](../TOOLS.md#flat-pattern-as-dxf-sm_flat_dxf) `sm_flat_dxf` | Writes the flat pattern of a sheet metal body as a DXF file, with its bend lines. |

<!-- commands: end -->
