// SPDX-License-Identifier: AGPL-3.0-or-later
//! Line Calculator, Filter Design, Radio Link, Filter of Lines and Network Tables
//! (docs/design/waves.md, "Lines and filters", "Links", "Tables of networks"):
//! commands, texts, icons and help. Those of the last two are in `lines_more.rs`.

use crate::commands::lines::filter::FilterDesign;
use crate::commands::lines::line::LineCalculator;
use crate::commands::lines::link::RadioLink;
use crate::commands::lines::network::NetworkTables;
use crate::commands::lines::pieces::FilterOfLines;
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

const LINE: &str = "ana_line";
const FILTER: &str = "ana_filter";
const LINK: &str = "ana_radio_link";
const PIECES: &str = "ana_line_filter";
const NETWORK: &str = "ana_network";
/// The group of the studies with ports.
const GROUP: &str = "tb_ana_wave_ports";

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(LINE)
            .on(ANA)
            .create(|_| Box::new(LineCalculator::default())),
    );
    r.command(
        Cmd::new(FILTER)
            .on(ANA)
            .create(|_| Box::new(FilterDesign::default())),
    );
    r.command(
        Cmd::new(LINK)
            .on(ANA)
            .create(|_| Box::new(RadioLink::default())),
    );
    r.command(
        Cmd::new(PIECES)
            .on(ANA)
            .create(|_| Box::new(FilterOfLines::default())),
    );
    r.command(
        Cmd::new(NETWORK)
            .on(ANA)
            .create(|_| Box::new(NetworkTables::default())),
    );
    r.item(GROUP, 90, LINE);
    r.item(GROUP, 100, FILTER);
    r.item(GROUP, 110, PIECES);
    r.item(GROUP, 120, NETWORK);
    r.item(GROUP, 130, LINK);
    super::lines_more::register(r);
    r.strings(TEXT);
    r.help(HELP);
    r.icons(&[(LINE, LINE_ICON), (FILTER, FILTER_ICON), (LINK, LINK_ICON)]);
}

/// A strip on a board over a plane.
const LINE_ICON: &[Stroke] = &[
    Stroke::Line(Accent, &[(0.32, 0.36), (0.68, 0.36)]),
    Stroke::Closed(
        Plain,
        &[(0.08, 0.42), (0.92, 0.42), (0.92, 0.68), (0.08, 0.68)],
    ),
    Stroke::Line(Accent, &[(0.08, 0.76), (0.92, 0.76)]),
];

/// What a filter lets through over the frequency.
const FILTER_ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.1), (0.1, 0.9), (0.92, 0.9)]),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.26),
            (0.44, 0.26),
            (0.56, 0.34),
            (0.68, 0.56),
            (0.84, 0.86),
        ],
    ),
];

