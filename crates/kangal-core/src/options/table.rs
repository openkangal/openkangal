// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pages of the Options window and the settings of the core
//! (docs/design/options.md). A workbench declares its own rows in its crate
//! and may use these pages or one of its own; the units are in
//! `units/settings.rs`.

use super::row::{Effect, Page, Row, RowKind, RowValue, Setter};
use super::{Background, Options, DEFAULT_SINGLE_BACKGROUND};
use crate::interface::theme;

const PROGRAM: &str = "op_program";
const WORKBENCHES: &str = "op_workbenches";

const fn page(key: &'static str, section: &'static str, order: u32) -> Page {
    Page {
        key,
        section,
        order,
    }
}

pub static GENERAL: Page = page("o_general", PROGRAM, 10);
pub static UNITS: Page = page("o_units", PROGRAM, 20);
pub static DISPLAY: Page = page("o_display", PROGRAM, 30);
/// Colours, the background and the lines of the view.
pub static APPEARANCE: Page = page("o_view_appearance", PROGRAM, 31);
pub static NAVIGATION: Page = page("o_navigation", PROGRAM, 40);
/// Ribbon, tree, tooltips, status line.
pub static INTERFACE: Page = page("o_interface", PROGRAM, 50);
pub static SELECTION: Page = page("o_selection", PROGRAM, 60);
pub static FILES: Page = page("o_files", PROGRAM, 70);
pub static SKETCHER: Page = page("o_sketcher", WORKBENCHES, 110);
pub static PART: Page = page("o_part", WORKBENCHES, 120);
pub static ASSEMBLY: Page = page("o_assembly", WORKBENCHES, 130);
pub static DRAWING: Page = page("o_drawing", WORKBENCHES, 140);
pub static ANALYSIS: Page = page("o_analysis", WORKBENCHES, 150);

const fn flag(on: bool) -> RowKind {
    RowKind::Flag(on)
}

const fn whole(default: i64, range: &std::ops::RangeInclusive<i64>) -> RowKind {
    RowKind::Whole {
        default,
        min: *range.start(),
        max: *range.end(),
    }
}

const fn choice(names: &'static [&'static str], labels: &'static [&'static str]) -> RowKind {
    RowKind::Choice {
        names,
        labels,
        default: 0,
    }
}

const fn choice_at(
    default: usize,
    names: &'static [&'static str],
    labels: &'static [&'static str],
) -> RowKind {
    RowKind::Choice {
        names,
        labels,
        default,
    }
}

/// How many steps Undo keeps.
pub static UNDO_STEPS: Row = Row::new(
    "o_undo_steps",
    "undo_steps",
    &GENERAL,
    "og_editing",
    whole(crate::doc::UNDO_LIMIT as i64, &(10..=1000)),
)
.advanced();

/// How many earlier versions of a file a save keeps beside it.
pub static BACKUPS: Row = Row::new(
    "o_backups",
    "backups",
    &FILES,
    "og_safety",
    whole(1, &(1..=20)),
)
.advanced()
.shown(|o| crate::platform::file_backup() && o.backup);

/// The least time between two writes of recovery data, seconds. One: a step
/// is written as soon as it is done.
pub static RECOVERY_INTERVAL: Row = Row::new(
    "o_recovery_interval",
    "recovery_interval",
    &FILES,
    "og_safety",
    whole(1, &(1..=60)),
)
.advanced()
.shown(|o| o.recovery);

/// Keep the computed geometry of parts, so that they open at once
/// (docs/design/kept-geometry.md).
pub static KEEP_GEOMETRY: Row = Row::new(
    "o_keep_geometry",
    "keep_geometry",
    &FILES,
    "og_opening_parts",
    flag(true),
)
.shown(|_| crate::platform::file_backup());

/// Keep it beside the saved parts too, so that it goes where they go.
pub static KEEP_BESIDE: Row = Row::new(
    "o_keep_beside",
    "keep_geometry_beside",
    &FILES,
    "og_opening_parts",
    flag(true),
)
.shown(|o| crate::platform::file_backup() && o.flag(&KEEP_GEOMETRY));

/// The room all kept geometry may take, megabytes.
pub static KEEP_GEOMETRY_ROOM: Row = Row::new(
    "o_keep_geometry_room",
    "keep_geometry_room",
    &FILES,
    "og_opening_parts",
    whole(4000, &(100..=200_000)),
)
.advanced()
.shown(|o| crate::platform::file_backup() && o.flag(&KEEP_GEOMETRY));

/// The folder the file dialogs start in; empty: the one used last.
pub static START_FOLDER: Row = Row::new(
    "o_start_folder",
    "start_folder",
    &FILES,
    "og_folders",
    RowKind::Text,
)
.set_by(Setter::PersonAtWindow)
.shown(|_| crate::platform::file_backup());

