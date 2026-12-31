// SPDX-License-Identifier: AGPL-3.0-or-later
//! Filter of Lines and Network Tables: texts, icons and help
//! (docs/design/waves.md). `lines.rs` registers the commands.

use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::Registrar;

const PIECES: &str = "ana_line_filter";
const NETWORK: &str = "ana_network";

pub(super) fn register(r: &mut Registrar) {
    r.strings(PIECES_TEXT);
    r.strings(NETWORK_TEXT);
    r.help(HELP);
    r.icons(&[(PIECES, PIECES_ICON), (NETWORK, NETWORK_ICON)]);
}

/// A strip that gets wide and narrow in turn.
const PIECES_ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.04, 0.5), (0.14, 0.5)]),
    Stroke::Closed(
        Accent,
        &[(0.14, 0.26), (0.32, 0.26), (0.32, 0.74), (0.14, 0.74)],
    ),
    Stroke::Line(Plain, &[(0.32, 0.5), (0.5, 0.5)]),
    Stroke::Closed(
        Accent,
        &[(0.5, 0.26), (0.68, 0.26), (0.68, 0.74), (0.5, 0.74)],
    ),
    Stroke::Line(Plain, &[(0.68, 0.5), (0.96, 0.5)]),
];

/// A box with two ports: one wave in, one out.
const NETWORK_ICON: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.3, 0.24), (0.7, 0.24), (0.7, 0.76), (0.3, 0.76)]),
    Stroke::Arrow(Accent, (0.04, 0.4), (0.28, 0.4)),
    Stroke::Arrow(Accent, (0.28, 0.6), (0.04, 0.6)),
    Stroke::Arrow(Accent, (0.72, 0.4), (0.96, 0.4)),
];

const PIECES_TEXT: &[(&str, &str, &str)] = &[
    (PIECES, "Filter of Lines", ""),
    ("prompt_ana_line_filter", "Choose what it is made of and type what it shall do", ""),
    ("f_ana_pieces_kind", "Made of", ""),
    ("ana_pieces_stepped", "wide and narrow pieces in turn (low-pass)", ""),
    ("ana_pieces_coupled", "half waves beside each other (band)", ""),
    ("ana_pieces_resonators", "resonators that are coupled (band)", ""),
    ("ana_pieces_halves", "divider in two halves", ""),
    ("ana_pieces_square", "coupler of four arms", ""),
    ("ana_pieces_beside", "coupler of two strips beside each other", ""),
    ("f_ana_pieces_middle", "Middle", ""),
    ("f_ana_pieces_band", "Width of the band", ""),
    ("f_ana_pieces_low", "Lowest impedance that can be made", ""),
    ("f_ana_pieces_high", "Highest impedance that can be made", ""),
    ("f_ana_pieces_echo", "Comes back in the band, less by", ""),
    ("f_ana_pieces_zero", "Nothing goes through at (0: nowhere)", ""),
    ("f_ana_pieces_zero_2", "And at (0: nowhere)", ""),
    ("f_ana_pieces_handed", "Handed over, less by", ""),
    ("f_ana_pieces_results", "Pieces", ""),
    ("f_ana_pieces_chart", "Over the frequency", ""),
    ("f_ana_pieces_mind", "Mind", ""),
    (
        "ana_pieces_none",
        "There is none: look at the band (up to a fifth of the middle for half waves), at impedances on both sides of the resistance, and at frequencies without passage, which lie outside the band and are fewer than the resonators",
        "",
    ),
    ("ana_pieces_short", "All pieces are shorter than an eighth of a wave", ""),
    (
        "ana_pieces_long",
        "Some pieces are longer than an eighth of a wave: they are no real coils and capacitors any more, and the curve falls less than the response says. Impedances further apart help",
        "",
    ),
    ("ana_pieces_pair", "pair", ""),
    (
        "ana_pieces_coupled_mind",
        "They pass again at three times the middle. On a board both kinds of wave run unequally fast, which lets some through at twice the middle",
        "",
    ),
    (
        "ana_pieces_resonators_mind",
        "Resonators without loss; with a sign, a coupling of the other kind: electric in the place of magnetic",
        "",
    ),
    ("ana_pieces_halves_mind", "Both ends are kept apart by the resistance between them", ""),
    ("ana_pieces_square_mind", "Both halves are a quarter turn apart; good over about a tenth of the middle", ""),
    ("ana_pieces_beside_mind", "What is handed over comes out at the end beside the source, a quarter turn ahead", ""),
    ("ana_pieces_tuned", "tuned to", ""),
    ("ana_pieces_handing", "coupling, part of the frequency", ""),
    ("ana_pieces_outer", "outer quality", ""),
    ("ana_pieces_past", "past all resonators", ""),
    ("ana_pieces_quarters", "Two quarter waves", ""),
    ("ana_pieces_between_ends", "Resistance between the ends", ""),
    ("ana_pieces_along", "Two arms along", ""),
    ("ana_pieces_cross", "Two arms across", ""),
    ("ana_pieces_half", "To one end", ""),
    ("ana_pieces_ends", "From end to end", ""),
    ("ana_pieces_on", "Goes on", ""),
    ("ana_pieces_over", "Handed over", ""),
    ("ana_pieces_nothing", "To the end that gets nothing", ""),
    ("ana_col_pieces_piece", "Piece", ""),
    ("ana_col_pieces_impedance", "Impedance", ""),
    ("ana_col_pieces_angle", "Angle at the edge", ""),
    ("ana_col_pieces_length", "Length in air", ""),
    ("ana_col_pieces_alike", "Both alike", ""),
    ("ana_col_pieces_against", "Against each other", ""),
    ("ana_col_pieces_between", "Between", ""),
    ("ana_col_pieces_coupling", "Coupling", ""),
    ("ana_col_pieces_meaning", "It is", ""),
];

