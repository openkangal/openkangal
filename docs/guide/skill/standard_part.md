<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Standard parts and materials

Screws, nuts, bearings, keys, seals, profiles by size; frames of profiles; the material library.

**Begin.** asm_standard_parts in a product, standard_part in a part: search by size, click the hole. bar_frame puts a profile on every line of a sketch, make_saw_list lists the bars. apply_material gives a part its material.

**Limits.**

- A part keeps the copy of its material: apply it again after the library changed.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › CREATE**

- `standard_part`: Adds a part of the standard library to the body as one feature: screws, nuts, washers, stand-offs, sleeves, rivets, threaded inserts, grommets, pins, retaining rings, keys, seals, bearings, steel profiles, springs, gears and toothed pulleys, exact and in the size you choose

**Part Design › INSPECT › Material**

- `apply_material`: Gives the part, or one body, a material from the library: its density for Measure Inertia, its mechanical values, and its colour in Shading with Material
- `material_new`: Adds a material of your own to the library (or changes or removes one): name, family, density, mechanical values and colour
- `materials`: Everything about materials in one window: the libraries, every value with its unit, quality and source, tables over temperature and curves, and what each kind of study still needs

**Part Design › FRAMES**

- `bar_frame`: Puts a steel profile on every line of a drawn skeleton and cuts the bars where they meet: a machine stand, a rack or a gate from one sketch

**Assembly Design › PRODUCT STRUCTURE**

- `asm_standard_parts`: Puts screws, nuts, washers, stand-offs, sleeves, rivets, threaded inserts, grommets, pins, retaining rings, keys, seals, bearings, profiles, springs, gears and toothed pulleys into the product

## Recipe: A screw from the library

```jsonl
open_file {"path":"flange_with_shaft.kproduct"}
run_command {"command":"asm_standard_parts"}
set_field {"key":"f_std_search","value":"M10 hex"}
ok {}
list_components {}
save_file {"path":"flange_with_screw.kproduct"}
```

If you click the wall of a hole before `ok`, the screw is placed there and takes its size from the hole. Otherwise it is placed
at the origin.

## Recipe: Holes on a circle, fillet, material

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"hole"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Pad.2:EndCap.1)","at":[0,0,42]}
set_field {"key":"f_hole_extension","value":"Up to last"}
set_field {"key":"f_hole_diameter","value":25}
ok {}
run_command {"command":"hole"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Pad.1:EndCap.1)","at":[38,0,12]}
set_field {"key":"f_hole_extension","value":"Up to last"}
set_field {"key":"f_hole_diameter","value":11}
ok {}
run_command {"command":"circ_pattern"}
click_sub {"feature":"PartBody","kind":"face","name":"Face(Hole.1:Side.1)"}
set_field {"key":"f_cp_mode","value":"Complete crown"}
set_field {"key":"f_cp_instances","value":6}
ok {}
run_command {"command":"edge_fillet"}
click_sub {"feature":"PartBody","kind":"edge","name":"Edge(Pad.1:EndCap.1,Pad.2:Side.1)"}
set_field {"key":"f_fillet_radius","value":5}
ok {}
run_command {"command":"apply_material"}
set_field {"key":"f_mat_search","value":"S355"}
set_field {"key":"f_mat_list","value":"Steel S355"}
ok {}
save_file {}
```

`solids` in the state now reports 126 574 mm³ and 0.994 kg. Circular Pattern takes the last feature automatically; the
wall of the bore provides the axis.

## Then

[Assembly](assembly.md), [Strength](strength.md), [Drawing](drawing.md). More: [the chapter of the guide](../standard-parts.md).
