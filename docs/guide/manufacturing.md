# Manufacturing

Can the part be made, by which process and at roughly what cost? The checks in this chapter examine the part and point out
problem areas before a workshop does.

Switch to the **Manufacturing** workbench at the upper left. Assign a [material](standard-parts.md) to the part first.

## Example: how to make a flange

Open the flange from [Your first part](start.md).

1. Click **Manufacturing Check**. Each process has a row with its findings, an approximate time and, once you have entered
   your prices, an approximate cost.
2. For this flange, turning plus milling is quicker than milling alone: 2 setups and about 31 minutes per part in a batch of
   10, compared with 46 minutes. Moulding is shown in red, with nine findings.
3. Click the row, then **Open this check**. The arrows show the setups.
4. If there is a finding, click it. The faces concerned are highlighted, and the reason, the measured value and the limit appear
   below. **Make this change** applies the suggested fix as a single step that you can undo.
5. Open **Shop Values** and enter what your machines can do and what they cost. The program comes without
   prices, so until you do, a cost is only given as "at least" what is known. All estimates update.

## The checks

| Check | What it looks for |
|---|---|
| Machining | Places tools cannot reach, sharp inner corners, thin walls, deep holes, number of setups |
| 3D Printing | Overhangs, supports, thin walls and the size of the machine. It also suggests which way up to print |
| Sheet Metal Check | Bend radii, holes near bends, short flanges, and what the flat pattern leaves out. It lists the die opening and the force of every bend |
| Bent Tube | Size and wall of a bent tube, radii without a die, short straights, thin walls outside bends. It gives the points and the table for the bending machine |
| Nest on Sheets | How many sheets the flat parts need, how much of them is used, and a cut file for each sheet |
| Moulding and Casting | Draft, undercuts, parting line, thick sections |

## From the part to the printer

1. **Best Way Up** lists the ways the part can stand. Name faces that must lie on the plate, stay clean or stay smooth, and the list
   follows them.
2. **Supports** holds what hangs. Put supports on a face, or take them away, by hand under *More*. When you change the part later,
   the supports say that they are old; double-click them and press OK.
3. **Print Plate** lays the parts, with their supports, on as few plates as they need. It says which part would tip and how wide a brim
   would hold it, and writes a 3MF or STL file for each plate.

## Water and pins of a mould

