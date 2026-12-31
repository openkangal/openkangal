<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Forming, moulding and printing computed

Deep drawing, blank size, filling of moulds, warping of printed parts.

**Begin.** As strength: new_analysis and a study of the map; blank, punch and die, the gate of the mould or the build plate take the place of loads.

**Tools.** `tool_sets {"on": "analysis"}` lists those that are not in the first set.

**Limits.**

- Tools of a drawing are rigid.
- Dies, screws, threads and blown sheets are by formula: swelling behind a die and melts that remember their stretching are left out.
- Filling is for thin walls; runners and the direction of fibres are left out.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Analysis › STUDIES**

- `ana_case_printing`: Adds a case that builds a part layer by layer on a plate and cuts it off: how it warps, which stresses stay in it, where it gets too hot, where the blade may hit it or it may crack, and what it takes in time and money
- `ana_case_forming`: Adds a case that presses a flat sheet into its shape between a punch, a die and a blank holder, trims it and takes it out of the tools
- `ana_case_blank`: Adds a case that lays a formed sheet flat in one step: the outline of the blank it takes, and roughly how thin it gets
- `ana_case_moulding`: Adds a case that presses a molten plastic into the mould of the part: when it is where, which pressure and clamping force it takes, where fronts meet, where air is caught, what stays empty, and how the part shrinks, sinks and warps when it is cold
- `ana_case_gate_search`: Adds a case that finds the place of a gate from which a plastic part fills with the least pressure
- `ana_case_melting`: Adds a case that works out by formula how wide and deep a beam melts, how a layer cools by radiation, how two metals bow as they cool, or how a part of powder shrinks and sags in the oven
- `ana_case_dies`: Adds a case that says by formula what pressure a melt or paste needs in a die, how outlets share it, what a screw carries and how hard a drawn thread pulls
- `ana_case_blown_sheet`: Adds a case that says by formula how thin a hot sheet gets in a cone or a trough, or what pressure a balloon of rubber takes

**Analysis › PRINTING**

- `ana_printing_kept`: Says which faces stay on the plate when the part is cut off
- `ana_printing_fits`: Says which faces must come out right when the part is bent against its warping
- `ana_printing_supports`: Says which bodies are supports that were drawn: they are built with the parts they touch and leave with the plate
- `ana_test_strip`: Finds how much a layer shrinks on your own printer, from a strip you printed, cut free and measured

**Analysis › SHEET FORMING**

- `ana_forming_blank`: Says which body is the flat sheet
- `ana_forming_punch`: Says which faces push the sheet
- `ana_forming_die`: Says which faces the sheet is drawn over or into
- `ana_forming_holder`: Says which faces press the rim of the sheet against the die
- `ana_forming_mirror`: Says where the sheet was cut to compute only a part of it
- `ana_forming_bead`: Brakes the sheet along a line on its way into the die, as a bead in the blank holder does
- `ana_forming_cut`: Cuts the sheet along a closed line after a press

**Analysis › BLANK ESTIMATE**

- `ana_formed_faces`: Says which faces are the formed sheet

**Analysis › MOULDING**

- `ana_mould_gate`: Says where the melt comes into the mould
- `ana_mould_runner`: Says which bodies are runners: they lead the melt to the parts and fall off afterwards

**Analysis › GATE SEARCH**

- `ana_gate_faces`: Says on which faces the gate may be that Gate Search looks for

**Analysis › PLASTICS BY FORMULA**

- `ana_die_outlets`: Lists the channels that lead from one room of a die to the outside
- `ana_measured_flow`: Takes a flow curve from a rheometer: shear stress over the shear rate

**Analysis › DESIGN AND CHECKS**

- `ana_against_warp`: Puts the printed part into its document bent the other way, so that it warps into the wanted shape; or in the shape it must have before its loads

## Then

[Manufacturing check](manufacture.md), [Sheet metal](sheet_metal.md). More: [the chapter of the guide](../analysis.md).
