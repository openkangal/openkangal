// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: manufacturability (docs/design/manufacturability.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[
    OVERVIEW, MACHINING, PRINTING, SHEET, MOULDING, TUBE, SHOP, COST, COST_OVER,
];

const NOTES: &[&str] = &["docs/design/manufacturability.md"];

const CHECK_EVENTS: &str = "run; click (SelFilter::Body, or Direction for f_make_pull); set_field f_make_way / f_make_stuff / f_make_hold (Choice), f_make_hold_free (Slot; click SelFilter::Face), f_make_hold_longer (Bool), f_make_clampings (List: a row), f_make_ups / f_make_found (List: a row), f_make_length (Length) / f_make_angle (Angle) of the proposed change; press f_make_do makes it as one undo step, f_make_save; set_cell f_make_limits[Name, Value]; ok keeps the values / cancel";

const OVERVIEW: ToolHelp = ToolHelp {
    id: "make_check",
    summary: en("Puts every way of making the part side by side: what speaks against each, a rough time and a rough cost."),
    when: en("Before a process is chosen, and again after the part changed: to see which ways are open and what each would take."),
    steps: &[
        en("In the menu at the upper left open Manufacturing and choose Manufacturing Check. The body in work is taken; click another one to check that."),
        en("Read the table: a red sign says that something cannot be made this way, an orange one that it costs extra, the star is the cheapest way without a red finding, among those whose prices are all known."),
        en("Click a way. Below are its time and cost line by line, and every value of the shop they rest on."),
        en("Type your own values into the table: the estimate follows at once."),
        en("Open this check leads into the findings of the way you chose."),
    ],
    inputs: &[
        en("Pieces in a batch: setting up and moulds are spread over them, so this value decides between processes more than any other."),
    ],
    creates: en("Nothing in the part. OK keeps the values you typed for later parts. The tables can be saved for a spreadsheet."),
    shortcuts: NONE,
    tips: en("The estimate compares designs and processes; it is not an offer. No prices come with the program: one you have not given is named as missing, and the cost is then \"at least\" what is known. Threads and holes with a close tolerance cost their own time. A sheet metal row is there only for a body made with the sheet metal tools, a tube row only for a bent tube."),
    dev: Dev {
        code: "commands::overview (Overview)",
        files: &["crates/kangal-cmd-make/src/commands/overview.rs", "crates/kangal-make/src/cost/mod.rs"],
        events: "run; click (SelFilter::Body); set_field f_make_ways (List: a row); set_cell f_make_rests[Name, Value]; press f_make_open (goes on with the check of that process) / f_make_save; ok / cancel. The drawer: Workspace::start_check",
        data: "none; the preference make_shop",
        kernel: "kangal_make::{machining, printing, sheet, moulding, tube, cost}",
        tests: &[
            "crates/kangal-commands/tests/making/session_make_overview_tests.rs::every_way_stands_beside_the_others",
            "crates/kangal-make/src/tests/machining.rs::a_tilting_table_saves_clampings_and_the_estimate_names_its_values",
        ],
        notes: NOTES,
    },
};