/// The folder of the user's own part files, rows of Standard Parts and
/// templates of Insert Template (docs/design/standard-parts.md section 8).
pub static OWN_PARTS_FOLDER: Row = Row::new(
    "o_own_parts_folder",
    "own_parts_folder",
    &FILES,
    "og_folders",
    RowKind::Text,
)
.set_by(Setter::PersonAtWindow)
.shown(|_| crate::platform::file_backup());

/// The folder of the user's or firm's own blocks of graphs
/// (docs/design/artisan-core.md §19); empty: that of the own parts.
pub static BLOCKS_FOLDER: Row = Row::new(
    "o_blocks_folder",
    "blocks_folder",
    &FILES,
    "og_folders",
    RowKind::Text,
)
.set_by(Setter::PersonAtWindow)
.shown(|_| crate::platform::file_backup());

/// A block of the library placed in a graph follows it: a change there is
/// said at the block.
pub static LINK_BLOCKS: Row = Row::new(
    "o_link_blocks",
    "link_blocks",
    &FILES,
    "og_folders",
    flag(false),
)
.advanced();
/// Surfaces of a STEP or IGES file come in exactly as the file has them
/// (docs/design/import.md, "Surfaces are not healed").
pub static IMPORT_EXACT: Row = Row::new(
    "o_import_exact",
    "import_exact",
    &FILES,
    "og_exchange",
    flag(false),
);

/// Skins of a STEP or IGES file that are no solid come in too.
pub static IMPORT_SURFACES: Row = Row::new(
    "o_import_surfaces",
    "import_surfaces",
    &FILES,
    "og_exchange",
    flag(true),
);

/// Curves and points of a STEP or IGES file come in too.
pub static IMPORT_CURVES: Row = Row::new(
    "o_import_curves",
    "import_curves",
    &FILES,
    "og_exchange",
    flag(true),
);

/// What the numbers of a STEP file that names no unit are in.
pub static IMPORT_UNIT: Row = Row::new(
    "o_import_unit",
    "import_unit",
    &FILES,
    "og_exchange",
    choice(
        &["mm", "m", "inch", "cm"],
        &["unit_mm", "unit_m", "unit_inch", "unit_cm"],
    ),
);

/// A new part gets a geometrical set of its own.
pub static NEW_PART_SET: Row = Row::new(
    "o_new_part_set",
    "new_part_set",
    &PART,
    "og_new_part",
    flag(false),
)
.effect(Effect::NewDocuments);

/// What a part takes from another component, edited in its product, follows
/// it from then on.
pub static KEEP_LINK: Row = Row::new(
    "o_keep_link",
    "keep_link",
    &ASSEMBLY,
    "og_in_context",
    flag(true),
);

/// Delete opens its window also when nothing depends on what is deleted.
pub static DELETE_ASK: Row = Row::new(
    "o_delete_ask",
    "delete_ask",
    &PART,
    "og_deleting",
    flag(true),
);

/// The Delete window starts with the children deleted too.
pub static DELETE_CHILDREN: Row = Row::new(
    "o_delete_children",
    "delete_children",
    &PART,
    "og_deleting",
    flag(true),
);

/// The elements of the mesh of a new analysis (registered by the crate of
/// the workbench; here because the workspace makes the document).
pub static ELEMENT_ORDER: Row = Row::new(
    "o_ana_order",
    "analysis_element_order",
    &ANALYSIS,
    "og_new_analysis",
    choice(
        &["parabolic", "linear"],
        crate::analysis::ElementOrder::KEYS,
    ),
)
.effect(Effect::NewDocuments);

/// The volume meshes go into the results file of an analysis too
/// (docs/design/analysis-results-kept.md, "After opening").
pub static KEEP_MESHES: Row = Row::new(
    "o_ana_keep_meshes",
    "analysis_keep_meshes",
    &ANALYSIS,
    "og_ana_saving",
    flag(true),
)
.shown(|_| crate::platform::file_backup());

/// The upper colour of a background of two colours.
pub static BACKGROUND_TOP: Row = Row::new(
    "o_background_top",
    "background_top",
    &APPEARANCE,
    "og_background",
    RowKind::Colour([90, 110, 150]),
)
.shown(|o| o.background == Background::Two);

/// The theme of the window. The interface holds and stores it; it stands
/// here too, beside the background it can follow.
pub static THEME: Row = Row::new(
    "o_theme",
    "theme",
    &APPEARANCE,
    "og_background",
    choice(theme::NAMES, theme::LABELS),
)
.over(theme::read, theme::write);

/// The rows under More are shown when a window opens for the first time.
pub static MORE_OPEN: Row = Row::new(
    "o_more_open",
    "more_open",
    &INTERFACE,
    "og_windows",
    flag(false),
);

