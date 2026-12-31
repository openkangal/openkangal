<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Sheet metal

Walls, flanges, cutouts, the unfolded blank as DXF.

**Begin.** In a part: sm_parameters first (thickness, bend radius), then a sketch and sm_wall.

**Limits.**

- Openings are made with sm_cutout, repeated with the patterns and part_mirror, corners with sm_corners. Of other tools only what goes square through a wall is in the flat pattern; no sheet feature can follow them.
- Flat sizes follow the DIN rule until the shop has measured bends (make_shop, f_make_which) and the part takes them (sm_parameters, f_sm_table); a hem pressed shut has no length before that.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › WALLS**

- `sm_parameters`: Sets the part's sheet metal values: thickness, bend radius, K factor, reliefs and the corner relief
- `sm_wall`: Makes walls from a sketch: a plate from a closed line, or a bent section from an open one
- `sm_wall_on_edge`: Bends new walls up from straight edges of walls, each with a bend of the part's radius
- `sm_flange`: Sweeps a flange (a bend and a straight part) along edges of walls
- `sm_hem`: Folds a hem back by 180 degrees along edges of walls
- `sm_tear_drop`: Rolls the edge of a wall into a tear drop that comes down to the sheet
- `sm_rolled`: Rolls a sheet to a tube, a part of a tube or a cone
- `sm_transition`: Makes the sheet between two closed outlines on parallel planes, such as square to round
- `sm_from_solid`: Reads a thin solid as sheet metal: walls, bends and a flat pattern

**Part Design › CUTS AND BENDS**

- `sm_cutout`: Cuts the closed areas of a sketch through a wall, normal to it, and over its bends when asked
- `sm_corners`: Rounds or cuts the free corners of a sheet: all of them by a rule, or picked ones
- `sm_close`: Closes the corners between walls that stand beside each other: edge to edge, or one wall over the other
- `sm_outline`: Gives a wall of the sheet the outline of a sketch
- `sm_stamp`: Presses a shape out of a wall: dimple, embossed field, bead, louvre, bridge, bent tab, drawn collar, or a pin pressed part way through
- `sm_mark`: Puts lines, areas and a text on one face of a wall, engraved or only drawn
- `sm_bend_from_flat`: Bends a wall along lines drawn on it
- `sm_joggle`: Sets a wall off by a small step along a line, with two bends side by side
- `sm_fold_unfold`: Shows the sheet metal bodies flat, or folded again
- `sm_flat_dxf`: Writes the flat pattern of a sheet metal body as a DXF file, with its bend lines

## Recipe: Sheet metal bracket

A plate with two flanges and a hole. It is checked, then saved as a flat pattern for the laser cutter.

```jsonl
new_document {}
run_command {"command":"sm_parameters"}
set_field {"key":"f_sm_thickness","value":2}
ok {}
run_command {"command":"sketch"}
click_feature {"feature":"xy plane"}
run_command {"command":"rectangle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":80,"y":50}
run_command {"command":"exit_sketch"}
run_command {"command":"sm_wall"}
ok {}
run_command {"command":"sm_wall_on_edge"}
click_sub {"feature":"PartBody","kind":"edge","name":"Edge(Wall.1:EndCap.1,Wall.1:Side.2)"}
click_sub {"feature":"PartBody","kind":"edge","name":"Edge(Wall.1:EndCap.1,Wall.1:Side.4)"}
set_field {"key":"f_sm_wall_on_edge_height","value":30}
ok {}
run_command {"command":"sketch"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Wall.1:EndCap.1)"}
run_command {"command":"circle"}
sketch_point {"x":40,"y":25}
sketch_point {"x":46,"y":25}
run_command {"command":"exit_sketch"}
run_command {"command":"sm_cutout"}
ok {}
run_command {"command":"make_sheet"}
cancel {}
run_command {"command":"sm_flat_dxf"}
ok {"path":"bracket_flat.dxf"}
save_file {"path":"bracket.kpart"}
```

The blank measures 131.1 mm by 50 mm. Openings of Cutout and round holes square through a wall are in the flat pattern; what other tools
cut is named by the check.

## Then

[Manufacturing check](manufacture.md), [Drawing](drawing.md), [Strength](strength.md). More: [the chapter of the guide](../sheet-metal.md).
