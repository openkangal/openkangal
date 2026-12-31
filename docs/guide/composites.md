# Composites

Use these tools for parts laid up from plies. The program keeps track of the material and direction of
every ply, builds the solid and produces the cutting patterns.

You will find the tools on the **COMPOSITES** tab of Part Design.

## Example: an eight-ply panel

1. Click **Sketch**, then the xy plane. Draw a rectangle of 300 by 200 and click **Finish Sketch**.
2. In Surface Design, click **Fill**, then the sketch, then OK. The plies will lie on this surface.
3. Click **Layup**, then the surface. Click the **Direction of 0°** box, then the X axis of the
   compass or an edge along the panel.
4. In the Laminate box, enter `[45/-45/0/90]s`. The table now shows eight plies, the dialog gives a
   thickness of 1 mm and 1600 g/m², and Rules says "All kept". Click OK. The part now contains a solid 1 mm
   thick.
5. Click **Ply Book**. It lists the cloth, mass and shear of each ply; the total is 0.096 kg.
   You can save the table, the cutting patterns as DXF at 1:1, or the sheets as PDF.

## How to write a laminate

| You enter | Meaning |
|---|---|
| `[0/90]` | Two plies. The first one lies on the surface |
| `[45/-45/0/90]s` | These four plies, then the same four mirrored: eight plies |
| `[0_2/90]` | Two plies at 0°, then one at 90° |

Angles are measured from the 0° direction, anticlockwise when seen from above.

## Beyond a flat panel

- **Plies that cover only part of the surface**: click the ply's row, then the closed curves around it.
- **Zones**: give each zone its own laminate. The program works out which plies run through and where the
  others end.
- **Zones between ribs and spars**: choose the curves of the ribs and of the spars under **Net of zones** and press
  **Make the cells of the net zones**. Every cell gets the same laminate; then change those that differ.
- **A strip where plies end**: draw a zone between two others and switch on **A strip between two zones**. The ends spread over it,
  farther apart where the strip gets wider.
- **A layup on a layup**, such as the upper skin of a sandwich: **Variable Offset** on the same surface, with the first
  layup under **Over the plies of**, makes a smooth face over it. Lay the next one on that face.
- **A shape that is there already**: lay by **Out of a solid**. Click the surface the solid begins on, then the body
  itself, and write the layers that are laid over and over, such as `[45/-45/0/90]`. The program finds how many plies
  fit and where each one ends. Look at **To look at**: it names plies that are too small and ends that follow each other too
  closely. Under More there is a core in the middle, and plies that are pressed a little to come out even.
- **The tool**: corners come out of the oven tighter than the tool. **Deform** on the surface tools has the shape
  **Tool for corners that close**: type how the laminate grows and shrinks, and it opens every bend by what it will close.
- **Strongly curved surfaces**: the Ply Book colours the threads. Red means that the cloth would shear too
  much. Click the row in Layup and use **Propose cuts**.
- **For the cutter**: a **Border to trim off** in Layup makes every pattern larger all round. When a ply is cut in pieces, they can
  overlap or leave a gap, and **Joints of plies apart** keeps the joints of neighbouring plies from lying on each other. The Ply Book
  marks places where three overlaps meet, and saves a file for each material when you click it under **Cut from**.
- **Rolls of several widths**: type them in the values of the material. Wide plies are then divided so that the least cloth is used.
- **The other half of a part**: **Mirrored Layup**, in the menu of the LAYUP group, lays the plies again on the other side of a plane.
  A ply at +45 becomes one at -45. Change the first layup, and the other one follows.
- **Laminate Calculator** tells you which ply fails first and at what load. It does not need a part.
- **Core Sample** shows the plies at a single point, and along a curve as a section with the thickness drawn larger.

## Does it hold: a curved skin under pressure

A skin of six plies on a curved surface, thicker in the middle, held at one end and pressed from below.

1. Sketch a spline on the yz plane, about 90 mm long, and make a surface of it with **Extrude**, 80 mm long.
2. Click **Layup**, then the surface. Take the X axis as **Direction of 0°** and enter `[45/-45/0/0/-45/45]`.
3. Click the third ply and give it a place: a closed curve under **Contour**, or a rule under **Or where, by a rule**. Do the same with the
   fourth. The skin is now six plies thick there and four elsewhere. Click OK.
4. Click **New Analysis**, then OK. Add a **Thin Part** study, and choose **The plies of its Layup** under **Walls are of**. The part needs no
   material: the plies have theirs.
5. Click **Clamp**, then the narrow end of the skin. Click **Pressure**, then the large face under the plies.
6. Set the size of the elements in **Mesh**, click **Compute**, read what it tells, and click OK.