/// Two masts, and the wave from one to the other.
const LINK_ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.4), (0.14, 0.9)]),
    Stroke::Line(Plain, &[(0.86, 0.6), (0.86, 0.9)]),
    Stroke::Line(Plain, &[(0.05, 0.9), (0.95, 0.9)]),
    Stroke::Line(Accent, &[(0.14, 0.36), (0.86, 0.56)]),
    Stroke::Line(Accent, &[(0.3, 0.26), (0.38, 0.42), (0.3, 0.56)]),
    Stroke::Line(Accent, &[(0.5, 0.26), (0.58, 0.48), (0.5, 0.68)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    (LINK, "Radio Link", ""),
    ("prompt_ana_radio_link", "Say where the wave goes and how far, and with which power and antennas", ""),
    ("f_ana_link_kind", "The wave goes", ""),
    ("ana_link_free", "through empty space", ""),
    ("ana_link_ground", "over flat ground", ""),
    ("ana_link_town", "over a town or open land", ""),
    ("ana_link_inside", "inside a building", ""),
    ("f_ana_link_around", "Around", ""),
    ("ana_link_small_town", "a small town", ""),
    ("ana_link_large_town", "a large town", ""),
    ("ana_link_suburb", "a suburb", ""),
    ("ana_link_open", "open land", ""),
    ("f_ana_link_frequency", "Frequency", ""),
    ("f_ana_link_way", "Way", ""),
    ("f_ana_link_power", "Power into the antenna", ""),
    ("f_ana_link_gain_out", "Gain of the antenna that sends, dBi", ""),
    ("f_ana_link_gain_in", "Gain of the antenna that receives, dBi", ""),
    ("f_ana_link_needs", "The receiver needs, dB over 1 mW", ""),
    ("f_ana_link_station", "Height of the station", ""),
    ("f_ana_link_other", "Height of the other antenna", ""),
    ("f_ana_link_grows", "Loss for ten times the way", ""),
    ("f_ana_link_floors", "Loss in floors between", ""),
    ("f_ana_link_results", "Values", ""),
    ("f_ana_link_chart", "What arrives over the way", ""),
    ("f_ana_link_note", "Note", ""),
    ("f_ana_link_source", "Formulas", ""),
    ("f_ana_link_save", "Save as a table", ""),
    ("ana_link_none", "No law for this: the way has to be longer than a wave, inside a building at least 1 m, and power and heights more than 0", ""),
    ("ana_link_none_town", "This law holds for 0.15 to 1.5 GHz, 1 to 10 km, a station 30 to 200 m high and the other antenna 1 to 10 m", ""),
    ("ana_link_loss", "Lost on the way", ""),
    ("ana_link_arrives", "Arrives, dB over 1 mW", ""),
    ("ana_link_spare", "More than needed by", ""),
    ("ana_link_field", "Field there, V/m, effective", ""),
    ("ana_link_bend", "Falls faster from", ""),
    ("ana_link_free_source", "Friis 1946: nothing in the way and nothing near it", ""),
    ("ana_link_ground_source", "The straight wave and the one thrown back by the ground, which loses nothing there", ""),
    ("ana_link_town_source", "Hata 1980: a mean over many towns; single places differ by 6 to 10 dB, and hills are not in it", ""),
    ("ana_link_inside_source", "ITU-R P.1238-10: a mean; single places differ by about 10 dB", ""),
    (LINE, "Line Calculator", ""),
    ("prompt_ana_line", "Choose the kind of line and type its sizes", ""),
    ("f_ana_line_kind", "Line", ""),
    ("ana_line_coax", "coaxial", ""),
    ("ana_line_microstrip", "strip on a board (microstrip)", ""),
    ("ana_line_stripline", "strip between two planes (stripline)", ""),
    ("ana_line_two_wires", "two round wires", ""),
    ("ana_line_wire_over", "a round wire over a plane", ""),
    ("ana_line_coplanar", "strip with ground beside it (coplanar)", ""),
    ("ana_line_coplanar_metal", "the same with metal below the board", ""),
    ("ana_line_pair_board", "two strips on a board", ""),
    ("ana_line_pair_planes", "two strips between two planes", ""),
    ("f_ana_line_wire", "Diameter of a wire", ""),
    ("f_ana_line_apart", "Between the middles of the wires", ""),
    ("f_ana_line_above", "Middle of the wire above the plane", ""),
    ("f_ana_line_slot", "Slot beside the strip", ""),
    ("f_ana_line_gap", "Gap between the strips", ""),
    ("f_ana_line_wanted_alike", "Wanted: both alike", ""),
    ("f_ana_line_wanted_against", "Wanted: against each other", ""),
    ("f_ana_line_inner", "Inner diameter", ""),
    ("f_ana_line_outer", "Diameter inside the outer conductor", ""),
    ("f_ana_line_width", "Width of the strip", ""),
    ("f_ana_line_height", "Thickness of the board", ""),
    ("f_ana_line_distance", "Distance of the planes", ""),
    ("f_ana_line_thickness", "Thickness of the strip", ""),
    ("f_ana_line_permittivity", "Permittivity", ""),
    ("f_ana_line_loss_tangent", "Loss tangent", ""),
    ("f_ana_line_resistivity", "Resistivity, ohm mm\u{b2}/m", ""),
    ("f_ana_line_frequency", "Frequency", ""),
    ("f_ana_line_wanted", "Wanted impedance", ""),
    ("f_ana_line_find", "Set the size for it", ""),
    ("f_ana_line_results", "Values", ""),
    ("f_ana_line_chart", "Impedance over the size", ""),
    ("f_ana_line_note", "Note", ""),
    ("f_ana_line_source", "Formulas", ""),
    ("f_ana_line_save", "Save as a table", ""),
    ("ana_line_none", "With these sizes there is no such line", ""),
    (
        "ana_line_no_pair",
        "Outside of what the formulas are for: on a board a width and a gap of 0.1 to 10 times its thickness, permittivity up to 18",
        "",
    ),
    (
        "err_ana_line_wanted",
        "No size between 0.01 and 100 times the distance has this impedance",
        "",
    ),
    (
        "err_ana_line_wanted_pair",
        "No such pair: both alike must be the larger impedance, and the sizes must stay where the formulas hold",
        "",
    ),
    ("ana_line_differential", "Between the two strips (differential)", ""),
    ("ana_line_common", "Both together against ground (common)", ""),
    ("ana_line_alike", "One strip, both alike (even)", ""),
    ("ana_line_against", "One strip, against each other (odd)", ""),
    ("ana_line_alike_effective", "Effective permittivity, alike", ""),
    ("ana_line_against_effective", "Effective permittivity, against", ""),
    ("ana_line_handed", "A quarter wave hands over", ""),
    ("ana_line_mind", "Mind", ""),
    (
        "ana_line_is_microstrip",
        "the metal below is nearer than the ground beside: it is rather a strip on a board",
        "",
    ),
    ("ana_line_impedance", "Impedance", ""),
    ("ana_line_effective", "Effective permittivity", ""),
    ("ana_line_wave", "Wave length", ""),
    ("ana_line_quarter", "A quarter of it", ""),
    ("ana_line_in_metal", "Lost in metal", ""),
    ("ana_line_in_insulator", "Lost in the insulator", ""),
    ("ana_line_capacitance", "Capacitance", ""),
    ("ana_line_inductance", "Inductance", ""),
    ("ana_line_second", "A second kind of wave from about", ""),
    ("ana_col_line_what", "What", ""),
    ("ana_col_line_value", "Value", ""),
    (
        "ana_line_coax_source",
        "Exact for smooth, round conductors; losses as in Pozar, Microwave Engineering",
        "",
    ),
    (
        "ana_line_microstrip_source",
        "Hammerstad and Jensen 1980, Kirschning and Jansen 1982; the loss in metal is rough for narrow strips",
        "",
    ),
    (
        "ana_line_stripline_source",
        "Cohn 1954 for a thin strip, Wheeler 1978 for a thick one",
        "",
    ),
    (
        "ana_line_wires_source",
        "Exact for smooth, round wires in an even insulator",
        "",
    ),
    (
        "ana_line_coplanar_source",
        "Ghione and Naldi 1984, without thickness, at low frequency; the loss in metal is not in them",
        "",
    ),
    (
        "ana_line_coplanar_metal_source",
        "Ghione and Naldi 1984, for the wave between the strip and all metal around; the loss in metal is not in them",
        "",
    ),
    (
        "ana_line_pair_board_source",
        "Kirschning and Jansen 1984, without thickness, at low frequency; within about 0.5 %",
        "",
    ),
    (
        "ana_line_pair_planes_source",
        "Cohn 1955, exact for strips without thickness",
        "",
    ),
    (FILTER, "Filter Design", ""),
    ("prompt_ana_filter", "Say what goes through and what is held back", ""),
    ("f_ana_filter_response", "Response", ""),
    ("ana_filter_flat", "as flat as can be (Butterworth)", ""),
    ("ana_filter_ripple", "with ripple (Chebyshev)", ""),
    ("ana_filter_steep", "steepest, ripple below and above (elliptic)", ""),
    ("ana_filter_flat_stop", "flat below, ripple above (Chebyshev II)", ""),
    ("ana_filter_delay", "even delay (Bessel)", ""),
    ("f_ana_filter_off", "Parts are off by up to, %", ""),
    ("f_ana_filter_lose", "Lose at most at the edge", ""),
    ("f_ana_filter_yield", "Of many", ""),
    (
        "ana_filter_counted",
        "{} % (\u{b1} {}) of such circuits hold both limits; {} matters most: {} dB for 1 %",
        "",
    ),
    ("f_ana_filter_ripple", "Ripple", ""),
    ("f_ana_filter_pass", "Goes through", ""),
    ("ana_filter_below", "what lies below a frequency", ""),
    ("ana_filter_above", "what lies above a frequency", ""),
    ("ana_filter_between", "what lies between two", ""),
    ("ana_filter_outside", "what does not lie between two", ""),
    ("f_ana_filter_edge", "Edge", ""),
    ("f_ana_filter_from", "Lower edge", ""),
    ("f_ana_filter_to", "Upper edge", ""),
    ("f_ana_filter_order", "Order", ""),
    ("f_ana_filter_stop", "At this frequency", ""),
    ("f_ana_filter_held", "Hold back at least", ""),
    ("f_ana_filter_take_order", "Take the least order for it", ""),
    ("f_ana_filter_resistance", "Resistance of the source", ""),
    ("f_ana_filter_first", "First element", ""),
    ("ana_filter_first_across", "across the line", ""),
    ("ana_filter_first_along", "in the line", ""),
    ("f_ana_filter_coils", "Quality of the coils (0: perfect)", ""),
    ("f_ana_filter_capacitors", "Quality of the capacitors (0: perfect)", ""),
    ("f_ana_filter_series", "Values", ""),
    ("ana_filter_exact", "exact", ""),
    ("ana_filter_e12", "nearest of series E12", ""),
    ("ana_filter_e24", "nearest of series E24", ""),
    ("ana_filter_e96", "nearest of series E96", ""),
    ("f_ana_filter_elements", "Elements", ""),
    ("f_ana_filter_chart", "The circuit of these elements", ""),
    ("f_ana_filter_said", "There", ""),
    ("f_ana_filter_note", "Note", ""),
    ("f_ana_filter_save", "Save as a table", ""),
    ("ana_filter_none", "There is no such filter: look at the edges, the ripple (up to 10 dB) and the resistance. With ripple above the edge the order is odd, 3 to 9, and not every one can be made of real parts: try another order or hold back more. With even delay the order goes to 10", ""),
    ("ana_filter_holds", "the circuit holds back {}", ""),
    ("ana_filter_least", "order {} is enough by the formula", ""),
    ("ana_filter_no_order", "no order there is enough, or it lies where waves go through", ""),
    ("ana_filter_through", "Goes through", ""),
    ("ana_filter_back", "Comes back", ""),
    ("ana_filter_across", "across", ""),
    ("ana_filter_along", "in the line", ""),
    ("ana_filter_coil", "coil", ""),
    ("ana_filter_capacitor", "capacitor", ""),
    ("ana_filter_in_series", "both in series", ""),
    ("ana_filter_side_by_side", "both side by side", ""),
    ("ana_filter_source", "Source", ""),
    ("ana_filter_load", "Load", ""),
    ("ana_col_filter_place", "Place", ""),
    ("ana_col_filter_element", "Element", ""),
    ("ana_col_filter_coil", "Coil", ""),
    ("ana_col_filter_capacitor", "Capacitor", ""),
    ("ana_col_filter_frequency", "Frequency", ""),
    ("ana_col_filter_level", "Level", ""),
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: LINE,
        summary: en("Works out impedance, speed and loss of coaxial lines, strips, wires and pairs of strips, and the size for an impedance."),
        when: en("Before a board or a cable is drawn, and to hold a computed Conductor Matrix or Wave Port against a formula."),
        steps: &[
            en("Choose the line and type its sizes and its material."),
            en("Or type the wanted impedance and click Set the size for it."),
            en("Read the values; the chart shows how the impedance follows the width."),
        ],
        inputs: &[
            en("Sizes: of a coaxial line both diameters; else the width and thickness of the strip and the thickness of the board, or the distance of both planes. Of wires their diameter and distance."),
            en("Two strips: the impedance of one strip while both swing alike and while they swing against each other. A source between them sees twice the second; both together see half the first."),
            en("Permittivity and loss tangent of the insulator."),
            en("Resistivity of the metal: 0.0172 ohm mm2/m for copper."),
            en("Frequency: it sets the losses, the wave length and, of a strip on a board, the effective permittivity."),
        ],
        creates: en("Nothing in the document; Save as a table writes a file."),
        shortcuts: NONE,
        tips: en("The formulas are for smooth metal and no housing. Above the second kind of wave a coaxial line is not a good line any more."),
        dev: dev("commands::lines::line::LineCalculator -> kangal_waves::lines", &["crates/kangal-cmd-analysis/src/commands/lines/line.rs", "crates/kangal-waves/src/lines/mod.rs"], "none"),
    },
    ToolHelp {
        id: FILTER,
        summary: en("Finds the coils and capacitors of a filter, and computes the circuit made of them."),
        when: en("To let some frequencies through and hold others back between a source and a load."),
        steps: &[
            en("Choose the response and what goes through, and type the edges."),
            en("Type what has to be held back at which frequency, and click Take the least order for it."),
            en("Read the elements in turn from the source to the load; the chart shows what the circuit does."),
        ],
        inputs: &[
            en("Response: as flat as can be, 3 dB down at the edge; or with a ripple up to the edge and a steeper fall after it. Steepest: with coils and capacitors side by side that let nothing through at some frequencies; it holds back at least what is asked for from close above the edge on. Even delay: a pulse keeps its form, but the fall is slow."),
            en("Order: the number of elements, for a band the number of pairs."),
            en("First element: across the line or in it; both do the same with other values."),
            en("Quality of coils and capacitors: what swings in them over what they lose. Coils often have 30 to 200."),
            en("Parts are off by: many circuits with parts evenly spread so far are computed, and those counted that lose no more than wanted at the edge and hold back enough. 0 leaves it out."),
            en("Values: exact, or the nearest that parts are sold in; the chart is computed with them."),
        ],
        creates: en("Nothing in the document; Save as a table writes the elements to a file."),
        shortcuts: NONE,
        tips: en("With ripple and an even order the load is not the resistance of the source: the table says which it is. Above some hundred MHz the wires of real parts count too, which the circuit does not know."),
        dev: dev("commands::lines::filter::FilterDesign -> kangal_waves::filters", &["crates/kangal-cmd-analysis/src/commands/lines/filter.rs", "crates/kangal-waves/src/filters/mod.rs"], "none"),
    },
    ToolHelp {
        id: LINK,
        summary: en("Works out how much of a radio wave arrives over a way, and how far a link reaches."),
        when: en("Before an antenna is drawn, to know the gain and the power it needs."),
        steps: &[
            en("Choose where the wave goes: through empty space, over flat ground, over a town, or inside a building."),
            en("Type the frequency, the way, the power and both gains."),
            en("Read what arrives and how much more it is than the receiver needs. The chart shows it for a tenth to ten times the way."),
        ],
        inputs: &[
            en("Gains, dBi: 2.15 of a half-wave dipole; an Antenna study gives that of yours as realised gain."),
            en("The receiver needs: from its data sheet, in dB over 1 mW."),
            en("Heights over the ground, for the ways over ground and town. The station is the high one."),
            en("Loss for ten times the way, inside a building: 20 dB in empty space, about 28 in homes and 30 in offices at 2.4 GHz."),
            en("Loss in floors between: about 14 dB for one floor of an office at 2.4 GHz, 16 at 5.2 GHz."),
        ],
        creates: en("Nothing in the document; Save as a table writes a file."),
        shortcuts: NONE,
        tips: en("Towns and buildings are means over many places: keep 10 dB or more to spare. Over flat ground the loss grows twice as fast from the way the table names on; higher antennas move it out."),
        dev: dev("commands::lines::link::RadioLink -> kangal_waves::links", &["crates/kangal-cmd-analysis/src/commands/lines/link.rs", "crates/kangal-waves/src/links.rs"], "none"),
    },
];
