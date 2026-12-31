// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the Sketcher's SKETCH PALETTE group (element types, grid and
//! snapping). The Profile options of that group are in `sketch_create.rs`.

use super::{en, t, Dev, Text, ToolHelp, NONE};

const SESSION: &str = "crates/kangal-core/src/session/mod.rs";
const COMMAND: &str = "crates/kangal-core/src/command/mod.rs";

const TOGGLE_DEV: Dev = Dev {
    code: "GridSettings::apply / checked (command/display.rs); Session::gate_constraints",
    files: &[COMMAND, SESSION],
    events: "run (toggle); checked",
    data: "cx.grid.geometric, cx.grid.dimensional (session settings, not saved in the document)",
    kernel: "",
    tests: &[
        "crates/kangal-commands/tests/sketch/session_constraint_definition_tests.rs::with_geometrical_constraints_off_a_rectangle_has_no_constraints",
        "crates/kangal-commands/tests/sketch/session_constraint_definition_tests.rs::with_dimensional_constraints_off_a_typed_length_makes_no_dimension",
    ],
    notes: &[],
};

const ROLE_DEV: Dev = Dev {
    code: "Session::run -> role_command / Session::toggle_element_role / set_element_role",
    files: &[SESSION, "crates/kangal-sketch/src/sketch.rs", "crates/kangal-model/src/build/mod.rs"],
    events: "run (with or without selected elements); checked",
    data: "ElementRole (Standard, Construction) of sketch elements; cx.element_mode for new ones (the Axis role comes only from the Axis command)",
    kernel: "",
    tests: &[
        "crates/kangal-commands/tests/general/base/sketch_drawing.rs::construction_elements_and_the_axis_stay_out_of_the_profile",
        "crates/kangal-commands/tests/general/base/sketch_drawing.rs::the_element_toggle_flips_the_type_and_the_old_ids_set_it",
        "crates/kangal-app/src/app/tests/constraints.rs::sketch_tools_set_the_element_type",
    ],
    notes: &[],
};

const ROLE_STEPS: &[Text] = &[
    t(
        "With sketch elements selected: click it to turn them to Construction, or back to Standard when they all are Construction already (one undo step).",
        "Sketch elemanları seçiliyken: onları yardımcı yapmak için tıklayın; hepsi zaten yardımcıysa Standart'a döner (tek geri alma adımı).",
    ),
    t(
        "With nothing selected: click it to switch the type of the elements drawn next; it stays until you click it again.",
        "Hiçbir şey seçili değilken: sonra çizilecek elemanların türünü değiştirmek için tıklayın; yeniden tıklayana kadar kalır.",
    ),
];

const GRID_DEV: Dev = Dev {
    code: "GridSettings::apply / checked (command/display.rs); Session::snap_target",
    files: &[COMMAND, SESSION, "crates/kangal-app/src/viewport/mod.rs"],
    events: "run (toggle); checked",
    data: "cx.grid (session setting, not saved in the document)",
    kernel: "",
    tests: &[
        "crates/kangal-commands/tests/sketch/session_sketch_tools_tests.rs::snap_to_point_snaps_to_the_grid_and_can_be_turned_off",
        "crates/kangal-commands/tests/sketch/session_sketch_tools_tests.rs::grid_settings_belong_to_the_session_not_the_document",
        "crates/kangal-commands/tests/sketch/session_constraint_definition_tests.rs::shift_turns_smartpick_off_for_creation_tools_only",
        "crates/kangal-app/src/value_bar.rs::snap_grid_and_grid_options_buttons_work",
    ],
    notes: &[],
};

