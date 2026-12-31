// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: commands available in every workbench (files, edit, view,
//! display, selection).

use super::{en, t, Dev, ToolHelp, NONE};

const SESSION: &str = "crates/kangal-core/src/session/mod.rs";
const COMMAND: &str = "crates/kangal-core/src/command/mod.rs";
const DOC: &str = "crates/kangal-model/src/doc/mod.rs";
const FILES: &str = "crates/kangal-app/src/files.rs";
const VIEWPORT: &str = "crates/kangal-app/src/viewport/mod.rs";
const APP: &str = "crates/kangal-app/src/app/mod.rs";
const WORKSPACE: &str = "crates/kangal-core/src/workspace.rs";

const FILE_EVENTS: &str =
    "run; answer (the save question); the front end reports opened / saved / \
                           file_cancelled / file_failed after doing the FileRequest";

const VIEW_DEV: Dev = Dev {
    code: "Session::run asks through cx.request_view (ViewRequest); the view animates the camera \
           (Viewport::apply_view_request)",
    files: &[SESSION, COMMAND, VIEWPORT],
    events: "run",
    data: "none (camera only, not part of the document)",
    kernel: "",
    tests: &[
        "crates/kangal-app/src/app/tests/ribbon.rs::the_navigation_bar_works_and_leaves_the_rest_of_the_view_alone",
    ],
    notes: &["docs/adr/0006-window-layout.md"],
};

const VIEW_STEPS: &[super::Text] = &[t(
    "Click the button in the navigation bar at the bottom of the 3D view (or View menu). The view turns smoothly; nothing in the part changes.",
    "3B görünümün altındaki gezinme çubuğunda (veya Görünüm menüsünde) düğmeye tıklayın. Görünüm yumuşakça döner; parçada hiçbir şey değişmez.",
)];

const VIEW_TIPS: super::Text = t(
    "Mouse: middle drag pans, middle + left (or right) drag rotates, middle then left/right up-down zooms, the wheel zooms about the cursor, a middle click centres on the point under the cursor.",
    "Fare: orta tuşla sürükleme kaydırır, orta + sol (veya sağ) sürükleme döndürür, orta tuş sonra sol/sağ ile yukarı-aşağı yakınlaştırır, tekerlek imlecin olduğu yere yakınlaştırır, orta tık imlecin altındaki noktayı merkez yapar.",
);

/// A standard view entry: summary in both languages.
const fn view(id: &'static str, en: &'static str, tr: &'static str) -> ToolHelp {
    ToolHelp {
        id,
        summary: t(en, tr),
        when: t(
            "To look at the part from a standard direction.",
            "Parçaya standart bir yönden bakmak için.",
        ),
        steps: VIEW_STEPS,
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: VIEW_TIPS,
        dev: VIEW_DEV,
    }
}

const MODE_DEV: Dev = Dev {
    code: "Display::apply / Display::checked (command/display.rs), handled in Session::run before the \
           running command is touched",
    files: &[COMMAND, SESSION, VIEWPORT, "crates/kangal-app/src/gpu.rs"],
    events: "run; checked tells the front end which choice is on",
    data: "cx.display (session setting, not saved in the document)",
    kernel: "",
    tests: &[
        "crates/kangal-commands/tests/general/base/selection.rs::view_modes_and_render_style_are_choices",
        "crates/kangal-app/src/app/tests/picking.rs::picking_works_in_perspective_and_wireframe_has_no_faces",
    ],
    notes: &["docs/design/renderer.md"],
};

const MODE_STEPS: &[super::Text] = &[t(
    "Click it in the navigation bar (DISPLAY) or the View menu. The running command goes on.",
    "Gezinme çubuğunda (GÖSTERİM) veya Görünüm menüsünde tıklayın. Çalışan komut sürer.",
)];

const FILTER_STEPS: &[super::Text] = &[
            t(
                "Click the filter in the FILTER group at the right of the ribbon to switch it off (or on again). Lit means allowed.",
                "Şeridin sağındaki FİLTRE grubunda filtreye tıklayarak kapatın (veya yeniden açın). Yanık olan izinlidir.",
            ),
            t(
                "Clicks and selection traps in the 3D view then skip that kind of object. The specification tree always selects.",
                "3B görünümdeki tıklamalar ve seçim tuzakları artık o türü atlar. Belirtim ağacı her zaman seçer.",
            ),
        ];

/// A display choice (view mode, render style).
const fn mode(id: &'static str, en: &'static str, tr: &'static str) -> ToolHelp {
    ToolHelp {
        id,
        summary: t(en, tr),
        when: t(
            "To change how solids are drawn; it is a choice: one of its group is on.",
            "Katıların nasıl çizildiğini değiştirmek için; bir seçimdir: grubundan biri açıktır.",
        ),
        steps: MODE_STEPS,
        inputs: &[],
        creates: t(
            "Nothing in the part: a display setting of this session.",
            "Parçada hiçbir şey: bu oturumun bir görüntü ayarı.",
        ),
        shortcuts: NONE,
        tips: NONE,
        dev: MODE_DEV,
    }
}

const FILTER_DEV: Dev = Dev {
    code:
        "SelectionFilter::flag_mut / allows (command/selection.rs); Session::pickable checks it for clicks \
           and trap selection",
    files: &[COMMAND, SESSION, VIEWPORT],
    events: "run (toggle); checked",
    data: "cx.filter (session setting)",
    kernel: "",
    tests: &[
        "crates/kangal-commands/tests/general/base/selection.rs::the_user_selection_filter_limits_what_can_be_picked",
        "crates/kangal-app/src/app/tests/picking.rs::selection_filter_buttons_change_what_a_click_picks",
    ],
    notes: &[],
};

/// A User Selection Filter toggle.
const fn filter(id: &'static str, en: &'static str, tr: &'static str) -> ToolHelp {
    ToolHelp {
        id,
        summary: t(en, tr),
        when: t(
            "When a click in the 3D view keeps picking the wrong kind of object (a face instead of its edge, for example).",
            "3B görünümde bir tıklama yanlış türde nesne seçtiğinde (örneğin kenar yerine yüz).",
        ),
        steps: FILTER_STEPS,
        inputs: &[],
        creates: t(
            "Nothing in the part: a selection setting of this session.",
            "Parçada hiçbir şey: bu oturumun bir seçim ayarı.",
        ),
        shortcuts: NONE,
        tips: t(
            "Switching a filter does not end the running command.",
            "Bir filtreyi değiştirmek çalışan komutu bitirmez.",
        ),
        dev: FILTER_DEV,
    }
}

const TRAP_DEV: Dev = Dev {
    code: "TrapMode::apply / checked (command/selection.rs); the view draws the rectangle and reports \
           Session::select_trapped",
    files: &[COMMAND, SESSION, VIEWPORT],
    events: "run (choice); select_trapped(items, additive)",
    data: "cx.trap (session setting); cx.selection",
    kernel: "",
    tests: &[
        "crates/kangal-commands/tests/general/base/selection.rs::trapped_items_replace_or_extend_the_selection",
        "crates/kangal-app/src/app/tests/picking.rs::a_rectangle_trap_selects_what_lies_inside_or_crosses_it",
    ],
    notes: &[],
};