const NETWORK_TEXT: &[(&str, &str, &str)] = &[
    (NETWORK, "Network Tables", ""),
    ("prompt_ana_network", "Open a file of scattering parameters and say what to do with it", ""),
    ("f_ana_network_do", "Do", ""),
    ("ana_network_as_it_is", "take it as it is", ""),
    ("ana_network_refer", "refer it to another resistance", ""),
    ("ana_network_chain", "put them one behind the other", ""),
    ("ana_network_take_out", "take out what stands before and behind", ""),
    ("ana_network_close", "close a port", ""),
    ("ana_network_loop", "join two of its ports", ""),
    ("ana_network_join", "join it to the second", ""),
    ("ana_network_mend", "hold it to what goes in", ""),
    ("f_ana_network_first", "Open the first file...", ""),
    ("f_ana_network_second", "Open the second file (what stands before)...", ""),
    ("f_ana_network_third", "Open the third file (what stands behind)...", ""),
    ("f_ana_network_loaded", "Files", ""),
    ("f_ana_network_refer", "Resistance", ""),
    ("f_ana_network_port", "Port", ""),
    ("f_ana_network_other_port", "And port", ""),
    ("f_ana_network_end", "Closed by (0: a short)", ""),
    ("f_ana_network_shown", "Show", ""),
    ("ana_network_levels", "all parameters", ""),
    ("ana_network_along", "the impedance along the line", ""),
    ("ana_network_ends", "gain, best ends and how to match", ""),
    ("ana_network_trust", "whether it can be a real part", ""),
    ("f_ana_network_from_port", "Seen from port", ""),
    ("f_ana_network_permittivity", "Permittivity the wave sees", ""),
    ("f_ana_network_at", "At", ""),
    ("f_ana_network_band", "Over a band of", ""),
    ("f_ana_network_results", "Values", ""),
    ("f_ana_network_chart", "Over the frequency", ""),
    ("f_ana_network_note", "Note", ""),
    ("f_ana_network_save", "Save the ports as a file...", ""),
    ("f_ana_network_save_values", "Save the values as a table...", ""),
    ("err_ana_network_file", "This is no table of scattering parameters with rising frequencies and one resistance", ""),
    ("ana_network_no_file", "Open a file first", ""),
    ("ana_network_second_missing", "Open the second file, too", ""),
    ("ana_network_not_two", "This is for tables of two ports", ""),
    ("ana_network_no_port", "There is no such port, or none would be left", ""),
    ("ana_network_no_common", "The tables have no frequency in common, or nothing goes through one of them", ""),
    ("ana_network_no_refer", "Type a resistance above 0", ""),
    ("ana_network_rings", "Closed like this it rings without end at one of the frequencies", ""),
    (
        "ana_network_hides",
        "What stands before or behind hides the part at some frequency: errors of the files count a thousand times and more there",
        "",
    ),
    ("ana_network_no_along", "This needs three frequencies or more, a port that is there and a permittivity of at least 1", ""),
    ("ana_network_no_ends", "This needs a port that is there and a frequency inside the table", ""),
    ("ana_network_outside", "The table has no such frequency", ""),
    ("ana_network_looks_like", "Port {}, the others closed, looks like", ""),
    ("ana_network_place", "Place", ""),
    ("ana_network_at_place", "{} at {}", ""),
    ("ana_network_highest", "Highest", ""),
    ("ana_network_lowest", "Lowest", ""),
    ("ana_network_melts", "Two changes melt into one below", ""),
    (
        "ana_network_behind_first",
        "behind the first strong change the values are off by what it took from the step",
        "",
    ),
    ("ana_network_mu", "mu (above 1: steady with any ends)", ""),
    ("ana_network_k", "K", ""),
    ("ana_network_load_circle", "Loads at which it can swing by itself: rim", ""),
    ("ana_network_source_circle", "Sources at which it can: rim", ""),
    ("ana_network_circle", "middle {}, radius {}", ""),
    ("ana_network_gain", "Most gain", ""),
    ("ana_network_no_end", "no end: it can swing by itself", ""),
    ("ana_network_best_source", "Best source throws back", ""),
    ("ana_network_best_load", "Best load throws back", ""),
    ("ana_network_seen", "The port looks like", ""),
    ("ana_network_match", "Match", ""),
    ("ana_network_no_match", "no two parts do it", ""),
    ("ana_network_way", "Match, way {}, from the source on", ""),
    ("ana_network_limit", "Over the band no net without loss is better than", ""),
    ("ana_network_energy", "Energy", ""),
    ("ana_network_sends_more", "{} % of what goes in comes out at {}: no part without a source does that", ""),
    ("ana_network_sends_less", "never more comes out than goes in", ""),
    ("ana_network_two_way", "There and back", ""),
    ("ana_network_both_ways", "the same both ways", ""),
    ("ana_network_one_way", "differs by up to {}: it amplifies, or holds magnets", ""),
    ("ana_network_in_time", "In time", ""),
    ("ana_network_after_cause", "{} poles meet it to {} %: it answers after the cause", ""),
    (
        "ana_network_before_cause",
        "{} poles miss it by {} %: it answers before the cause, is noisy, or is long for so few poles",
        "",
    ),
    ("ana_network_not_tried", "not tried: more than four ports, or fewer than eight frequencies", ""),
    ("ana_network_between", "Between and beyond the frequencies", ""),
    ("ana_network_model_more", "the poles send out {} % of what goes in at {}: mend it before a run in time", ""),
    ("ana_network_model_far", "the poles send out more than goes in at very high frequencies: mend it before a run in time", ""),
    ("ana_network_model_less", "never more comes out than goes in", ""),
    ("ana_col_network_file", "File", ""),
    ("ana_col_network_ports", "Ports", ""),
    ("ana_col_network_range", "GHz", ""),
    ("ana_col_network_points", "Points", ""),
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: PIECES,
        summary: en("Finds the pieces of line, or the couplings of resonators, that make a filter, a divider or a coupler, and computes what they do."),
        when: en("Above some hundred MHz, where lines take the place of coils and capacitors, and before a filter of cavities is drawn."),
        steps: &[
            en("Choose what it is made of and type the edge or the middle and the band."),
            en("Read impedances and lengths, or the couplings; the chart is computed with them."),
            en("Get the widths for the impedances from the Line Calculator, and check the drawn part with a Wave Ports study."),
        ],
        inputs: &[
            en("Wide and narrow pieces: the impedances that can be made, from the widest and the narrowest strip. The further apart, the better the filter."),
            en("Half waves beside each other: every pair is a quarter of a wave long; both impedances belong to one strip, both alike and against each other."),
            en("Resonators: how much comes back in the band, and up to two frequencies at which nothing goes through. These need a coupling past two resonators or more."),
            en("Length in air: on a board divide it by the root of the effective permittivity."),
        ],
        creates: en("Nothing in the document; Save as a table writes a file."),
        shortcuts: NONE,
        tips: en("What the open ends and the steps of real strips add is not in it: shorten the ends by about a third of the board's thickness, and trust the field study more. For resonators the coupling as a part of the frequency is what two of them split by when they are tried alone."),
        dev: dev("commands::lines::pieces::FilterOfLines -> kangal_waves::filters::{on_lines, coupling}", &["crates/kangal-cmd-analysis/src/commands/lines/pieces.rs", "crates/kangal-waves/src/filters/on_lines.rs", "crates/kangal-waves/src/filters/coupling.rs"], "none"),
    },
    ToolHelp {
        id: NETWORK,
        summary: en("Works with files of scattering parameters, computed or measured: another reference, one behind the other, fixtures taken out, ports closed and joined, and what they say of the part."),
        when: en("To free a measured part of its cables, to see where along a line something is wrong, to match an amplifier or an antenna, or before a table goes into another program."),
        steps: &[
            en("Open the first file (.s1p, .s2p and so on; a Wave Ports study writes them)."),
            en("Choose what to do, and open the second and the third file where it asks for them."),
            en("Choose what to show, and save the new table if you need it."),
        ],
        inputs: &[
            en("Take out: the first file is the whole, the second what stands before the part, from outside to inside; the third what stands behind it, from inside to outside. Without a third the second is taken the other way round."),
            en("Tables with other frequencies are put on those of the coarser one, in the range they share."),
            en("Along the line: the wave goes with the root of the permittivity it sees; the finer the place, the higher the last frequency has to be."),
            en("Hold it to what goes in: samples that send out more are mended one by one, for pictures and other programs that refuse them."),
            en("Best ends: what source and load should throw back, size and angle, and two parts that make them from the resistance of the table."),
        ],
        creates: en("Nothing in the document; both Save buttons write files."),
        shortcuts: NONE,
        tips: en("References are resistances: tables with a complex or a different one at each port are not read. Mended samples no longer belong to one part in time."),
        dev: dev("commands::lines::network::NetworkTables -> kangal_waves::networks", &["crates/kangal-cmd-analysis/src/commands/lines/network.rs", "crates/kangal-cmd-analysis/src/commands/lines/network/told.rs", "crates/kangal-waves/src/networks/mod.rs"], "none"),
    },
];