const BODIES_DEV: Dev = Dev {
    code: "GridSettings::bodies (command/display.rs); Session::visible, shows_solid",
    files: &["crates/kangal-model/src/command/display.rs", "crates/kangal-core/src/session/shown.rs"],
    events: "run (toggle); checked",
    data: "cx.grid.bodies (session)",
    kernel: "",
    tests: &["crates/kangal-commands/tests/sketch/session_sketch_view_tests.rs::the_part_is_pale_or_hidden_only_while_a_sketch_is_edited"],
    notes: &["docs/design/sketch-options.md"],
};

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "element_toggle",
        summary: t(
            "Switches between Standard elements (the geometry that makes profiles, the default) and Construction elements (dashed helper geometry that constraints can use but that is never part of a profile).",
            "Standart elemanlar (profilleri oluşturan geometri, varsayılan) ile yardımcı elemanlar (kısıtların kullanabildiği ama hiçbir zaman profile girmeyen kesikli yardımcı geometri) arasında geçiş yapar.",
        ),
        when: t(
            "For centre lines, guide circles and other helpers; to turn construction lines back into profile geometry.",
            "Merkez çizgileri, kılavuz çemberler ve diğer yardımcılar için; yardımcı çizgileri profil geometrisine geri çevirmek için.",
        ),
        steps: ROLE_STEPS,
        inputs: &[],
        creates: t("Changes the elements' role.", "Elemanların rolünü değiştirir."),
        shortcuts: NONE,
        tips: t(
            "Choosing a type does not end the running tool. Pad ignores construction elements, so a closed profile with a construction line through it still pads. The old ids element_standard and element_construction still work for agents and set the type explicitly.",
            "Tür seçmek çalışan aracı bitirmez. Pad yardımcı elemanları yok sayar, böylece içinden yardımcı çizgi geçen kapalı bir profil yine de uzatılır. Eski element_standard ve element_construction kimlikleri yapay zekâ ajanları için çalışmaya devam eder ve türü açıkça ayarlar.",
        ),
        dev: ROLE_DEV,
    },
    ToolHelp {
        id: "snap_to_point",
        summary: t(
            "Snaps indicated points to the grid as well as to existing points.",
            "Gösterilen noktaları var olan noktalara ek olarak ızgaraya da yakalar.",
        ),
        when: t("Turn it off to place points freely between grid lines.", "Noktaları ızgara çizgileri arasına serbestçe koymak için kapatın."),
        steps: &[t(
            "Click it to switch it on or off; the running tool goes on.",
            "Açmak veya kapatmak için tıklayın; çalışan araç sürer.",
        )],
        inputs: &[],
        creates: t("Nothing in the part: a setting of this session.", "Parçada hiçbir şey: bu oturumun bir ayarı."),
        shortcuts: NONE,
        tips: t(
            "Existing points always win over the grid and are snapped to even when this is off. Hold Shift while a creation tool indicates a point to turn SmartPick off: the point lands where it is clicked, with nothing snapped or detected.",
            "Var olan noktalar her zaman ızgaraya üstün gelir ve bu kapalıyken de yakalanır. SmartPick'i kapatmak için bir oluşturma aracı nokta gösterirken Shift'i basılı tutun: nokta tıklandığı yere düşer, hiçbir şey yakalanmaz veya algılanmaz.",
        ),
        dev: GRID_DEV,
    },
    ToolHelp {
        id: "grid_display",
        summary: t("Shows or hides the Sketcher grid.", "Sketcher ızgarasını gösterir veya gizler."),
        when: t("To unclutter the view.", "Görünümü sadeleştirmek için."),
        steps: &[t(
            "Click it to switch it on or off; the running tool goes on.",
            "Açmak veya kapatmak için tıklayın; çalışan araç sürer.",
        )],
        inputs: &[],
        creates: t("Nothing in the part: a setting of this session.", "Parçada hiçbir şey: bu oturumun bir ayarı."),
        shortcuts: NONE,
        tips: t(
            "Snapping does not depend on whether the grid is drawn. When zoomed out, only every n-th line is drawn so it stays readable.",
            "Yakalama ızgaranın çizilip çizilmemesine bağlı değildir. Uzaklaşınca okunur kalması için yalnızca her n'inci çizgi çizilir.",
        ),
        dev: GRID_DEV,
    },
    ToolHelp {
        id: "grid_options",
        summary: t(
            "Sets the grid's primary spacing and graduations (the snap step is their ratio).",
            "Izgaranın ana aralığını ve bölüntü sayısını ayarlar (yakalama adımı oranlarıdır).",
        ),
        when: t("To snap to a coarser or finer step.", "Daha kaba veya ince bir adıma yakalamak için."),
        steps: &[t(
            "Click Grid Options, change the values, press OK (or Cancel).",
            "Izgara Seçenekleri'ne tıklayın, değerleri değiştirin, Tamam'a (veya İptal'e) basın.",
        )],
        inputs: &[
            t("Primary spacing: distance between main lines, 0.001 to 1000000 mm (default 100 mm).", "Ana aralık: ana çizgiler arası mesafe, 0,001 ile 1000000 mm (varsayılan 100 mm)."),
            t("Graduations: divisions of the primary spacing, 1 to 100 (default 10, so a 10 mm step).", "Bölüntü sayısı: ana aralığın bölümleri, 1 ile 100 (varsayılan 10, yani 10 mm adım)."),
        ],
        creates: t("Nothing in the part: a setting of this session.", "Parçada hiçbir şey: bu oturumun bir ayarı."),
        shortcuts: t("Enter is OK, Esc is Cancel.", "Enter Tamam, Esc İptal'dir."),
        tips: t("Values out of range are refused with a message.", "Aralık dışındaki değerler bir iletiyle reddedilir."),
        dev: Dev {
            code: "commands::sketch_grid::GridOptions (Command)",
            files: &["crates/kangal-cmd-sketch/src/commands/sketch_grid.rs", COMMAND],
            events: "run; set_field (f_grid_primary, f_grid_graduations); ok / cancel",
            data: "cx.grid.primary, cx.grid.graduations",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_sketch_tools_tests.rs::the_grid_options_dialog_sets_the_snap_step"],
            notes: &[],
        },
    },
    ToolHelp {
        id: "geometrical_constraints",
        summary: t(
            "Lets the creation tools add geometrical constraints (coincidence, horizontal, tangency) as they draw.",
            "Oluşturma araçlarının çizerken geometrik kısıtlar (çakışıklık, yatay, teğetlik) eklemesine izin verir.",
        ),
        when: t(
            "Turn it off to draw loose geometry and constrain it yourself afterwards.",
            "Serbest geometri çizip sonra kendiniz kısıtlamak için kapatın.",
        ),
        steps: &[t(
            "Click it to switch it on or off; the running tool goes on.",
            "Açmak veya kapatmak için tıklayın; çalışan araç sürer.",
        )],
        inputs: &[],
        creates: t("Nothing in the part: a setting of this session.", "Parçada hiçbir şey: bu oturumun bir ayarı."),
        shortcuts: NONE,
        tips: t(
            "It governs every tool of the create groups and Offset. The constraint tools, trims and transformations are not affected. Points still snap; only the constraint is left out.",
            "Oluşturma gruplarındaki her aracı ve Offset'i yönetir. Kısıt araçları, kırpmalar ve dönüşümler etkilenmez. Noktalar yine yakalanır; yalnızca kısıt eklenmez.",
        ),
        dev: TOGGLE_DEV,
    },
    ToolHelp {
        id: "dimensional_constraints",
        summary: t(
            "Lets the creation tools turn typed values (a length, a radius) into dimensions.",
            "Oluşturma araçlarının yazılan değerleri (uzunluk, yarıçap) ölçülere çevirmesine izin verir.",
        ),
        when: t(
            "Turn it off to type exact sizes without leaving dimensions behind.",
            "Arkada ölçü bırakmadan tam boyut yazmak için kapatın.",
        ),
        steps: &[t(
            "Click it to switch it on or off; the running tool goes on.",
            "Açmak veya kapatmak için tıklayın; çalışan araç sürer.",
        )],
        inputs: &[],
        creates: t("Nothing in the part: a setting of this session.", "Parçada hiçbir şey: bu oturumun bir ayarı."),
        shortcuts: NONE,
        tips: t(
            "The typed value still sizes the element. The Constraint tool still makes dimensions.",
            "Yazılan değer elemanı yine boyutlandırır. Constraint aracı yine ölçü oluşturur.",
        ),
        dev: TOGGLE_DEV,
    },
    ToolHelp {
        id: "cut_part_by_sketch",
        summary: en("While a sketch is edited, cuts away from the picture what lies in front of its plane; the cut is filled and hatched."),
        when: en("To draw on a plane inside the part: a rib in a housing, a pocket seen from its section."),
        steps: &[en("Click it to switch it on or off; the running tool goes on.")],
        inputs: &[],
        creates: en("Nothing in the part: only the picture is cut, by the live section of the view."),
        shortcuts: NONE,
        tips: en("The section you had set comes back when the sketch is left or the toggle is switched off. While it is on, Section in the view tools still changes it, for example to look from the other side. Hidden edges are not picked."),
        dev: Dev {
            code: "GridSettings (command/display.rs); Session::follow_sketch_cut",
            files: &["crates/kangal-model/src/command/display.rs", "crates/kangal-core/src/session/sketch_cut.rs"],
            events: "run (toggle); checked",
            data: "cx.grid.cut_part; cx.view.section (session)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_sketch_view_tests.rs::the_part_is_cut_by_the_sketch_plane_while_the_sketch_is_edited"],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "pale_part_in_sketch",
        summary: en("While a sketch is edited, draws the bodies see-through, so that the lines of the sketch stand out."),
        when: en("To draw on or inside a part and still see where its material is."),
        steps: &[en("Click it to switch it on or off; the running tool goes on.")],
        inputs: &[],
        creates: en("Nothing in the part: only the picture changes."),
        shortcuts: NONE,
        tips: en("It is off again in the next start of the program. Hide Part while Sketching takes its place when switched on."),
        dev: BODIES_DEV,
    },
    ToolHelp {
        id: "hide_part_in_sketch",
        summary: en("While a sketch is edited, does not draw the bodies at all."),
        when: en("To work on a crowded sketch alone."),
        steps: &[en("Click it to switch it on or off; the running tool goes on.")],
        inputs: &[],
        creates: en("Nothing in the part: the bodies come back when the sketch is left."),
        shortcuts: NONE,
        tips: en("What is hidden cannot be projected; use Pale Part while Sketching for that."),
        dev: BODIES_DEV,
    },
    ToolHelp {
        id: "show_geometrical",
        summary: en("Shows or hides the symbols of the geometrical constraints of the sketch being edited."),
        when: en("To read the dimensions of a crowded sketch."),
        steps: &[en("Click it to switch it on or off; the running tool goes on.")],
        inputs: &[],
        creates: en("Nothing: the constraints stay and go on holding."),
        shortcuts: NONE,
        tips: en("A hidden symbol cannot be picked in the view; the tree still lists the constraint. Tools > Options > Sketcher hides all symbols for good."),
        dev: Dev {
            code: "GridSettings (command/display.rs); viewport::sketcher::shown",
            files: &["crates/kangal-model/src/command/display.rs", "crates/kangal-app/src/viewport/sketcher.rs"],
            events: "run (toggle); checked",
            data: "cx.grid.show_geometric (session)",
            kernel: "",
            tests: &["crates/kangal-app/src/app/tests/constraints.rs::the_symbols_and_the_dimensions_are_hidden_apart"],
            notes: &["docs/design/sketch-options.md"],
        },
    },
    ToolHelp {
        id: "show_dimensional",
        summary: en("Shows or hides the dimensions of the sketch being edited."),
        when: en("To see the shape and its geometrical constraints without the values."),
        steps: &[en("Click it to switch it on or off; the running tool goes on.")],
        inputs: &[],
        creates: en("Nothing: the dimensions stay and go on holding."),
        shortcuts: NONE,
        tips: en("A hidden value cannot be picked in the view; the tree still lists it."),
        dev: Dev {
            code: "GridSettings (command/display.rs); viewport::sketcher::shown",
            files: &["crates/kangal-model/src/command/display.rs", "crates/kangal-app/src/viewport/sketcher.rs"],
            events: "run (toggle); checked",
            data: "cx.grid.show_dimensional (session)",
            kernel: "",
            tests: &["crates/kangal-app/src/app/tests/constraints.rs::the_symbols_and_the_dimensions_are_hidden_apart"],
            notes: &["docs/design/sketch-options.md"],
        },
    },
];
