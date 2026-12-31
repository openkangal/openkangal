// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands that write programs for a milling machine, their texts and
//! icons (docs/design/tool-paths.md): `(key, English, Turkish)`; English only
//! for now.

use crate::commands::{
    drill_program::DrillProgram, mill_program::MillProgram, path_list::PathList,
};
use crate::registry::icon::{Icon, Ink::*, Stroke};
use crate::registry::{Cmd, Group, Place, Registrar};
use crate::workbench::WorkbenchId::PartDesign;

const GROUP: &str = "tb_make_paths";

pub(super) fn register(r: &mut Registrar, tab: &'static str) {
    r.command(
        Cmd::new("make_drill_program")
            .on(PartDesign)
            .create(|_| Box::<DrillProgram>::default())
            .order(1523),
    );
    r.command(
        Cmd::new("make_mill_program")
            .on(PartDesign)
            .create(|_| Box::<MillProgram>::default())
            .order(1524),
    );
    r.command(
        Cmd::new("make_path_list")
            .on(PartDesign)
            .create(|_| Box::<PathList>::default())
            .order(1525),
    );
    r.group(Group {
        name: GROUP,
        place: Place::Ribbon(PartDesign, tab),
        order: 906,
        large: &[
            "make_drill_program",
            "make_mill_program",
            "make_form_program",
            "make_turning_program",
        ],
        small: &["make_path_list"],
    });
    r.item(GROUP, 10, "make_drill_program");
    r.item(GROUP, 20, "make_mill_program");
    super::form_program::register(r, GROUP);
    super::turning_program::register(r, GROUP);
    r.item(GROUP, 30, "make_path_list");
    super::follow_program::register(r, GROUP);
    super::joined_program::register(r, GROUP);
    super::touch_program::register(r, GROUP);
    r.help(crate::help::tool_paths::ENTRIES);
    r.icons(ICONS);
    r.strings(TEXT);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("tb_make_paths", "Tool Paths", ""),
    ("make_drill_program", "Drill Program", ""),
    ("make_mill_program", "Mill Program", ""),
    ("make_path_list", "Kept Tool Paths", ""),
    ("prompt_pal", "Choose a path to open it, or to change its place", ""),
    ("prompt_pal_none", "No tool path is kept with this part yet: Drill Program and Mill Program keep theirs", ""),
    ("f_pal_list", "Tool paths, in the order of the work", ""),
    ("f_pal_list_help", "Out of date: the part or its holes changed since the path was kept. Open it, look at it and press OK; then it is kept for the part as it is now.", ""),
    ("f_pal_open", "Open", ""),
    ("f_pal_earlier", "Earlier", ""),
    ("f_pal_later", "Later", ""),
    ("f_pal_away", "Take away", ""),
    ("pal_col_name", "Name", ""),
    ("pal_col_kind", "Made by", ""),
    ("pal_col_state", "State", ""),
    ("pal_same", "up to date", ""),
    ("pal_changed", "out of date: the part changed", ""),
    ("pal_no_face", "its face is gone", ""),
    ("err_pal_no_face", "The face this path was made on is gone: make a new one", ""),
    ("err_pal_unknown", "This version does not know how this path is made", ""),
    ("err_pal_lacks", "A value this path needs was not kept with it: make a new one", ""),
    ("f_tpa_keep", "Keep with the part", ""),
    ("f_tpa_keep_help", "OK and Write keep the face and these values under the name below. Kept Tool Paths lists them and tells when the part changed since.", ""),
    ("f_tpa_name", "Name of the path", ""),
    ("prompt_tpa_face", "Select the flat face that lies up on the machine", ""),
    ("f_tpa_face", "Face up", ""),
    ("f_tpa_face_help", "The part lies so that this face looks up. For a pocket it is the floor.", ""),
    ("f_tpa_zero", "Zero of the program", ""),
    ("f_tpa_zero_help", "X and Y as chosen, Z on the highest point of the part. X goes the way it does in a sketch on the face.", ""),
    ("tpa_corner", "Lower left corner of the part", ""),
    ("tpa_middle", "Middle of the part", ""),
    ("tpa_axes", "Origin of a sketch on the face", ""),
    ("f_tpa_speed", "Cutting speed, m/min", ""),
    ("f_tpa_speed_help", "Only a careful value to begin with. Take the one the maker of your tool tells for your material.", ""),
    ("f_tpa_said", "Path", ""),
    ("f_tpa_picture", "Seen from above", ""),
    ("f_tpa_write", "Write the program", ""),
    ("tpa_part", "Face", ""),
    ("tpa_cutting", "Cutting", ""),
    ("tpa_rapid", "Rapid", ""),
    ("tpa_air", "Not proved on a machine: run it in air first. Clamps, the holder of the tool and what is left of the raw piece are not looked at.", ""),
    ("tpa_hits", "The tool of {} goes {} into the part, first near X {}, Y {}", ""),
    ("f_tpa_travel", "Travel height above the top", ""),
    ("f_tpa_start", "Feed begins above", ""),
    ("f_tpa_start_help", "So far above the metal rapid ends and feed begins.", ""),
    ("f_tpa_most", "Most turns of the machine, 1/min", ""),
    ("f_tpa_rapid", "Rapid, mm/min", ""),
    ("f_tpa_rapid_help", "Of your machine, for the time only. The program does not use it.", ""),
    ("tpa_time", "At least {}: speeding up, corners and changes of tools are not counted", ""),
    ("f_tpa_coolant", "Coolant", ""),
    ("tpa_mist", "Mist", ""),
    ("tpa_flood", "Flood", ""),
    ("f_tpa_tool", "Number of the first tool", ""),
    ("f_tpa_g54", "Zero in the control", ""),
    ("tpa_g54", "G54", ""),
    ("tpa_g55", "G55", ""),
    ("tpa_g56", "G56", ""),
    ("tpa_g57", "G57", ""),
    ("tpa_g58", "G58", ""),
    ("tpa_g59", "G59", ""),
    ("f_tpa_lengths", "Tool length by G43", ""),
    ("f_tpa_lengths_help", "Off only when the control knows the length of each tool in another way.", ""),
    ("f_tpa_cycles", "Holes as cycles", ""),
    ("f_tpa_cycles_help", "Off: every hole in single moves, for a control without G81 to G85.", ""),
    ("f_tpa_returns", "The control knows G98 and G99", ""),
    ("f_tpa_returns_help", "Off: neither is written, and the control stays between holes where it is set to.", ""),
    ("f_tpa_inches", "In inches", ""),
    ("f_tpa_decimals", "Decimals", ""),
    ("f_tpa_decimals_help", "With three some arcs are refused by the control; the program is not written then.", ""),
    ("f_tpa_numbered", "Lines with numbers", ""),
    ("f_tpa_first", "Your lines at the beginning", ""),
    ("f_tpa_first_help", "Several are kept apart by |. The program is read back before it is saved, so only words this program knows are taken; the rest can stand in brackets.", ""),
    ("f_tpa_last", "Your lines at the end", ""),
    ("err_tpa_shape", "The size of this body cannot be measured", ""),
    ("err_tpa_number", "A size of the path is missing or not possible", ""),
    ("err_tpa_decimals", "An arc cannot be told exactly enough: take more decimals", ""),
    ("err_tpa_back", "Read back, the program is not the path that was meant. Nothing was saved; look at your own lines", ""),
    ("err_tpa_hits", "The tool would go into the part: nothing was saved", ""),
    ("tpa_not_told", "Not told", ""),
    ("tpa_steel_soft", "Steel, less than 0.55 % carbon", ""),
    ("tpa_steel_hard", "Steel, more carbon", ""),
    ("tpa_steel_low_alloy", "Low-alloy steel", ""),
    ("tpa_steel_tool", "Tool steel", ""),
    ("tpa_stainless", "Stainless steel", ""),
    ("tpa_iron_grey", "Grey iron", ""),
    ("tpa_aluminium", "Aluminium, nearly pure", ""),
    ("tpa_titanium", "Titanium", ""),
    ("f_dri_holes", "Holes", ""),
    ("f_dri_holes_help", "The Hole features that go straight down into the face. Click a row to leave it out or take it in again.", ""),
    ("dri_col_diameter", "Diameter", ""),
    ("dri_col_depth", "Depth", ""),
    ("dri_through", "through", ""),
    ("dri_col_top", "Top", ""),
    ("dri_col_thread", "Thread", ""),
    ("dri_bore", "Counterbore", ""),
    ("dri_sink", "Countersink", ""),
    ("dri_tap", "Tap", ""),
    ("f_dri_tops", "Counterbores and countersinks", ""),
    ("f_dri_tops_help", "After the drills, with a tool as wide as each top: a flat one for a counterbore, a cone of its angle for a countersink.", ""),
    ("f_dri_threads", "Threads", ""),
    ("f_dri_threads_help", "Last of all, with a tap of the size told in the Hole feature. It goes down by its pitch with every turn.", ""),
    ("f_dri_tapping", "Cutting speed of taps, m/min", ""),
    ("f_dri_steps", "Own Steps", ""),
    ("f_dri_steps_help", "Lists of steps for kinds of holes, for example  Bolts = M8: centre 4, drill, tap; 8-10 plain: centre 3, drill 5, drill.  A hole takes the first list that fits. Kinds: a diameter or a range in mm, M8, thread, plain, through, blind, counterbore, countersink, all; several words hold together. Steps: centre and its size, drill and its size for a narrower one, drill, ream, top, tap. Empty: a drill for each size, then the tops, then the taps.", ""),
    ("dri_col_steps", "Steps", ""),
    ("dri_centre", "Centre drill", ""),
    ("dri_reamer", "Reamer", ""),
    ("dri_steps_none", "{} holes fit no list of steps and are made the usual way", ""),
    ("err_dri_steps_text", "Own Steps: this cannot be read", ""),
    ("err_dri_steps_order", "Own Steps: a centre comes first, a reamer after a narrower drill, a tap after the drill, and one drill or ream makes the full width", ""),
    ("err_dri_steps_wide", "Own Steps: this is too wide for the hole", ""),
    ("err_dri_steps_top", "Own Steps: this hole has no wider top", ""),
    ("err_dri_steps_tap", "Own Steps: this hole has no thread that can be tapped", ""),
    ("dri_holder", "Tapping by G84: the tap needs a holder that gives way along its axis", ""),
    ("dri_untapped", "{} threads are left out: left-hand ones, and those told on the face and not in the Hole feature", ""),
    ("dri_conical", "{} tapered holes are not among them", ""),
    ("dri_tool", "Drill", ""),
    ("dri_file", "holes", ""),
    ("f_dri_cycle", "Way of drilling", ""),
    ("dri_drill", "In one go", ""),
    ("dri_dwell", "In one go, wait at the bottom", ""),
    ("dri_peck", "Out again and again for the chips", ""),
    ("dri_ream", "Out with feed", ""),
    ("f_dri_peck", "Out after, diameters", ""),
    ("f_dri_peck_help", "The drill comes out of the hole each time it has gone so many diameters deeper.", ""),
    ("f_dri_wait", "Wait, s", ""),
    ("f_dri_feed", "Feed a turn, % of the diameter", ""),
    ("f_dri_tip", "Angle of the tip", ""),
    ("f_dri_to", "Depth of a hole is told to", ""),
    ("f_dri_to_help", "To the full width: the tip goes deeper than the hole by its own height.", ""),
    ("dri_full", "Its full width", ""),
    ("dri_tip", "The tip of the drill", ""),
    ("f_dri_out", "Out below a hole that goes through", ""),
    ("f_dri_from", "Feed begins above", ""),
    ("f_dri_from_help", "From the hole itself saves time, but the metal above it must be gone already.", ""),
    ("dri_top", "The top of the part", ""),
    ("dri_hole", "Each hole", ""),
    ("dri_said", "{} holes, {} tools, {} from hole to hole", ""),
    ("dri_aslant", "{} holes go another way and are not among them", ""),
    ("err_dri_none", "No Hole feature goes straight down into this face", ""),
    ("f_mil_kind", "What is cut", ""),
    ("f_mil_kind_help", "The outline or the openings go through the whole part. A pocket is cleared from the top down to the face. Flat: straight ways over the whole box of the part take off the raw piece above the face, so say under More how high it stands.", ""),
    ("mil_outline", "Round the outline", ""),
    ("mil_openings", "Along the openings", ""),
    ("mil_pocket", "Pocket down to the face", ""),
    ("mil_both", "The openings, then the outline", ""),
    ("mil_flat", "The top, flat down to the face", ""),
    ("mil_tool", "Cutter", ""),
    ("mil_file", "milling", ""),
    ("f_mil_cutter", "Diameter of the cutter", ""),
    ("f_mil_teeth", "Teeth", ""),
    ("f_mil_feed", "Feed a tooth", ""),
    ("f_mil_deep", "Deeper each time, at most", ""),
    ("f_mil_side", "Between rings, % of the diameter", ""),
    ("f_mil_side_help", "The rings lie at this distance from each other. In corners and in the first ring the cutter meets more metal than between two rings: choose speed and depth for its full width.", ""),
    ("f_mil_out", "Below the part", ""),
    ("f_mil_extra", "Left at the walls", ""),
    ("f_mil_floor", "Left at the floor", ""),
    ("f_mil_raw", "Raw piece above the part", ""),
    ("f_mil_raw_help", "So much metal lies on the top of the part. The first cut begins there.", ""),
    ("f_mil_down", "Feed down, % of the feed", ""),
    ("f_mil_down_help", "Where the cutter goes straight down.", ""),
    ("f_mil_climb", "Climb milling", ""),
    ("f_mil_climb_help", "The wall is on the right of the cutter. Off: on its left.", ""),
    ("f_mil_metal", "Material, for the power", ""),
    ("f_mil_metal_help", "Roughly what the spindle needs with the cutter in the metal over its full width and a worn edge. Aluminium alloys need more than the pure metal told here.", ""),
    ("mil_said", "{} turns a minute, feed {} mm a minute", ""),
    ("mil_load", "At full width about {} kW and {} N m", ""),
    ("mil_open", "A side of the floor is open. The cutter stops at it: a strip stays there", ""),
    ("mil_step", "Strips would stay at the corners: at most {} % between rings", ""),
    ("f_mil_lead", "In and out by a quarter circle of", ""),
    ("f_mil_lead_help", "The cutter meets and leaves the wall along it, so that no mark stays. A smaller one is taken where it does not fit; 0 for none.", ""),
    ("f_mil_bridges", "Bridges for each outline", ""),
    ("f_mil_bridges_help", "They hold the piece until the end; cut them by hand. They are never higher than half the part.", ""),
    ("f_mil_bridge_wide", "Width of a bridge", ""),
    ("f_mil_bridge_high", "Height of a bridge", ""),
    ("f_mil_entry", "Down into the metal", ""),
    ("f_mil_entry_help", "Straight down is only for a cutter that cuts with its middle. The ramp follows the way itself; a helix without room becomes a ramp.", ""),
    ("mil_straight", "Straight", ""),
    ("mil_ramp", "On a ramp", ""),
    ("mil_helix", "On a helix", ""),
    ("f_mil_angle", "Angle down, at most", ""),
    ("f_mil_before", "Only what a cutter left of", ""),
    ("f_mil_before_help", "The diameter of a larger cutter that cleared the pocket before: only its corners are cut now. 0: the whole pocket.", ""),
    ("err_mil_rest", "The larger cutter left nothing for this one", ""),
    ("mil_removed", "{} of the raw piece are cut away", ""),
    ("mil_crash", "A rapid move goes {} deep through metal near X {}, Y {}", ""),
    ("mil_fewer", "{} outlines are too short for so many bridges and have fewer or none", ""),
    ("err_mil_none", "There is nothing of this kind at the face", ""),
    ("err_mil_flat", "There is nothing to cut above the face", ""),
    ("err_mil_border", "The border of the face cannot be followed", ""),
    ("err_mil_wide", "The cutter does not fit: take a smaller one", ""),
];

