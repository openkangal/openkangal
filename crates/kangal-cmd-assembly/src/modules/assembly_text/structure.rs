// SPDX-License-Identifier: AGPL-3.0-or-later
//! Texts of module `assembly`: the structure of a product: its components, their names and what is not
//! loaded.

/// `(key, English, Turkish)`.
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    (
        "asm_flexible",
        "Flexible/Rigid Sub-Assembly",
        "Flexible/Rigid Sub-Assembly",
    ),
    (
        "asm_flexible_title",
        "Flexible/Rigid Sub-Assembly",
        "Flexible/Rigid Sub-Assembly",
    ),
    (
        "prompt_asm_flexible",
        "Select an instance of a product document to make it flexible (or rigid again), then OK",
        "Select an instance of a product document to make it flexible (or rigid again), then OK",
    ),
    (
        "err_asm_flexible_pick",
        "Select an instance of a product document (a sub-assembly) whose file is open",
        "Select an instance of a product document (a sub-assembly) whose file is open",
    ),
    (
        "note_asm_flexible",
        "{} is flexible: its components move on their own; its document does not change",
        "{} is flexible: its components move on their own; its document does not change",
    ),
    (
        "note_asm_rigid",
        "{} is rigid: its components are where its document has them",
        "{} is rigid: its components are where its document has them",
    ),
    (
        "f_asm_creation_mode",
        "Creation mode",
        "Creation mode",
    ),
    (
        "asm_creation_default",
        "Default: close after one",
        "Default: close after one",
    ),
    (
        "asm_creation_chain",
        "Chain: from the last element",
        "Chain: from the last element",
    ),
    (
        "asm_creation_stack",
        "Stack: from the first element",
        "Stack: from the first element",
    ),
    (
        "f_asm_connection",
        "Elements",
        "Elements",
    ),
    (
        "asm_connected",
        "Connected",
        "Connected",
    ),
    (
        "asm_disconnected",
        "Disconnected: pick the element again in the active box",
        "Disconnected: pick the element again in the active box",
    ),
    (
        "asm_is_flexible",
        "Flexible sub-assembly",
        "Flexible sub-assembly",
    ),
    (
        "asm_is_hidden",
        "Hidden (Hide/Show shows it again)",
        "Hidden (Hide/Show shows it again)",
    ),
    (
        "note_undo_linked",
        "Undone in {} too",
        "Undone in {} too",
    ),
    (
        "note_redo_linked",
        "Redone in {} too",
        "Redone in {} too",
    ),
    (
        "note_undo_not_linked",
        "{} has newer changes: its own change stays, undo it there",
        "{} has newer changes: its own change stays, undo it there",
    ),
    (
        "journal_why_component",
        "a component of this step is not in the product",
        "a component of this step is not in the product",
    ),
    ("wb_assembly", "Assembly Design", "Montaj Tasarımı"),
    ("tab_assembly", "ASSEMBLY", "MONTAJ"),
    ("tb_product_structure", "PRODUCT STRUCTURE", "ÜRÜN YAPISI"),
    ("new_product", "New Product", "Yeni Ürün"),
    ("asm_new_component", "New Component", "Yeni Bileşen"),
    ("asm_new_product", "New Product", "Yeni Ürün"),
    ("asm_new_part", "New Part", "Yeni Parça"),
    (
        "asm_existing_component",
        "Existing Component",
        "Mevcut Bileşen",
    ),
    ("asm_rename", "Rename Instance", "Örneği Yeniden Adlandır"),
    ("f_part_number", "Part number", "Parça numarası"),
    (
        "asm_part_number_conflict",
        "Part Number Conflict",
        "Parça Numarası Çakışması",
    ),
    (
        "asm_part_number_conflict_title",
        "Part Number Conflict",
        "Parça Numarası Çakışması",
    ),
    (
        "prompt_part_number_conflict",
        "Give the inserted document a new part number, or keep the document already in the product",
        "Eklenen belgeye yeni bir parça numarası verin veya üründeki belgeyi kullanın",
    ),
    ("f_pnc_what", "Conflict", "Çakışma"),
    (
        "pnc_what",
        "{} has the part number {}, which another document of this product has.",
        "{} belgesinin parça numarası {}; bu üründe başka bir belge de bu numarayı taşıyor.",
    ),
    ("f_pnc_new", "New part number", "Yeni parça numarası"),
    ("f_pnc_rename", "Rename", "Yeniden adlandır"),
    (
        "f_pnc_keep",
        "Keep the existing document",
        "Mevcut belgeyi kullan",
    ),
    (
        "err_part_number_taken",
        "Another document of this product has this part number.",
        "Bu üründe başka bir belge bu parça numarasını taşıyor.",
    ),
    (
        "err_part_number_empty",
        "Type a part number.",
        "Bir parça numarası yazın.",
    ),
    (
        "err_part_number_keep",
        "The part number belongs to a component of the product's own: there is no document to keep.",
        "Parça numarası ürünün kendi bileşenine ait: kullanılacak bir belge yok.",
    ),
    (
        "err_part_number_conflict_none",
        "There is no part number conflict to settle.",
        "Çözülecek bir parça numarası çakışması yok.",
    ),
    (
        "asm_rename_title",
        "Rename Instance",
        "Örneği Yeniden Adlandır",
    ),
    (
        "prompt_asm_rename",
        "Select a component, type its instance name, then OK",
        "Bir bileşen seçin, örnek adını yazın, sonra Tamam",
    ),
    ("f_component", "Component", "Bileşen"),
    ("f_instance_name", "Instance name", "Örnek adı"),
    (
        "err_asm_rename_none",
        "Select the component to rename.",
        "Yeniden adlandırılacak bileşeni seçin.",
    ),
    (
        "err_asm_rename_empty",
        "An instance name cannot be empty.",
        "Örnek adı boş olamaz.",
    ),
    (
        "err_asm_rename_taken",
        "Another component of the same product has this instance name.",
        "Aynı üründe başka bir bileşen bu örnek adını taşıyor.",
    ),
    (
        "err_asm_cycle",
        "A product cannot contain itself: the component was not inserted.",
        "Bir ürün kendini içeremez: bileşen eklenmedi.",
    ),
    (
        "err_asm_not_document",
        "The file is not an OpenKangal part or product: it was not inserted.",
        "Dosya bir OpenKangal parçası veya ürünü değil: eklenmedi.",
    ),
    (
        "asm_searching",
        "{} is not open: looking for its file.",
        "{} açık değil: dosyası aranıyor.",
    ),
    (
        "asm_missing",
        "{} was not found (looked for: {}). Open its file to load the component, or take another file with Replace Component.",
        "{} bulunamadı (arandığı yer: {}). Bileşeni yüklemek için dosyasını açın ya da Replace Component ile başka dosya seçin.",
    ),
    (
        "asm_missing_other",
        "Another document lies at {}, under the name of the one this product was made with ({}; looked for: {}). The component keeps its place and constraints: Take the Document Found or Replace Component gives it the new document.",
        "",
    ),
    (
        "asm_not_loaded",
        "{} component(s) not shown: {}. Replace Component gives them a document",
        "",
    ),
    (
        "asm_not_loaded_other",
        "{} (another document lies at this path)",
        "",
    ),
    ("asm_not_loaded_no_file", "{} (no file)", ""),
    (
        "asm_not_loaded_several",
        "{} (several files hold it and differ: open the one that is meant)",
        "",
    ),
    (
        "asm_not_loaded_hover",
        "They are marked in the tree and keep their places and constraints. Take the Document Found gives them the documents that lie in the place of theirs; Replace Component gives a selected one any other. Or open the file of the document it was made with.",
        "",
    ),
    ("f_absent", "Not included", ""),
    ("note_absent", "Written without: {}", ""),
    ("absent_no_file", "not loaded, its file was not found", ""),
    (
        "absent_other",
        "not loaded, another document lies at {}",
        "",
    ),
    ("absent_searching", "not loaded yet, its file is looked for", ""),
    ("absent_cycle", "not shown, it contains this product", ""),
    ("absent_computing", "its geometry is still being computed", ""),
    ("absent_no_body", "it has no body", ""),
    ("absent_failed", "it has no body, {}", ""),
    ("absent_hidden", "its bodies are hidden in its document", ""),
    ("absent_no_solid", "it has no solid", ""),
    ("absent_mesh", "a mesh, over the size budget of the file", ""),
    ("absent_waits", "as it was before, it waits for Update", ""),
    ("absent_earlier", "without a feature that failed, {}", ""),
    (
        "asm_cycle",
        "{} contains this product: it is not shown.",
        "{} bu ürünü içeriyor: gösterilmiyor.",
    ),
    (
        "chk_component_duplicate",
        "the component id {} is used twice",
        "{} bileşen kimliği iki kez kullanılmış",
    ),
    (
        "chk_component_next_id",
        "the component id {} is not below next_id",
        "{} bileşen kimliği next_id değerinin altında değil",
    ),
    (
        "chk_component_placement",
        "the placement of {} is not a rotation and a translation",
        "{} konumu bir döndürme ve öteleme değil",
    ),
    (
        "chk_component_document",
        "{} names a document that is not in the list of documents",
        "{} belge listesinde olmayan bir belgeyi gösteriyor",
    ),
    (
        "chk_component_instance",
        "two components of one parent are named {}",
        "aynı üst öğenin iki bileşeni {} adını taşıyor",
    ),
];