[Mould Numbers](../TOOLS.md#mould-numbers-make_mould_numbers) on this tab helps to choose sizes:
how evenly a row of holes cools a wall, the force that pushes a part off its core, the radii of
runner branches. Values that differ from shop to shop begin at 0; type yours.

[Mould Holes](../TOOLS.md#mould-holes-mould_holes) in Part Design then makes them. Work in the body
of the cavity or the core, draw the lines of the water, and pick them: the end you choose is carried
on to the outside. For ejector pins pick points; a second run makes the pins themselves, their heads
cut to the face they push. The thinnest walls stand in the window, and places thinner than you asked
for are marked in the view.

## What the estimates take into account

- A long part whose section is the same all along, such as a tube, a beam or a flat bar, is taken as **cut from a bar**: saw
  cuts and holes, no milling. How long it has to be is a value of the shop.
- **Threads and close holes** cost their own time each, copies in a pattern included. A hole counts as close when its
  tolerance is narrower than a value of the shop.
- The **least bend radius** is that of the sheet's material, when the material gives one. The result line of the check says
  whether it comes from the material or from the shop.

## The tables of your shop

Under **Show** in **Shop Values** stand six tables beside the single values. You need none of them; each makes a check more exact.

| Table | What it changes |
|---|---|
| Sheets in stock | Sheet Metal Parameters offers them as gauges |
| Measured bends | The flat size of a sheet follows them instead of the DIN rule |
| Dies of the press brake | The die opening and the force of every bend |
| Dies of the tube bender | Which radii and straights a tube of this size may have |
| End mills with their holders | Which faces and slots a tool really gets to |
| Punches for stamps | **Stamp** offers them with their sizes |

Type the rows, or read them from a spreadsheet saved as .csv. Its first line names the columns, for example
`Material, Thickness (mm), Radius (mm), Angle, Deduction`. Lines that are not understood are listed and left out.

To measure a bend, cut a strip and note its length, bend it, and measure the legs outside. Click the row of the bend, enter
both under More, and press **Put it into the row**.

## Troubleshooting

| Problem | What to do |
|---|---|
| Sheet metal is not in the table | The body was not made with the [sheet metal](sheet-metal.md) tools |
| "Not in the flat pattern and not priced" | A later feature changed the folded sheet. Make openings with [Cutout](sheet-metal.md) |
| The force of a bend is not known | The material has no tensile strength. Assign one that has |
| The cost is missing or looks wrong | The program names any price that is missing. Enter it, or correct it, in **Shop Values** |
| There are many findings about thin walls | Check that the limit suits your process. It is under More, together with its source |
| A change is refused | The feature cannot be changed that way. Edit it yourself in its dialog |

## Limits

The estimates are meant for comparing processes and designs. They are not quotations. The checks do not generate tool paths.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Part Design › CHECK**

| Command | What it does |
|---|---|
| [Manufacturing Check](../TOOLS.md#manufacturing-check-make_check) `make_check` | Puts every way of making the part side by side: what speaks against each, a rough time and a rough cost. |
| [Machining](../TOOLS.md#machining-make_machining) `make_machining` | Checks the part for milling, on three axes or with a tilting table, and for turning. |
| [3D Printing](../TOOLS.md#3d-printing-make_printing) `make_printing` | Checks the part for printing in layers: filament, resin or powder, and lists the ways up. |
| [Sheet Metal Check](../TOOLS.md#sheet-metal-check-make_sheet) `make_sheet` | Checks a sheet metal part for bending and cutting. |
| [Moulding and Casting](../TOOLS.md#moulding-and-casting-make_moulding) `make_moulding` | Checks the part for plastic moulding or die casting: draft, undercuts, parting line, even walls, heaps and ribs. |
| [Bent Tube](../TOOLS.md#bent-tube-make_tube) `make_tube` | Reads a body as a bent tube, checks its bends, and gives the table for the bending machine. |
| [Mould Numbers](../TOOLS.md#mould-numbers-make_mould_numbers) `make_mould_numbers` | Works out three things about a mould from typed values: how evenly a row of cooling holes cools a wall, the force and the pins that push a part off its core, and the radii of runner branches that fill alike. |

**Part Design › MOULDS**

| Command | What it does |
|---|---|
| [Mould Halves](../TOOLS.md#mould-halves-mould_halves) `mould_halves` | Makes the cavity and the core of a mould around a body, larger by the shrinkage. |
| [Mould Holes](../TOOLS.md#mould-holes-mould_holes) `mould_holes` | Drills a mould along straight lines for its cooling water, makes the holes of its ejector pins, or the pins themselves with heads cut to the face they push; it measures the walls that are left and says where they are too thin. |

**Part Design › STOCK**

| Command | What it does |
|---|---|
| [Nest on Sheets](../TOOLS.md#nest-on-sheets-make_nest) `make_nest` | Lays the flat patterns of the part's sheet metal bodies on stock sheets and writes a cut file for each sheet. |
| [Bend Table](../TOOLS.md#bend-table-make_bend_table) `make_bend_table` | Lists the bends of a sheet metal body in the order they are made, with what the press needs, and looks for an order that can be made. |
| [Files for the Cutter](../TOOLS.md#files-for-the-cutter-make_sheet_files) `make_sheet_files` | Writes a cut file for each sheet metal piece, with how many of it are needed and a list. |
| [Saw List](../TOOLS.md#saw-list-make_saw_list) `make_saw_list` | Lists the bars and plates of the frames in the part with count, length and angles, and lays the bars on the lengths they are sold in. |

**Part Design › PRINTING**

| Command | What it does |
|---|---|
| [Best Way Up](../TOOLS.md#best-way-up-make_way_up) `make_way_up` | Looks for the best way up in the printer: directions all round the part, weighed by support, height, steps on the skin and hanging area. |
| [Supports](../TOOLS.md#supports-make_supports) `make_supports` | Makes supports below what hangs, as a body of its own that touches the part with thin necks only. |
| [Print Plate](../TOOLS.md#print-plate-make_plate) `make_plate` | Lays bodies of the part with their supports on the plate of the printer, as many of each as asked, on as few plates as they need, and writes a file for each plate. |

**Part Design › COST**

| Command | What it does |
|---|---|
| [Part Cost](../TOOLS.md#part-cost-make_cost) `make_cost` | What a body costs, roughly, kept in the part as a parameter that formulas, checks, graphs and part lists read. |
| [Cost over Price or Count](../TOOLS.md#cost-over-price-or-count-make_cost_over) `make_cost_over` | What a piece costs in every way it can be made, while one price or the count changes, and from where on which way is the cheapest. |

**Part Design › SHOP**

| Command | What it does |
|---|---|
| [Shop Values](../TOOLS.md#shop-values-make_shop) `make_shop` | The values of your shop: what its machines can do and what they cost. |

**Part Design › Tool Paths**

| Command | What it does |
|---|---|
| [Drill Program](../TOOLS.md#drill-program-make_drill_program) `make_drill_program` | Writes a program that drills the Hole features of a face, a drill for each diameter, then its counterbores, countersinks and threads, on a short way from hole to hole. |
| [Mill Program](../TOOLS.md#mill-program-make_mill_program) `make_mill_program` | Writes a program that mills round the outline of a flat face, along its openings, clears a pocket down to it, or cuts the top flat. |
| [Form Program](../TOOLS.md#form-program-make_form_program) `make_form_program` | Writes a program that mills a part of any form from above with three axes: rough by layers, then finished by lines or by height. |
| [Turning Program](../TOOLS.md#turning-program-make_turning_program) `make_turning_program` | Writes a program that turns the outside of a round part from a bar: front, rough, finish, grooves, thread, parting off. |
| [Kept Tool Paths](../TOOLS.md#kept-tool-paths-make_path_list) `make_path_list` | Lists the tool paths kept with the part, in the order of the work, and tells which are out of date. |
| [One Program of Kept Paths](../TOOLS.md#one-program-of-kept-paths-make_joined_program) `make_joined_program` | Writes one program of several tool paths kept with the part, in the order you gave them, and shows what each step finds of the raw piece. |
| [Touch Program](../TOOLS.md#touch-program-make_touch_program) `make_touch_program` | Writes a short program with which the machine itself finds a hole, an edge or a corner with a switching ball, and sets the zero by it. |
| [Follow a Program](../TOOLS.md#follow-a-program-make_follow_program) `make_follow_program` | Reads a finished milling program back from its file and follows it: its way, the ends of the axes, and where tool or holder meet the table, a clamp or the raw piece. |

<!-- commands: end -->