const MACHINING: ToolHelp = ToolHelp {
    id: "make_machining",
    summary: en("Checks the part for milling, on three axes or with a tilting table, and for turning."),
    when: en("While a machined part is drawn: to find faces no tool reaches, corners no tool makes, and what makes it dear."),
    steps: &[
        en("Click Machining. The body in work is taken; click another one to check that."),
        en("Choose the machine under Made by. The numbered arrows show the clampings and the side the tool comes from."),
        en("Click a finding: its faces or edges are lit, and below stand the reason, the measured value and its limit."),
        en("Where a command can settle it, change the proposed value if you like and press Make this change. It is one undo step, and the part is checked again."),
        en("Under More are the values of the shop the check reads: type your own."),
    ],
    inputs: &[
        en("Material to cut: that of the body, or one you choose; it sets the thinnest wall, the speed of roughing and the price."),
        en("Turning and milling: what is round about one axis is turned, the rest is milled with driven tools."),
        en("Held by: not looked at, or a vice, clamps from above, screws through the holes of the part, a sucker plate, a chuck, or whatever of these holds it best. The clampings are then planned so that no jaw or clamp stands in the way of the tool, and the list says what holds the part in each. Click one to see the jaws or clamps as boxes. Faces that stay free are touched by nothing. The blank may be longer lets the vice hold a piece that is cut off later."),
    ],
    creates: en("Nothing by itself. Make this change adds an Edge Fillet or a Thickness, or changes the number of a fillet or hole that is there. The findings can be saved for a spreadsheet."),
    shortcuts: NONE,
    tips: en("Tools are taken as straight cylinders as long as the way in, until Shop Values has a table of end mills with their necks and holders; tools that cut backwards are not looked at. What holds the part is a box in this check: soft jaws and fixtures made for one part are not known. A thin wall that stands free is checked for giving way under the last cut, with the force and the tool of Shop Values. A hole is drilled along its axis from either open end. Faces are looked at in about 2500 spots; what is smaller can slip through. A long part with an even section, such as a tube or a beam, is taken as sawn from a bar: only its holes are checked and priced as work."),
    dev: Dev {
        code: "commands::check (Check with Process::Machining)",
        files: &[
            "crates/kangal-cmd-make/src/commands/check.rs",
            "crates/kangal-cmd-make/src/commands/check_hold.rs",
            "crates/kangal-cmd-make/src/commands/proposal.rs",
            "crates/kangal-make/src/machining/mod.rs",
            "crates/kangal-make/src/machining/holding.rs",
        ],
        events: CHECK_EVENTS,
        data: "FeatureKind::EdgeFillet / Thickness / Hole, by the proposed change",
        kernel: "kangal_make::machining over kangal_kernel::bvh::PickIndex",
        tests: &[
            "crates/kangal-commands/tests/making/session_make_check_tests.rs::a_sharp_pocket_is_rounded_by_a_click",
            "crates/kangal-commands/tests/making/session_make_check_tests.rs::a_block_in_the_vice_lists_its_clampings",
            "crates/kangal-make/src/tests/machining.rs::a_pocket_behind_a_wall_is_reached_by_no_tool",
        ],
        notes: NOTES,
    },
};

const PRINTING: ToolHelp = ToolHelp {
    id: "make_printing",
    summary: en("Checks the part for printing in layers: filament, resin or powder, and lists the ways up."),
    when: en("Before a part is sent to the printer: to stand it well, and to find overhangs, bridges, thin walls and shut rooms."),
    steps: &[
        en("Click 3D Printing and choose what is printed under Made by. The arrow shows which side is up."),
        en("The list Ways up has the quickest first, each with its height, the room for support and its time; a red sign says that it does not fit into the machine. Click one to check the part standing so."),
        en("Click a finding to see its place and what helps. Make this change turns the part, moves a wall out or changes a hole."),
        en("Under More are the values of the printer: its size, the flattest overhang, the thinnest wall and the rest."),
    ],
    inputs: &[
        en("Smallest way out: powder and resin leave through openings of this size; 0 when nothing is left inside, as with filament."),
    ],
    creates: en("Nothing by itself. The part is not turned in its document: the way up is only for the check."),
    shortcuts: NONE,
    tips: en("Shut rooms are found on a grid of about a million cubes. In a part so large that an opening is smaller than two cubes the finding has no sign: look yourself."),
    dev: Dev {
        code: "commands::check (Check with Process::Printing)",
        files: &["crates/kangal-cmd-make/src/commands/check.rs", "crates/kangal-make/src/printing/mod.rs"],
        events: CHECK_EVENTS,
        data: "FeatureKind::Thickness / Hole, by the proposed change",
        kernel: "kangal_make::printing, kangal_voxel::{distance, parts}",
        tests: &[
            "crates/kangal-commands/tests/making/session_make_check_tests.rs::a_table_is_printed_better_on_its_head",
            "crates/kangal-make/src/tests/printing.rs::powder_stays_in_a_void_and_behind_a_narrow_hole",
        ],
        notes: NOTES,
    },
};

