// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Tools > Update Diagnosis (the update engine).

use super::{en, t, Dev, ToolHelp};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "update_diagnosis",
    summary: t(
        "Lists the features that could not be updated, each with the reason, and lets you redefine, deactivate, isolate or delete one.",
        "Güncellenemeyen özellikleri, her birinin nedeniyle listeler; birini yeniden tanımlamanızı, devre dışı bırakmanızı, bağını koparmanızı veya silmenizi sağlar.",
    ),
    when: t(
        "It opens by itself when a change leaves a feature failed that was not failed before (also right after opening a file). Open it from the Tools menu to see the failures again.",
        "Bir değişiklik daha önce hatasız olan bir özelliği hatalı bıraktığında kendiliğinden açılır (bir dosya açıldıktan hemen sonra da). Hataları yeniden görmek için Araçlar menüsünden açın.",
    ),
    steps: &[
        t(
            "Tools > Update Diagnosis.... The window lists each failed feature with the reason, in the order of the tree.",
            "Araçlar > Güncelleme Tanılaması.... Pencere her hatalı özelliği nedeniyle, ağaçtaki sırayla listeler.",
        ),
        t(
            "Click a row to select it. Edit... closes the window and opens the feature's dialog (a sketch opens in the Sketcher).",
            "Bir satırı seçmek için tıklayın. Düzenle... pencereyi kapatır ve özelliğin penceresini açar (bir sketch, Sketcher'da açılır).",
        ),
        t(
            "Delete deletes the selected feature as Delete does (with the features that need it; one undo step). The window keeps the failures that are left and closes when none is.",
            "Sil, seçili özelliği Sil komutu gibi siler (ona bağlı özelliklerle birlikte; tek geri alma adımı). Pencere kalan hataları gösterir, hiç kalmadığında kapanır.",
        ),
        t(
            "Deactivate deactivates the selected feature; it is kept but no longer a failure. Isolate cuts a sketch from the 3D geometry its projected and intersected elements follow: they stay where they are as ordinary geometry (one undo step); it is offered for such sketches, and for a plane, line or point of External References whose source in another component is gone: it keeps its place and moves into an Isolated External References geometrical set.",
            "Devre dışı bırak, seçili özelliği devre dışı bırakır; özellik kalır ama artık hata sayılmaz. Bağı Kopar, bir sketch'i projeksiyon ve kesişim elemanlarının izlediği 3B geometriden ayırır: elemanlar olduğu yerde sıradan geometri olarak kalır (tek geri alma adımı); yalnızca böyle sketch'lerde sunulur.",
        ),
        t(
            "In a product the rows are the assembly constraints Update could not apply (conflicting) or whose elements are gone (broken): Edit opens the constraint's dialog, Deactivate and Delete act on it as in the tree.",
            "Bir üründe satırlar, Güncelle'nin uygulayamadığı (çelişkili) ya da elemanları kaybolmuş (kopuk) montaj kısıtlarıdır: Düzenle kısıtın penceresini açar, Devre dışı bırak ve Sil ağaçtaki gibi çalışır.",
        ),
        en("Mend Picks... opens Mend Lost Picks when features have lost the face, edge or corner they were made on."),
        t("Close closes the window.", "Kapat pencereyi kapatır."),
    ],
    inputs: &[
        t(
            "Greyed out while every feature is up to date.",
            "Bütün özellikler güncelken soluk görünür.",
        ),
        t(
            "It never opens by itself while a tool's dialog is open or in the Sketcher, and not twice for the same failures.",
            "Bir aracın penceresi açıkken veya Sketcher'dayken kendiliğinden açılmaz; aynı hatalar için iki kez açılmaz.",
        ),
    ],
    creates: t(
        "Nothing; Delete changes the part as Delete does.",
        "Hiçbir şey; Sil, parçayı Sil komutu gibi değiştirir.",
    ),
    shortcuts: t(
        "No shortcut of its own; Esc closes the window.",
        "Kendi kısayolu yok; Esc pencereyi kapatır.",
    ),
    tips: t(
        "The update stops at a failure: the features after the failed one in its body, and every feature that reads a failed or not updated one, are not updated (an amber mark in the tree, no failure of their own), and the body shows the result of its last good feature. Other bodies and geometrical sets that do not read them still update. Once the failure is fixed (Edit, Deactivate, Isolate or Delete), the next update brings them back, and a failure further on, if any, is listed then. A sketch whose constraints can no longer all be met (a formula or a parameter moved a dimension against another) is an update error naming the conflicting constraints: its geometry is not solved and the features made from it fail; Edit opens it in the Sketcher, where the conflict is red. Only the features whose inputs changed are updated again, so undo and redo are immediate. A warning is not a failure: the feature keeps its result (stale Control Points edits, an option left out) and is drawn yellow in the tree and in the window, which does not open for warnings alone. Agents read get_state (failed_features, warned_features, update_diagnosis with each row's warning, a tree row's update_error or update_warning, a sketch's unsolved) and use the update_diagnosis tool.",
        "Güncelleme bir hatada durur: gövdesinde hatalı özellikten sonraki özellikler ve hatalı ya da güncellenmemiş bir özelliği okuyan her özellik güncellenmez (ağaçta turuncu bir işaret, kendilerine ait bir hata yok); gövde son sağlam özelliğinin sonucunu gösterir. Onları okumayan diğer gövdeler ve geometrik kümeler yine güncellenir. Hata giderildiğinde (Düzenle, Devre dışı bırak, Bağı Kopar veya Sil) sonraki güncelleme onları geri getirir; ilerideki bir hata varsa o zaman listelenir. Kısıtlarının hepsi artık sağlanamayan bir sketch (bir formül veya parametre bir ölçüyü başka bir ölçüyle çelişecek şekilde değiştirdi) çakışan kısıtları adıyla veren bir güncelleme hatasıdır: geometrisi çözülmez ve ondan yapılan özellikler hata verir; Düzenle onu Sketcher'da açar, çakışma orada kırmızıdır. Yalnızca girdileri değişen özellikler yeniden güncellenir; bu yüzden geri alma ve yineleme anında olur. Uyarı bir hata değildir: özellik sonucunu korur (eskimiş Kontrol Noktaları düzenlemeleri, atlanan bir seçenek) ve ağaçta ve pencerede sarı çizilir; pencere yalnızca uyarılar için açılmaz. Ajanlar get_state (failed_features, warned_features, her satırın warning alanıyla update_diagnosis, bir ağaç satırının update_error veya update_warning alanı, bir sketch'in unsolved alanı) okur ve update_diagnosis aracını kullanır.",
    ),
    dev: Dev {
        code: "update::UpdateCache (feature results by content key) and build::build_cached; Session::rebuild / note_failures and the window state in session_update.rs; the window in update_diagnosis.rs",
        files: &[
            "crates/kangal-model/src/update.rs",
            "crates/kangal-model/src/build/mod.rs",
            "crates/kangal-core/src/session_update.rs",
            "crates/kangal-app/src/update_diagnosis.rs",
            "docs/design/features.md",
        ],
        events: "run(\"update_diagnosis\"); diagnosis_select, diagnosis_edit, diagnosis_deactivate, diagnosis_isolate, diagnosis_mend, diagnosis_delete, diagnosis_close; MCP get_state (failed_features, warned_features, not_updated_features), update_diagnosis",
        data: "Session::update (memory only, never in the document): the cache, the known failures, the window",
        kernel: "",
        tests: &[
            "crates/kangal-commands/tests/general/session_update_tests.rs::after_random_edits_the_incremental_update_equals_a_full_build",
            "crates/kangal-commands/tests/general/session_update_tests.rs::an_edit_runs_only_the_features_that_depend_on_it",
            "crates/kangal-commands/tests/general/session_update_tests.rs::the_window_opens_on_a_new_failure_and_lists_it_with_its_reason",
            "crates/kangal-commands/tests/general/session_update_tests.rs::edit_redefines_the_feature_and_delete_deletes_it",
            "crates/kangal-commands/tests/general/session_update_tests.rs::the_update_stops_at_a_failure_and_other_bodies_go_on",
            "crates/kangal-commands/tests/general/session_update_tests.rs::what_reads_a_failure_is_not_updated",
            "crates/kangal-commands/tests/sketch/session_projection_tests.rs::a_lost_source_keeps_the_element_and_reports_the_sketch",
            "crates/kangal-app/src/app_update_tests.rs::the_update_diagnosis_window_deletes_the_selected_feature",
            "crates/kangal-mcp/tests/tools/settings.rs::an_agent_reads_and_answers_the_update_diagnosis",
        ],
        notes: &["docs/design/features.md"],
    },
},
// Manual update.
ToolHelp {
    id: "update",
    summary: t(
        "Updates the part: runs the features marked to update while Tools > Options > Part infrastructure > Update is Manual.",
        "Parçayı günceller: Araçlar > Seçenekler > Parça altyapısı > Güncelleme Elle iken güncellenecek olarak işaretli özellikleri çalıştırır.",
    ),
    when: t(
        "In Manual update mode, after changing features (a length, a sketch, a deactivation): the tree marks them and the features that depend on them, and the view keeps the last built shape until you update.",
        "Elle güncelleme kipinde, özellikleri değiştirdikten sonra (bir uzunluk, bir sketch, devre dışı bırakma): ağaç onları ve onlara bağlı özellikleri işaretler; görünüm siz güncelleyene kadar son kurulan şekli tutar.",
    ),
    steps: &[
        t(
            "Tools > Options > Part infrastructure: set Update to Manual.",
            "Araçlar > Seçenekler > Parça altyapısı: Güncelleme'yi Elle yapın.",
        ),
        t(
            "Change features as usual. Their tree icons get the to-update mark; the Update button in the quick access bar is enabled.",
            "Özellikleri her zamanki gibi değiştirin. Ağaç simgeleri güncellenecek işaretini alır; hızlı erişim çubuğundaki Güncelle düğmesi etkinleşir.",
        ),
        t(
            "Press Update (Ctrl+U, the quick access bar or Edit > Update). The marked features run and the marks go.",
            "Güncelle'ye basın (Ctrl+U, hızlı erişim çubuğu veya Düzen > Güncelle). İşaretli özellikler çalışır, işaretler kalkar.",
        ),
    ],
    inputs: &[
        t(
            "Greyed out while nothing is to be updated (always in Automatic mode). In a drawing also the views selected: they are projected again although their part has not changed.",
            "Güncellenecek bir şey yokken soluk görünür (Otomatik kipte her zaman).",
        ),
        t(
            "A feature added, deleted or moved updates at once, with everything marked.",
            "Eklenen, silinen veya taşınan bir özellik, işaretli olan her şeyle birlikte hemen güncellenir.",
        ),
    ],
    creates: t(
        "Nothing; the shown shape becomes the one the features define.",
        "Hiçbir şey; gösterilen şekil özelliklerin tanımladığı şekil olur.",
    ),
    shortcuts: t("Ctrl+U.", "Ctrl+U."),
    tips: t(
        "Saving, exporting and measuring work while the part is not updated: saving writes the definitions, exporting and measuring use the last built shape. Undo back to the built state clears the marks. A long update (Update, opening a file, the OK of a feature, Finish Sketch) shows a progress window with the feature being updated (i of n) and Cancel; the window stays responsive. Cancel or Esc stops the update after the feature being computed: the features after it are marked to update and Update finishes them (also in Automatic mode). Agents read get_state (needs_update, to_update) and run the command update.",
        "Parça güncel değilken kaydetme, dışa aktarma ve ölçme çalışır: kaydetme tanımları yazar, dışa aktarma ve ölçme son kurulan şekli kullanır. Kurulan duruma geri almak işaretleri kaldırır. Ajanlar get_state (needs_update, to_update) okur ve update komutunu çalıştırır.",
    ),
    dev: Dev {
        code: "Session::defer_update / needs_update / to_update in session_update.rs; Session::refresh runs the update or defers it; Options::manual_update",
        files: &[
            "crates/kangal-core/src/session_update.rs",
            "crates/kangal-core/src/options/mod.rs",
            "crates/kangal-base/src/progress.rs",
            "crates/kangal-app/src/long_ops.rs",
            "docs/design/long-operations.md",
            "crates/kangal-app/src/tree_icons.rs",
            "docs/design/features.md",
        ],
        events: "run(\"update\"); MCP get_state.needs_update, run_command update",
        data: "Session::update.pending (memory only): the features to update",
        kernel: "",
        tests: &[
            "crates/kangal-commands/tests/general/session_update_tests.rs::manual_update_marks_what_a_change_touches_and_update_runs_it",
            "crates/kangal-commands/tests/general/session_update_tests.rs::a_new_feature_updates_at_once_in_manual_mode",
            "crates/kangal-app/src/app_update_tests.rs::the_update_button_runs_a_manual_update",
            "crates/kangal-mcp/tests/tools/settings.rs::an_agent_runs_a_manual_update",
            "crates/kangal-commands/tests/general/session_update_tests.rs::an_interrupted_update_leaves_the_rest_not_updated_and_update_finishes_it",
            "crates/kangal-app/src/app_long_ops_tests.rs::cancel_interrupts_the_open_of_a_long_plate_and_update_finishes_it",
            "crates/kangal-app/src/app_long_ops_tests.rs::a_product_of_three_plates_opens_with_frames_and_progress",
        ],
        notes: &[
            "docs/design/features.md",
            "docs/design/options.md",
            "docs/design/long-operations.md",
        ],
    },
},
// Kept geometry (docs/design/kept-geometry.md).
ToolHelp {
    id: "compute_again",
    summary: en("Computes every feature of the part, or of every part of the product, again and replaces the geometry kept of it."),
    when: en("A file opens with the shape it was saved with, also when an earlier version of the program made that; the status line then says so. This takes nothing of what was kept: use it to see what the features make now."),
    steps: &[en("Edit > Compute Again. A long part shows its progress; Cancel stops as in Update.")],
    inputs: &[en("Greyed out in a sketch, and in documents other than parts and products.")],
    creates: en("Nothing; no undo step. The part is not changed."),
    shortcuts: en("None."),
    tips: en("Not needed after an edit: what an edit changes is always computed. Save afterwards to give the new shape to the file. Tools > Options > Files switches keeping geometry off, says whether it lies beside the saved parts too, and how much room the rest may take."),
    dev: Dev {
        code: "Session::compute_again in session_kept_geometry.rs: empties UpdateCache and the store's entry, then the ordinary update",
        files: &[
            "crates/kangal-model/src/kept_geometry/mod.rs",
            "crates/kangal-core/src/session_kept_geometry.rs",
            "crates/kangal-core/src/workspace_kept.rs",
            "crates/kangal-mcp/src/geometry_store.rs",
        ],
        events: "run(\"compute_again\")",
        data: "Session::update.geometry; files beside the parts and in the user's cache folder, never in the document",
        kernel: "stored: bodies and meshes as bytes",
        tests: &[
            "crates/kangal-commands/tests/general/kept_geometry_tests.rs::compute_again_runs_every_feature_and_keeps_the_result",
            "crates/kangal-commands/tests/general/kept_geometry_tests.rs::a_part_saved_by_another_version_opens_as_saved",
        ],
        notes: &["docs/design/kept-geometry.md", "docs/format/kgeom.md"],
    },
}, ToolHelp {
        id: "mend_picks",
        summary: en("Gives new faces, edges and corners to all features that lost theirs, in one go."),
        when: en("A sketch was drawn anew, a feature was replaced or a newer version of an imported solid was read, and fillets, sketches or holes no longer find the element they were made on."),
        steps: &[
            en("Tools > Mend Lost Picks..., or Mend Picks... in Update Diagnosis."),
            en("The list shows every lost pick by the features that use it. A point and an outline in the view show where it lay. A line leads to the element proposed for it."),
            en("Click a row to look at it. For one that is not certain, click the new element in the view, or in the list It could be."),
            en("Empty the box New element to leave a pick as it is."),
            en("Press OK. All features take their new elements at once."),
        ],
        inputs: &[
            en("Lost picks: a green sign is one with a new element, a yellow one could be several, a red one has nothing like it near."),
            en("New element: a face for a face, an edge for an edge, a corner for a corner."),
            en("It could be: what is most like the lost one, the likeliest first."),
            en("Propose: how clear it must be that an element is the lost one before it is proposed."),
        ],
        creates: en("Nothing new: the features refer to the new elements. One undo step."),
        shortcuts: en("Enter is OK. Escape leaves everything as it was."),
        tips: en("The body is compared with what it was when the feature last went well, by place, size, direction, radius and neighbours. After the file was closed only what each pick says of itself is left, so more is asked. Nothing is mended without OK. Picks of analyses, products and drawings are mended in their own dialogs."),
        dev: Dev {
            code: "commands::mend_picks::MendPicks; lost_picks::lost_picks, Document::mend_picks, Build::remember_good; matching::matched",
            files: &[
                "crates/kangal-cmd-general/src/commands/mend_picks.rs",
                "crates/kangal-model/src/lost_picks.rs",
                "crates/kangal-model/src/matching/mod.rs",
                "crates/kangal-model/src/matching/faces.rs",
                "crates/kangal-model/src/matching/assign.rs",
                "crates/kangal-model/src/replace_solid.rs",
            ],
            events: "run(\"mend_picks\") or diagnosis_mend; set_field f_mend_lost / f_mend_near (rows), f_mend_new, f_mend_care; click_sub; ok / cancel. MCP: update_diagnosis mend",
            data: "the references of the features; Build::last_good (memory only)",
            kernel: "",
            tests: &[
                "crates/kangal-model/src/matching/tests.rs::a_moved_hole_and_a_longer_plate_are_proposed",
                "crates/kangal-model/src/matching/tests.rs::two_as_near_as_each_other_are_asked_about",
                "crates/kangal-commands/tests/general/session_mend_picks_tests.rs::a_sketch_drawn_anew_is_mended_with_one_ok",
                "crates/kangal-commands/tests/general/session_mend_picks_tests.rs::after_reopening_what_is_not_certain_is_asked",
                "crates/kangal-commands/tests/general/session_import_tests.rs::faces_in_another_order_keep_what_stands_on_them",
            ],
            notes: &["docs/design/naming.md"],
        },
    },
];
