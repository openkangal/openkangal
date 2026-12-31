# Standard parts and materials

This chapter covers two libraries: standard parts by size (screws, nuts, washers, pins, retaining rings, keys,
seals, bearings, steel profiles and springs) and the materials that parts are made of.

## Example: bolt a flange

Open the product from [Assemblies](assembly.md), or any other product with a hole.

1. Click **Standard Parts** and type `M10 hex`. The list shows the matching parts, each with its standard.
2. Click the wall of an 11 mm hole. The program takes the axis and the size from it.
3. Tick **With washer** and **With nut**. The program follows the hole through the parts behind it and picks a
   stock length that is long enough. For the 12 mm plate, this is M10 x 30.
4. Tick **And all like them in the part** to fill the other five holes as well.
5. Two options under More: **Make the holes fit** drills the holes to suit the screw, and **Thread** cuts a
   real thread into the solid instead of leaving it plain.
6. Click OK. The screws, washers and nuts become parts of the product. They are held by constraints and listed
   in the bill of material.

Inside a part, **Standard Part** adds the same items as a feature of the body. Double-click the feature to change
its size.

## Assign a material

1. Click **Apply Material** in the INSPECT group.
2. Type in the Search box, for example `S355` or `6061`, and choose a row. Its values appear below.
3. If only one body is made of this material, pick that body. Click OK.

The mass, drawings, analyses and manufacturing checks all use this material.

**Materials** opens the full library. It shows every value with its unit and source, tables of values over
temperature, and which kinds of study can use the material. To add your own material, **Duplicate** an existing one
and edit the copy.

## Troubleshooting

| Problem | What to do |
|---|---|
| The mass is far too low or too high | The part has no material, so a density of 1000 kg/m³ is assumed |
| The screw points the wrong way | Click **Other end** |
| A study reports a missing value | **Materials** shows which one. Enter it, along with its source |
| You edited a material but the part did not change | A part keeps the copy it was given. Apply the material again |

## Limits

Sizes follow the standards shown. Tightening torques and load ratings are estimates based on the size; use the
manufacturer's figures for your final choice. Rows marked "to be checked" have not yet been compared with
their source.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › CREATE**

| Command | What it does |
|---|---|
| [Standard Part](../TOOLS.md#standard-part-standard_part) `standard_part` | Adds a part of the standard library to the body as one feature: screws, nuts, washers, stand-offs, sleeves, rivets, threaded inserts, grommets, pins, retaining rings, keys, seals, bearings, steel profiles, springs, gears and toothed pulleys, exact and in the size you choose. |

**Part Design › INSPECT › Material**

| Command | What it does |
|---|---|
| [Apply Material](../TOOLS.md#apply-material-apply_material) `apply_material` | Gives the part, or one body, a material from the library: its density for Measure Inertia, its mechanical values, and its colour in Shading with Material. |
| [New Material](../TOOLS.md#new-material-material_new) `material_new` | Adds a material of your own to the library (or changes or removes one): name, family, density, mechanical values and colour. |
| [Materials](../TOOLS.md#materials-materials) `materials` | Everything about materials in one window: the libraries, every value with its unit, quality and source, tables over temperature and curves, and what each kind of study still needs. |

**Part Design › FRAMES**

| Command | What it does |
|---|---|
| [Frame](../TOOLS.md#frame-bar_frame) `bar_frame` | Puts a steel profile on every line of a drawn skeleton and cuts the bars where they meet: a machine stand, a rack or a gate from one sketch. |

**Assembly Design › PRODUCT STRUCTURE**

| Command | What it does |
|---|---|
| [Standard Parts](../TOOLS.md#standard-parts-asm_standard_parts) `asm_standard_parts` | Puts screws, nuts, washers, stand-offs, sleeves, rivets, threaded inserts, grommets, pins, retaining rings, keys, seals, bearings, profiles, springs, gears and toothed pulleys into the product. |

<!-- commands: end -->