const SHEET: ToolHelp = ToolHelp {
    id: "make_sheet",
    summary: en("Checks a sheet metal part for bending and cutting."),
    when: en("Before the flat pattern goes to the workshop: tight bends, holes too near to bends and edges, short flanges, missing reliefs, a flat pattern that lies on itself."),
    steps: &[
        en("Click Sheet Metal Check. The body must be made with the sheet metal tools, and shown folded."),
        en("Click a finding to see its place and what helps."),
        en("For a tight bend, Make this change sets the bend radius of the whole sheet."),
        en("Bends on the press lists the die opening and the force of every bend, the angle to bend to so that it springs back to its own, the order of the bends and the punch for each."),
    ],
    inputs: &[
        en("The limits are ratios to the thickness of the sheet; they are under More. The least bend radius is that of the material when it gives one; the result line says which holds."),
    ],
    creates: en("Nothing by itself. Make this change writes the bend radius into the Sheet Metal Parameters."),
    shortcuts: NONE,
    tips: en("Bends with a radius of their own keep it. Round holes of the Hole tool square through a wall are checked and priced like cutouts; what else was done to the folded sheet is named as not in the flat pattern. The direction of rolling is not looked at. The order is searched for sheets with up to 14 bends: a wall already bent up may not meet the punch, the beam above it or the die. Sheet that hangs below the die is not looked at."),
    dev: Dev {
        code: "commands::check (Check with Process::Sheet)",
        files: &[
            "crates/kangal-cmd-make/src/commands/check.rs",
            "crates/kangal-make/src/sheet.rs",
            "crates/kangal-make/src/sheet/bending.rs",
            "crates/kangal-make/src/sheet/press.rs",
        ],
        events: CHECK_EVENTS,
        data: "FeatureKind::SheetMetalParameters::bend_radius",
        kernel: "kangal_make::sheet over kangal_kernel::sheet::SheetPart",
        tests: &[
            "crates/kangal-commands/tests/making/session_make_check_tests.rs::a_body_without_sheet_metal_says_so",
            "crates/kangal-commands/tests/making/session_make_sheet_tests.rs::a_hole_of_the_hole_tool_beside_a_bend_is_found_and_priced",
            "crates/kangal-make/src/tests/sheet.rs::a_tight_bend_a_hole_beside_it_and_a_short_flange_are_found",
            "crates/kangal-make/src/tests/sheet.rs::the_second_leg_of_a_narrow_channel_meets_the_punch",
        ],
        notes: NOTES,
    },
};

const MOULDING: ToolHelp = ToolHelp {
    id: "make_moulding",
    summary: en("Checks the part for plastic moulding or die casting: draft, undercuts, parting line, even walls, heaps and ribs."),
    when: en("While a housing or a cast part is drawn, before a mould is asked for."),
    steps: &[
        en("Click Moulding and Casting and choose plastic or metal under Made by."),
        en("The direction with the least undercut is taken and shown by an arrow, the parting line in red. Click a line, an edge, an axis or a plane for another direction."),
        en("Click a finding to see its place and what helps. Make this change leans walls (Draft Angle), or moves a wall or a rib (Thickness)."),
        en("Turn on Wall thickness in colours to see it all over the part: red below the least wall, grey within, orange above the largest. The thinnest and the thickest place are marked."),
    ],
    inputs: &[en("Opening direction: empty takes the best one."), en("Read by: the largest ball inside suits castings and shows heaps under ribs; straight through suits even walls and tells the height on a rim. Least and largest wall start as those of the shop.")],
    creates: en("Nothing by itself. Make this change adds a Draft or a Thickness feature."),
    shortcuts: NONE,
    tips: en("The usual wall is the one half of the surface is thinner than. Undercuts beside each other are counted as one slide. Slides that would hit each other are not looked at."),
    dev: Dev {
        code: "commands::check (Check with Process::Moulding)",
        files: &["crates/kangal-cmd-make/src/commands/check.rs", "crates/kangal-make/src/moulding/mod.rs", "crates/kangal-cmd-make/src/commands/thickness_view.rs", "crates/kangal-make/src/thickness.rs"],
        events: CHECK_EVENTS,
        data: "FeatureKind::DraftAngle / Thickness, by the proposed change",
        kernel: "kangal_make::moulding",
        tests: &[
            "crates/kangal-commands/tests/making/session_make_check_tests.rs::the_walls_of_a_block_lean_after_a_click",
            "crates/kangal-make/src/tests/moulding.rs::a_hole_in_the_side_of_a_housing_is_an_undercut",
            "crates/kangal-commands/tests/making/session_make_check_tests.rs::the_thickness_of_a_part_is_shown_in_colours",
            "crates/kangal-make/src/tests/thickness.rs::a_box_has_two_colours_and_no_stripe_at_its_rim",
        ],
        notes: NOTES,
    },
};

