// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the Sketcher's CREATE group (the profile tools) and
//! the options of Profile.

use super::{en, t, Dev, Text, ToolHelp, NONE, STICKY};

const TOOLS: &str = "crates/kangal-cmd-sketch/src/commands/sketch_tools.rs";
const SHAPES: &str = "crates/kangal-cmd-sketch/src/commands/sketch_shapes.rs";
const PROFILE: &str = "crates/kangal-cmd-sketch/src/commands/profile.rs";
const VALUE_BAR: &str = "crates/kangal-app/src/value_bar.rs";
const TOOL_SETTINGS: &str = "crates/kangal-app/src/tool_settings.rs";
const ARCS_NOTE: &str = "docs/design/sketch-arcs.md";

const POINT_EVENTS: &str =
    "run / run_sticky; point(p, tol) for clicks (snapped by Session::snap_target); \
                            hover; set_live(key, value) for typed values; cancel";

/// Shared wording: snapping and auto-constraints.
const SNAP: Text = en(
    "A click near an existing point snaps to it and adds a coincidence; a click on a line, circle or arc snaps onto it and puts the new point on that curve; a click near a corner or edge of the solid only places the point there (no projection, no constraint); elsewhere it snaps to the grid when Snap to Point is on. Every automatic constraint is checked by the solver first and left out when it would be redundant or conflicting, or when it says nothing (a curve on a curve). Values can be typed in the tool's window instead of clicking: a typed value stays locked while the mouse moves, and a typed size becomes a dimension that wins over the automatic constraints. Typed values stay locked until Enter or Esc: Tab, Shift+Tab or a click on another field locks the typed value and moves on without placing the point (from the last field Tab goes round to the first); Enter places the point from the locked values (also from a field nothing was typed in); Esc cancels. When the locked values contradict each other the newest wins and the older ones let go, so every field shows the point that will be made. After a point is placed the first field has the keyboard with its value selected: typing replaces it.",
);

/// Shared wording: the shortcuts of a tool whose family members are modes
/// (`workbench::mode_families`).
const MODE_STICKY: Text = t(
    "Double-click the button: the tool starts again after each shape until Esc or another command. Esc ends it. Typing a number goes into the first value field. While it runs, its settings window (top right of the view) shows the family's modes: click one, or press M to go to the next, and the tool goes on in that mode; the family's button keeps the mode used last.",
    "",
);

/// Shared wording: the element role.
const ROLE: Text = t(
    "The elements get the role chosen in SKETCH PALETTE (Standard or Construction); only the Axis tool makes an axis.",
    "Elemanlar SKETCH PALETİ'nde seçilen rolü alır (Standart veya Yardımcı).",
);

const fn shape_dev(code: &'static str, data: &'static str, tests: &'static [&'static str]) -> Dev {
    Dev {
        code,
        files: &[SHAPES, TOOLS, VALUE_BAR],
        events: POINT_EVENTS,
        data,
        kernel: "",
        tests,
        notes: &[ARCS_NOTE],
    }
}

const OPTION_DEV: Dev = Dev {
    code: "profile::Profile::settings / set_setting (Command: the profile_segment row); \
           Session::tool_settings, set_field, cycle_mode; Session::run(option id) sets the same row",
    files: &[PROFILE, "crates/kangal-core/src/session/tool_settings.rs", "crates/kangal-cmd-sketch/src/modules/sketch_create.rs", TOOL_SETTINGS],
    events: "set_field(profile_segment, Choice) or run(option id) while Profile runs; checked; tool_settings",
    data: "Profile's Mode (not saved; the next segment only)",
    kernel: "",
    tests: &[
        "crates/kangal-commands/tests/sketch/session_profile_drag_tests.rs::commands_without_drags_ignore_them_and_options_do_not_end_profile",
        "crates/kangal-commands/tests/sketch/session_tool_settings_tests.rs::profile_segments_are_the_type_row_of_its_settings_window",
        "crates/kangal-app/src/app_profile_options_tests.rs::profile_options_in_the_settings_window_change_the_next_segment_and_keep_profile",
    ],
    notes: &[ARCS_NOTE, "docs/design/tool-library.md", "docs/design/tool-settings.md"],
};