The answer has the displacement and the **Reserve of the weakest ply**: the factor on the loads at which the first ply gives way. Below 1 it
fails. The table names the ply and the place.

Only some faces can be held and loaded:

| Face | Can it? |
|---|---|
| The large faces under and over the plies | Yes |
| The narrow ends at the rim of the skin | Yes |
| The small ends of plies that stop inside the skin | No. Take the large face beside them |
| Edges and corners | No |

Compute names faces that cannot, before it makes a mesh. Bodies that touch have to be bonded in this study; **Bond What Only Touches** in
Compute does it for all. A pressure is the same all over its faces, so use several loads where it differs. If the skin moves further
than half its thickness, switch on **Bends far** in the study: the first computation does not follow that.

An assistant does the same with these calls. Where a line says so, take the names from the answer before it:

```text
run_command {"command":"cmp_layup"}
set_field {"key":"f_layup_surface","value":"Extrude.1"}
set_field {"key":"f_layup_direction","value":"X Axis"}
set_field {"key":"f_layup_laminate","value":"[45/-45/0/0/-45/45]"}
set_field {"key":"f_layup_plies","value":2}
set_field {"key":"f_layup_rule","value":"slab(40,0,0; 1,0,0; 20)"}
set_field {"key":"f_layup_plies","value":3}
set_field {"key":"f_layup_rule","value":"slab(40,0,0; 1,0,0; 20)"}
ok {}
run_command {"command":"new_analysis"}
ok {}
study_map_edit {"edit":"add","kind":"ana_case_thin_part"}
study_map_edit {"edit":"connect","source":"all","to":"Thin Part.1"}
study_map_edit {"edit":"open","study":"Thin Part.1"}
study_map_edit {"edit":"settings","study":"Thin Part.1"}
set_field {"key":"f_ana_thin_made_of","value":"The plies of its Layup"}
ok {}
find_subs {"kind":"face","within":{"min":[-1,-200,-200],"max":[1,200,200]}}
run_command {"command":"ana_clamp"}
click_sub {"kind":"face","name":"a name from find_subs"}
ok {}
run_command {"command":"ana_pressure"}
click_sub {"kind":"face","name":"Face(Layup.1:StartCap.1)"}
set_field {"key":"f_ana_pressure","value":0.002}
ok {}
run_command {"command":"ana_mesh"}
set_field {"key":"f_ana_size","value":5}
ok {}
run_command {"command":"ana_compute"}
ok {}
```

More about studies: [Analysis](analysis.md).

## Troubleshooting

| Problem | What to do |
|---|---|
| "The surface cannot be laid on" | You picked a sketch. A layup needs a surface |
| Rules reports a problem | Usually the laminate is not symmetrical and will warp. Click **Add the mirrored half** |
| The table cannot be saved | A cloth locks before it covers its ply. Cut the ply, or start laying it from another point |
| The cutter also cuts the arrow | Let it cut layer VISIBLE only. The arrow is on layer AXIS and the names are on TEXT |
| Measure Inertia and the Ply Book give different masses | The part itself has no material; the plies do. Trust the Ply Book |

## Limits

The materials supplied with the program have typical values. For a real part, use your supplier's data.
Resin-rich areas at ply ends are not modelled. Borders and overlaps are in the cutting patterns only, not in the solid or its
stiffness.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › LAYUP**

| Command | What it does |
|---|---|
| [Layup](../TOOLS.md#layup-cmp_layup) `cmp_layup` | Lays plies of composite material on a surface and makes their solid. |
| [Mirrored Layup](../TOOLS.md#mirrored-layup-cmp_layup_mirror) `cmp_layup_mirror` | Lays the plies of a layup again on the other side of a plane, and keeps both alike. |

**Part Design › PLIES**

| Command | What it does |
|---|---|
| [Core Sample](../TOOLS.md#core-sample-cmp_core_sample) `cmp_core_sample` | Shows the layers met at a point of a layup, as if a core were drilled there. |
| [Thickness Map](../TOOLS.md#thickness-map-cmp_thickness) `cmp_thickness` | Shows where a layup has which plies, how thick it is there, and how its fibres are shared among the directions. |
| [Ply Book](../TOOLS.md#ply-book-cmp_ply_book) `cmp_ply_book` | Lists every ply with its cloth, mass and shear, and saves the flat patterns for the cutter. |
| [Plies on the Roll](../TOOLS.md#plies-on-the-roll-cmp_roll) `cmp_roll` | Lays the flat patterns of a layup on their rolls, with the length used, the waste, the price and a kit list. |
| [Laminate Calculator](../TOOLS.md#laminate-calculator-cmp_calculator) `cmp_calculator` | Computes a laminate under forces, moments and heat, without a part. |

<!-- commands: end -->