/// The grid is drawn in a new session.
pub static GRID_DISPLAY: Row = Row::new(
    "o_grid_display",
    "grid_display",
    &SKETCHER,
    "og_grid",
    flag(true),
);

/// The drawing tools make the geometrical constraints they find.
pub static GEOMETRICAL: Row = Row::new(
    "o_geometrical",
    "geometrical_constraints",
    &SKETCHER,
    "og_constraints",
    flag(true),
);

/// A value typed while drawing becomes a dimension.
pub static DIMENSIONAL: Row = Row::new(
    "o_dimensional",
    "dimensional_constraints",
    &SKETCHER,
    "og_constraints",
    flag(true),
);

/// Opening a sketch turns the view square to it.
pub static SQUARE_VIEW: Row = Row::new(
    "o_square_view",
    "sketch_square_view",
    &SKETCHER,
    "og_opening",
    flag(true),
);

/// The settings of the core, page by page in the order they are shown.
pub static ROWS: &[Row] = &[
    Row::new(
        "o_language",
        "language",
        &GENERAL,
        "og_program",
        choice(&["en", "tr"], &["opt_lang_en", "opt_lang_tr"]),
    ),
    Row::new(
        "o_live_preview",
        "live_preview",
        &GENERAL,
        "og_editing",
        flag(true),
    ),
    UNDO_STEPS,
    Row::new(
        "o_log_level",
        "log_level",
        &GENERAL,
        "og_diagnosis",
        choice(
            &["warn", "info", "debug"],
            &["opt_log_warn", "opt_log_info", "opt_log_debug"],
        ),
    )
    .advanced(),
    Row::new(
        "o_view_mode",
        "view_mode",
        &DISPLAY,
        "og_view",
        choice_at(
            1,
            super::VIEW_MODE_NAMES,
            &[
                "view_shading",
                "view_shading_edges",
                "view_hidden_edges",
                "view_wireframe",
                "view_shading_material",
            ],
        ),
    ),
    Row::new(
        "o_projection",
        "perspective",
        &DISPLAY,
        "og_view",
        RowKind::Pair {
            labels: &["view_parallel", "view_perspective"],
            default: false,
        },
    ),
    THEME,
    Row::new(
        "o_background",
        "background",
        &APPEARANCE,
        "og_background",
        choice(
            &["gradient", "light", "single", "two"],
            &[
                "opt_bg_gradient",
                "opt_bg_light",
                "opt_bg_single",
                "opt_bg_two",
            ],
        ),
    ),
    Row::new(
        "o_background_color",
        "background_color",
        &APPEARANCE,
        "og_background",
        RowKind::Colour(DEFAULT_SINGLE_BACKGROUND),
    )
    .shown(|o| o.background.is_own()),
    BACKGROUND_TOP,
    Row::new(
        "o_origin",
        "origin_display",
        &DISPLAY,
        "og_view",
        choice(
            &["axis", "planes", "both"],
            &["opt_origin_axis", "opt_origin_planes", "opt_origin_both"],
        ),
    ),
    Row::new(
        "o_zebra_stripes",
        "zebra_stripes",
        &DISPLAY,
        "og_surface_views",
        whole(12, &Options::ZEBRA_STRIPES),
    )
    .advanced(),
    Row::new(
        "o_zebra_angle",
        "zebra_angle",
        &DISPLAY,
        "og_surface_views",
        whole(90, &Options::ZEBRA_ANGLE),
    )
    .advanced(),
    Row::new(
        "o_comb_scale",
        "comb_scale",
        &DISPLAY,
        "og_surface_views",
        whole(100, &Options::COMB_SCALE),
    )
    .advanced(),
    Row::new(
        "o_zoom_invert",
        "zoom_invert",
        &NAVIGATION,
        "og_mouse",
        flag(false),
    ),
    Row::new(
        "o_rotation_percent",
        "rotation_percent",
        &NAVIGATION,
        "og_mouse",
        whole(100, &Options::ROTATION),
    ),
    Row::new("o_recovery", "recovery", &FILES, "og_safety", flag(true)),
    RECOVERY_INTERVAL,
    // A browser build saves by download: there is no file to back up.
    Row::new("o_backup", "backup", &FILES, "og_safety", flag(true))
        .shown(|_| crate::platform::file_backup()),
    BACKUPS,
    KEEP_GEOMETRY,
    KEEP_BESIDE,
    KEEP_GEOMETRY_ROOM,
    START_FOLDER,
    OWN_PARTS_FOLDER,
    BLOCKS_FOLDER,
    LINK_BLOCKS,
    Row::new(
        "o_step_schema",
        "step_schema",
        &FILES,
        "og_exchange",
        choice(&["ap214", "ap242"], &["fmt_step", "fmt_step_ap242"]),
    ),
    IMPORT_SURFACES,
    IMPORT_CURVES,
    IMPORT_EXACT,
    IMPORT_UNIT,
    GRID_DISPLAY,
    Row::new(
        "o_grid_primary",
        "grid_primary",
        &SKETCHER,
        "og_grid",
        RowKind::Length {
            default: 100.0,
            min: *Options::GRID_PRIMARY.start(),
            max: *Options::GRID_PRIMARY.end(),
        },
    ),
    Row::new(
        "o_grid_graduations",
        "grid_graduations",
        &SKETCHER,
        "og_grid",
        RowKind::Whole {
            default: 10,
            min: *Options::GRADUATIONS.start() as i64,
            max: *Options::GRADUATIONS.end() as i64,
        },
    ),
    Row::new(
        "o_snap_to_point",
        "snap_to_point",
        &SKETCHER,
        "og_grid",
        flag(true),
    ),
    Row::new("o_snap_3d", "snap_3d", &SKETCHER, "og_grid", flag(false)),
    GEOMETRICAL,
    DIMENSIONAL,
    Row::new(
        "o_show_constraints",
        "show_constraints",
        &SKETCHER,
        "og_constraints",
        flag(true),
    ),
    SQUARE_VIEW,
    NEW_PART_SET,
    KEEP_LINK,
    DELETE_ASK,
    DELETE_CHILDREN,
    MORE_OPEN,
    Row::new(
        "o_update",
        "update",
        &PART,
        "og_update",
        choice(
            &["automatic", "manual"],
            &["opt_update_automatic", "opt_update_manual"],
        ),
    ),
];