const OPTION_STEPS: &[Text] = &[
    t(
        "While Profile runs, click the option in Profile's settings window at the top right of the view (or in the SKETCH PALETTE menu), or press M for the next one. Profile keeps running.",
        "",
    ),
    t(
        "The next click (or clicks) draw that kind of segment from the end of the chain.",
        "Sonraki tıklama (veya tıklamalar) zincirin ucundan o tür parçayı çizer.",
    ),
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "profile",
        summary: t(
            "Draws a chain of lines and arcs in one go, each segment starting where the last one ended.",
            "Her parçası bir öncekinin bittiği yerden başlayan bir çizgi ve yay zincirini tek seferde çizer.",
        ),
        when: t(
            "For outlines: a slot, an L shape, any closed profile for a Pad.",
            "Dış çizgiler için: bir kanal, bir L şekli, Pad için herhangi bir kapalı profil.",
        ),
        steps: &[
            t("Click Profile, then click the start point.", "Profil'e tıklayın, sonra başlangıç noktasına tıklayın."),
            t(
                "Click the next points: each click adds a line from the end of the chain.",
                "Sonraki noktalara tıklayın: her tıklama zincirin ucundan bir çizgi ekler.",
            ),
            t(
                "For a tangent arc, press the mouse button on the last point and drag: the arc leaves tangent to the last segment and its end follows the cursor; release the button at the arc's end. The next segment is a line again.",
                "Teğet yay için fare düğmesine son noktada basıp sürükleyin: yay son parçaya teğet çıkar ve ucu imleci izler; düğmeyi yayın bitişinde bırakın. Sonraki parça yine çizgidir.",
            ),
            t(
                "Or choose Tangent Arc or Three Point Arc in Profile's settings window (top right of the view; M goes to the next) before the next click; after the arc Profile returns to Line.",
                "",
            ),
            t(
                "Click the first point to close the profile (this ends the command), or double-click to end it open; Esc also ends it, keeping what was drawn.",
                "Profili kapatmak için ilk noktaya tıklayın (bu komutu bitirir) veya açık bitirmek için çift tıklayın; Esc de bitirir, çizileni korur.",
            ),
        ],
        inputs: &[
            t(
                "Segment (settings window and SKETCH PALETTE menu): Line, Tangent Arc, Three Point Arc.",
                "",
            ),
            t(
                "Value fields: H and V of the next point; for a line also Length and Angle (a typed length or angle becomes a dimension).",
                "Değer alanları: sonraki noktanın H ve V'si; çizgi için ayrıca Uzunluk ve Açı (yazılan uzunluk veya açı ölçü olur).",
            ),
            en("More > Type a chain: many segments as one line of text, then Draw it. Entries parted by semicolons: 10 20 (to the point H 10, V 20), @5 0 (a step along H and V), 40<90 (40 long at 90 degrees from H), 40<<30 (40 long, turned by 30 degrees from the segment before), ~ before one of these for a tangent arc to that place, c to close. Example: 0 0; 60<0; 30<90; ~@-20 20; c. Lengths and angles become dimensions; units and formulas may be used."),
        ],
        creates: t(
            "Lines and arcs; a coincidence at every joint, a tangency at every smooth joint: a tangent arc and the segment before it, a line clicked along the end direction of the arc before it (it is put onto that direction), a three point arc leaving along the segment before it, and the closing joint when the last segment arrives along the first one's direction and either is an arc; Horizontal / Vertical for lines drawn nearly level within the snapping distance on screen (SmartPick; typed coordinates only when they line up exactly), the closing segment and segments ending on a snapped point included when they come out exactly level; otherwise Perpendicular or Parallel for a line drawn nearly square to or along the line before it (or, for the first segment, a line at its first point), under the same rule, with the symbol shown beside the cursor first; coincidences with snapped points and curves (the H and V axes too), typed points included. The whole chain is one undo step.",
            "Çizgiler ve yaylar; her eklemde çakışıklık, her yumuşak eklemde teğetlik: teğet yay ile önceki parça, önceki yayın bitiş yönünde tıklanan çizgi (o yöne oturtulur), önceki parçanın yönünde çıkan üç noktalı yay ve kapanış eklemi; ekranda yakalama mesafesi içinde neredeyse düz çizilen çizgilere Yatay / Dikey (SmartPick; yazılan koordinatlar yalnız tam hizalıysa), yakalanan noktalarla çakışıklık. Bütün zincir tek geri alma adımıdır.",
        ),
        shortcuts: t(
            "Drag from the last point: tangent arc. Double-click: end open. Click the first point: close and end. Double-click the button: a new profile starts after each one until Esc.",
            "Son noktadan sürükleme: teğet yay. Çift tıklama: açık bitir. İlk noktaya tıklama: kapat ve bitir. Düğmeye çift tıklama: Esc'e kadar her profilden sonra yenisi başlar.",
        ),
        tips: t(
            "As a line after an arc is not made tangent to it, and an arc is tangent only to the segment before it; add other tangencies with Constraint. Clicking another tool (Arc in CREATE, for example) ends Profile: use the options instead. A drag before the first segment does nothing (there is no direction yet).",
            "Yaydan sonraki çizgi ona teğet yapılmaz ve bir yay yalnızca önceki parçaya teğettir; diğer teğetlikleri Kısıt ile ekleyin. Başka bir araca (örneğin OLUŞTUR'daki Yay) tıklamak Profil'i bitirir: bunun yerine seçenekleri kullanın. İlk parçadan önceki sürükleme hiçbir şey yapmaz (henüz yön yoktur).",
        ),
        dev: Dev {
            code: "commands::profile::Profile (Command: point, hover, set_live, finish, drag_start, drag_end, settings, set_setting)",
            files: &[PROFILE, "crates/kangal-core/src/session/sketch_events.rs", VALUE_BAR, "crates/kangal-app/src/viewport/mod.rs"],
            events: "run / run_sticky; point; hover; double_click; command_drag_start(p, tol) / command_drag_end(p, tol); run(profile_*) for options; set_live; cancel",
            data: "SketchEntity::Line / Arc (Curve2::Line / Arc); ConstraintKind::Coincident, Tangent, Horizontal, Vertical, Parallel, Perpendicular, Length, Angle",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/sketch/session_profile_tests.rs::profile_chains_lines_and_tangent_arcs_into_a_closed_slot",
                "crates/kangal-commands/tests/sketch/session_sketch_arc_dimensions_tests.rs::a_profile_with_square_corners_off_the_axes",
                "crates/kangal-commands/tests/sketch/session_profile_tests.rs::profile_ends_open_on_double_click_or_esc_and_repeats_when_sticky",
                "crates/kangal-commands/tests/sketch/session_profile_drag_tests.rs::dragging_from_the_end_of_a_profile_draws_a_tangent_arc_then_lines_again",
                "crates/kangal-app/src/app_profile_tests.rs::a_double_click_ends_an_open_profile",
                "crates/kangal-app/src/app_profile_options_tests.rs::a_drag_from_the_end_of_a_profile_in_the_view_draws_a_tangent_arc",
            ],
            notes: &[ARCS_NOTE, "docs/design/tool-library.md", "docs/design/sketch-inference.md"],
        },
    },
    ToolHelp {
        id: "spline",
        summary: t(
            "Draws a smooth curve through the points you click (an interpolating cubic spline).",
            "",
        ),
        when: t(
            "For free-form outlines: a cam, a handle, a blended contour that Pad or Pocket turns into a solid.",
            "",
        ),
        steps: &[
            t("Click Spline, then click the first point.", ""),
            en("Or select points of the sketch first, in order: the curve runs through them and goes on from the last."),
            t(
                "Click the next points: the curve passes through every one of them in order.",
                "",
            ),
            t(
                "Double-click to end the spline open, or click its first point again (three points or more) to close it; Esc also ends it, keeping what was drawn.",
                "",
            ),
            t(
                "Start or end on a line, an arc or a spline and go on in its direction (within 2 degrees): the spline becomes tangent to it when it ends. Or select the spline's end point and the other element and add a Tangency (the ends must coincide).",
                "",
            ),
        ],
        inputs: &[
            t("Value fields: H and V of the next point.", ""),
            en("Points (settings window): the curve passes through them (the default), or they control it: a polygon the curve follows without passing through its inner points, of the chosen Degree. The choice used last comes back."),
            en("Double-click a drawn spline for its definition: the points by number with their coordinates, a set tangent with its angle and tension and a radius of curvature at any of them, the weight of a control point, points added or removed, closed or open, and the change from one kind to the other."),
        ],
        creates: t(
            "One spline element; every clicked point is a sketch point that takes coincidences, distances and Fix like any other, and gets a coincidence with the point it snapped to. The whole spline is one undo step.",
            "",
        ),
        shortcuts: t(
            "Double-click: end open. Click the first point: close and end.",
            "",
        ),
        tips: t(
            "Drag the points (or dimension them) to reshape the curve. A point takes a Coincidence with the curve itself and a line or circle a Tangency anywhere along it. Pad, Pocket, Shaft and Groove work on closed profiles that contain splines.",
            "",
        ),
        dev: Dev {
            code: "commands::spline::Spline (Command: point, hover, set_live, finish); spline::{point_refs, point_index, apply_tangents}",
            files: &[
                "crates/kangal-cmd-sketch/src/commands/spline.rs",
                "crates/kangal-sketch/src/spline.rs",
                "crates/kangal-sketch/src/constrain/mod.rs",
                "crates/kangal-geom/src/spline.rs",
            ],
            events: "run; point; hover; double_click; set_live; cancel",
            data: "SketchEntity::Spline (Curve2::Spline { points, closed, start_tangent, end_tangent, shape }); Part::Through(k); ConstraintKind::Coincident, Tangent",
            kernel: "profile::Curve2::spline_curve, prism (Curve::Spline edges, Surface::Extrusion faces), intersect::ssi_extrusion",
            tests: &[
                "crates/kangal-commands/tests/sketch/session_spline_tests.rs::a_closed_spline_by_clicks_pads_to_the_exact_volume",
                "crates/kangal-commands/tests/sketch/session_smooth_joint_tests.rs::a_spline_drawn_on_from_an_arc_is_tangent_to_it",
                "crates/kangal-commands/tests/sketch/session_spline_tests.rs::an_open_spline_ends_on_double_click_and_its_points_take_constraints",
                "crates/kangal-kernel/src/base_tests/spline.rs::pocket_through_a_block",
                "crates/kangal-commands/tests/sketch/session_sketch_curves_tests.rs::a_point_lies_on_a_spline_and_a_line_touches_it",
                "crates/kangal-app/src/app_spline_tests.rs::a_spline_drawn_by_clicks_closes_on_its_first_point",
            ],
            notes: &["docs/design/spline.md", "docs/design/tool-library.md"],
        },
    },
    ToolHelp {
        id: "line",
        summary: t("Draws a line between two points.", "İki nokta arasında bir çizgi çizer."),
        when: t("For a single straight segment.", "Tek bir düz parça için."),
        steps: &[
            t("Click Line, click the start point, then the end point.", "Line'a tıklayın, başlangıç noktasına, sonra bitiş noktasına tıklayın."),
            SNAP,
        ],
        inputs: &[t(
            "Value fields: H, V of the start; then H, V, Length, Angle of the end. Length and angle together fix the end.",
            "Değer alanları: başlangıcın H, V'si; sonra bitişin H, V, Uzunluk, Açı'sı. Uzunluk ve açı birlikte bitişi belirler.",
        ), en("Symmetric (settings window): the first point is the middle; the line goes as far to the other side, Length is its whole length, and a point the first click snapped to stays its middle.")],
        creates: en(
            "A line; Horizontal or Vertical when drawn within 2 degrees of level and its end lies within the snapping distance of level on screen (SmartPick, so zoomed in a slanted click stays slanted; not when an angle was typed, nor when the line is made tangent; typed coordinates only when they line up exactly); otherwise Perpendicular or Parallel when drawn nearly square to or along a line at either end under the same rule (the symbol of what will be added is shown beside the cursor); Length / Angle dimensions for typed values; coincidences with snapped points and curves, the H and V axes included, typed points too. An end clicked on a circle or arc where the line nearly touches it (within the pick distance) is moved to the exact contact point and gets a Tangency as well; with both ends on circles the line becomes their common tangent. One undo step."
        ),
        shortcuts: STICKY,
        tips: ROLE,
        dev: Dev {
            code: "commands::sketch_tools::TwoPoint (Shape::Line)",
            files: &[TOOLS, VALUE_BAR],
            events: POINT_EVENTS,
            data: "SketchEntity::Line; ConstraintKind::Coincident, Horizontal, Vertical, Parallel, Perpendicular, Length, Angle",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/base/sketch_drawing.rs::drawing_adds_coincidences_and_smart_horizontal_vertical",
                "crates/kangal-commands/tests/sketch/session_sketch_arc_dimensions_tests.rs::lines_drawn_off_square_to_a_slanted_side_become_perpendicular",
                "crates/kangal-commands/tests/sketch/session_sketch_arc_dimensions_tests.rs::typed_points_on_axes_and_curves_are_constrained_there",
                "crates/kangal-commands/tests/sketch/session_sketch_auto_tests.rs::a_line_end_clicked_on_a_circle_lies_on_it",
                "crates/kangal-commands/tests/sketch/session_sketch_auto_tests.rs::a_line_that_nearly_touches_a_circle_where_it_ends_is_made_tangent",
                "crates/kangal-commands/tests/sketch/session_sketch_tools_tests.rs::a_line_from_a_typed_length_and_angle_is_exact_and_dimensioned",
                "crates/kangal-app/src/value_bar.rs::typing_a_length_and_an_angle_draws_that_line",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "rectangle",
        summary: t(
            "Draws an axis-aligned rectangle from two opposite corners.",
            "İki karşı köşeden eksenlere hizalı bir dikdörtgen çizer.",
        ),
        when: t("For rectangular profiles.", "Dikdörtgen profiller için."),
        steps: &[
            t("Click Rectangle, click one corner, then the opposite corner.", "Rectangle'a tıklayın, bir köşeye, sonra karşı köşeye tıklayın."),
            SNAP,
        ],
        inputs: &[t(
            "Value fields: H, V of the first corner; then H, V, Width, Height. Width and height together fix the second corner.",
            "Değer alanları: ilk köşenin H, V'si; sonra H, V, Genişlik, Yükseklik. Genişlik ve yükseklik birlikte ikinci köşeyi belirler.",
        ), en("Corner radius (settings window): 0 is sharp; otherwise the four corners are rounded as the shape is made, equal to one another and driven by one Radius dimension. The value used last comes back.")],
        creates: t(
            "Four lines closed by coincidences, two horizontal and two vertical, so it stays a rectangle when edited; Length dimensions for a typed width or height. One undo step.",
            "Çakışıklıklarla kapanan dört çizgi, ikisi yatay ikisi dikey, böylece düzenlenince dikdörtgen kalır; yazılan genişlik veya yükseklik için Uzunluk ölçüleri. Tek geri alma adımı.",
        ),
        shortcuts: MODE_STICKY,
        tips: ROLE,
        dev: Dev {
            code: "commands::sketch_tools::TwoPoint (Shape::Rectangle)",
            files: &[TOOLS, VALUE_BAR],
            events: POINT_EVENTS,
            data: "4 x SketchEntity::Line; ConstraintKind::Coincident, Horizontal, Vertical, Length",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/base/constraints.rs::a_rectangle_comes_with_its_constraints_and_stays_one",
                "crates/kangal-commands/tests/sketch/session_sketch_tools_tests.rs::rectangle_fields_and_typed_sides",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "circle",
        summary: t("Draws a circle from its centre and a point on it.", "Merkezinden ve üzerindeki bir noktadan bir çember çizer."),
        when: t("For holes and round profiles.", "Delikler ve yuvarlak profiller için."),
        steps: &[
            t("Click Circle, click the centre, then a point on the circle.", "Circle'a tıklayın, merkeze, sonra çember üzerindeki bir noktaya tıklayın."),
            SNAP,
        ],
        inputs: &[t(
            "Value fields: H, V of the centre; then H, V, Radius, Diameter. A typed radius or diameter fixes the circle.",
            "Değer alanları: merkezin H, V'si; sonra H, V, Yarıçap, Çap. Yazılan yarıçap veya çap çemberi belirler.",
        )],
        creates: t(
            "A circle; a Radius or a Diameter dimension for a typed one; a coincidence of the centre with a snapped point, and of the circle with a point the rim snapped to. One undo step.",
            "Bir çember; yazılan yarıçap veya çap için ölçüsü; merkezin yakalanan noktayla, çemberin çevrenin yakalandığı noktayla çakışıklığı. Tek geri alma adımı.",
        ),
        shortcuts: MODE_STICKY,
        tips: ROLE,
        dev: Dev {
            code: "commands::sketch_tools::TwoPoint (Shape::Circle)",
            files: &[TOOLS, VALUE_BAR],
            events: POINT_EVENTS,
            data: "SketchEntity::Circle; ConstraintKind::Coincident, Radius",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_sketch_tools_tests.rs::circle_fields_and_typed_radius"],
            notes: &[],
        },
    },
    ToolHelp {
        id: "arc",
        summary: t(
            "Draws an arc from its centre, start point and end direction.",
            "Merkezinden, başlangıç noktasından ve bitiş yönünden bir yay çizer.",
        ),
        when: t("When the centre of the arc is known.", "Yayın merkezi bilindiğinde."),
        steps: &[
            t(
                "Click Arc, click the centre, then the start point (it sets the radius), then the end (it sets only the angle).",
                "Yay'a tıklayın, merkeze, sonra başlangıç noktasına (yarıçapı belirler), sonra bitişe (yalnızca açıyı belirler) tıklayın.",
            ),
            t(
                "The arc runs the way the cursor turned from the start point, clockwise or counter-clockwise.",
                "Yay, imlecin başlangıç noktasından döndüğü yönde, saat yönünde veya tersine ilerler.",
            ),
        ],
        inputs: &[t(
            "Value fields: H, V of the centre; Radius, Angle, H, V of the start; Sweep (signed angle), H, V of the end.",
            "Değer alanları: merkezin H, V'si; başlangıcın Yarıçap, Açı, H, V'si; bitişin Yay açısı (işaretli), H, V'si.",
        )],
        creates: t(
            "An arc; a Radius dimension for a typed radius; coincidences of its centre, start and end with snapped points. An end on a line, an arc or a spline that it leaves smoothly (within 2 degrees and the snapping distance) also gets a Tangency. One undo step.",
            "Bir yay; yazılan yarıçap için Yarıçap ölçüsü; merkezinin, başlangıcının ve bitişinin yakalanan noktalarla çakışıklığı. Tek geri alma adımı.",
        ),
        shortcuts: MODE_STICKY,
        tips: t(
            "To continue a profile with an arc, do not use this tool (it ends Profile): drag from the last point of the profile, or use its options.",
            "Bir profile yayla devam etmek için bu aracı kullanmayın (Profil'i bitirir): profilin son noktasından sürükleyin veya seçeneklerini kullanın.",
        ),
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::ArcCenter)",
            "SketchEntity::Arc { center, start, end } (counter-clockwise); ConstraintKind::Coincident, Radius",
            &[
                "crates/kangal-commands/tests/sketch/session_profile_tests.rs::an_arc_from_its_centre_runs_the_way_the_cursor_turned",
                "crates/kangal-app/src/app_profile_tests.rs::an_arc_is_drawn_by_clicks_and_its_curve_ends_and_centre_are_picked",
            ],
        ),
    },
    ToolHelp {
        id: "point",
        summary: t("Places a sketch point.", "Bir sketch noktası koyar."),
        when: t(
            "For a reference point that constraints can use (a hole centre, a distance target).",
            "Kısıtların kullanabileceği bir referans noktası için (delik merkezi, mesafe hedefi).",
        ),
        steps: &[t("Click Point, then click where the point goes.", "Nokta'ya tıklayın, sonra noktanın gideceği yere tıklayın.")],
        inputs: &[t("Value fields: H, V.", "Değer alanları: H, V.")],
        creates: t(
            "A point element; a coincidence with a snapped point. One undo step.",
            "Bir nokta elemanı; yakalanan noktayla çakışıklık. Tek geri alma adımı.",
        ),
        shortcuts: STICKY,
        tips: t("Points are never part of a profile.", "Noktalar hiçbir zaman profilin parçası değildir."),
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::Point)",
            "SketchEntity::Point (Curve2::Point); ConstraintKind::Coincident",
            &["crates/kangal-commands/tests/sketch/session_profile_tests.rs::points_are_sketch_elements_that_constraints_can_use"],
        ),
    },
    ToolHelp {
        id: "point_coordinates",
        summary: t(
            "Places a sketch point from typed coordinates: Cartesian (H, V) or Polar (Radius, Angle).",
            "Yazılan koordinatlardan bir sketch noktası koyar: Kartezyen (H, V) veya Kutupsal (Yarıçap, Açı).",
        ),
        when: t(
            "When the position of the point is known as numbers, from the sketch origin or from another point.",
            "Noktanın konumu sayılarla, çizim başlangıcından veya başka bir noktadan biliniyorsa.",
        ),
        steps: &[
            t(
                "Click Point, then Mode: Point by Using Coordinates in its settings window (or run point_coordinates). A point selected before the tool starts is the reference; otherwise pick one in the Reference box, or leave it empty for the sketch origin. The note row says which one counts.",
                "Nokta'ya tıklayın, sonra ayar penceresinde Mod: Koordinatlarla Nokta'yı seçin (veya point_coordinates komutunu çalıştırın). Araç başlamadan önce seçili nokta referanstır; yoksa Referans kutusunda bir nokta seçin veya çizim başlangıcı için boş bırakın. Not satırı hangisinin geçerli olduğunu söyler.",
            ),
            t(
                "Choose Cartesian or Polar, type the values and press OK.",
                "Kartezyen veya Kutupsal'ı seçin, değerleri yazın ve Tamam'a basın.",
            ),
        ],
        inputs: &[t(
            "Reference point (box), Coordinates (Cartesian / Polar), H, V or Radius, Angle, Keep radius and angle (off).",
            "Referans noktası (kutu), Koordinatlar (Kartezyen / Kutupsal), H, V veya Yarıçap, Açı.",
        )],
        creates: t(
            "A point element. Cartesian from the sketch origin also gets its H and V dimensions (the distances to the V and H axis; none for a value of 0). Measured from another point, the two values stay as a horizontal and a vertical distance dimension from that point (none for a value of 0). A polar point is not constrained; with Keep radius and angle a construction line from the reference holds it by its length and its angle from H. One undo step.",
            "Bir nokta elemanı. Çizim başlangıcından Kartezyen nokta H ve V ölçülerini de alır (V ve H eksenine mesafeler; 0 değeri için yok). Başka bir noktadan ölçülünce iki değer o noktadan yatay ve dikey mesafe ölçüsü olarak kalır (0 değeri için yok). Kutupsal nokta kısıtlanmaz: yarıçapı ve açısı saklanmaz. Tek geri alma adımı.",
        ),
        shortcuts: STICKY,
        tips: t(
            "A mode of the Point tool: Point by Clicking and Point by Using Coordinates share one button and one settings window (M switches mode).",
            "Nokta aracının bir modu: Tıklayarak Nokta ile Koordinatlarla Nokta tek düğmeyi ve tek ayar penceresini paylaşır (M modu değiştirir).",
        ),
        dev: Dev {
            code: "commands::point_coordinates::PointCoordinates (family fam_point with point)",
            files: &["crates/kangal-cmd-sketch/src/commands/point_coordinates.rs"],
            events: "run; set_field (reference box, coordinates, values); pick; ok; cancel",
            data: "SketchEntity::Point; ConstraintKind::Distance (to the H and V axis), DirectedDistance (from a reference point)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/part/session_zoom_area_and_hidden_space_tests.rs::point_by_coordinates_cartesian_from_the_origin_is_dimensioned",
                "crates/kangal-commands/tests/part/session_zoom_area_and_hidden_space_tests.rs::point_by_coordinates_from_a_selected_point_keeps_h_and_v_dimensions",
                "crates/kangal-commands/tests/sketch/session_directed_tests.rs::point_by_coordinates_from_a_point_keeps_h_and_v_dimensions",
                "crates/kangal-commands/tests/part/session_zoom_area_and_hidden_space_tests.rs::point_by_coordinates_polar_is_not_constrained",
                "crates/kangal-app/src/app_zoom_area_and_hidden_space_tests.rs::point_by_coordinates_is_a_mode_of_the_point_tool",
            ],
            notes: &["docs/design/tool-settings.md"],
        },
    },
    ToolHelp {
        id: "arc_3pt",
        summary: t(
            "Draws an arc through three points: start, a point on the arc, end.",
            "Üç noktadan geçen bir yay çizer: başlangıç, yay üzerinde bir nokta, bitiş.",
        ),
        when: t("When three points of the arc are known.", "Yayın üç noktası bilindiğinde."),
        steps: &[
            t("Click Three Point Arc, then the start, a point the arc passes through, and the end.", "Üç Noktalı Yay'a, sonra başlangıca, yayın geçtiği bir noktaya ve bitişe tıklayın."),
            SNAP,
        ],
        inputs: &[t("Value fields: H, V of each point.", "Değer alanları: her noktanın H, V'si.")],
        creates: t(
            "An arc; its ends coincide with points they snapped to and the arc passes through a snapped middle point. An end on a line, an arc or a spline that it leaves smoothly (within 2 degrees and the snapping distance) also gets a Tangency. One undo step.",
            "Bir yay; uçları yakalandıkları noktalarla çakışır ve yay yakalanan orta noktadan geçer. Tek geri alma adımı.",
        ),
        shortcuts: MODE_STICKY,
        tips: t("Three points in a line make no arc; the click is not taken.", "Aynı doğru üzerindeki üç nokta yay yapmaz; tıklama alınmaz."),
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::Arc3); arc_through_points",
            "SketchEntity::Arc; ConstraintKind::Coincident",
            &[
                "crates/kangal-commands/tests/sketch/session_smooth_joint_tests.rs::an_arc_drawn_on_from_a_line_is_tangent_to_it",
                "crates/kangal-commands/tests/sketch/session_profile_tests.rs::a_three_point_arc_goes_through_its_clicks",
                "crates/kangal-commands/tests/sketch/session_profile_tests.rs::arcs_are_coincident_with_the_points_they_snap_to",
            ],
        ),
    },
    ToolHelp {
        id: "arc_3pt_limits",
        summary: t(
            "Draws an arc from its two ends, then a point it passes through.",
            "Bir yayı iki ucundan, sonra geçtiği bir noktadan çizer.",
        ),
        when: t("When the ends of the arc are known first.", "Yayın uçları önce bilindiğinde."),
        steps: &[
            t("Click the tool, then the start, the end, and a point on the arc.", "Araca, sonra başlangıca, bitişe ve yay üzerindeki bir noktaya tıklayın."),
            SNAP,
        ],
        inputs: &[t("Value fields: H, V of each point.", "Değer alanları: her noktanın H, V'si.")],
        creates: t(
            "An arc with coincidences at snapped points. An end on a line, an arc or a spline that it leaves smoothly (within 2 degrees and the snapping distance) also gets a Tangency. One undo step.",
            "Yakalanan noktalarda çakışıklıklarla bir yay. Tek geri alma adımı.",
        ),
        shortcuts: MODE_STICKY,
        tips: NONE,
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::ArcLimits)",
            "SketchEntity::Arc; ConstraintKind::Coincident",
            &["crates/kangal-commands/tests/sketch/session_profile_tests.rs::a_three_point_arc_goes_through_its_clicks"],
        ),
    },
    ToolHelp {
        id: "circle_3pt",
        summary: t("Draws the circle through three points.", "Üç noktadan geçen çemberi çizer."),
        when: t("When three points on the circle are known.", "Çember üzerinde üç nokta bilindiğinde."),
        steps: &[
            t("Click Three Point Circle, then three points on the circle.", "Üç Noktalı Çember'e, sonra çember üzerinde üç noktaya tıklayın."),
            SNAP,
        ],
        inputs: &[t("Value fields: H, V of each point.", "Değer alanları: her noktanın H, V'si.")],
        creates: t(
            "A circle; it passes through the points the clicks snapped to (coincidence of a point and the circle). One undo step.",
            "Bir çember; tıklamaların yakalandığı noktalardan geçer (nokta ile çemberin çakışıklığı). Tek geri alma adımı.",
        ),
        shortcuts: MODE_STICKY,
        tips: t("Three points in a line make no circle.", "Aynı doğru üzerindeki üç nokta çember yapmaz."),
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::Circle3)",
            "SketchEntity::Circle; ConstraintKind::Coincident (point on curve)",
            &["crates/kangal-commands/tests/sketch/session_profile_tests.rs::a_three_point_circle_lies_on_its_points"],
        ),
    },
    ToolHelp {
        id: "rectangle_centered",
        summary: t("Draws a rectangle from its centre and a corner.", "Merkezinden ve bir köşesinden bir dikdörtgen çizer."),
        when: t("For rectangles placed by their middle.", "Ortasından yerleştirilen dikdörtgenler için."),
        steps: &[
            t("Click Centered Rectangle, click the centre, then a corner.", "Merkezli Dikdörtgen'e, merkeze, sonra bir köşeye tıklayın."),
            SNAP,
        ],
        inputs: &[t(
            "Value fields: H, V of the centre; then H, V, Width, Height (whole width and height).",
            "Değer alanları: merkezin H, V'si; sonra H, V, Genişlik, Yükseklik (tüm genişlik ve yükseklik).",
        ), en("Corner radius (settings window): 0 is sharp; otherwise the four corners are rounded as the shape is made, equal to one another and driven by one Radius dimension. The value used last comes back.")],
        creates: t(
            "Four lines closed by coincidences, horizontal and vertical; a construction centre point, equidistant from each pair of opposite sides; Length dimensions for typed width and height. One undo step.",
            "Çakışıklıklarla kapanan, yatay ve dikey dört çizgi; bir yardımcı köşegen ve ortasında bir merkez noktası; yazılan genişlik ve yükseklik için Uzunluk ölçüleri. Tek geri alma adımı.",
        ),
        shortcuts: MODE_STICKY,
        tips: ROLE,
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::CenteredRect)",
            "4 x SketchEntity::Line, a construction Point; ConstraintKind::Coincident, Horizontal, Vertical, Equidistant, Length",
            &["crates/kangal-commands/tests/sketch/session_profile_tests.rs::a_centered_rectangle_keeps_its_centre_and_pads", "crates/kangal-commands/tests/sketch/session_corner_chain_tests.rs::a_rectangle_is_drawn_with_round_corners"],
        ),
    },
    ToolHelp {
        id: "rectangle_oriented",
        summary: t(
            "Draws a rectangle at any angle: first side, then its height.",
            "Herhangi bir açıda dikdörtgen çizer: önce ilk kenar, sonra yüksekliği.",
        ),
        when: t("For tilted rectangles.", "Eğik dikdörtgenler için."),
        steps: &[
            t(
                "Click Oriented Rectangle, click the two ends of the first side, then a point that sets the height.",
                "Yönlendirilmiş Dikdörtgen'e, ilk kenarın iki ucuna, sonra yüksekliği belirleyen bir noktaya tıklayın.",
            ),
            SNAP,
        ],
        inputs: &[t(
            "Value fields: H, V; then H, V, Length, Angle of the first side; then H, V, Height.",
            "Değer alanları: H, V; sonra ilk kenarın H, V, Uzunluk, Açı'sı; sonra H, V, Yükseklik.",
        ), en("Corner radius (settings window): 0 is sharp; otherwise the four corners are rounded as the shape is made, equal to one another and driven by one Radius dimension. The value used last comes back.")],
        creates: t(
            "Four lines closed by coincidences, the first two perpendicular and opposite sides parallel; Length / Angle / Height dimensions for typed values. One undo step.",
            "Çakışıklıklarla kapanan dört çizgi; ilk ikisi dik, karşı kenarlar paralel; yazılan değerler için Uzunluk / Açı / Yükseklik ölçüleri. Tek geri alma adımı.",
        ),
        shortcuts: MODE_STICKY,
        tips: ROLE,
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::OrientedRect)",
            "4 x SketchEntity::Line; ConstraintKind::Coincident, Perpendicular, Parallel, Length, Angle",
            &["crates/kangal-commands/tests/sketch/session_profile_tests.rs::an_oriented_rectangle_stays_a_rectangle"],
        ),
    },
    ToolHelp {
        id: "line_bitangent",
        summary: en("Draws a line tangent to two circles, arcs or ellipses, from one tangency point to the other."),
        when: en("For a belt over two pulleys, the straight side of a cam or lever between two bosses."),
        steps: &[en("Click Bi-Tangent Line (Lines family), then the two curves, each near where the line should touch it.")],
        inputs: &[],
        creates: en(
            "A line, each end on its curve, tangent to both. The curves do not move. The clicks choose among the common tangents (outer on one side or the other, crossed). When there is none near the clicks, the prompt says so and the tool waits for a new first curve. One undo step.",
        ),
        shortcuts: MODE_STICKY,
        tips: en("Click both curves on the same side for an outer tangent, on opposite sides for a crossed one."),
        dev: Dev {
            code: "commands::line_kinds::BiTangent, line_kinds::bitangent (solved on a scratch sketch holding the two curves fixed)",
            files: &["crates/kangal-cmd-sketch/src/commands/line_kinds.rs"],
            events: "run; point (two clicks); cancel",
            data: "SketchEntity::Line; ConstraintKind::Coincident, Tangent",
            kernel: "",
            tests: &[
                "crates/kangal-cmd-sketch/src/commands/line_kinds.rs::tests::the_clicks_choose_the_common_tangent",
                "crates/kangal-commands/tests/sketch/session_ellipse_tests.rs::a_cam_profile_of_bi_tangent_lines_and_normals",
            ],
            notes: &["docs/design/sketch-relimit-shapes.md"],
        },
    },
    ToolHelp {
        id: "line_normal",
        summary: en("Draws a line from a point to a curve, normal to the curve where it lands."),
        when: en("For a radial rib on a hub, a leader square to an edge, the shortest distance from a point to a curve."),
        steps: &[
            en("Click Line Normal To Curve (Lines family), click or select the start point, then click the line, circle or arc."),
            en("Or start on a line, circle or arc and click empty space, or type the Length: the line leaves that curve square to it, to the side of the cursor."),
        ],
        inputs: &[en("Length, when the line starts on a curve; it becomes a dimension.")],
        creates: en(
            "A line from the point to the foot of the perpendicular on the curve (on a circle, the side clicked). Constraints: its end on the curve, and Perpendicular to a line, or through the centre of a circle or arc; a start snapped to a point is coincident with it. An arc that the normal misses is not taken. One undo step.",
        ),
        shortcuts: MODE_STICKY,
        tips: en("Click the far side of a circle to get the normal through its centre to the far side."),
        dev: Dev {
            code: "commands::line_kinds::NormalLine, normal_foot",
            files: &["crates/kangal-cmd-sketch/src/commands/line_kinds.rs"],
            events: "run; point (start, then curve); cancel",
            data: "SketchEntity::Line; ConstraintKind::Coincident, Perpendicular",
            kernel: "",
            tests: &[
                "crates/kangal-cmd-sketch/src/commands/line_kinds.rs::tests::the_foot_of_the_normal_is_on_the_curve",
                "crates/kangal-commands/tests/sketch/session_ellipse_tests.rs::a_cam_profile_of_bi_tangent_lines_and_normals",
            ],
            notes: &["docs/design/sketch-relimit-shapes.md"],
        },
    },
    ToolHelp {
        id: "circle_coordinates",
        summary: en("Draws a circle from the typed coordinates of its centre and its radius."),
        when: en("When the centre of a hole or boss is known as numbers, from the sketch origin or from another point."),
        steps: &[
            en("Click Circle Using Coordinates (a mode of the Circle tool). A point selected before the tool starts is the reference; otherwise pick one in the Reference box, or leave it empty for the sketch origin."),
            en("Choose Cartesian or Polar, type the centre and the radius, press OK."),
        ],
        inputs: &[en("Reference point (box), Coordinates (Cartesian / Polar), H, V or Radius, Angle of the centre, Circle radius.")],
        creates: en(
            "A circle with a Radius dimension. Its centre is dimensioned as Point by Using Coordinates dimensions its point (H and V from the axes or from the reference; a polar centre is not held). One undo step.",
        ),
        shortcuts: STICKY,
        tips: en("A radius of zero or less is not taken; the field keeps its value."),
        dev: Dev {
            code: "commands::point_coordinates::PointCoordinates::circle (family fam_circle)",
            files: &["crates/kangal-cmd-sketch/src/commands/point_coordinates.rs"],
            events: "run; set_field (reference box, coordinates, values, radius); pick; ok; cancel",
            data: "SketchEntity::Circle; ConstraintKind::Radius, Distance (to the H and V axis), DirectedDistance (from a reference point)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_ellipse_tests.rs::circle_using_coordinates_makes_a_dimensioned_circle"],
            notes: &["docs/design/sketch-relimit-shapes.md"],
        },
    },
    ToolHelp {
        id: "circle_tritangent",
        summary: en("Draws a circle tangent to three elements: lines, circles, arcs or ellipses."),
        when: en("For a fillet-like round between three walls, the inscribed circle of a triangle, a pulley touching two lines and a circle."),
        steps: &[en("Click Tri-Tangent Circle, then the three elements, each near where the circle should touch it.")],
        inputs: &[],
        creates: en(
            "A circle and three Tangency constraints. The elements clicked do not move. When no circle touches the three near the clicks, the prompt says so and the tool waits for a new first element. One undo step.",
        ),
        shortcuts: MODE_STICKY,
        tips: en("The clicks choose among the solutions: of the circles tangent to a corner and a round, clicking near the corner gives the small one."),
        dev: Dev {
            code: "commands::tri_tangent::TriTangent, tri_tangent::tri_tangent (solved on a scratch sketch holding the three elements fixed)",
            files: &["crates/kangal-cmd-sketch/src/commands/tri_tangent.rs"],
            events: "run; point (three clicks); cancel",
            data: "SketchEntity::Circle; ConstraintKind::Tangent",
            kernel: "",
            tests: &[
                "crates/kangal-cmd-sketch/src/commands/tri_tangent.rs::tests::the_clicks_choose_the_tangent_circle",
                "crates/kangal-commands/tests/sketch/session_ellipse_tests.rs::a_tri_tangent_circle_touches_three_elements_that_stay",
            ],
            notes: &["docs/design/sketch-relimit-shapes.md"],
        },
    },
    ToolHelp {
        id: "parallelogram",
        summary: en("Draws a parallelogram from two corners of its first side and a third corner."),
        when: en("For slanted profiles: dovetails, sheared plates, rhombic openings."),
        steps: &[
            en("Click Parallelogram, click the first corner, the second corner of the first side, then the third corner; the fourth closes it."),
            SNAP,
        ],
        inputs: &[en(
            "Value fields: H, V of the first corner; then Length, Angle, H, V of the second; then H, V of the third.",
        )],
        creates: en(
            "Four lines closed by coincidences, opposite sides parallel. A typed Length of the first side becomes a Length dimension, a typed Angle an angle from the H axis. One undo step.",
        ),
        shortcuts: MODE_STICKY,
        tips: en("A third corner on the line of the first side makes no parallelogram: the click is ignored."),
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::Parallelogram)",
            "4 x SketchEntity::Line; ConstraintKind::Coincident, Parallel, Length, Angle",
            &["crates/kangal-commands/tests/sketch/session_ellipse_tests.rs::a_parallelogram_is_closed_with_parallel_sides_and_pads"],
        ),
    },
    ToolHelp {
        id: "elongated_hole",
        summary: t(
            "Draws a slot: two straight sides joined by half circles.",
            "Bir kanal çizer: yarım çemberlerle birleşen iki düz kenar.",
        ),
        when: t("For slots and oblong holes.", "Kanallar ve oval delikler için."),
        steps: &[
            t(
                "Click Elongated Hole, click the two centres of the ends, then a point that sets the radius.",
                "Uzatılmış Delik'e, iki uç merkezine, sonra yarıçapı belirleyen bir noktaya tıklayın.",
            ),
            SNAP,
        ],
        inputs: &[t(
            "Value fields: H, V; then H, V, Length, Angle of the axis; then Radius, H, V.",
            "Değer alanları: H, V; sonra eksenin H, V, Uzunluk, Açı'sı; sonra Yarıçap, H, V.",
        ), en("Corner radius (settings window): 0 is sharp; otherwise the four corners are rounded as the shape is made, equal to one another and driven by one Radius dimension. The value used last comes back.")],
        creates: t(
            "Two lines and two arcs in a closed chain, tangent at every joint, the arcs equal, their centres on the ends of a construction axis line; Length / Radius dimensions for typed values. One undo step.",
            "Kapalı zincirde iki çizgi ve iki yay, her eklemde teğet, yaylar eşit, merkezleri bir yardımcı eksen çizgisinin uçlarında; yazılan değerler için Uzunluk / Yarıçap ölçüleri. Tek geri alma adımı.",
        ),
        shortcuts: STICKY,
        tips: NONE,
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::ElongatedHole)",
            "2 x Line, 2 x Arc, a construction Line; ConstraintKind::Coincident, Tangent, Equal, Length, Radius",
            &["crates/kangal-commands/tests/sketch/session_profile_tests.rs::an_elongated_hole_is_well_defined_and_pads"],
        ),
    },
    ToolHelp {
        id: "cylindrical_elongated_hole",
        summary: t(
            "Draws a curved slot: a slot that follows an arc, with round ends.",
            "Eğri bir kanal çizer: bir yayı izleyen, uçları yuvarlak kanal.",
        ),
        when: t(
            "For arc-shaped slots: adjusting slots on a flange, cam tracks, the travel of a lever.",
            "Yay biçimli kanallar için: flanştaki ayar kanalları, kam yolları, bir kolun hareket yolu.",
        ),
        steps: &[
            t(
                "Click Cylindrical Elongated Hole, click the centre of the arc the slot follows, its start point (radius and start angle), its end point (the sweep: the arc runs the way the cursor turned, clockwise too, and may pass half a turn), then a point that sets the radius of the ends (half the width of the slot).",
                "Silindirik Uzatılmış Delik'e, kanalın izlediği yayın merkezine, başlangıç noktasına (yarıçap ve başlangıç açısı), bitiş noktasına (yay açısı: yay imlecin döndüğü yönde, saat yönünde de, yarım turdan fazla da olabilir), sonra uçların yarıçapını (kanal genişliğinin yarısı) belirleyen bir noktaya tıklayın.",
            ),
            SNAP,
        ],
        inputs: &[t(
            "Value fields: H, V of the centre; then Radius, Angle, H, V of the start; then Sweep (signed: negative runs clockwise), H, V of the end; then Radius of the ends, H, V.",
            "Değer alanları: merkezin H, V'si; sonra başlangıcın Yarıçap, Açı, H, V'si; sonra bitişin Yay açısı (işaretli: eksi saat yönünde), H, V'si; sonra uçların Yarıçapı, H, V.",
        )],
        creates: t(
            "Four arcs in a closed chain, tangent at every joint: the outer and inner arcs around the centre of a construction centre-line arc, two end arcs whose centres are the ends of the centre line; a construction radius from the centre to the start of the centre line; Radius dimensions for a typed radius of the centre line or of the ends. One undo step. Dragging and dimension edits keep the shape; a radius of the ends that reaches the radius of the arc, or ends that would meet across the gap of an arc of nearly a full turn, is refused and the prompt says why.",
            "Kapalı zincirde, her eklemde teğet dört yay: bir yardımcı merkez çizgisi yayının merkezi etrafında dış ve iç yaylar, merkezleri merkez çizgisinin uçlarında olan iki uç yayı; merkezden merkez çizgisinin başına bir yardımcı yarıçap çizgisi; merkez çizgisinin veya uçların yazılan yarıçapı için Yarıçap ölçüleri. Tek geri alma adımı. Sürükleme ve ölçü düzenlemeleri şekli korur; yayın yarıçapına ulaşan uç yarıçapı veya neredeyse tam tur bir yayın boşluğunda birleşecek uçlar reddedilir ve istem nedenini söyler.",
        ),
        shortcuts: STICKY,
        tips: t(
            "The outer arc is concentric with the centre line; the inner arc's centre lies on the construction radius instead, because the tangencies already tie it to the centre and a second concentricity would over-define the sketch.",
            "Dış yay merkez çizgisiyle eş merkezlidir; iç yayın merkezi ise yardımcı yarıçap çizgisi üzerindedir, çünkü teğetlikler onu zaten merkeze bağlar ve ikinci bir eş merkezlilik taslağı aşırı tanımlar.",
        ),
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::CylindricalHole), cylindrical_slot",
            "4 x Arc, a construction Arc and Line; ConstraintKind::Coincident, Tangent, Concentric, Radius",
            &["crates/kangal-commands/tests/sketch/session_profile_tests.rs::a_cylindrical_elongated_hole_is_well_defined_and_pads"],
        ),
    },
    ToolHelp {
        id: "polygon",
        summary: t(
            "Draws a regular polygon (a hexagon by default) from its centre and a corner or the middle of a side.",
            "Merkezinden ve bir köşesinden ya da bir kenarın ortasından düzgün çokgen (varsayılan altıgen) çizer.",
        ),
        when: t("For hexagonal profiles (nuts, bars) and any other regular polygon.", "Altıgen profiller (somunlar, çubuklar) ve diğer düzgün çokgenler için."),
        steps: &[
            t("Click Polygon, set Sides (3 to 64) and Type in its settings window, click the centre, then a corner (Inscribed) or the middle of a side (Circumscribed).", "Çokgen'e tıklayın, ayar penceresinde Kenar sayısını (3-64) ve Türü seçin, merkeze, sonra bir köşeye (İçten) ya da bir kenarın ortasına (Dıştan) tıklayın."),
            SNAP,
        ],
        inputs: &[t(
            "Settings: Sides, Type (Inscribed / Circumscribed), and under More: Add constraints. Value fields: H, V of the centre; then Radius, Angle, H, V of the second point (for Circumscribed the Radius is the distance to the middle of the side).",
            "Ayarlar: Kenar sayısı, Tür (İçten / Dıştan), Daha fazla altında: Kısıt ekle. Değer alanları: merkezin H, V'si; sonra ikinci noktanın Yarıçap, Açı, H, V'si.",
        )],
        creates: t(
            "N lines closed by coincidences, all equal, their corners on a construction circle; for a typed radius a Radius dimension of that circle (Inscribed), or a Distance from the centre to the first side (Circumscribed: the typed value is the radius of the circle the polygon is drawn around, and the dimension reads it). Without Add constraints only the closing coincidences. The last Sides and Type are kept while the session runs. One undo step.",
            "Çakışıklıklarla kapanan N çizgi, hepsi eşit, köşeleri bir yardımcı çember üzerinde; yazılan yarıçap için o çemberin Yarıçap ölçüsü (İçten) ya da merkezden ilk kenara Mesafe (Dıştan: yazılan değer çokgenin çevrelediği çemberin yarıçapıdır ve ölçü onu gösterir). Kısıt ekle kapalıyken yalnızca kapanış çakışıklıkları. Son Kenar sayısı ve Tür oturum boyunca hatırlanır. Tek geri alma adımı.",
        ),
        shortcuts: STICKY,
        tips: t("The click on the centre stays when Type changes.", "Tür değişince merkeze yapılan tıklama kalır."),
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::Polygon); Command::settings / set_setting / remember; Cx::memory",
            "N x SketchEntity::Line, a construction Circle; ConstraintKind::Coincident, Equal, Radius, Midpoint",
            &["crates/kangal-commands/tests/sketch/session_polygon_offset_tests.rs::a_polygon_of_any_sides_is_closed_regular_and_solvable_in_both_modes"],
        ),
    },
    ToolHelp {
        id: "ellipse",
        summary: en(
            "Draws an ellipse from its centre, the end of its major semi-axis and a point it passes through.",
        ),
        when: en(
            "For oval outlines: elliptic slots and windows, cam lobes, gaskets, the view of a round hole on a slanted face.",
        ),
        steps: &[
            en("Click Ellipse, click the centre, then the end of the major semi-axis (its length and direction), then a point of the ellipse (the minor semi-axis: the ellipse passes through the point; a point beyond the end of the major semi-axis gives its distance from the major axis)."),
            SNAP,
        ],
        inputs: &[en(
            "Value fields: H, V of the centre; then Major radius, Angle, H, V of the end of the major semi-axis; then Minor radius, H, V (a typed minor radius puts the point on the minor axis).",
        )],
        creates: en(
            "One ellipse. A typed Major radius or Minor radius becomes a Semimajor axis or Semiminor axis dimension, a typed Angle an angle of the major axis from the H axis. An ellipse has five degrees of freedom: centre (2), direction of the major axis and the two semi-axes. Constraints on it: Coincidence of a point (on the ellipse), of the centre or of the ends of an elliptic arc; Tangency with a line, a circle or an arc (also at a shared end); Concentricity; Horizontal, Vertical, Parallel, Perpendicular and Angle apply to its major axis; Semimajor axis and Semiminor axis dimensions. Trim, Break and Quick Trim cut it into elliptic arcs. One undo step.",
        ),
        shortcuts: MODE_STICKY,
        tips: en("A closed ellipse is a profile by itself: Pad and Pocket take it as one loop. Tangency between two ellipses is not supported yet and shows as conflicting."),
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::Ellipse), ellipse_minor; constrain/model.rs Model (ellipse unknowns: centre, end of the major semi-axis, minor semi-axis)",
            "SketchEntity::Ellipse { center, major, minor, arc }; ConstraintKind::SemiMajor, SemiMinor",
            &["crates/kangal-commands/tests/sketch/session_ellipse_tests.rs::an_ellipse_by_clicks_with_typed_axes_is_dimensioned_and_pads"],
        ),
    },
    ToolHelp {
        id: "axis",
        summary: t(
            "Draws the axis of the sketch (a dash-dot line, for revolutions and symmetry).",
            "Sketch'in eksenini çizer (döndürme ve simetri için kesik-noktalı çizgi).",
        ),
        when: t("When a feature needs an axis from the sketch.", "Bir özellik sketch'ten bir eksene ihtiyaç duyduğunda."),
        steps: &[t("Click Axis, then the two ends.", "Eksen'e, sonra iki uca tıklayın.")],
        inputs: &[t(
            "Value fields as for Line: H, V; then H, V, Length, Angle.",
            "Line'daki gibi değer alanları: H, V; sonra H, V, Uzunluk, Açı.",
        )],
        creates: t(
            "A line with the Axis role; SmartPick and coincidences as for Line. A sketch has one axis: an earlier one becomes construction.",
            "Eksen rolünde bir çizgi; SmartPick ve çakışıklıklar Line'daki gibi. Bir sketch'in tek ekseni olur: önceki yardımcı olur.",
        ),
        shortcuts: STICKY,
        tips: t("The axis is never part of a profile.", "Eksen hiçbir zaman profilin parçası değildir."),
        dev: Dev {
            code: "commands::sketch_tools::TwoPoint::axis()",
            files: &[TOOLS, "crates/kangal-sketch/src/sketch.rs"],
            events: POINT_EVENTS,
            data: "SketchEntity::Line with ElementRole::Axis",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_profile_tests.rs::the_axis_tool_draws_the_sketch_axis"],
            notes: &[],
        },
    },
    ToolHelp {
        id: "profile_line",
        summary: t(
            "Profile option: the next segment is a line (the default).",
            "Profil seçeneği: sonraki parça bir çizgidir (varsayılan).",
        ),
        when: t("To go back to lines after choosing an arc option.", "Bir yay seçeneğinden sonra çizgilere dönmek için."),
        steps: OPTION_STEPS,
        inputs: &[],
        creates: t("Changes only the next segment of the running Profile.", "Yalnızca çalışan Profil'in sonraki parçasını değiştirir."),
        shortcuts: NONE,
        tips: t("Available only while Profile runs.", "Yalnızca Profil çalışırken kullanılabilir."),
        dev: OPTION_DEV,
    },
    ToolHelp {
        id: "profile_tangent_arc",
        summary: t(
            "Profile option: the next segment is an arc tangent to the end of the chain.",
            "Profil seçeneği: sonraki parça zincirin ucuna teğet bir yaydır.",
        ),
        when: t(
            "For a rounded turn; dragging from the last point does the same without choosing the option.",
            "Yuvarlak bir dönüş için; son noktadan sürüklemek seçeneği seçmeden aynısını yapar.",
        ),
        steps: OPTION_STEPS,
        inputs: &[],
        creates: t(
            "An arc with a coincidence and a tangency with the segment before it; then Profile returns to Line.",
            "Önceki parçayla çakışıklık ve teğetliği olan bir yay; sonra Profil Çizgi'ye döner.",
        ),
        shortcuts: t("Drag from the last point of the profile.", "Profilin son noktasından sürükleyin."),
        tips: t(
            "Before the first segment there is nothing to be tangent to: a line is drawn.",
            "İlk parçadan önce teğet olunacak bir şey yoktur: çizgi çizilir.",
        ),
        dev: OPTION_DEV,
    },
    ToolHelp {
        id: "profile_arc_3pt",
        summary: t(
            "Profile option: the next segment is an arc through a point you click, then its end.",
            "Profil seçeneği: sonraki parça tıkladığınız bir noktadan geçen, sonra bitişine giden bir yaydır.",
        ),
        when: t("For an arc that is not tangent to the chain.", "Zincire teğet olmayan bir yay için."),
        steps: OPTION_STEPS,
        inputs: &[],
        creates: t(
            "An arc with a coincidence at its start (no tangency); then Profile returns to Line.",
            "Başlangıcında çakışıklık olan (teğetlik olmayan) bir yay; sonra Profil Çizgi'ye döner.",
        ),
        shortcuts: NONE,
        tips: NONE,
        dev: OPTION_DEV,
    },
    ToolHelp {
        id: "line_infinite",
        summary: en("Draws an infinite line: horizontal, vertical, or through two points. It has no ends and is never part of a profile."),
        when: en("For reference lines that run across the whole sketch: a centre line of a cam, the direction of a row of holes, a line to mirror or dimension against."),
        steps: &[
            en("Click Infinite Line (CREATE menu). In its settings window choose Horizontal, Vertical or Through two points; the tool keeps the choice."),
            en("Horizontal or Vertical: click the point the line passes through. Through two points: click two points."),
            SNAP,
        ],
        inputs: &[en("Value fields: H, V of the point (each click).")],
        creates: en(
            "A line element marked infinite, stored as a line 100 m each way from where it was made; with Horizontal or Vertical the matching constraint, and a coincidence where a click snapped onto a point or curve. It has two freedoms (where it lies and how it is turned): Fix, a coincidence with a point, a distance or an angle define it. One undo step.",
        ),
        shortcuts: STICKY,
        tips: en("The line takes the role chosen in SKETCH PALETTE; leave it Standard or set Construction, it never joins a closed profile either way. A Length dimension does not apply to it."),
        dev: Dev {
            code: "commands::infinite_line::InfiniteLine (Command); Sketch::add_infinite, set_infinite; constrain::Model own equations for infinite lines",
            files: &["crates/kangal-cmd-sketch/src/commands/infinite_line.rs", "crates/kangal-sketch/src/sketch.rs", "crates/kangal-sketch/src/constrain/mod.rs"],
            events: POINT_EVENTS,
            data: "Element.infinite; ConstraintKind::Horizontal / Vertical / Coincident",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/sketch/session_sketch_lines_and_connect_tests.rs::an_infinite_centre_line_holds_a_cam_profile_and_stays_out_of_it",
            ],
            notes: &["docs/design/sketch-infinite-line.md"],
        },
    },
    ToolHelp {
        id: "line_bisecting",
        summary: en("Draws the infinite line that halves the angle between two lines."),
        when: en("For the middle of a V groove, the axis of a symmetric corner, a line to mirror one side of a chamfer onto the other."),
        steps: &[
            en("Click Bisecting Line (CREATE menu), click the first line and the second line, each on the side of their crossing that bounds the angle you want halved."),
        ],
        inputs: &[en("None: two clicks on lines.")],
        creates: en(
            "An infinite line through the crossing of the two lines, halving the angle between the clicked sides; for parallel lines, the line midway between them. No constraints: dimension or fix it as needed. One undo step.",
        ),
        shortcuts: STICKY,
        tips: NONE,
        dev: Dev {
            code: "commands::infinite_line::Bisecting (Command); infinite_line::bisector",
            files: &["crates/kangal-cmd-sketch/src/commands/infinite_line.rs"],
            events: "run; point (two clicks on lines); cancel",
            data: "Element.infinite",
            kernel: "",
            tests: &[
                "crates/kangal-cmd-sketch/src/commands/infinite_line.rs::tests::the_bisector_halves_the_clicked_sides",
                "crates/kangal-commands/tests/sketch/session_sketch_lines_and_connect_tests.rs::a_bisecting_line_halves_a_v_groove",
            ],
            notes: &["docs/design/sketch-infinite-line.md"],
        },
    },
    ToolHelp {
        id: "parallelogram_centered",
        summary: en("Draws a parallelogram centred on the crossing of two lines, with its sides parallel to them."),
        when: en("For a gasket or a plate centred on two axes that are not at right angles."),
        steps: &[
            en("Click Centered Parallelogram (CREATE menu), click the first line, the second line, then a corner."),
        ],
        inputs: &[en("None: two clicks on lines, one click for the corner.")],
        creates: en(
            "Four lines in a closed chain, sides parallel to the two lines; two construction diagonals and a construction point at their middle, on both lines. Two freedoms are left (the two side lengths). One undo step.",
        ),
        shortcuts: STICKY,
        tips: en("Infinite lines and axes are good lines to centre on."),
        dev: Dev {
            code: "commands::centered_parallelogram::CenteredParallelogram (Command); centered_parallelogram::corners",
            files: &["crates/kangal-cmd-sketch/src/commands/centered_parallelogram.rs"],
            events: "run; point (two lines, a corner); hover; cancel",
            data: "4 x Line, 2 construction Lines, a construction Point; ConstraintKind::Coincident, Midpoint, Parallel",
            kernel: "",
            tests: &[
                "crates/kangal-cmd-sketch/src/commands/centered_parallelogram.rs::tests::the_corners_are_centred_on_the_crossing",
                "crates/kangal-commands/tests/sketch/session_sketch_lines_and_connect_tests.rs::a_centered_parallelogram_gasket_pads",
            ],
            notes: &["docs/design/sketch-infinite-line.md"],
        },
    },
    ToolHelp {
        id: "keyhole_profile",
        summary: en("Draws a keyhole: a large arc and a small arc joined by two parallel lines, tangent at every joint."),
        when: en("For keyhole slots for hanging a plate on a screw, and lock or bayonet openings."),
        steps: &[
            en("Click Keyhole Profile (Shapes menu of CREATE), click the centre of the large arc, the centre of the small arc, a point that sets the small radius, then one that sets the large radius."),
            SNAP,
        ],
        inputs: &[en("Value fields: H, V of the large centre; then H, V, Length, Angle of the small centre; then Radius (small), H, V; then Radius (large), H, V.")],
        creates: en(
            "Two lines and two arcs in a closed chain, tangent at every joint (two Tangency constraints; the lines parallel to a construction axis through both centres make the other joints tangent), the lines parallel to that axis from the large centre to the small one; Length and Angle on the axis and Radius dimensions for typed values. One undo step. A large radius not larger than the small one, or a large arc that would reach the small arc, is refused and the prompt says why.",
        ),
        shortcuts: STICKY,
        tips: NONE,
        dev: shape_dev(
            "commands::sketch_shapes::Clicks (Kind::Keyhole), keyhole",
            "2 x Line, 2 x Arc, a construction Line; ConstraintKind::Coincident, Tangent, Parallel, Length, Angle, Radius",
            &["crates/kangal-commands/tests/sketch/session_sketch_lines_and_connect_tests.rs::a_keyhole_plate_pads"],
        ),
    },
    ToolHelp {
        id: "sketch_connect",
        summary: en("Joins the ends of two curves with an arc or a spline."),
        when: en("To close an outline between two curves that end apart, smoothly: a blend between two lines of a lever, the transition of a cam."),
        steps: &[
            en("Click Connect (CREATE menu). In its settings window choose Arc or Spline, for an arc whether it is tangent to both curves or to the first only, and for a spline Point, Tangency or Curvature continuity and the tension at each end."),
            en("Click the first curve near the end to connect, then the second curve near its end."),
        ],
        inputs: &[en("None: two clicks on curves.")],
        creates: en(
            "Arc: two arcs that leave the first curve, meet each other and run into the second curve smoothly, all held (how the way is shared between the two stays free: size one of them), or a single arc where one does it. Tangent to the first curve only: one arc, ending on the end of the second curve in a corner. Spline: a spline from end to end, coincident with both ends; with Tangency, tangent to both curves, with Curvature also as strongly bent as they are there; both hold when the curves change. One undo step. A click on a closed curve or an infinite line does nothing.",
        ),
        shortcuts: STICKY,
        tips: en("Ends that lie in one line, or nearly, get no arcs: the click is refused in words. Curvature continuity can also be set between a drawn spline and any curve it ends on, in Constraints Defined in Dialog Box."),
        dev: Dev {
            code: "commands::connect::Connect (Command); connect::arc_from; biarc::join",
            files: &["crates/kangal-cmd-sketch/src/commands/connect.rs", "crates/kangal-cmd-sketch/src/commands/biarc.rs", "crates/kangal-sketch/src/spline.rs"],
            events: "run; set_field (connect_type, connect_arc_ends, connect_continuity, connect_tension1, connect_tension2); point (two clicks); cancel",
            data: "Arc or Spline; ConstraintKind::Coincident, Tangent",
            kernel: "",
            tests: &[
                "crates/kangal-cmd-sketch/src/commands/connect.rs::tests::the_arc_leaves_tangentially_and_reaches_the_second_end",
                "crates/kangal-commands/tests/sketch/session_sketch_lines_and_connect_tests.rs::connect_closes_a_lever_with_a_tangent_arc_and_a_spline",
                "crates/kangal-commands/tests/sketch/session_sketch_lines_and_connect_tests.rs::two_arcs_join_two_lines_smoothly",
                "crates/kangal-cmd-sketch/src/commands/biarc.rs::tests::the_arcs_are_tangent_at_three_places",
            ],
            notes: &["docs/design/sketch-infinite-line.md"],
        },
    },
    ToolHelp {
        id: "conic",
        summary: en("Draws a piece of a conic from its two ends, the point their tangents meet in and one more point or a parameter."),
        when: en("For smooth transitions of a chosen fullness: domes, handles, ducts, a rounding that is softer than an arc."),
        steps: &[
            en("Click where the curve starts and where it ends."),
            en("Click the point where the tangents of the two ends meet."),
            en("Click a point the curve passes through, or type its Parameter (rho)."),
        ],
        inputs: &[
            en("Parameter (rho), between 0 and 1: below 0.5 a piece of an ellipse, 0.5 a parabola, above 0.5 a hyperbola. The larger, the closer the curve comes to the tangents' meeting point."),
        ],
        creates: en("One curve element whose three points are sketch points: dimension or constrain them and the conic follows. Double-click it to type another parameter."),
        shortcuts: STICKY,
        tips: en("The last point must lie inside the triangle of the first three; elsewhere no such conic exists."),
        dev: Dev {
            code: "commands::conic::Conic::new(Kind::Conic); spline_shape::{conic, rho_through}",
            files: &[
            "crates/kangal-cmd-sketch/src/commands/conic.rs",
            "crates/kangal-geom/src/spline_shape.rs",
        ],
            events: "run; point / click_point; hover; set_live(lf_h, lf_v, conic_rho)",
            data: "SketchEntity::Spline with SplineForm::Conic { rho }; ConstraintKind::Coincident at ends on sketch points",
            kernel: "",
            tests: &[
            "crates/kangal-commands/tests/sketch/session_sketch_options_tests.rs::a_conic_keeps_its_parameter_through_the_file",
        ],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "ellipse_box",
        summary: en("Draws the ellipse that fills a rectangle."),
        when: en("When you know how wide and high the oval is, not its semi-axes."),
        steps: &[
            en("Click a corner of the rectangle."),
            en("Click the opposite corner, or type Width and Height."),
        ],
        inputs: &[en("H, V of the corners; Width and Height of the box.")],
        creates: en("One ellipse with its major axis along the longer side, held level or upright. A typed Width or Height becomes the dimension of that semi-axis: half of it. One undo step."),
        shortcuts: STICKY,
        tips: en("The box itself is not drawn."),
        dev: Dev {
            code: "commands::ellipse_ways::EllipseWays (Kind::Box)",
            files: &["crates/kangal-cmd-sketch/src/commands/ellipse_ways.rs"],
            events: "run; point / click_point; hover; set_live",
            data: "one SketchEntity with its constraints",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_sketch_ways_tests.rs::an_ellipse_fills_a_typed_box"],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "ellipse_foci",
        summary: en("Draws an ellipse from its two foci and a point it passes through."),
        when: en("For reflectors and whispering shapes: what leaves one focus arrives at the other."),
        steps: &[
            en("Click the two foci."),
            en("Click a point the ellipse passes through."),
        ],
        inputs: &[en("H, V of each point.")],
        creates: en("One ellipse. A focus clicked on a point of the sketch stays on that point; with Foci as points in the tool's window the others are kept as construction points too. When the last click is on a point of the sketch, that point stays on the ellipse. One undo step."),
        shortcuts: STICKY,
        tips: en("The Focus constraint of Constraints Defined in Dialog Box puts any point of the sketch at a focus of any ellipse, the nearer one."),
        dev: Dev {
            code: "commands::ellipse_ways::EllipseWays (Kind::Foci)",
            files: &["crates/kangal-cmd-sketch/src/commands/ellipse_ways.rs"],
            events: "run; point / click_point; hover; set_live",
            data: "one SketchEntity with its constraints",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_sketch_ways_tests.rs::an_ellipse_by_its_foci_passes_through_a_point"],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "conic_5pt",
        summary: en("Draws the piece of a conic through five points."),
        when: en("To take a curve over from measured points."),
        steps: &[
            en("Click where the curve starts and where it ends."),
            en("Click three points between them, in any order."),
        ],
        inputs: &[en("H, V of each point.")],
        creates: en("One conic (as Conic makes it), its ends joined to points of the sketch they were clicked on; other points it was clicked through stay on it. One undo step."),
        shortcuts: STICKY,
        tips: en("The piece is shorter than half an ellipse. When no single piece runs through the points, the prompt says so and nothing is drawn."),
        dev: Dev {
            code: "commands::conic::points::five",
            files: &["crates/kangal-cmd-sketch/src/commands/conic/points.rs"],
            events: "run; point / click_point; hover; set_live",
            data: "one SketchEntity with its constraints",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_sketch_ways_tests.rs::a_conic_takes_five_points_or_four_and_a_tangent"],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "conic_4pt",
        summary: en("Draws the piece of a conic through four points with a given direction at its start."),
        when: en("To go on smoothly from another curve through measured points."),
        steps: &[
            en("Click where the curve starts, then a point its tangent runs through."),
            en("Click where the curve ends, then two points between."),
        ],
        inputs: &[en("H, V of each point.")],
        creates: en("One conic (as Conic makes it), joined to the points of the sketch it was clicked on. One undo step."),
        shortcuts: STICKY,
        tips: en("Add a tangency at the start afterwards to keep the direction."),
        dev: Dev {
            code: "commands::conic::points::four",
            files: &["crates/kangal-cmd-sketch/src/commands/conic/points.rs"],
            events: "run; point / click_point; hover; set_live",
            data: "one SketchEntity with its constraints",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_sketch_ways_tests.rs::a_conic_takes_five_points_or_four_and_a_tangent"],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "parabola",
        summary: en("Draws a piece of a parabola from its focus, its apex and its two ends."),
        when: en("For reflectors and other shapes defined by a focus."),
        steps: &[
            en("Click the focus, then the apex: they give the axis and the size."),
            en("Click near the two ends: each is put on the parabola beside the click."),
        ],
        inputs: &[
            en("Value fields: H and V of each point."),
        ],
        creates: en("One conic with parameter 0.5. Its ends and the point its end tangents meet in are its sketch points; the focus is not kept."),
        shortcuts: STICKY,
        tips: en("Double-click the curve for its definition."),
        dev: Dev {
            code: "commands::conic::Conic::new(Kind::Parabola)",
            files: &[
            "crates/kangal-cmd-sketch/src/commands/conic.rs",
            "crates/kangal-geom/src/spline_shape.rs",
        ],
            events: "run; point / click_point; hover; set_live(lf_h, lf_v, conic_rho)",
            data: "SketchEntity::Spline with SplineForm::Conic { rho }; ConstraintKind::Coincident at ends on sketch points",
            kernel: "",
            tests: &[
            "crates/kangal-commands/tests/sketch/session_sketch_options_tests.rs::a_conic_keeps_its_parameter_through_the_file",
        ],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "hyperbola",
        summary: en("Draws a piece of one branch of a hyperbola from its focus, centre, apex and two ends."),
        when: en("For profiles defined by a focus and a centre."),
        steps: &[
            en("Click the focus, then the centre, then the apex, which lies between them."),
            en("Click near the two ends: each is put on the branch beside the click."),
        ],
        inputs: &[
            en("Value fields: H and V of each point."),
        ],
        creates: en("One conic with a parameter above 0.5. Its ends and the point its end tangents meet in are its sketch points; the focus and centre are not kept."),
        shortcuts: STICKY,
        tips: en("The apex must be nearer to the centre than the focus is."),
        dev: Dev {
            code: "commands::conic::Conic::new(Kind::Hyperbola)",
            files: &[
            "crates/kangal-cmd-sketch/src/commands/conic.rs",
            "crates/kangal-geom/src/spline_shape.rs",
        ],
            events: "run; point / click_point; hover; set_live(lf_h, lf_v, conic_rho)",
            data: "SketchEntity::Spline with SplineForm::Conic { rho }; ConstraintKind::Coincident at ends on sketch points",
            kernel: "",
            tests: &[
            "crates/kangal-commands/tests/sketch/session_sketch_options_tests.rs::a_conic_keeps_its_parameter_through_the_file",
        ],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "points_on_curve",
        summary: en("Places points at equal steps along a curve of the sketch, where it crosses another or where it is nearest to a point."),
        when: en("To divide a line, an arc or a spline evenly, or to mark places at a given spacing along it."),
        steps: &[
            en("Click Equidistant Points and pick the curve; a curve selected before is taken at once."),
            en("Give the number of points, or choose Spacing along the curve and type it."),
            en("Or choose Given by: Where it crosses another curve and pick that curve (or an axis), or Nearest to a point and pick the point."),
            en("The points show before OK."),
        ],
        inputs: &[
            en("Where it crosses another curve: a point at every crossing, held on both curves; it follows them on the side where it stands. Nearest to a point: the place where the way from the point meets the curve squarely, held on lines, circles and arcs by a construction line; on an ellipse or a spline it is held on the curve only, and the window says so."),
            en("Curve; Given by, Points or Spacing; Points at the ends too (open curves); From the other end; Keep the spacing even (lines, circles and arcs)."),
        ],
        creates: en("Sketch points held on the curve. With Keep the spacing even each inner point stays as far from the one before as from the one after. One undo step."),
        shortcuts: STICKY,
        tips: en("The steps are measured along the curve, not straight. With Keep the spacing even they are spread again when the curve changes; on an ellipse or a spline they are a pattern along it then, which double-click changes. At most 200 points."),
        dev: Dev {
            code: "commands::points_on_curve::PointsOnCurve (Command); curve_steps::Run",
            files: &[
                "crates/kangal-cmd-sketch/src/commands/points_on_curve.rs",
                "crates/kangal-cmd-sketch/src/commands/points_at.rs",
                "crates/kangal-sketch/src/curve_steps.rs",
            ],
            events: "run; click_element; set_field(pc_*); ok",
            data: "SketchEntity::Point; ConstraintKind::Coincident, Equidistant, Pattern (PatternLayout::Curve)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/sketch/session_sketch_steps_tests.rs::points_divide_an_arc_evenly_and_stay_even",
                "crates/kangal-commands/tests/sketch/session_points_at_tests.rs::points_at_the_crossings_of_two_circles",
                "crates/kangal-commands/tests/sketch/session_points_at_tests.rs::the_foot_of_a_point_stays_square",
            ],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "sketch_text",
        summary: en("Turns a line of text into closed outlines to pad, pocket or engrave."),
        when: en("For names, part numbers and marks on a part."),
        steps: &[
            en("Click Text and type the text in its window."),
            en("Click where it stands, or pick a point of the sketch; type the height of the capitals and the angle."),
            en("The outlines show before OK."),
        ],
        inputs: &[
            en("Text; Height of capitals; Point or H and V; Angle; The point is at the start, middle or end; Extra space between letters; Font file; Hold the letters together."),
        ],
        creates: en("Lines and splines that follow the letters exactly. Held together, they form one rigid set with a construction base line, tied to the picked point. One undo step."),
        shortcuts: STICKY,
        tips: en("The part keeps the outlines, not the text or the font, so it looks the same on every computer. A letter the font lacks is refused. At most 60 letters."),
        dev: Dev {
            code: "commands::text_lines::TextLines (Command); kangal_sketch::text_outline::line",
            files: &[
                "crates/kangal-cmd-sketch/src/commands/text_lines.rs",
                "crates/kangal-sketch/src/text_outline.rs",
            ],
            events: "run; set_field_text(txt_text, txt_font); set_field(txt_*); click_point; point; ok",
            data: "SketchEntity::Line, SketchEntity::Spline with SplineForm::Control; ConstraintKind::FixTogether",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_sketch_steps_tests.rs::a_word_is_padded_with_the_area_of_its_letters"],
            notes: &["docs/design/sketch-text.md"],
        },
    },
    ToolHelp {
        id: "sketch_formula_curve",
        summary: en("Draws a curve from two formulas of t, one for H and one for V, as a spline within an allowed error."),
        when: en("For tooth flanks, cams, waves and other curves known by their equations."),
        steps: &[
            en("Click Curve from Formulas and type H and V as formulas of t."),
            en("Say what t is (an angle or a plain number) and its two ends; the curve shows at once."),
            en("Click where its origin lies, or type it, then OK."),
        ],
        inputs: &[
            en("H of t; V of t; t is: Angle or Real; From; To; Origin H and V; Turned by; Allowed error; Hold its shape."),
        ],
        creates: en("One spline with as many points as the allowed error needs. Held, it keeps its shape and can be moved and turned as a whole. One undo step."),
        shortcuts: STICKY,
        tips: en("The involute of a circle of 10 mm: 10 mm * (cos(t) + t / 1 rad * sin(t)) and 10 mm * (sin(t) - t / 1 rad * cos(t)). The formulas may use the parameters of the part, by their value now: the sketch keeps the curve, not the formulas. A kink is refused with the t where it is."),
        dev: Dev {
            code: "commands::formula_curve::FormulaCurve (Command); kangal_sketch::formula_curve::through",
            files: &[
                "crates/kangal-cmd-sketch/src/commands/formula_curve.rs",
                "crates/kangal-sketch/src/formula_curve.rs",
                "crates/kangal-model/src/law/mod.rs",
            ],
            events: "run; set_field_text(fc_x, fc_y); set_field(fc_*); point; ok",
            data: "SketchEntity::Spline; ConstraintKind::FixTogether",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_clash_and_curve_tests.rs::an_involute_is_drawn_from_its_two_formulas"],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "sketch_insert_file",
        summary: en("Reads the outlines of a DXF or SVG file into the sketch as lines, arcs, circles, ellipses and splines."),
        when: en("To pad, cut or engrave what was drawn elsewhere: a plate, a gasket, a logo."),
        steps: &[
            en("In a sketch click Insert DXF or SVG and choose the file. File > Import in an open sketch does the same."),
            en("Read the size. When the file does not say its unit, choose it."),
            en("Click where the lower left corner goes, or press OK for the position in the dialog."),
        ],
        inputs: &[
            en("Unit of the File: what the file says, when it does; else millimetres for a DXF and pixels (96 per inch) for an SVG until you choose."),
            en("Scale: a factor on top of the unit."),
            en("Position: the lower left corner at the origin of the sketch, or the coordinates of the file (an SVG page stands on the origin with its lower left corner)."),
            en("More, Dashed Lines: dashed and centre lines become construction elements, stay lines of the profile, or are left out."),
            en("More, Join Ends That Meet: ends no farther apart than Largest Gap become one point. Keep Them Joined ties them with coincidences; above 500 corners it is off at first, because many constraints make a sketch slow."),
        ],
        creates: en("Elements of the sketch, without dimensions. Lines that lie on one another come once. One undo step."),
        shortcuts: en("None."),
        tips: en("Texts, filled areas and pictures are left out and named beside the file. Sketch Analysis finds the places where an outline is still open. A file may bring at most 10000 curves."),
        dev: Dev {
            code: "commands::insert_file::InsertFile (Command); Session::sketch_import; import::drawn (read, join); export::dxf_import::read_curves",
            files: &[
                "crates/kangal-cmd-sketch/src/commands/insert_file.rs",
                "crates/kangal-exchange/src/import/drawn/mod.rs",
                "crates/kangal-exchange/src/import/drawn/svg.rs",
                "crates/kangal-exchange/src/import/drawn/join.rs",
            ],
            events: "run; the front end answers FileRequest::Import with the file's bytes (import_file); set_field f_di_*; click_point or ok. MCP: import_file with a .dxf or .svg path while a sketch is open",
            data: "SketchEntity; ConstraintKind::Coincident; Cx::sketch_file",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/sketch/session_drawn_files_tests.rs::a_drawing_in_inches_becomes_a_closed_profile",
                "crates/kangal-exchange/src/import/drawn/tests.rs::the_commands_of_a_path_are_lines_arcs_and_splines",
            ],
            notes: &["docs/design/drawn-files.md"],
        },
    },
];