const TREE_DEV: Dev = Dev {
    code: "Session::run: Display::apply (view_specifications), cx.tree_focus (center_graph), \
           ViewRequest::ReframeOn (reframe_on)",
    files: &[SESSION, COMMAND, APP],
    events: "run",
    data: "cx.display.tree, cx.tree_focus, cx.view_requests (session state)",
    kernel: "",
    tests: &[
        "crates/kangal-commands/tests/general/base/selection.rs::tree_commands_specifications_center_graph_reframe_on",
        "crates/kangal-app/src/app/tests/picking.rs::the_tree_floats_over_the_view_collapses_hides_and_zooms",
        "crates/kangal-app/src/app/tests/picking.rs::reframe_on_from_the_tree_centres_the_feature",
    ],
    notes: &[],
};

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "new",
        summary: t("Starts a new, empty part as another document.", "Başka bir belge olarak yeni, boş bir parça başlatır."),
        when: t("To begin another part.", "Başka bir parçaya başlamak için."),
        steps: &[
            t("Click New in quick access or the File menu (Ctrl+N).", "Hızlı erişimde veya Dosya menüsünde Yeni'ye tıklayın (Ctrl+N)."),
            t(
                "The new part (Part2, Part3, ...) becomes the active document; the documents open before stay open and are listed in the Window menu.",
                "Yeni parça (Part2, Part3, ...) etkin belge olur; önceden açık belgeler açık kalır ve Pencere menüsünde listelenir.",
            ),
        ],
        inputs: &[],
        creates: t(
            "A new document with the xy, yz and zx planes and PartBody.",
            "xy, yz, zx düzlemleri ve PartBody içeren yeni bir belge.",
        ),
        shortcuts: t("Ctrl+N", "Ctrl+N"),
        tips: t(
            "The new document has its own undo history and journal; the clipboard, the options and the shortcuts are shared.",
            "Yeni belgenin kendi geri alma geçmişi ve günlüğü vardır; pano, seçenekler ve kısayollar ortaktır.",
        ),
        dev: Dev {
            code: "Workspace::run(\"new\") -> Workspace::new_document (a new Session, made active)",
            files: &[WORKSPACE, SESSION, DOC],
            events: FILE_EVENTS,
            data: "Document::new()",
            kernel: "",
            tests: &[
                "crates/kangal-commands/src/core_tests/workspace_tests.rs::new_adds_a_document_and_makes_it_active",
                "crates/kangal-app/src/app/tests/files.rs::file_menu_saves_opens_another_document_and_reopens",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "open",
        summary: t("Opens a part file (.kpart).", "Bir parça dosyası (.kpart) açar."),
        when: t("To continue work saved earlier.", "Daha önce kaydedilmiş bir işe devam etmek için."),
        steps: &[
            t("Click Open... in quick access or the File menu (Ctrl+O).", "Hızlı erişimde veya Dosya menüsünde Aç...'a tıklayın (Ctrl+O)."),
            t(
                "Choose the file: a file dialog on the desktop, an upload in the browser.",
                "Dosyayı seçin: masaüstünde dosya iletişim kutusu, tarayıcıda yükleme.",
            ),
        ],
        inputs: &[],
        creates: t(
            "The file opens as another document and becomes the active one; the view fits the part. A file that is already open is made active instead of opened twice. When the file was changed or saved over since, what is in the file counts: it is read again, or opened as the other document it now is; the older one stays open without a file. With unsaved changes in the open document nothing is opened and the message says why.",
            "Dosya başka bir belge olarak açılır ve etkin belge olur; görünüm parçaya sığar. Zaten açık olan bir dosya ikinci kez açılmaz, etkin yapılır. Dosya bu arada değiştiyse ya da üzerine kaydedildiyse dosyadaki geçerlidir: yeniden okunur ya da artık olduğu öteki belge olarak açılır; eskisi dosyasız olarak açık kalır. Açık belgede kaydedilmemiş değişiklikler varsa hiçbir şey açılmaz ve ileti nedenini söyler.",
        ),
        shortcuts: t("Ctrl+O", "Ctrl+O"),
        tips: t(
            "Damaged files and files from a newer OpenKangal are refused with a message; the current part stays. A file whose update is long (a product's parts are opened and updated one after another) shows a progress window with the feature being updated and Cancel: Cancel or Esc opens the rest without updating it, and Update finishes it.",
            "Bozuk dosyalar ve daha yeni bir OpenKangal'dan gelen dosyalar bir iletiyle reddedilir; geçerli parça kalır.",
        ),
        dev: Dev {
            code: "Workspace::run(\"open\") -> cx.file_request = FileRequest::Open; the front end answers \
                   Workspace::opened(text, location), which adds a Session (Session::opened)",
            files: &[WORKSPACE, SESSION, DOC, FILES],
            events: FILE_EVENTS,
            data: "Document::from_json (FORMAT_VERSION)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/base/files.rs::save_then_open_restores_the_document",
                "crates/kangal-commands/tests/general/base/files.rs::invalid_and_newer_files_are_refused_with_a_notice",
                "crates/kangal-app/src/app/tests/files.rs::opening_a_broken_file_shows_a_notice",
                "crates/kangal-commands/src/core_tests/workspace_tests.rs::a_file_already_open_is_activated",
                "crates/kangal-commands/tests/general/session_open_path_tests.rs::another_document_saved_over_the_file_of_an_open_one_is_opened",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "save",
        summary: t("Saves the part where it came from.", "Parçayı geldiği yere kaydeder."),
        when: t("Often.", "Sık sık."),
        steps: &[
            t("Click Save in quick access or the File menu (Ctrl+S).", "Hızlı erişimde veya Dosya menüsünde Kaydet'e tıklayın (Ctrl+S)."),
            t(
                "A part that was never saved asks where to save it (in the browser it is downloaded).",
                "Hiç kaydedilmemiş bir parça nereye kaydedileceğini sorar (tarayıcıda indirilir).",
            ),
        ],
        inputs: &[],
        creates: t(
            "The .kpart file; the part's name becomes the file's name and the part counts as unmodified.",
            ".kpart dosyası; parçanın adı dosyanın adı olur ve parça değişmemiş sayılır.",
        ),
        shortcuts: t("Ctrl+S", "Ctrl+S"),
        tips: en("When the file cannot be written, it and its backup copies stay as they were and the notice says why. When somebody else has changed the file since it was opened or saved here, Save asks before it writes over that: save all the same, save under another name, or open the changed file beside your document."),
        dev: Dev {
            code: "Session::run(\"save\") -> FileRequest::Save { location }; Session::saved(location)",
            files: &[SESSION, DOC, FILES],
            events: FILE_EVENTS,
            data: "Document::to_json",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/base/files.rs::save_then_open_restores_the_document",
                "crates/kangal-commands/tests/general/session_changed_file_tests.rs::a_save_over_somebody_elses_change_asks_and_writes_nothing",
                "crates/kangal-commands/tests/general/base/files.rs::undo_back_to_the_saved_state_is_unmodified",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "save_as",
        summary: t(
            "Saves the document under a new name or in a new place, or saves a copy of it as STEP, IGES or STL.",
            "Saves the document under a new name or in a new place, or saves a copy of it as STEP, IGES or STL.",
        ),
        when: t(
            "To keep a copy, to choose where a document is stored, or to hand a part or product to another CAD system.",
            "To keep a copy, to choose where a document is stored, or to hand a part or product to another CAD system.",
        ),
        steps: &[
            t(
                "File > Save As..., then choose the place and name. Later Saves go there.",
                "File > Save As..., then choose the place and name. Later Saves go there.",
            ),
            t(
                "To write an exchange file, choose its type in the dialog's type list (or type a name ending in .stp, .igs or .stl): a part can be saved as STEP, IGES or STL, a product as STEP.",
                "To write an exchange file, choose its type in the dialog's type list (or type a name ending in .stp, .igs or .stl): a part can be saved as STEP, IGES or STL, a product as STEP.",
            ),
        ],
        inputs: &[],
        creates: t(
            "The .kpart (.kproduct, .kdraw) file; or a copy in the exchange format: every visible body with its colours and material (STEP: material name; IGES: colour), a product as one STEP assembly file. The document keeps its own file and stays unsaved.",
            "The .kpart (.kproduct, .kdraw) file; or a copy in the exchange format: every visible body with its colours and material (STEP: material name; IGES: colour), a product as one STEP assembly file. The document keeps its own file and stays unsaved.",
        ),
        shortcuts: NONE,
        tips: t(
            "STEP is written as AP214 unless Tools > Options > Files > STEP application protocol says AP242. File > Export has the same formats with their tolerances and the choice of one body.",
            "STEP is written as AP214 unless Tools > Options > Files > STEP application protocol says AP242. File > Export has the same formats with their tolerances and the choice of one body.",
        ),
        dev: Dev {
            code: "Session::run(\"save_as\") -> FileRequest::Save { location: None }; Workspace::{save_types, is_save_type, save_as_type} (workspace_save_as.rs); commands::export::part_file",
            files: &[SESSION, FILES],
            events: FILE_EVENTS,
            data: "Document::to_json",
            kernel: "",
            tests: &[
                "crates/kangal-app/src/app/tests/files.rs::file_menu_saves_opens_another_document_and_reopens",
                "crates/kangal-commands/tests/general/session_save_as_type_tests.rs::save_as_step_writes_a_copy_and_keeps_the_document",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "save_as_new",
        summary: t(
            "Saves the document as a new document: a copy with its own permanent id that remembers where it came from.",
            "Saves the document as a new document: a copy with its own permanent id that remembers where it came from.",
        ),
        when: t(
            "To start a variant of a part or product that must not be taken for the original by links or a later vault.",
            "To start a variant of a part or product that must not be taken for the original by links or a later vault.",
        ),
        steps: &[
            t(
                "File > Save As New Document..., then choose the place and name. The document in the window becomes the new one; the file you had stays as it was.",
                "File > Save As New Document..., then choose the place and name. The document in the window becomes the new one; the file you had stays as it was.",
            ),
        ],
        inputs: &[],
        creates: t(
            "The file, with a new document id and the old id as its origin.",
            "The file, with a new document id and the old id as its origin.",
        ),
        shortcuts: NONE,
        tips: t(
            "Plain Save As keeps the id: products that point to the document by id follow it to the new file. Save As New Document is the box \"Save as new document\".",
            "Plain Save As keeps the id: products that point to the document by id follow it to the new file. Save As New Document is the box \"Save as new document\".",
        ),
        dev: Dev {
            code: "Session::run(\"save_as_new\") -> Session::save_as_new_document (FileMeta::as_copy, put back on cancel)",
            files: &[SESSION, WORKSPACE, FILES],
            events: FILE_EVENTS,
            data: "Document::meta (FileMeta::as_copy)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/session_file_management_tests.rs::save_as_new_document_gives_a_new_id_and_remembers_the_old_one",
            ],
            notes: &["docs/design/file-management.md"],
        },
    },
    ToolHelp {
        id: "new_from",
        summary: t(
            "Makes a new document from a file: a copy with a new id and a fresh name, ready to change.",
            "Makes a new document from a file: a copy with a new id and a fresh name, ready to change.",
        ),
        when: t(
            "To start a part, product or drawing from an existing one, as a template.",
            "To start a part, product or drawing from an existing one, as a template.",
        ),
        steps: &[
            t(
                "File > New From..., then choose the file. It opens as Part2, Product2 or Drawing2 and counts as unsaved; the file you chose is not touched.",
                "File > New From..., then choose the file. It opens as Part2, Product2 or Drawing2 and counts as unsaved; the file you chose is not touched.",
            ),
        ],
        inputs: &[],
        creates: t(
            "A new unsaved document with the properties of the file (not its revision) and the id of the file as its origin.",
            "A new unsaved document with the properties of the file (not its revision) and the id of the file as its origin.",
        ),
        shortcuts: NONE,
        tips: t(
            "A product made this way points to the same components as the original.",
            "A product made this way points to the same components as the original.",
        ),
        dev: Dev {
            code: "Workspace::run(\"new_from\") -> FileRequest::NewFrom; Workspace::opened -> new_from (workspace_file_management.rs)",
            files: &[SESSION, WORKSPACE, FILES],
            events: FILE_EVENTS,
            data: "Document::meta (FileMeta::as_copy)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/session_file_management_tests.rs::new_from_makes_an_unsaved_copy_with_a_new_id",
            ],
            notes: &["docs/design/file-management.md"],
        },
    },
    ToolHelp {
        id: "save_all",
        summary: t(
            "Saves every open document that has unsaved changes.",
            "Saves every open document that has unsaved changes.",
        ),
        when: t(
            "After work across several parts, products and drawings, to store them all at once.",
            "After work across several parts, products and drawings, to store them all at once.",
        ),
        steps: &[t(
            "File > Save All. Each changed document is stored where it was opened from or last saved; a product also stores the new documents below it next to itself. A document that was never saved is left alone and named in the status bar: store it with Save As.",
            "File > Save All. Each changed document is stored where it was opened from or last saved; a product also stores the new documents below it next to itself. A document that was never saved is left alone and named in the status bar: store it with Save As.",
        )],
        inputs: &[],
        creates: t(
            "The .kpart, .kproduct and .kdraw files of the changed documents.",
            "The .kpart, .kproduct and .kdraw files of the changed documents.",
        ),
        shortcuts: NONE,
        tips: NONE,
        dev: Dev {
            code: "Workspace::run(\"save_all\") -> Workspace::save_all -> FileRequest::Save per document",
            files: &["crates/kangal-core/src/workspace_assembly.rs", FILES],
            events: FILE_EVENTS,
            data: "Document::to_json",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/session_save_all_tests.rs::save_all_stores_every_changed_document_and_names_the_never_saved",
                "crates/kangal-commands/tests/general/session_save_all_tests.rs::save_all_saves_a_product_with_its_new_parts_once_each",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "exit",
        summary: t("Closes OpenKangal.", "OpenKangal'ı kapatır."),
        when: t("At the end of the work.", "İşin sonunda."),
        steps: &[t(
            "File > Exit, or close the window. For each document with unsaved changes you are asked first (Yes / No / Cancel); Cancel keeps every document open.",
            "Dosya > Çıkış veya pencereyi kapatın. Kaydedilmemiş değişikliği olan her belge için önce sorulur (Evet / Hayır / İptal); İptal bütün belgeleri açık tutar.",
        )],
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: NONE,
        dev: Dev {
            code: "Workspace::run(\"exit\") asks for each modified document, then Session::quit; \
                   the window closes when it sees quit",
            files: &[WORKSPACE, SESSION, APP],
            events: FILE_EVENTS,
            data: "",
            kernel: "",
            tests: &["crates/kangal-commands/src/core_tests/workspace_tests.rs::exit_asks_for_each_modified_document"],
            notes: &[],
        },
    },
    ToolHelp {
        id: "undo",
        summary: t("Takes back the last change.", "Son değişikliği geri alır."),
        when: t("After a mistake.", "Bir hatadan sonra."),
        steps: &[t(
            "Click Undo in quick access or the Edit menu (Ctrl+Z). Repeat to go further back.",
            "Hızlı erişimde veya Düzen menüsünde Geri Al'a tıklayın (Ctrl+Z). Daha geri gitmek için tekrarlayın.",
        )],
        inputs: &[],
        creates: NONE,
        shortcuts: t("Ctrl+Z", "Ctrl+Z"),
        tips: t(
            "One command is one step: a whole Profile chain, a whole drag, a dialog's OK.",
            "Bir komut bir adımdır: bütün bir Profil zinciri, bütün bir sürükleme, bir iletişim kutusunun Tamam'ı.",
        ),
        dev: Dev {
            code: "Document::undo (snapshots of DocState taken by Document::checkpoint)",
            files: &[DOC, SESSION],
            events: "run",
            data: "DocState history",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/base/part_flow.rs::double_click_edits_and_undo_redo_follow",
                "crates/kangal-app/src/app/tests/ribbon.rs::quick_access_undo_and_redo_work",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "redo",
        summary: t("Does again what Undo took back.", "Geri Al'ın geri aldığını yeniden yapar."),
        when: t("After undoing too far.", "Fazla geri aldıktan sonra."),
        steps: &[t(
            "Click Redo in quick access or the Edit menu (Ctrl+Y or Ctrl+Shift+Z).",
            "Hızlı erişimde veya Düzen menüsünde Yinele'ye tıklayın (Ctrl+Y veya Ctrl+Shift+Z).",
        )],
        inputs: &[],
        creates: NONE,
        shortcuts: t("Ctrl+Y, Ctrl+Shift+Z", "Ctrl+Y, Ctrl+Shift+Z"),
        tips: t("A new change clears what could be redone.", "Yeni bir değişiklik yinelenebilecekleri siler."),
        dev: Dev {
            code: "Document::redo",
            files: &[DOC, SESSION],
            events: "run",
            data: "DocState history",
            kernel: "",
            tests: &["crates/kangal-app/src/app/tests/ribbon.rs::quick_access_undo_and_redo_work"],
            notes: &[],
        },
    },
    ToolHelp {
        id: "delete",
        summary: t("Deletes what is selected.", "Seçili olanı siler."),
        when: t("To remove features, sketch elements or constraints.", "Özellikleri, sketch elemanlarını veya kısıtları kaldırmak için."),
        steps: &[
            t("Select what to delete (tree, 3D view, or a constraint symbol in the Sketcher).", "Silinecekleri seçin (ağaç, 3B görünüm veya Sketcher'da bir kısıt simgesi)."),
            t("Press Del, or Edit > Delete, or Delete in the tree's context menu.", "Del'e basın veya Düzen > Sil ya da ağacın bağlam menüsünde Sil."),
            t("Features: the Delete dialog opens; check what it lists and press OK (or Enter).", "Özellikler: Sil penceresi açılır; listelenenleri kontrol edip Tamam'a (veya Enter'a) basın."),
        ],
        inputs: &[],
        creates: t(
            "Part Design: removes the selected features and what depends on them (the reference planes and PartBody cannot be deleted). Sketcher: removes the selected elements with their constraints, and the selected constraints. One undo step.",
            "Part Design: seçili özellikleri ve onlara bağlı olanları kaldırır (referans düzlemler ve PartBody silinemez). Sketcher: seçili elemanları kısıtlarıyla birlikte ve seçili kısıtları kaldırır. Tek geri alma adımı.",
        ),
        shortcuts: t("Del", "Del"),
        tips: t(
            "Available only while something deletable is selected. Deleting features always goes through the Delete dialog, even when nothing depends on them; Cancel or Esc deletes nothing. Sketch elements and constraints in the Sketcher are deleted at once. When other features depend on what is deleted, the Delete dialog lists them with \"Delete all children\" (on); off, they stay and fail with a missing reference. A fillet or chamfer that also holds edges of features that stay is kept (listed as Kept): it loses only the deleted edges; one whose edges all lay on deleted features but that names a face of a feature that stays (a fillet at the root of a deleted pad) is kept too and fails, saying its edges are gone.",
            "Yalnızca silinebilir bir şey seçiliyken kullanılabilir. Özellik silme, onlara hiçbir şey bağlı olmasa da her zaman Sil penceresinden geçer; İptal veya Esc hiçbir şey silmez. Sketcher'daki sketch elemanları ve kısıtlar hemen silinir. Silinene bağlı başka özellikler varsa Sil penceresi onları \"Tüm alt özellikleri sil\" (açık) ile listeler; kapalıyken kalırlar ve eksik başvuru ile hata verirler. Kalan özelliklerin kenarlarını da tutan bir pah veya yuvarlatma korunur (Kalır olarak listelenir): yalnızca silinen kenarları kaybeder; kenarlarının hepsi silinen özelliklerde olan ama kalan bir özelliğin yüzünü adlandıran biri (silinen bir pad'in dibindeki yuvarlatma) de korunur ve kenarlarının gittiğini söyleyerek hata verir.",
        ),
        dev: Dev {
            code: "Session::run(\"delete\"): Document::delete / delete_targets / delete_kept (features: always through commands::tree_ops::DeleteDialog) or Sketch::remove / Sketch::unconstrain",
            files: &[SESSION, DOC, "crates/kangal-sketch/src/sketch.rs"],
            events: "run",
            data: "Document features; Sketch elements and constraints",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/base/part_flow.rs::delete_removes_dependents_but_not_origin_elements",
                "crates/kangal-commands/tests/general/session_tree_tests.rs::delete_with_children_on_or_off",
                "crates/kangal-commands/tests/part/session_pattern_objects_tests.rs::delete_keeps_a_fillet_that_also_holds_an_edge_of_another_feature",
                "crates/kangal-commands/tests/general/base/part_flow.rs::sketch_elements_are_selected_and_deleted_in_the_sketcher",
                "crates/kangal-app/src/app/tests/picking.rs::sketch_elements_are_picked_and_deleted_in_the_view",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "hide_show",
        summary: t("Hides the selected features, or shows them again.", "Seçili özellikleri gizler veya yeniden gösterir."),
        when: t("To see past a solid or a sketch.", "Bir katının veya sketch'in arkasını görmek için."),
        steps: &[
            t(
                "Select features (tree or view), then click Hide/Show in the navigation bar or the tree's context menu.",
                "Özellikleri seçin (ağaç veya görünüm), sonra gezinme çubuğunda veya ağacın bağlam menüsünde Gizle/Göster'e tıklayın.",
            ),
            t(
                "Select an arrow of the part origin (X, Y or Z axis) in the view to hide the three arrows together; View > Origin Axes does the same without selecting.",
                "Üç oku birlikte gizlemek için görünümde parça başlangıcının bir okunu (X, Y veya Z ekseni) seçin; Görünüm > Başlangıç Eksenleri seçmeden aynısını yapar.",
            ),
        ],
        inputs: &[],
        creates: t(
            "Switches the features' hidden flag (saved with the part; one undo step). Hidden features are grey in the tree. Hidden origin arrows are in the swapped space, where Hide/Show on one of them brings them back.",
            "Özelliklerin gizli bayrağını değiştirir (parçayla kaydedilir; tek geri alma adımı). Gizli özellikler ağaçta gridir. Gizli başlangıç okları değiştirilmiş alandadır; orada birine Gizle/Göster uygulamak onları geri getirir.",
        ),
        shortcuts: NONE,
        tips: en("Part Design and Assembly Design. In a product it hides the selected components in that product only (their constraints hold, their rows are dimmed), and it leaves a running command alone: hide a housing while a constraint waits for a face inside it. Pad hides its sketch by itself."),
        dev: Dev {
            code: "Session::run(\"hide_show\") toggles Feature::hidden (in a product Component::hidden: Session::hide_show_components), and DocState::origin_axes_hidden when an arrow of the part origin is selected",
            files: &[SESSION, DOC],
            events: "run",
            data: "Feature::hidden, DocState::origin_axes_hidden",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/assembly/session_asm_tree_tests.rs::hiding_the_housing_keeps_the_constraint_dialog_and_its_picks",
                "crates/kangal-app/src/app_harness_asm_depth_tests.rs::hide_show_on_a_product_row_takes_the_housing_out_of_the_picture",
                "crates/kangal-commands/tests/general/session_options_tests.rs::hide_show_on_an_origin_arrow_hides_the_three_and_the_swapped_space_brings_them_back",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "object_properties",
        summary: en("Opens the Properties window of the selection: the name, colour, transparency and, for sketches, the line colour, thickness and type."),
        when: en("To colour a body, a feature or a single face, make something transparent, rename a feature, or style the lines of a sketch."),
        steps: &[
            en("Select a body, a feature, a face or a sketch (tree or 3D view; several of one kind are fine), then Edit > Properties, Alt+Enter, or Properties in the tree's context menu."),
            en("Under Graphic click the colour swatch to open the colour picker: drag in the square (saturation and brightness) and the bar (hue), type red, green and blue (0 to 255) or a hex code (#RRGGBB), or click one of the standard or last used colours. Set the transparency. Default gives the value back to what it inherits. The view shows the choice at once."),
            en("Click Apply to keep the values and stay, OK to keep them and close, or Cancel to drop what is not applied."),
        ],
        inputs: &[
            en("Name: the name of a feature, body or sketch; it must not be empty or used by another feature."),
            en("Remark: why it is as it is, for one feature. It changes nothing of the part; the tree marks it with a dot, tells it under the mouse and finds its words."),
            en("Fill colour: any colour from the colour picker (agents set \"#RRGGBB\" or \"default\"); Transparency 0 to 100 percent."),
            en("Sketches: line colour, thickness (thin, medium, thick) and type (solid, dashed, dotted)."),
            en("Look like: click the box, then an object: the selected ones get its colour and transparency as it is drawn, or its line colour, thickness and type. They do not follow it afterwards."),
            en("A row shows the common value of the selection, or Mixed."),
        ],
        creates: en("Nothing new: the values are stored in the part and every view draws them. A face wins over the feature that made it, the feature over its body, the body over the default colour. One undo step per OK or Apply; selection colours still show over them."),
        shortcuts: en("Alt+Enter; Enter is OK, Esc is Cancel."),
        tips: en("Greyed out until something it can describe is selected. The document properties (part number, material) are File > Properties."),
        dev: Dev {
            code: "commands::object_properties::ObjectProperties edits a draft of graphics::GraphicsTable (DocState::graphics); Session::visible resolves FaceLook / LineLook once for every renderer",
            files: &[
                "crates/kangal-cmd-general/src/commands/object_properties.rs",
                "crates/kangal-model/src/graphics.rs",
                SESSION,
                DOC,
            ],
            events: "run, set_field, set_field_text, press, ok",
            data: "DocState::graphics",
            kernel: "",
            tests: &[],
            notes: &[],
        },
    },
    ToolHelp {
        id: "swap_visible_space",
        summary: t(
            "Shows the hidden elements instead of the shown ones, so that they can be selected and shown again.",
            "Gösterilenlerin yerine gizli elemanları gösterir; böylece seçilip yeniden gösterilebilirler.",
        ),
        when: t(
            "To bring back something hidden with Hide/Show.",
            "Gizle/Göster ile gizlenmiş bir şeyi geri getirmek için.",
        ),
        steps: &[
            t(
                "Click Swap Visible Space in the navigation bar (or the View menu): the background turns dark green and only the hidden elements are drawn.",
                "Gezinme çubuğunda (veya Görünüm menüsünde) Görünür Alanı Değiştir'e tıklayın: arka plan koyu yeşile döner ve yalnızca gizli elemanlar çizilir.",
            ),
            t(
                "Select the elements to bring back and click Hide/Show: they leave the swapped space. Click Swap Visible Space again to return.",
                "Geri getirilecek elemanları seçin ve Gizle/Göster'e tıklayın: elemanlar değiştirilmiş alandan çıkar. Dönmek için Görünür Alanı Değiştir'e yeniden tıklayın.",
            ),
        ],
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: t(
            "Part Design only. Session state: it is not saved with the part and starts off again with New and Open. The specification tree shows everything as before. Pad hides its sketch, so the sketches of pads are in the swapped space.",
            "Yalnızca Part Design. Oturum durumudur: parçayla kaydedilmez, Yeni ve Aç ile kapalı başlar. Belirtim ağacı her şeyi eskisi gibi gösterir. Pad kendi sketch'ini gizler; pad'lerin sketch'leri değiştirilmiş alandadır.",
        ),
        dev: Dev {
            code: "Display::swapped (command::Display::apply); the one rule is Session::space_shows / is_shown, used by Session::visible and by picking",
            files: &[SESSION, COMMAND, VIEWPORT],
            events: "run (a toggle: it does not end the running command)",
            data: "none (session state, not part of the document)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/part/session_zoom_area_and_hidden_space_tests.rs::swapping_the_visible_space_shows_only_what_was_hidden",
                "crates/kangal-commands/tests/part/session_zoom_area_and_hidden_space_tests.rs::hide_show_in_the_swapped_space_brings_the_element_back",
                "crates/kangal-app/src/app_zoom_area_and_hidden_space_tests.rs::swap_visible_space_shows_the_hidden_body_and_hide_show_returns_it",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "view_zebra",
        summary: en("Paints stripes of reflected light on the faces, so that a bend in the surface or a kink between two faces shows as a bend or a break in the stripes."),
        when: en("To judge the smoothness of a free-form surface, or how two faces meet: stripes that run on across an edge say the faces are tangent, a break says they are not."),
        steps: &[
            en("Click View > Zebra. A check mark says it is on."),
            en("Turn the model: the stripes move over it as light bars would reflect in a glossy part."),
            en("Tools > Options > Display sets the number of stripes and their direction."),
        ],
        inputs: &[],
        creates: en("Nothing: a view setting, not saved with the part and not a feature."),
        shortcuts: NONE,
        tips: en("The stripes come from the exact normal of the surface at every vertex of the display mesh, not from the flat triangles, so a smooth face shows smooth stripes."),
        dev: Dev {
            code: "Display::zebra (command::Display::apply); viewport.rs builds the face vertices with kangal_kernel::tess::exact_vertex_normals when it is on; scene.wgsl fs_mesh stripes the reflected view direction (Uniforms::zebra)",
            files: &[COMMAND, VIEWPORT],
            events: "run (a toggle: it does not end the running command)",
            data: "none (session state); Options zebra_stripes, zebra_angle",
            kernel: "tess::exact_vertex_normals",
            tests: &[
                "crates/kangal-app/src/app_freeform_tests.rs::zebra_and_comb_toggles_run_in_the_gui_without_panicking",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "view_curvature_comb",
        summary: en("Draws a comb on the selected curves, sketch elements and edges: a tooth at each sample, as long as the curvature there, with a line joining the tips."),
        when: en("To see where a curve bends sharply, where its curvature changes sign, or how smoothly two curves join."),
        steps: &[
            en("Select a curve, a sketch element or an edge."),
            en("Click View > Curvature Comb. A check mark says it is on."),
            en("Tools > Options > Display sets the length of the teeth."),
        ],
        inputs: &[],
        creates: en("Nothing: a view setting, not saved with the part and not a feature."),
        shortcuts: NONE,
        tips: en("The teeth point to the outside of the bend, as in common surfacing programs. A straight line has no comb. The samples use the exact first and second derivatives of the curve."),
        dev: Dev {
            code: "Display::curvature_comb (command::Display::apply); viewport/comb.rs samples the curves of the selection (comb_samples) and draws the teeth and the envelope",
            files: &[COMMAND, VIEWPORT],
            events: "run (a toggle: it does not end the running command)",
            data: "none (session state); Options comb_scale",
            kernel: "Curve::d1, Curve::d2, BsplineCurve2::ders",
            tests: &[
                "crates/kangal-kernel/src/comb.rs::tests::a_circle_comb_has_equal_outward_teeth",
                "crates/kangal-app/src/app_freeform_tests.rs::zebra_and_comb_toggles_run_in_the_gui_without_panicking",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "zoom_area",
        summary: t(
            "Zooms so that a rectangle dragged in the view fills the view.",
            "Görünümde sürüklenen dikdörtgen görünümü dolduracak şekilde yakınlaştırır.",
        ),
        when: t("To look closely at one part of the model.", "Modelin bir bölümüne yakından bakmak için."),
        steps: &[
            t(
                "Choose Zoom Area in the View menu, then drag a rectangle in the view.",
                "Görünüm menüsünden Alanı Yakınlaştır'ı seçin, sonra görünümde bir dikdörtgen sürükleyin.",
            ),
            t(
                "The view zooms to the rectangle and the tool ends. Esc cancels; a click (a rectangle too small to zoom to) only ends the tool.",
                "Görünüm dikdörtgene yakınlaşır ve araç biter. Esc iptal eder; tıklama (yakınlaşmak için fazla küçük dikdörtgen) yalnızca aracı bitirir.",
            ),
        ],
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: t(
            "The view direction is kept. Works in Part Design and in the Sketcher; it ends the sketch tool that was running.",
            "Bakış yönü korunur. Part Design'da ve Sketcher'da çalışır; çalışan sketch aracını bitirir.",
        ),
        dev: Dev {
            code: "commands::zoom_area::ZoomArea (Command::wants_area); Session::drag_area -> ViewRequest::ZoomArea",
            files: &[SESSION, COMMAND, VIEWPORT],
            events: "run; drag_area(a, b) (two corners, fractions of the view); cancel",
            data: "none (camera only, not part of the document, not journalled)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/part/session_zoom_area_and_hidden_space_tests.rs::zoom_area_asks_the_camera_for_the_dragged_rectangle",
                "crates/kangal-app/src/app_zoom_area_and_hidden_space_tests.rs::zoom_area_zooms_to_the_dragged_rectangle",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "fit_all",
        summary: t("Zooms so that the whole part fits the view.", "Bütün parça görünüme sığacak şekilde yakınlaştırır."),
        when: t("When the part is out of sight or too small.", "Parça görüş dışında veya çok küçükken."),
        steps: VIEW_STEPS,
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: VIEW_TIPS,
        dev: VIEW_DEV,
    },
    ToolHelp {
        id: "normal_view",
        summary: t(
            "Looks straight at a plane: the sketch being edited, or a selected plane, planar face or sketch.",
            "Bir düzleme dik bakar: düzenlenen sketch'e veya seçili bir düzleme, düzlemsel yüze ya da sketch'e.",
        ),
        when: t("To draw or check something flat on.", "Bir şeyi tam karşıdan çizmek veya kontrol etmek için."),
        steps: &[
            t("In the Sketcher just click Normal View in the navigation bar.", "Sketcher'da gezinme çubuğunda Dik Görünüm'e tıklamanız yeterlidir."),
            t("Elsewhere select a plane, a planar face or a sketch first.", "Başka yerde önce bir düzlem, düzlemsel yüz veya sketch seçin."),
        ],
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: t("With nothing suitable selected nothing happens.", "Uygun bir şey seçili değilse hiçbir şey olmaz."),
        dev: VIEW_DEV,
    },
    view("view_iso", "Isometric view of the part.", "Parçanın izometrik görünümü."),
    view("view_front", "Looks at the part from the front.", "Parçaya önden bakar."),
    view("view_back", "Looks at the part from the back.", "Parçaya arkadan bakar."),
    view("view_left", "Looks at the part from the left.", "Parçaya soldan bakar."),
    view("view_right", "Looks at the part from the right.", "Parçaya sağdan bakar."),
    view("view_top", "Looks at the part from the top.", "Parçaya üstten bakar."),
    view("view_bottom", "Looks at the part from below.", "Parçaya alttan bakar."),
    ToolHelp {
        id: "trap_rectangle",
        summary: t(
            "Selection trap: a rectangle dragged in the view selects what lies entirely inside it.",
            "Seçim tuzağı: görünümde sürüklenen dikdörtgen tamamen içinde kalanları seçer.",
        ),
        when: t("To select many objects at once.", "Birçok nesneyi birden seçmek için."),
        steps: &[
            t("Choose it in the SELECT group (it is the default).", "SEÇİM grubunda seçin (varsayılandır)."),
            t(
                "With no command running, press on empty space in the view and drag a rectangle. Ctrl adds to the selection.",
                "Hiçbir komut çalışmıyorken görünümde boş bir yere basıp dikdörtgen sürükleyin. Ctrl seçime ekler.",
            ),
        ],
        inputs: &[],
        creates: t(
            "A selection: features in Part Design, elements of the sketch being edited in the Sketcher.",
            "Bir seçim: Part Design'da özellikler, Sketcher'da düzenlenen sketch'in elemanları.",
        ),
        shortcuts: t("Ctrl + drag adds", "Ctrl + sürükleme ekler"),
        tips: t("The User Selection Filter applies to the trap too.", "Kullanıcı Seçim Filtresi tuzağa da uygulanır."),
        dev: TRAP_DEV,
    },
    ToolHelp {
        id: "trap_intersecting",
        summary: t(
            "Selection trap: a rectangle dragged in the view selects what lies inside it or crosses it.",
            "Seçim tuzağı: görünümde sürüklenen dikdörtgen içinde kalanları veya onu kesenleri seçer.",
        ),
        when: t("When objects are too long to fit inside a rectangle.", "Nesneler bir dikdörtgene sığmayacak kadar uzunken."),
        steps: &[
            t("Choose it in the SELECT group.", "SEÇİM grubunda seçin."),
            t(
                "With no command running, press on empty space in the view and drag a rectangle. Ctrl adds to the selection.",
                "Hiçbir komut çalışmıyorken görünümde boş bir yere basıp dikdörtgen sürükleyin. Ctrl seçime ekler.",
            ),
        ],
        inputs: &[],
        creates: t("A selection.", "Bir seçim."),
        shortcuts: t("Ctrl + drag adds", "Ctrl + sürükleme ekler"),
        tips: NONE,
        dev: TRAP_DEV,
    },
    ToolHelp {
        id: "view_specifications",
        summary: t("Shows or hides the specification tree.", "Belirtim ağacını gösterir veya gizler."),
        when: t("To make room in the view, or to get the tree back.", "Görünümde yer açmak veya ağacı geri getirmek için."),
        steps: &[t("Press F3, or View > Specifications.", "F3'e basın veya Görünüm > Belirtimler.")],
        inputs: &[],
        creates: NONE,
        shortcuts: t(
            "F3. Over the tree, Ctrl + wheel zooms the tree.",
            "F3. Ağacın üzerinde Ctrl + tekerlek ağacı yakınlaştırır.",
        ),
        tips: NONE,
        dev: TREE_DEV,
    },
    ToolHelp {
        id: "view_origin_axes",
        summary: t(
            "Shows or hides the three arrows of the part origin (its X, Y and Z axes).",
            "Parça başlangıcının üç okunu (X, Y ve Z eksenleri) gösterir veya gizler.",
        ),
        when: t(
            "When the arrows are in the way, or to get them back.",
            "Oklar engel olduğunda veya onları geri getirmek için.",
        ),
        steps: &[t(
            "View > Origin Axes. A check mark says the arrows are shown.",
            "Görünüm > Başlangıç Eksenleri. Onay işareti okların gösterildiğini belirtir.",
        )],
        inputs: &[],
        creates: t(
            "Nothing new: the arrows' hidden flag is saved with the part (one undo step). Hidden, they are in the swapped space and are not picked in the view; selection boxes still take the axes by name.",
            "Yeni bir şey oluşturmaz: okların gizli bayrağı parçayla kaydedilir (tek geri alma adımı). Gizliyken değiştirilmiş alandadırlar ve görünümde seçilmezler; seçim kutuları eksenleri yine adıyla alır.",
        ),
        shortcuts: NONE,
        tips: t(
            "Part Design only. The same as Hide/Show on an arrow. The origin planes are hidden on their own with Hide/Show; Tools > Options > Origin display says how the origin is drawn.",
            "Yalnızca Part Design. Bir oka Gizle/Göster uygulamakla aynıdır. Başlangıç düzlemleri Gizle/Göster ile ayrıca gizlenir; Araçlar > Seçenekler > Başlangıç gösterimi başlangıcın nasıl çizildiğini belirler.",
        ),
        dev: Dev {
            code: "Session::run(\"view_origin_axes\") toggles DocState::origin_axes_hidden; Session::checked; Session::visible (origin_axes) by Session::space_shows",
            files: &[SESSION, DOC],
            events: "run",
            data: "DocState::origin_axes_hidden",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/session_options_tests.rs::view_origin_axes_toggles_the_arrows_with_undo_and_is_saved",
            ],
            notes: &[],
        },
    },
    ToolHelp {
        id: "center_graph",
        summary: t(
            "Scrolls the specification tree to the selected feature and opens the branches above it.",
            "Belirtim ağacını seçili özelliğe kaydırır ve üstündeki dalları açar.",
        ),
        when: t("To find a feature picked in the view in a long tree.", "Görünümde seçilen bir özelliği uzun bir ağaçta bulmak için."),
        steps: &[t(
            "Select a feature, then View > Center Graph or the tree's context menu.",
            "Bir özellik seçin, sonra Görünüm > Ağacı Ortala veya ağacın bağlam menüsü.",
        )],
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: t("Needs a selected feature.", "Seçili bir özellik gerekir."),
        dev: TREE_DEV,
    },
    ToolHelp {
        id: "reframe_on",
        summary: t("Fits the view to the selected feature.", "Görünümü seçili özelliğe sığdırır."),
        when: t("To zoom onto one feature.", "Tek bir özelliğe yakınlaşmak için."),
        steps: &[t(
            "Select a feature, then View > Reframe On or the tree's context menu.",
            "Bir özellik seçin, sonra Görünüm > Üzerine Odaklan veya ağacın bağlam menüsü.",
        )],
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: t("Needs a selected feature.", "Seçili bir özellik gerekir."),
        dev: TREE_DEV,
    },
    mode("view_shading", "Shaded faces without edges.", "Kenarsız gölgeli yüzler."),
    mode(
        "view_shading_edges",
        "Shaded faces with their edges (the default).",
        "Kenarlarıyla gölgeli yüzler (varsayılan).",
    ),
    mode(
        "view_hidden_edges",
        "Shaded faces with edges; edges behind faces are drawn faintly.",
        "Kenarlarıyla gölgeli yüzler; yüzlerin arkasındaki kenarlar soluk çizilir.",
    ),
    mode(
        "view_wireframe",
        "Edges only, all visible; faces cannot be picked.",
        "Yalnızca kenarlar, hepsi görünür; yüzler seçilemez.",
    ),
    mode(
        "view_shading_material",
        "Shaded faces without edges, in the colours of their materials: a face with no colour of its own (Properties) takes its body's material, else the part's (Apply Material).",
        "",
    ),
    mode(
        "view_perspective",
        "Perspective projection: far things look smaller.",
        "Perspektif izdüşüm: uzaktakiler daha küçük görünür.",
    ),
    mode(
        "view_parallel",
        "Parallel projection (the default): sizes do not change with distance.",
        "Paralel izdüşüm (varsayılan): boyutlar uzaklıkla değişmez.",
    ),
    filter(
        "filter_point",
        "User Selection Filter: allows picking vertices and sketch points in the view.",
        "Kullanıcı Seçim Filtresi: görünümde köşe ve sketch noktası seçmeye izin verir.",
    ),
    filter(
        "filter_curve",
        "User Selection Filter: allows picking edges and sketches in the view.",
        "Kullanıcı Seçim Filtresi: görünümde kenar ve sketch seçmeye izin verir.",
    ),
    filter(
        "filter_surface",
        "User Selection Filter: allows picking faces and planes in the view.",
        "Kullanıcı Seçim Filtresi: görünümde yüz ve düzlem seçmeye izin verir.",
    ),
    filter(
        "filter_volume",
        "User Selection Filter: allows picking whole solids in the view.",
        "Kullanıcı Seçim Filtresi: görünümde bütün katıları seçmeye izin verir.",
    ),
    filter(
        "filter_feature",
        "User Selection Filter: allows picking whole features in the view (a solid, a sketch, a plane, an extracted sheet, wire or points). Off, a click picks only faces, edges and vertices.",
        "Kullanıcı Seçim Filtresi: görünümde bütün öznitelikleri (katı, sketch, düzlem, çıkarılmış yüzey, tel veya noktalar) seçmeye izin verir. Kapalıyken tıklama yalnızca yüz, kenar ve köşe seçer.",
    ),
    filter(
        "filter_geometry",
        "User Selection Filter: allows picking faces, edges and vertices of solids, sheets, wires and points in the view. Off, a click on them picks the feature that made them.",
        "Kullanıcı Seçim Filtresi: görünümde katıların, yüzeylerin, tellerin ve noktaların yüz, kenar ve köşelerini seçmeye izin verir. Kapalıyken onlara tıklama, onları yapan özniteliği seçer.",
    ),
    ToolHelp {
        id: "document_units",
        summary: t("Gives the document units of its own, kept in its file.", ""),
        when: t(
            "When a part, product, drawing or analysis is to be read in the same units by everybody, whatever each has chosen in the options.",
            "",
        ),
        steps: &[
            t(
                "Tools > Document Units..., or click the units in the status bar.",
                "",
            ),
            t(
                "Choose a unit system and click OK. Those of whoever opens it takes the units out of the file again.",
                "",
            ),
        ],
        inputs: &[t(
            "Units: millimetre, metre, centimetre, inch, feet and inches, each with the units of mass, force and the rest that go with it. Decimal sign: point (1234.5) or comma (1234,5), your own setting, not kept in the document.",
            "",
        )],
        creates: t(
            "Nothing: no length changes. Dialogs, measures, the tree, reports, tables and the dimensions of a drawing are written in the units.",
            "",
        ),
        shortcuts: NONE,
        tips: t(
            "A part in inches in a product in millimetres keeps its size; each window shows its own document's units. In formulas a number without a unit is always mm and degrees. New documents: Options, Units kept by new documents.",
            "",
        ),
        dev: Dev {
            code: "commands::document_units::DocumentUnits; Session::choose_units, Session::choose_decimal_sign (status bar), Session::follow_document_units; units::settings::format",
            files: &[
                "crates/kangal-cmd-general/src/commands/document_units.rs",
                "crates/kangal-core/src/session/document_units.rs",
                "crates/kangal-core/src/session/decimal_sign.rs",
                "crates/kangal-core/src/units/settings.rs",
            ],
            events: "Session::run, Session::set_field, Session::ok",
            data: "DocState::units (UnitSystem)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/document_units_tests.rs::a_document_shows_its_own_units",
                "crates/kangal-commands/tests/general/decimal_sign_tests.rs::the_sign_is_chosen_beside_the_units_and_is_the_persons_own",
            ],
            notes: &["docs/design/document-units.md"],
        },
    },
    ToolHelp {
        id: "options",
        summary: t(
            "Opens the Options window: your own preferences, on pages for the program (units, display, files ...) and for the workbenches, kept on this computer for every document.",
            "",
        ),
        when: t(
            "To choose the units and how numbers are written, what a new part, view or analysis starts with, the language, where files are kept, or to take your settings to another computer.",
            "",
        ),
        steps: &[
            t(
                "Tools > Options.... Choose a page at the left, or type words into Search: it looks through the names, explanations and choices of every setting.",
                "",
            ),
            t(
                "Change the values; the tooltip of a name explains it. Show advanced settings also shows the rows few people need. A changed row has a Reset button; Reset this page and Reset to defaults put back more.",
                "",
            ),
            t(
                "Click OK to apply and save, or Cancel to drop the changes, resets and an import too.",
                "",
            ),
        ],
        inputs: &[
            t(
                "Units and numbers: a unit system sets every unit at once, or choose them one by one; decimals of typed and of computed values per quantity, trailing zeros, decimal point or comma, inches as fractions, powers of ten.",
                "",
            ),
            t(
                "A value may always be typed with another unit (2 in, 1' 3 1/2\", 0.5 rad), and both decimal signs are understood.",
                "",
            ),
            t(
                "Files: recovery data and how often it is written, how many earlier versions a save keeps, the folder the file windows start in.",
                "",
            ),
            t(
                "Sketcher, Part, Assembly, Drawing, Analysis: what the tools and new documents start with.",
                "",
            ),
            t(
                "Export... writes your changed settings to a file; Import... reads one.",
                "",
            ),
        ],
        creates: t(
            "Nothing in the document: options are per user, never stored in a file, and no value of a part changes by them.",
            "",
        ),
        shortcuts: t("Enter is OK (in Search it ends the typing), Esc is Cancel.", ""),
        tips: t(
            "The settings of a tool stay in the tool's own window; this window only holds global preferences and what things start with. A greyed row that says so was set by the administrator of the computer. Decimals only hide digits: a field you do not change keeps its exact value.",
            "",
        ),
        dev: Dev {
            code: "commands::options::OptionsCommand (Command) edits a draft of options::Options; its rows are the declared options::Row of every module (Registrar::settings); ok writes cx.options and Session::sync_options applies it; the front end stores Session::take_options_change",
            files: &[
                "crates/kangal-core/src/options/mod.rs",
                "crates/kangal-core/src/options/table.rs",
                "crates/kangal-core/src/units/settings.rs",
                "crates/kangal-cmd-general/src/commands/options.rs",
                "crates/kangal-app/src/paged_dialog.rs",
                "crates/kangal-app/src/prefs.rs",
                "docs/design/options.md",
            ],
            events: "run; set_field (o_* rows, also those not shown); press a row's key to reset it, o_reset_page, o_reset, o_export, o_import; ok / cancel; agents without the window: get_settings, set_setting, export_settings, import_settings",
            data: "cx.options (per user, in the preferences under the key options); never in the document",
            kernel: "",
            tests: &[
                "crates/kangal-core/src/options/tests.rs::options_round_trip_through_json",
                "crates/kangal-commands/tests/general/session_options_tests.rs::ok_applies_and_cancel_discards",
                "crates/kangal-commands/tests/general/options_window_tests.rs::the_search_finds_folded_rows_of_every_page",
                "crates/kangal-app/src/app_options_tests.rs::tools_options_changes_a_value_and_ok_applies_and_stores_it",
                "crates/kangal-mcp/tests/tools/settings.rs::an_agent_drives_the_options_dialog",
            ],
            notes: &["docs/design/options.md", "docs/design/parameters.md"],
        },
    },
    ToolHelp {
        id: "shortcuts",
        summary: t(
            "Opens the Keyboard Shortcuts window: every command with its shortcut keys, where you give a command your own keys. Kept on this computer for every part.",
            "Klavye Kısayolları penceresini açar: her komut kısayol tuşlarıyla listelenir; bir komuta kendi tuşlarınızı verirsiniz. Bu bilgisayarda her parça için saklanır.",
        ),
        when: t(
            "To start a tool you use often with one key, or to move a shortcut you do not like.",
            "Sık kullandığınız bir aracı tek tuşla başlatmak veya beğenmediğiniz bir kısayolu değiştirmek için.",
        ),
        steps: &[
            t(
                "Tools > Keyboard Shortcuts.... The list shows every command, where it lives and its shortcut. Type in the search box to narrow it.",
                "Araçlar > Klavye Kısayolları.... Liste her komutu, yerini ve kısayolunu gösterir. Daraltmak için arama kutusuna yazın.",
            ),
            t(
                "Select a command and click Assign, then press the key combination. A command can have several shortcuts; Assign adds one.",
                "Bir komut seçip Ata'ya tıklayın, sonra tuş birleşimine basın. Bir komutun birden çok kısayolu olabilir; Ata bir tane ekler.",
            ),
            t(
                "If another command already has the combination, the window says which; Reassign moves it to the selected command, Keep leaves things as they were.",
                "Birleşim başka bir komutta varsa pencere hangisinde olduğunu söyler; Yeniden ata onu seçili komuta taşır, Koru her şeyi olduğu gibi bırakır.",
            ),
            t(
                "The quick way: right-click a command in the ribbon, a menu, the tool library or the tool search and choose Assign Shortcut...; the window opens on it, waiting for the keys.",
                "",
            ),
            t(
                "Clear removes the shortcuts of the command, Reset gives it its defaults back, Reset all does that for every command.",
                "Temizle komutun kısayollarını kaldırır, Sıfırla varsayılanlarını geri verir, Tümünü sıfırla bunu her komut için yapar.",
            ),
            t(
                "Click OK to apply and save, or Cancel to drop the changes.",
                "Uygulamak ve kaydetmek için Tamam'a, değişiklikleri atmak için İptal'e tıklayın.",
            ),
        ],
        inputs: &[
            t(
                "Two keys one after the other, S then R say, are a shortcut too: click Assign Two Keys and press both. When you use it, the status line names the second keys there are for a moment. A key that starts others cannot be a shortcut alone; every other key acts at once.",
                "",
            ),
            t(
                "Save to File... and Load from File...: your own shortcuts as a file for another computer. Before a file is used the window shows what it changes and what of it clashes.",
                "",
            ),
            t(
                "Reserved keys cannot be assigned: Esc (cancel), Enter (OK), Tab (next value field), F2 (tool library), Ctrl+K (tool search) and M (mode of the running tool).",
                "Şu tuşlar atanamaz: Esc (iptal), Enter (Tamam), Tab (sonraki değer alanı), F2 (araç kitaplığı), Ctrl+K (araç arama) ve M (çalışan aracın kipi).",
            ),
            t(
                "A key without Ctrl (a letter, say) only works while no text box has the keyboard, and digits typed into a tool's value fields always go to the field.",
                "Ctrl'siz bir tuş (örneğin bir harf) yalnızca hiçbir metin kutusu klavyeyi tutmuyorken çalışır; bir aracın değer alanlarına yazılan rakamlar her zaman alana gider.",
            ),
        ],
        creates: t(
            "Nothing in the part: shortcuts are per user and are never stored in a part file.",
            "Parçada hiçbir şey: kısayollar kullanıcıya özeldir ve parça dosyasında saklanmaz.",
        ),
        shortcuts: t(
            "No shortcut of its own; Enter is OK, Esc is Cancel.",
            "Kendi kısayolu yok; Enter Tamam, Esc İptal'dir.",
        ),
        tips: t(
            "The tooltips, the menus, the tool library and the tool search always show the shortcut you have now. Tools > Customize has them on its page Keyboard. Agents use get_shortcuts, set_shortcut, clear_shortcut, reset_shortcuts, export_shortcuts and import_shortcuts; two keys are written with a space, \"S R\".",
            "",
        ),
        dev: Dev {
            code: "shortcuts::Shortcuts holds the user's overrides of the defaults the modules register (registry::Cmd::shortcut); Session::shortcuts is the effective table; the window (shortcut_editor.rs) edits shortcuts::ShortcutEditor's draft; the front end stores Session::take_shortcuts_change",
            files: &[
                "crates/kangal-core/src/shortcuts.rs",
                "crates/kangal-core/src/shortcuts/keys.rs",
                "crates/kangal-core/src/shortcuts/editor.rs",
                "crates/kangal-core/src/shortcuts/file.rs",
                "crates/kangal-core/src/session_shortcuts.rs",
                "crates/kangal-core/src/session_shortcut_keys.rs",
                "crates/kangal-app/src/shortcut_editor.rs",
                "crates/kangal-app/src/shortcut_keys.rs",
                "crates/kangal-app/src/command_menu.rs",
                "crates/kangal-app/src/prefs.rs",
                "docs/design/shortcuts.md",
            ],
            events: "run; shortcut_editor_mut().{select, start_capture, press, resolve, clear_selected, reset_*}; shortcut_editor_ok / cancel; press_key; assign_shortcut / remove_shortcut; MCP get_shortcuts, set_shortcut, clear_shortcut, reset_shortcuts, export_shortcuts, import_shortcuts",
            data: "Session::shortcut_bindings (per user, in the preferences under the key shortcuts); never in the document",
            kernel: "",
            tests: &[
                "crates/kangal-commands/src/core_tests/shortcuts_tests.rs::conflicts_are_reported_and_reassign_moves_the_key",
                "crates/kangal-commands/src/core_tests/session_shortcuts_tests.rs::the_defaults_are_what_the_window_always_did",
                "crates/kangal-app/src/app_shortcut_tests.rs::two_keys_run_a_command_and_the_status_line_tells_the_second",
                "crates/kangal-app/src/app_shortcut_tests.rs::a_reassigned_shortcut_works_and_the_old_key_does_not",
                "crates/kangal-mcp/tests/tools/settings.rs::an_agent_lists_sets_clears_and_resets_keyboard_shortcuts",
            ],
            notes: &["docs/design/shortcuts.md"],
        },
    },
    ToolHelp {
        id: "about",
        summary: t(
            "Opens the About OpenKangal window: the logo, the version of the program, its licence and the font it bundles.",
            "OpenKangal Hakkında penceresini açar: logo, program sürümü, lisansı ve birlikte gelen yazı tipi.",
        ),
        when: t(
            "To see which version you run (for a bug report, say) or under which licence OpenKangal is shared.",
            "Hangi sürümü kullandığınızı (örneğin bir hata raporu için) veya OpenKangal'ın hangi lisansla paylaşıldığını görmek için.",
        ),
        steps: &[
            t(
                "Help (the ? in the menu bar) > About OpenKangal.... It works with or without an open document.",
                "Yardım (menü çubuğundaki ?) > OpenKangal Hakkında.... Açık bir belge olsa da olmasa da çalışır.",
            ),
            t(
                "Click Close, or the cross of the window, when you are done.",
                "İşiniz bitince Kapat'a veya pencerenin çarpısına tıklayın.",
            ),
        ],
        inputs: &[],
        creates: t(
            "Nothing: the window only shows information.",
            "Hiçbir şey: pencere yalnızca bilgi gösterir.",
        ),
        shortcuts: t("No shortcut.", "Kısayol yok."),
        tips: t(
            "The logo is a kangal puppy, the shepherd dog of Anatolia.",
            "Logo, Anadolu'nun çoban köpeği kangalın bir yavrusudur.",
        ),
        dev: Dev {
            code: "Session::run(\"about\") sets Session::about_open; the front end draws the window (about.rs) with the logo of logo.rs and closes it with Session::close_about",
            files: &[
                "crates/kangal-core/src/session_shortcuts.rs",
                "crates/kangal-app/src/about.rs",
                "crates/kangal-app/src/logo.rs",
                "assets/logo/README.md",
            ],
            events: "run; close_about",
            data: "Session::about_open (never in the document)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/src/core_tests/session_shortcuts_tests.rs::the_about_window_opens_without_a_document_and_closes",
                "crates/kangal-app/src/app_snapshots/workspace.rs::about_window",
            ],
            notes: &["assets/logo/README.md"],
        },
    },
    ToolHelp {
        id: "open_guide",
        summary: t(
            "Opens the guide in your browser: a chapter for each field of the program, each with an example step by step.",
            "Kılavuzu tarayıcınızda açar: programın her alanı için, adım adım örneği olan bir bölüm.",
        ),
        when: t(
            "When you begin, or enter a field you have not used yet.",
            "Başlarken veya henüz kullanmadığınız bir alana girerken.",
        ),
        steps: &[t(
            "Help (the ? in the menu bar) > Guide.... Choose what you want to do.",
            "Yardım (menü çubuğundaki ?) > Kılavuz.... Ne yapmak istediğinizi seçin.",
        )],
        inputs: &[],
        creates: t(
            "Nothing: only your browser opens a page.",
            "Hiçbir şey: yalnızca tarayıcınız bir sayfa açar.",
        ),
        shortcuts: t("No shortcut.", "Kısayol yok."),
        tips: t(
            "It needs the internet. F2 over a tool explains that tool without it. An agent reads the guide of its build as the resource openkangal://guide.",
            "İnternet gerekir. Bir aracın üzerinde F2, o aracı internetsiz açıklar. Bir ajan kendi sürümünün kılavuzunu openkangal://guide kaynağından okur.",
        ),
        dev: Dev {
            code: "Session::run(\"open_guide\") sets Session::open_url to version::GUIDE_URL; the front end takes it with take_open_url and calls egui's open_url",
            files: &[
                "crates/kangal-model/src/version.rs",
                "crates/kangal-core/src/session_shortcuts.rs",
                "crates/kangal-mcp/src/guide.rs",
                "crates/kangal-app/src/app/mod.rs",
            ],
            events: "run; take_open_url",
            data: "Session::open_url (never in the document)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/src/core_tests/session_shortcuts_tests.rs::the_guide_opens_in_the_browser_without_a_document",
                "crates/kangal-mcp/src/guide.rs::every_chapter_of_the_index_can_be_read",
            ],
            notes: &["docs/guide/README.md"],
        },
    },
    ToolHelp {
        id: "report_problem",
        summary: t(
            "Opens a window in which you tell the project what went wrong. It adds the program version, the file format number, your operating system and architecture, and shows everything before you send it.",
            "Projeye neyin ters gittiğini anlattığınız bir pencere açar. Program sürümünü, dosya biçimi numarasını, işletim sistemini ve mimariyi ekler; göndermeden önce her şeyi gösterir.",
        ),
        when: t(
            "When something does not work as it should and you want to tell the project.",
            "Bir şey olması gerektiği gibi çalışmadığında ve projeye bildirmek istediğinizde.",
        ),
        steps: &[
            t(
                "Help (the ? in the menu bar) > Report a Problem.... The window opens.",
                "Yardım (menü çubuğundaki ?) > Sorun Bildir.... Pencere açılır.",
            ),
            t(
                "Write what you did, what you expected and what happened. Look through what would be sent, tick what may go along, then press Send, or Save as a File.",
                "Ne yaptığınızı, ne beklediğinizi ve ne olduğunu yazın. Gönderilecekleri gözden geçirin, eklenebilecekleri işaretleyin, sonra Gönder'e ya da Dosya Olarak Kaydet'e basın.",
            ),
        ],
        inputs: &[],
        creates: t(
            "Nothing in the document. A report goes to the project's site only when you press Send.",
            "Belgede hiçbir şey. Rapor projenin sitesine yalnız siz Gönder'e basınca gider.",
        ),
        shortcuts: t("No shortcut.", "Kısayol yok."),
        tips: t(
            "The name of your document is in the report; the log, a picture of the view and your e-mail address are in it only if you tick them. An agent reads a text for an issue, without file names, paths or content, from MCP get_state (problem_report), and cannot send one. Your part and the journal are never sent. Send is for you alone; Save as a File keeps the report, also when the site cannot be reached. Signing in to an account of the site is optional (Help > Sign In): the program never needs one, and never asks for your password, which you type on the site only. If you are signed in, the report goes in your name unless you take the tick away, and Help > My Reports shows the answers. A newer version is told at the bell at the top right of the window, where all messages of this run stand; Update Now there fetches it, checks that it comes from the project and puts it in place when you restart. It never does so by itself.",
            "Raporda belgenizin adı bulunur; günlük, görünümün resmi ve e-posta adresiniz yalnız işaretlerseniz girer. Bir ajan rapor gönderemez.",
        ),
        dev: Dev {
            code: "Session::run(\"report_problem\") sets Session::open_url to version::problem_report_url(); the front end takes it with take_open_url and calls egui's open_url",
            files: &[
                "crates/kangal-model/src/version.rs",
                "crates/kangal-core/src/session_shortcuts.rs",
                "crates/kangal-core/src/site/session.rs",
                "crates/kangal-app/src/site/report.rs",
                "crates/kangal-app/src/app/mod.rs",
            ],
            events: "run; take_open_url; MCP problem_report",
            data: "Session::open_url, Session::site (never in the document)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/site_tests.rs::a_report_goes_as_it_was_shown_and_only_when_sent",
                "crates/kangal-commands/tests/general/site_account_tests.rs::a_report_goes_with_the_account_or_without_as_the_person_says",
                "crates/kangal-commands/src/core_tests/session_shortcuts_tests.rs::report_a_problem_without_the_site_asks_for_the_issue_page_once",
                "crates/kangal-model/src/version.rs::the_report_names_the_build_and_nothing_personal",
                "crates/kangal-model/src/version.rs::the_url_is_encoded",
            ],
            notes: &["docs/adr/0008-versioning.md", "docs/design/site.md"],
        },
    },
    ToolHelp {
        id: "journal_save",
        summary: t(
            "Saves the journal of this session to a text file: every step that changed the session, in the order it happened. Open it later as a macro or attach it to a bug report.",
            "Bu oturumun günlüğünü bir metin dosyasına kaydeder: oturumu değiştiren her adım, olduğu sırayla. Sonra makro olarak çalıştırabilir veya hata raporuna ekleyebilirsiniz.",
        ),
        when: t(
            "To keep what you did as a macro, or to show someone exactly how a problem happened.",
            "Yaptıklarınızı makro olarak saklamak veya bir sorunun tam olarak nasıl oluştuğunu göstermek için.",
        ),
        steps: &[
            t(
                "Tools > Save Journal.... Choose where to store the file (extension .kjournal).",
                "Araçlar > Günlüğü Kaydet.... Dosyanın nereye kaydedileceğini seçin (uzantı .kjournal).",
            ),
            t(
                "The file has one step per line, so you can read it and edit it in any text editor.",
                "Dosyada satır başına bir adım vardır; herhangi bir metin düzenleyicide okuyabilir ve düzenleyebilirsiniz.",
            ),
        ],
        inputs: &[],
        creates: t(
            "Nothing in the part: the journal is never stored in the part file. It starts again with New and Open.",
            "Parçada hiçbir şey: günlük parça dosyasında saklanmaz. Yeni ve Aç ile yeniden başlar.",
        ),
        shortcuts: t("No shortcut.", "Kısayol yok."),
        tips: t(
            "Camera moves, hovering, window layout, options and shortcut changes are not recorded. Agents use get_journal.",
            "Kamera hareketleri, üzerine gelme, pencere düzeni, seçenekler ve kısayol değişiklikleri kaydedilmez. Ajanlar get_journal kullanır.",
        ),
        dev: Dev {
            code: "Session::run(\"journal_save\") -> FileRequest::Export (extension kjournal) of Session::journal().text(); recording is Session::rec in session_journal.rs",
            files: &[
                "crates/kangal-core/src/journal.rs",
                "crates/kangal-core/src/session_journal.rs",
                "docs/design/journal.md",
            ],
            events: "run; MCP get_journal",
            data: "Session::journal (in memory, never in the document)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/session_journal_tests.rs::a_recorded_session_replays_to_the_same_document",
                "crates/kangal-mcp/tests/tools/settings.rs::an_agent_reads_and_runs_a_journal",
            ],
            notes: &["docs/design/journal.md"],
        },
    },
    ToolHelp {
        id: "save_bug_report",
        summary: t(
            "Saves one zip file a developer can reproduce your problem from: the part as it is now, the journal of your steps on it, the end of the program's log, the program version and commit, your operating system and graphics adapter, how long the last update took feature by feature, and the failed features with their messages.",
            "Bir geliştiricinin sorununuzu yeniden oluşturabileceği tek bir zip dosyası kaydeder: parçanın şimdiki hali, üzerindeki adımlarınızın günlüğü, program günlüğünün sonu, program sürümü ve commit'i, işletim sisteminiz ve grafik kartınız, son güncellemenin özellik özellik ne kadar sürdüğü ve başarısız özellikler ile iletileri.",
        ),
        when: t(
            "When a feature fails, the update is slow or something else goes wrong and you want to report it: attach the file to the issue (Help > Report a Problem...).",
            "Bir özellik başarısız olduğunda, güncelleme yavaş olduğunda veya başka bir şey ters gittiğinde ve bunu bildirmek istediğinizde: dosyayı sorun kaydına ekleyin (Yardım > Sorun Bildir...).",
        ),
        steps: &[
            t(
                "Help (the ? in the menu bar) > Save Bug Report.... Choose where to store the file (extension .zip). A command you are in stays open.",
                "Yardım (menü çubuğundaki ?) > Hata Raporunu Kaydet.... Dosyanın nereye kaydedileceğini seçin (uzantı .zip). İçinde olduğunuz komut açık kalır.",
            ),
            t(
                "Look at what it holds before you share it (README.txt lists the files), then attach it to the issue.",
                "Paylaşmadan önce içine bakın (README.txt dosyaları listeler), sonra sorun kaydına ekleyin.",
            ),
        ],
        inputs: &[],
        creates: t(
            "Nothing in the part. The program sends nothing: the file stays where you save it. Besides your part and its journal (what you modelled and the names you gave) it holds no personal data: no user or machine name and no paths of your files.",
            "Parçada hiçbir şey. Program hiçbir şey göndermez: dosya kaydettiğiniz yerde kalır. Parçanız ve günlüğü (modellediğiniz şey ve verdiğiniz adlar) dışında kişisel veri içermez: kullanıcı veya makine adı ve dosyalarınızın yolları yoktur.",
        ),
        shortcuts: t("No shortcut.", "Kısayol yok."),
        tips: t(
            "For more detail in the log, set Tools > Options > Files > Log detail to Debug, or start the program with OPENKANGAL_LOG=debug, repeat the steps, then save the report. Agents call save_bug_report with a path.",
            "Günlükte daha fazla ayrıntı için Araçlar > Seçenekler > Dosyalar > Günlük ayrıntısı'nı Hata ayıklama yapın veya programı OPENKANGAL_LOG=debug ile başlatın, adımları tekrarlayın, sonra raporu kaydedin. Ajanlar save_bug_report'u bir yol ile çağırır.",
        ),
        dev: Dev {
            code: "Session::run(\"save_bug_report\") -> FileRequest::Export (extension zip) of Session::bug_report() (diag/report.rs: part, journal, logger::tail, report.json with diag::timings_json and diag::failures), without ending the running command",
            files: &[
                "crates/kangal-core/src/diag/mod.rs",
                "crates/kangal-core/src/diag/report.rs",
                "crates/kangal-core/src/diag/logger.rs",
                "crates/kangal-core/src/diag/zip.rs",
                "docs/design/diagnostics.md",
            ],
            events: "run; MCP save_bug_report",
            data: "Session::bug_report (never in the document)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/src/core_tests/diag_tests.rs::a_bug_report_holds_every_part_and_reopens",
                "crates/kangal-mcp/tests/tools/commands.rs::an_agent_saves_a_bug_report_of_a_failing_part",
            ],
            notes: &["docs/design/diagnostics.md"],
        },
    },
    ToolHelp {
        id: "journal_run",
        summary: t(
            "Runs a macro: replays the steps of a journal file on the document you have open. The result is shown in the status bar.",
            "Bir makro çalıştırır: bir günlük dosyasının adımlarını açık belgenizde yeniden oynatır. Sonuç durum çubuğunda görünür.",
        ),
        when: t(
            "To repeat a recorded sequence, or to reproduce a bug report.",
            "Kaydedilmiş bir diziyi tekrarlamak veya bir hata raporunu yeniden üretmek için.",
        ),
        steps: &[
            t(
                "Tools > Run Macro.... Choose a journal file.",
                "Araçlar > Makro Çalıştır.... Bir günlük dosyası seçin.",
            ),
            t(
                "The steps run one after another, each with its own undo entry. If the program refuses a step, the macro stops and the status bar names the step number, the step and the reason; the steps before it stay done.",
                "Adımlar birbiri ardına çalışır, her birinin kendi geri alma kaydı olur. Program bir adımı reddederse makro durur ve durum çubuğu adım numarasını, adımı ve nedenini söyler; öncesindeki adımlar yapılmış kalır.",
            ),
        ],
        inputs: &[],
        creates: t(
            "Whatever the steps do. The replayed steps are recorded in the journal of this session too.",
            "Adımların yaptığı her şey. Oynatılan adımlar bu oturumun günlüğüne de kaydedilir.",
        ),
        shortcuts: t("No shortcut.", "Kısayol yok."),
        tips: t(
            "A journal that holds more than a macro may do, such as an import or a macro to keep in the part, asks first whether it is yours: run it only if you recorded it or trust who did. On another document an object that was there when the recording began is found by its name in the tree (a plane, a sketch, a body); what the macro makes itself needs no name. The grid and constraint settings of the recording hold while it runs. Files are not exported. Agents use run_journal.",
            "Nesneler kimlikleriyle adlandırılır; bu yüzden makro kaydedildiği belgeye uyar (genelde yeni bir belge). Ajanlar run_journal kullanır.",
        ),
        dev: Dev {
            code: "Session::run(\"journal_run\") -> FileRequest::Macro; the front end reads the file and calls Workspace::run_journal_file(text), which asks (Session::question) or replays",
            files: &[
                "crates/kangal-core/src/journal.rs",
                "crates/kangal-core/src/session_journal.rs",
                "docs/design/journal.md",
            ],
            events: "run; MCP run_journal",
            data: "Session::journal (in memory); Session::macro_message for the status bar",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/general/session_journal_tests.rs::a_step_the_session_refuses_stops_the_replay_and_keeps_the_earlier_steps",
                "crates/kangal-app/src/app_journal_tests.rs::the_tools_menu_saves_the_journal_and_runs_a_macro_and_the_status_bar_says_how_it_went",
            ],
            notes: &["docs/design/journal.md"],
        },
    },
];
