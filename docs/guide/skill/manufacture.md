<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Manufacturing check

Can it be milled, printed, bent or moulded, how long and for how much.

**Begin.** With the part in front and a material given: make_check compares all ways; the single checks name the faces; make_nest lays flat parts on sheets of stock, make_bend_table says how to bend them, make_sheet_files writes a cut file for each; mould_halves makes the cavity and the core; make_drill_program, make_mill_program and, over curved faces, make_form_program write a program for a milling machine, make_turning_program one for a lathe, to be run in air first, and make_path_list tells which of those kept with the part are out of date and make_joined_program writes several of them as one program; make_touch_program lets the machine find a hole, an edge or a corner itself; make_follow_program reads a finished milling program back from its file and tells where tool or holder meet table, clamps or raw piece; make_way_up, make_supports and make_plate get a part ready for a printer; mould_holes drills the water and the ejector pins of a mould, make_mould_numbers gives their sizes.

**Limits.**

- Times and costs are rough and rest on the shop values (make_shop).

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › CHECK**

- `make_check`: Puts every way of making the part side by side: what speaks against each, a rough time and a rough cost
- `make_machining`: Checks the part for milling, on three axes or with a tilting table, and for turning
- `make_printing`: Checks the part for printing in layers: filament, resin or powder, and lists the ways up
- `make_sheet`: Checks a sheet metal part for bending and cutting
- `make_moulding`: Checks the part for plastic moulding or die casting: draft, undercuts, parting line, even walls, heaps and ribs
- `make_tube`: Reads a body as a bent tube, checks its bends, and gives the table for the bending machine
- `make_mould_numbers`: Works out three things about a mould from typed values: how evenly a row of cooling holes cools a wall, the force and the pins that push a part off its core, and the radii of runner branches that fill alike

**Part Design › MOULDS**

- `mould_halves`: Makes the cavity and the core of a mould around a body, larger by the shrinkage
- `mould_holes`: Drills a mould along straight lines for its cooling water, makes the holes of its ejector pins, or the pins themselves with heads cut to the face they push; it measures the walls that are left and says where they are too thin

**Part Design › STOCK**

- `make_nest`: Lays the flat patterns of the part's sheet metal bodies on stock sheets and writes a cut file for each sheet
- `make_bend_table`: Lists the bends of a sheet metal body in the order they are made, with what the press needs, and looks for an order that can be made
- `make_sheet_files`: Writes a cut file for each sheet metal piece, with how many of it are needed and a list
- `make_saw_list`: Lists the bars and plates of the frames in the part with count, length and angles, and lays the bars on the lengths they are sold in

**Part Design › PRINTING**

- `make_way_up`: Looks for the best way up in the printer: directions all round the part, weighed by support, height, steps on the skin and hanging area
- `make_supports`: Makes supports below what hangs, as a body of its own that touches the part with thin necks only
- `make_plate`: Lays bodies of the part with their supports on the plate of the printer, as many of each as asked, on as few plates as they need, and writes a file for each plate

**Part Design › COST**

- `make_cost`: What a body costs, roughly, kept in the part as a parameter that formulas, checks, graphs and part lists read
- `make_cost_over`: What a piece costs in every way it can be made, while one price or the count changes, and from where on which way is the cheapest

**Part Design › SHOP**

- `make_shop`: The values of your shop: what its machines can do and what they cost

**Part Design › Tool Paths**

- `make_drill_program`: Writes a program that drills the Hole features of a face, a drill for each diameter, then its counterbores, countersinks and threads, on a short way from hole to hole
- `make_mill_program`: Writes a program that mills round the outline of a flat face, along its openings, clears a pocket down to it, or cuts the top flat
- `make_form_program`: Writes a program that mills a part of any form from above with three axes: rough by layers, then finished by lines or by height
- `make_turning_program`: Writes a program that turns the outside of a round part from a bar: front, rough, finish, grooves, thread, parting off
- `make_path_list`: Lists the tool paths kept with the part, in the order of the work, and tells which are out of date
- `make_joined_program`: Writes one program of several tool paths kept with the part, in the order you gave them, and shows what each step finds of the raw piece
- `make_touch_program`: Writes a short program with which the machine itself finds a hole, an edge or a corner with a switching ball, and sets the zero by it
- `make_follow_program`: Reads a finished milling program back from its file and follows it: its way, the ends of the axes, and where tool or holder meet the table, a clamp or the raw piece

## Recipe: How can it be made

```jsonl
open_file {"path":"flange.kpart"}
run_command {"command":"make_check"}
cancel {}
run_command {"command":"make_machining"}
cancel {}
```

The first reply has a row for each process, with its findings, time and cost. The second lists the findings for machining, each
with the measured value and the limit. Costs stay empty until you enter your shop's prices in `make_shop`.

## Then

[Draw a part](part.md), [Sheet metal](sheet_metal.md), [Drawing](drawing.md), [Files and exchange](files.md). More: [the chapter of the guide](../manufacturing.md).