const ICONS: &[Icon] = &[
    ("make_drill_program", DRILL),
    ("make_mill_program", MILL),
    ("make_path_list", LIST),
];

/// Lines of a list, the first with a way beside it.
const LIST: &[Stroke] = &[
    Stroke::Line(
        Accent,
        &[(0.08, 0.32), (0.08, 0.14), (0.26, 0.14), (0.26, 0.32)],
    ),
    Stroke::Line(Plain, &[(0.4, 0.22), (0.94, 0.22)]),
    Stroke::Line(Plain, &[(0.08, 0.52), (0.94, 0.52)]),
    Stroke::Line(Plain, &[(0.08, 0.8), (0.94, 0.8)]),
];

/// A drill over a row of holes.
const DRILL: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[
            (0.4, 0.06),
            (0.6, 0.06),
            (0.6, 0.44),
            (0.5, 0.54),
            (0.4, 0.44),
        ],
    ),
    Stroke::Line(Accent, &[(0.4, 0.3), (0.6, 0.18)]),
    Stroke::Line(Accent, &[(0.4, 0.42), (0.6, 0.3)]),
    Stroke::Line(Plain, &[(0.06, 0.62), (0.4, 0.62), (0.4, 0.94)]),
    Stroke::Line(Plain, &[(0.94, 0.62), (0.6, 0.62), (0.6, 0.94)]),
    Stroke::Line(Plain, &[(0.06, 0.94), (0.94, 0.94)]),
];

/// Rings in a pocket.
const MILL: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.06, 0.14), (0.94, 0.14), (0.94, 0.86), (0.06, 0.86)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.2, 0.28), (0.8, 0.28), (0.8, 0.72), (0.2, 0.72)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.34, 0.42), (0.66, 0.42), (0.66, 0.58), (0.34, 0.58)],
    ),
];