const TUBE: ToolHelp = ToolHelp {
    id: "make_tube",
    summary: en("Reads a body as a bent tube, checks its bends, and gives the table for the bending machine."),
    when: en("When a pipe, a rail or a frame of tube is drawn or imported and is to be bent: for its points, pushes, turns and bends, and for what the shop cannot bend."),
    steps: &[
        en("Click Bent Tube. The body in work is taken; click another one to check that. It may come from Rib or from an imported file."),
        en("Read its size, its wall and its length before bending; the arrow shows the end it begins at. Begin at the other end turns it round."),
        en("Points and bends lists the start, every corner and the end, with the push, the turn and the bend of each. Save the bending table writes it for a spreadsheet."),
        en("Click a finding to see its place and what helps."),
        en("Under More type the bend radii your shop has dies for, the straight its clamp needs, and how much further it bends for springing back."),
    ],
    inputs: &[
        en("Dies: the radius is that of the middle line. While all of them are 0 the radii are not held against any."),
    ],
    creates: en("Nothing in the part. The table and the findings can be saved."),
    shortcuts: NONE,
    tips: en("The turn is counter-clockwise seen against the push; some machines count the other way. The wall outside a bend follows from the material keeping its volume; flattening, wrinkles and the choice of a mandrel are not looked at. Only round tubes of one diameter are read."),
    dev: Dev {
        code: "commands::check (Check with Process::Tube); commands::tube_table",
        files: &[
            "crates/kangal-cmd-make/src/commands/check.rs",
            "crates/kangal-cmd-make/src/commands/tube_table.rs",
            "crates/kangal-make/src/tube/read.rs",
            "crates/kangal-make/src/tube/table.rs",
            "crates/kangal-make/src/tube/check.rs",
        ],
        events: "run; click (SelFilter::Body); set_field f_make_tube_back (Bool), f_make_tube_table / f_make_found (List: a row); press f_make_tube_save / f_make_save; set_cell f_make_limits[Name, Value]; ok keeps the values / cancel",
        data: "none; the preference make_shop",
        kernel: "kangal_make::tube",
        tests: &[
            "crates/kangal-commands/tests/making/session_make_tube_tests.rs::a_tube_along_points_gives_them_back",
            "crates/kangal-make/src/tests/tube.rs::a_drawn_tube_is_read_with_its_wall_and_its_bend",
        ],
        notes: NOTES,
    },
};