/// Every setting the modules registered, by page and in their order.
pub fn all() -> Vec<&'static Row> {
    crate::registry::registry().settings().to_vec()
}

/// The setting of this key or stored name.
pub fn row(name: &str) -> Option<&'static Row> {
    let rows = crate::registry::registry().settings();
    rows.iter()
        .find(|r| r.key == name)
        .or_else(|| rows.iter().find(|r| r.stored == name))
        .copied()
}

/// A value as words: what the window shows, for lists and the agents.
pub fn value_text(o: &Options, row: &Row, value: &RowValue, lang: crate::i18n::Lang) -> String {
    use crate::i18n::tr;
    let label = |labels: &[&'static str], i: usize| {
        tr(lang, labels.get(i).copied().unwrap_or_default()).to_owned()
    };
    match (row.kind, value) {
        (RowKind::Pair { labels, .. }, RowValue::Flag(v)) => label(labels, usize::from(*v)),
        (RowKind::Choice { labels, .. }, RowValue::Choice(i)) => label(labels, *i),
        (_, RowValue::Flag(v)) => tr(lang, if *v { "opt_on" } else { "opt_off" }).to_owned(),
        (_, RowValue::Whole(v)) => v.to_string(),
        (RowKind::Angle { .. }, RowValue::Number(v)) => o
            .number_format()
            .text(crate::units::Quantity::Angle, v.to_radians()),
        (RowKind::Number { .. }, RowValue::Number(v)) => {
            o.number_format().number(crate::units::Quantity::Real, *v)
        }
        (_, RowValue::NoColour) => tr(lang, "opt_own_colour").to_owned(),
        (_, RowValue::Number(v)) => o.number_format().text(crate::units::Quantity::Length, *v),
        (_, RowValue::Colour(rgb)) => super::hex(*rgb),
        (_, RowValue::Text(t)) => t.clone(),
        (_, RowValue::Choice(i)) => i.to_string(),
    }
}

/// Does the search text find `row`? Every word must be in its label, its
/// help, its page, its group, one of its choices or its name in the
/// preferences, in the user's language or in English.
pub fn matches(row: &Row, query: &str, lang: crate::i18n::Lang) -> bool {
    use crate::i18n::{tr, Lang};
    let mut text = row.stored.replace('_', " ");
    let help = format!("{}_help", row.key);
    let labels: &[&str] = match row.kind {
        RowKind::Pair { labels, .. } => labels,
        RowKind::Choice { labels, .. } => labels,
        _ => &[],
    };
    for lang in [lang, Lang::En] {
        for key in [row.key, &help, row.page.key, row.group]
            .into_iter()
            .chain(labels.iter().copied())
        {
            text.push(' ');
            text.push_str(tr(lang, key));
        }
    }
    let text = text.to_lowercase();
    query
        .split_whitespace()
        .all(|w| text.contains(&w.to_lowercase()))
}

/// Settings that take effect later say so.
pub fn help_text(row: &Row, lang: crate::i18n::Lang) -> String {
    use crate::i18n::tr;
    let key = format!("{}_help", row.key);
    let mut text = match tr(lang, &key) {
        t if t == key => String::new(),
        t => t.to_owned(),
    };
    if let Some(note) = Effect::key(row.effect) {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(tr(lang, note));
    }
    text
}
