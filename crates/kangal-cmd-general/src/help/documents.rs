// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: several documents open at once: Close and the Window menu's
//! Next / Previous Document.

use super::{t, Dev, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-core/src/workspace.rs",
    "crates/kangal-core/src/session/files.rs",
    "crates/kangal-app/src/app/mod.rs",
];

const NOTES: &[&str] = &["docs/design/workspace.md"];

const CYCLE_DEV: Dev = Dev {
    code: "Workspace::run(\"window_next\" / \"window_previous\") -> Workspace::cycle; the shared \
           values (options, shortcuts, clipboard, ribbon) are handed to the session made active",
    files: FILES,
    events: "run",
    data: "none (which document is active is not part of a document)",
    kernel: "",
    tests: &[
        "crates/kangal-commands/src/core_tests/workspace_tests.rs::cycling_goes_round_the_documents",
        "crates/kangal-app/src/app_workspace_tests.rs::ctrl_tab_cycles_the_documents",
    ],
    notes: NOTES,
};

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "save_management",
        summary: t(
            "Lists every open document with its state and lets you choose, per document, to save it, save it under another name, or leave it.",
            "Lists every open document with its state and lets you choose, per document, to save it, save it under another name, or leave it.",
        ),
        when: t(
            "Before closing a session of several parts, products and drawings, or to move a whole product to a new folder.",
            "Before closing a session of several parts, products and drawings, or to move a whole product to a new folder.",
        ),
        steps: &[
            t(
                "File > Save Management...",
                "File > Save Management...",
            ),
            t(
                "Pick a row, then choose Save, Save As, Don't save or Save as new document (a copy with an identity of its own) for it. New and modified documents start as Save As and Save.",
                "Pick a row, then choose Save, Save As, Don't save or Save as new document (a copy with an identity of its own) for it. New and modified documents start as Save As and Save.",
            ),
            t(
                "For Save As, type the file name, give a directory or use Propagate directory (the folder of the chosen document goes to every Save As row), then click OK.",
                "For Save As, type the file name, give a directory or use Propagate directory (the folder of the chosen document goes to every Save As row), then click OK.",
            ),
        ],
        inputs: &[],
        creates: t(
            "The files of the chosen documents; a product's links are rewritten to the new places.",
            "The files of the chosen documents; a product's links are rewritten to the new places.",
        ),
        shortcuts: NONE,
        tips: t(
            "Documents saved with Save As keep their permanent id (use Save As New Document for a new one); a new document never replaces a file that already exists, it takes the next free name.",
            "Documents saved with Save As keep their permanent id (use Save As New Document for a new one); a new document never replaces a file that already exists, it takes the next free name.",
        ),
        dev: Dev {
            code: "Workspace::run(\"save_management\") -> Workspace::feed_file_management; SaveManagement::ok -> Order::Save -> Workspace::queue_save",
            files: &[
                "crates/kangal-cmd-general/src/commands/file_management.rs",
                "crates/kangal-core/src/workspace_file_management.rs",
                "crates/kangal-core/src/file_management.rs",
            ],
            events: "run; set_field / set_field_text / select_row / press; ok (the workspace carries out the orders at the next take_file_request)",
            data: "Cx::files (Bridge, Order)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/general/session_file_management_tests.rs::save_management_lists_the_documents_and_saves_a_product_with_its_parts_into_one_new_directory"],
            notes: &["docs/design/file-management.md"],
        },
    },
    ToolHelp {
        id: "send_to_directory",
        summary: t(
            "Copies the active document and every document it links to into a folder, with new file names if you like and the links rewritten.",
            "Copies the active document and every document it links to into a folder, with new file names if you like and the links rewritten.",
        ),
        when: t(
            "To hand a complete product to someone, or to archive it as one folder.",
            "To hand a complete product to someone, or to archive it as one folder.",
        ),
        steps: &[
            t(
                "File > Send To Directory...",
                "File > Send To Directory...",
            ),
            t(
                "The list shows the document and the open documents it links to; pick a row to rename its file. Type the directory, then click OK.",
                "The list shows the document and the open documents it links to; pick a row to rename its file. Type the directory, then click OK.",
            ),
            t(
                "Documents it links to that are not open are counted: click Take the ones that are not open along to read and list them; what is not found stays behind.",
                "Documents it links to that are not open are counted: click Take the ones that are not open along to read and list them; what is not found stays behind.",
            ),
        ],
        inputs: &[t(
            "More, One Packed File: the copies in one ZIP file instead of a folder; OK asks where to save it.",
            "More, One Packed File: the copies in one ZIP file instead of a folder; OK asks where to save it.",
        )],
        creates: t(
            "One file per row in the directory; permanent ids are kept and the path hints of the copies point to each other.",
            "One file per row in the directory; permanent ids are kept and the path hints of the copies point to each other.",
        ),
        shortcuts: NONE,
        tips: t(
            "The open documents are not changed: they keep their files and names.",
            "The open documents are not changed: they keep their files and names.",
        ),
        dev: Dev {
            code: "Workspace::run(\"send_to_directory\"); SendToDirectory::ok -> Order::SendTo -> Workspace::send_to -> FileRequest::WriteFiles",
            files: &[
                "crates/kangal-cmd-general/src/commands/file_management.rs",
                "crates/kangal-core/src/workspace_file_management.rs",
                "crates/kangal-core/src/file_management.rs",
            ],
            events: "run; set_field / set_field_text / select_row / press; ok (the workspace carries out the orders at the next take_file_request)",
            data: "Cx::files (Bridge, Order)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/general/session_file_management_tests.rs::send_to_directory_copies_a_product_with_its_parts_and_rewrites_the_links"],
            notes: &["docs/design/file-management.md"],
        },
    },
    ToolHelp {
        id: "desk",
        summary: t(
            "Shows the links of the active document, and of the documents below it, as an indented list; missing documents are marked.",
            "Shows the links of the active document, and of the documents below it, as an indented list; missing documents are marked.",
        ),
        when: t(
            "To see what a product or drawing depends on and to repair a broken link.",
            "To see what a product or drawing depends on and to repair a broken link.",
        ),
        steps: &[
            t(
                "File > Desk...",
                "File > Desk...",
            ),
            t(
                "A document that cannot be found is marked MISSING. Find looks for it again beside the product; Open makes a found document active; Replace points the link to another open document (tick the box if it is not the same document).",
                "A document that cannot be found is marked MISSING. Find looks for it again beside the product; Open makes a found document active; Replace points the link to another open document (tick the box if it is not the same document).",
            ),
        ],
        inputs: &[],
        creates: t(
            "Nothing by itself; Replace and Isolate change the document (one undo step).",
            "Nothing by itself; Replace and Isolate change the document (one undo step).",
        ),
        shortcuts: NONE,
        tips: t(
            "Find follows the same search as opening a product: the stored path, the name beside the product, then every file in its folder with that id.",
            "Find follows the same search as opening a product: the stored path, the name beside the product, then every file in its folder with that id.",
        ),
        dev: Dev {
            code: "Workspace::run(\"desk\"); Desk::press -> Order::{Find, Open, Replace}",
            files: &[
                "crates/kangal-cmd-general/src/commands/file_management.rs",
                "crates/kangal-core/src/workspace_file_management.rs",
                "crates/kangal-core/src/file_management.rs",
            ],
            events: "run; set_field / set_field_text / select_row / press; ok (the workspace carries out the orders at the next take_file_request)",
            data: "Cx::files (Bridge, Order)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/general/session_file_management_tests.rs::desk_lists_the_link_graph_and_marks_missing_documents"],
            notes: &["docs/design/file-management.md"],
        },
    },
    ToolHelp {
        id: "links",
        summary: t(
            "Lists the links of the active document (one level) and lets you find, open or replace each.",
            "Lists the links of the active document (one level) and lets you find, open or replace each.",
        ),
        when: t(
            "To repair one link of a product or drawing.",
            "To repair one link of a product or drawing.",
        ),
        steps: &[
            t(
                "Edit > Links...",
                "Edit > Links...",
            ),
            t(
                "Pick a link, then Find, Open or Replace as in the Desk; Isolate makes the views of a drawing keep what they show and forget the document.",
                "Pick a link, then Find, Open or Replace as in the Desk; Isolate makes the views of a drawing keep what they show and forget the document.",
            ),
        ],
        inputs: &[],
        creates: t(
            "Nothing by itself; Replace and Isolate change the document (one undo step).",
            "Nothing by itself; Replace and Isolate change the document (one undo step).",
        ),
        shortcuts: NONE,
        tips: t(
            "The Desk shows the same list for every level.",
            "The Desk shows the same list for every level.",
        ),
        dev: Dev {
            code: "Workspace::run(\"links\"); Desk::links",
            files: &[
                "crates/kangal-cmd-general/src/commands/file_management.rs",
                "crates/kangal-core/src/workspace_file_management.rs",
                "crates/kangal-core/src/file_management.rs",
            ],
            events: "run; set_field / set_field_text / select_row / press; ok (the workspace carries out the orders at the next take_file_request)",
            data: "Cx::files (Bridge, Order)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/general/session_file_management_tests.rs::edit_links_replaces_a_link_with_another_open_document_only_when_the_box_allows_it"],
            notes: &["docs/design/file-management.md"],
        },
    },
    ToolHelp {
        id: "close",
        summary: t("Closes the active document.", "Etkin belgeyi kapatır."),
        when: t(
            "When you are done with one of the open documents.",
            "Açık belgelerden biriyle işiniz bittiğinde.",
        ),
        steps: &[
            t(
                "File > Close (Ctrl+W). A document with unsaved changes asks first: Yes saves it (asking where if it was never saved) and closes it, No closes it without saving, Cancel keeps it open.",
                "Dosya > Kapat (Ctrl+W). Kaydedilmemiş değişikliği olan bir belge önce sorar: Evet kaydeder (hiç kaydedilmediyse nereye diye sorar) ve kapatır, Hayır kaydetmeden kapatır, İptal açık tutar.",
            ),
            t(
                "The document before it in the Window menu becomes active. After the last one the view is empty and only New, Open, Options and Keyboard Shortcuts work.",
                "Pencere menüsünde ondan önceki belge etkin olur. Sonuncusundan sonra görünüm boştur ve yalnız Yeni, Aç, Seçenekler ve Klavye Kısayolları çalışır.",
            ),
        ],
        inputs: &[],
        creates: NONE,
        shortcuts: t("Ctrl+W", "Ctrl+W"),
        tips: t(
            "The clipboard stays: what you copied can still be pasted into another document.",
            "Pano kalır: kopyaladığınız başka bir belgeye yine yapıştırılabilir.",
        ),
        dev: Dev {
            code: "Workspace::run(\"close\") -> Workspace::close_active (Session::confirm = \
                   \"close\" when modified; Workspace::answer, Workspace::saved)",
            files: FILES,
            events: "run; answer (the save question); saved / file_cancelled / file_failed",
            data: "none",
            kernel: "",
            tests: &[
                "crates/kangal-commands/src/core_tests/workspace_tests.rs::close_asks_when_modified_and_closes_on_no",
                "crates/kangal-app/src/app_workspace_tests.rs::close_with_unsaved_changes_asks_first",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "window_next",
        summary: t(
            "Makes the next open document the active one.",
            "Sonraki açık belgeyi etkin yapar.",
        ),
        when: t(
            "To switch between the open documents.",
            "Açık belgeler arasında geçiş yapmak için.",
        ),
        steps: &[t(
            "Window > Next Document (Ctrl+Tab), or choose the document by name in the Window menu. Each document comes back with its own view, workbench, selection, running command and undo history.",
            "Pencere > Sonraki Belge (Ctrl+Tab) veya Pencere menüsünde belgeyi adıyla seçin. Her belge kendi görünümü, tezgâhı, seçimi, çalışan komutu ve geri alma geçmişiyle geri gelir.",
        )],
        inputs: &[],
        creates: NONE,
        shortcuts: t("Ctrl+Tab", "Ctrl+Tab"),
        tips: t(
            "In a browser Ctrl+Tab switches the browser's tabs: use the Window menu there.",
            "Tarayıcıda Ctrl+Tab tarayıcının sekmelerini değiştirir: orada Pencere menüsünü kullanın.",
        ),
        dev: CYCLE_DEV,
    },
    ToolHelp {
        id: "window_previous",
        summary: t(
            "Makes the previous open document the active one.",
            "Önceki açık belgeyi etkin yapar.",
        ),
        when: t(
            "To switch back between the open documents.",
            "Açık belgeler arasında geri geçiş yapmak için.",
        ),
        steps: &[t(
            "Window > Previous Document (Ctrl+Shift+Tab).",
            "Pencere > Önceki Belge (Ctrl+Shift+Tab).",
        )],
        inputs: &[],
        creates: NONE,
        shortcuts: t("Ctrl+Shift+Tab", "Ctrl+Shift+Tab"),
        tips: NONE,
        dev: CYCLE_DEV,
    },
];