const SHOP: ToolHelp = ToolHelp {
    id: "make_shop",
    summary: en("The values of your shop: what its machines can do and what they cost."),
    when: en("Once, before the checks are relied on, and whenever a machine or a price changes."),
    steps: &[
        en("Click Shop Values. Click a heading to open its values."),
        en("Type over a value. The last column says where the usual one comes from: a page that was read, or to be checked."),
        en("Prices stand empty until you give them. Beside the amount type what it is for (kg, m, m², piece, or a piece of stock such as 2000 x 1000 x 3 mm), who asked it, when, and in what money."),
        en("Add a material by its name when you have its own price: it goes before the one for light metal, steel or plastic."),
        en("Click a row to read the whole source, and to go back to the usual value."),
        en("Under Show choose a table: sheets in stock, measured bends, dies and punches of the press brake, dies of the tube bender, end mills, punches for stamps. Add a row and type into it, or read the rows from a spreadsheet (.csv)."),
        en("For a bend measured on a trial strip click its row, type its thickness, inside radius and angle, and under More the length of the strip and the sum of its legs; Put it into the row writes the deduction."),
        en("Save a shop file to give it to others; Open a shop file reads one."),
    ],
    inputs: &[
        en("Money of the estimates: the one the costs are given in. A price may be in another one; add that money and say what one of it is worth."),
        en("Measured bends: material, thickness, inside radius, the angle the sheet turned, and the length of the bend, the deduction or the K factor. Beyond 90 degrees say where the legs of a deduction were measured to. A closed hem is a row of radius 0 and 180 degrees with its length."),
        en("End mills: their steps from the tip up as length x diameter, such as 20 x 8; 25 x 7.5; 35 x 40 for cutting part, neck and holder. The machining check then sees which of them get where."),
        en("Punches for stamps: name, what it makes, width or diameter, length, height, angle of the side and both inner radii. Stamp offers them."),
        en("Punches of the press brake: how far the outline reaches to the front and to the back at each height over the tip, as height x reach from the tip up; a reach below zero lies behind the line of the tip, as in a swan-neck. The shortest piece is 0 for a punch that is one bar."),
        en("Spreadsheet: the first line names the columns, with units such as Thickness (mm) or Radius (in); the columns Length, Deduction and K say themselves how a bend is told. Several radii, sizes or steps stand in one cell with a semicolon or a slash between them. A line that is not understood is named and left out."),
    ],
    creates: en("A preference of yours, kept with OK. A shop file (.kshop) holds the values that are not the usual ones."),
    shortcuts: NONE,
    tips: en("Values marked to be checked are common practice, not measured in your shop. The date of a price is set to today when you type its amount."),
    dev: Dev {
        code: "commands::shop (ShopValues)",
        files: &[
            "crates/kangal-cmd-make/src/commands/shop.rs",
            "crates/kangal-cmd-make/src/commands/values.rs",
            "crates/kangal-cmd-make/src/commands/shop_tables.rs",
            "crates/kangal-cmd-make/src/commands/prices.rs",
            "crates/kangal-make/src/shop/tables.rs",
            "crates/kangal-make/src/shop/tables_csv.rs",
            "crates/kangal-make/src/shop/prices.rs",
            "crates/kangal-make/src/shop/table.rs",
        ],
        events: "run; set_field f_make_which (Choice) shows a table: set_cell f_make_rows[#0, #2], press f_make_row_add / f_make_row_remove / f_make_rows_read (the text of the spreadsheet goes into f_make_table_file) / f_make_strip_take, set_field f_make_strip_bends / f_make_strip_flat / f_make_strip_legs; with the values: set_field_text f_make_shop_name / f_make_currency / f_make_add_material / f_make_add_money; set_cell f_make_values[Name, Value], for a price also Unit, From, Date, Money; set_field f_make_values (Table: a row); press f_make_usual / f_make_forget / f_make_all_usual / f_make_shop_open / f_make_shop_save; the text of a file goes into f_make_shop_file; ok / cancel",
        data: "the preference make_shop",
        kernel: "",
        tests: &[
            "crates/kangal-commands/tests/making/session_make_overview_tests.rs::the_values_of_the_shop_are_kept_and_travel_as_a_file",
            "crates/kangal-make/src/tests/shop.rs::a_shop_keeps_what_it_changed_and_what_a_later_version_wrote",
            "crates/kangal-make/src/tests/shop_tables.rs::rows_of_a_spreadsheet_come_in_and_the_others_are_named",
            "crates/kangal-commands/tests/sheet_metal/session_sheet_shop_tests.rs::a_hem_pressed_shut_asks_for_its_length",
        ],
        notes: NOTES,
    },
};

const COST_NOTES: &[&str] = &["docs/design/cost.md", "docs/design/manufacturability.md"];

const COST: ToolHelp = ToolHelp {
    id: "make_cost",
    summary: en("What a body costs, roughly, kept in the part as a parameter that formulas, checks, graphs and part lists read."),
    when: en("When a design is to be judged by its cost too: to hold a limit, to look for the cheapest design, or to add up a product."),
    steps: &[
        en("Click Part Cost. The body in work is taken; click another one for that."),
        en("Choose how it is made, or Bought for a part you do not make."),
        en("Fill in the prices it asks for. Click one and name a parameter of the part to let that give the price or the count."),
        en("Press OK. The parameter Cost.1 is there and follows every change of the part."),
        en("Use it like any parameter: in a formula, in a Check such as `Cost.1` < 20, or in a design graph with the block Part Value."),
    ],
    inputs: &[
        en("Its parts as parameters too: material, work, setting up, mould and finishing beside the whole."),
        en("Counts in part lists: of several costs of one body, the one a product adds up."),
        en("Take the present values of the shop: the part keeps the prices it was given until you press this."),
    ],
    creates: en("A costing in the part with the prices it rests on, and one or six parameters, in one undo step."),
    shortcuts: NONE,
    tips: en("It is a rough estimate, no offer. A price that is missing is named; the cost is then not known, and a formula that reads it says so instead of taking it for 0. Nothing of the shape can follow from a cost, for the cost follows from the shape."),
    dev: Dev {
        code: "commands::part_cost (PartCost); commands::costing::work_out after every update",
        files: &[
            "crates/kangal-cmd-make/src/commands/part_cost.rs",
            "crates/kangal-cmd-make/src/commands/costing.rs",
            "crates/kangal-model/src/params/costing.rs",
        ],
        events: "run; click (SelFilter::Body); set_field f_make_costs (List: a row), f_make_cost_way (Choice), f_make_coated / f_make_counted / f_make_split (Bool), f_make_rests (Table: a row); set_field_text f_make_cost_name, f_make_link (the name of a parameter; empty: none); set_cell f_make_rests[Name, Value]; press f_make_cost_new / f_make_take / f_make_cost_delete; ok / cancel",
        data: "Parameters.costs (Costing), user parameters",
        kernel: "kangal_make::cost",
        tests: &[
            "crates/kangal-commands/tests/making/session_make_cost_tests.rs::the_cost_of_a_part_is_a_parameter_that_formulas_read",
            "crates/kangal-make/src/tests/cost.rs::a_milled_plate_costs_what_the_sum_by_hand_says",
        ],
        notes: COST_NOTES,
    },
};

const COST_OVER: ToolHelp = ToolHelp {
    id: "make_cost_over",
    summary: en("What a piece costs in every way it can be made, while one price or the count changes, and from where on which way is the cheapest."),
    when: en("When a price may change or the count is not settled: what if aluminium goes from 2 to 5, or a thousand pieces are wanted."),
    steps: &[
        en("Click Cost over Price or Count. The body in work is taken; click another one for that."),
        en("Choose what changes: the pieces in a batch, or a price one of the ways asks for."),
        en("Type from where to where."),
        en("Read which way is the cheapest from where on; below are the lines and the table."),
    ],
    inputs: &[
        en("The prices are those of Shop Values. A way that lacks one is left out and named."),
    ],
    creates: en("Nothing in the part. The table can be saved for a spreadsheet."),
    shortcuts: NONE,
    tips: en("Counts are whole: the number given is the first at which the other way is the cheaper. It is a rough estimate, no offer."),
    dev: Dev {
        code: "commands::cost_over (CostOver)",
        files: &[
            "crates/kangal-cmd-make/src/commands/cost_over.rs",
            "crates/kangal-make/src/cost/over.rs",
        ],
        events: "run; click (SelFilter::Body); set_field f_make_along (List: a row), f_make_from / f_make_to (Number); press f_make_save; ok / cancel",
        data: "none; the preference make_shop",
        kernel: "kangal_make::cost::over",
        tests: &[
            "crates/kangal-commands/tests/making/session_make_cost_tests.rs::the_cheapest_way_changes_with_the_count",
            "crates/kangal-make/src/tests/cost.rs::another_way_gets_cheaper_at_the_price_and_the_count_worked_out",
        ],
        notes: COST_NOTES,
    },
};
