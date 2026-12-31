// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `import`: File > Import (STL and STEP into the part) and the
//! Import Mesh dialog; the imported features `Solid.n` and `Mesh.n`
//! (docs/design/import.md). File > Open of an .stl, .stp or .step file is
//! the workspace's (workspace_import.rs).

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, FeatureHooks, Menu, Registrar};

pub fn register(r: &mut Registrar) {
    // The front end chooses the file and hands its bytes back
    // (`FileRequest::Import`, session_import.rs).
    r.command(Cmd::new("import").order(395));
    r.command(
        Cmd::new("mesh_import")
            .create(|_| Box::new(mesh_import::MeshImportCommand::empty()))
            .order(396),
    );
    r.command(Cmd::new("replace_solid").order(397));
    r.command(
        Cmd::new("open_parts")
            .create(|_| Box::<open_parts::OpenParts>::default())
            .without_document()
            .order(398),
    );
    r.menu(Menu::File, 55, "import");
    r.menu(Menu::File, 56, "open_parts");
    r.tree_menu(
        75,
        crate::workbench::TreeMenuEntry::Command("replace_solid"),
    );
    r.feature(FeatureHooks {
        kind: "DatumSolid",
        command: Some("import"),
        tree_icon: "datum_solid",
    });
    r.feature(FeatureHooks {
        kind: "DatumShape",
        command: Some("import"),
        tree_icon: "datum_shape",
    });
    r.feature(FeatureHooks {
        kind: "Mesh",
        command: Some("mesh_import"),
        tree_icon: "mesh_import",
    });
    r.help(crate::help::import::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`.
const TEXT: &[(&str, &str, &str)] = &[
    ("open_parts", "Open Parts of a File...", ""),
    ("open_parts_title", "Open Parts of a File", ""),
    ("prompt_pf_file", "Choose a STEP file", ""),
    (
        "prompt_pf_choose",
        "Click what is not wanted, then Open: only the rest is read",
        "",
    ),
    ("f_pf_file", "File...", ""),
    ("f_pf_state", "In it", ""),
    ("f_pf_products", "Products", ""),
    ("f_pf_open", "Open", ""),
    (
        "pf_state",
        "{file}: {n} of {all} solids, surfaces and sets of curves will be read",
        "",
    ),
    ("pf_in", "\u{2022}", ""),
    ("pf_out", "\u{2013}", ""),
    ("pf_some", "partly", ""),
    (
        "err_pf_kind",
        "{} is not a STEP file: only a STEP file says what is in it before it is read",
        "",
    ),
    ("import", "Import...", "İçe Aktar..."),
    (
        "replace_solid",
        "Replace from File...",
        "Dosyadan Değiştir...",
    ),
    (
        "err_replace_solid_pick",
        "Select one imported solid, surface or curve (Solid.n, Surface.n, Curve.n) to replace from a file",
        "",
    ),
    (
        "err_replace_solid_kind",
        "{} is not a STEP or IGES file: an imported solid is replaced from a STEP or IGES file.",
        "{} bir STEP veya IGES dosyası değil: içe aktarılmış katı bir STEP veya IGES dosyasından değiştirilir.",
    ),
    (
        "err_replace_solid_count",
        "The file holds {} solids: Replace from File needs a file with one solid.",
        "Dosyada {} katı var: Dosyadan Değiştir tek katılı bir dosya ister.",
    ),
    (
        "err_replace_shape_count",
        "The file holds {} of the kind selected: Replace from File needs a file with one.",
        "",
    ),
    ("mesh_import", "Import Mesh", ""),
    ("mesh_import_title", "Import Mesh", ""),
    (
        "prompt_mesh_import",
        "Choose the unit the file's numbers are in, then click OK",
        "Dosyadaki sayıların birimini seçin, sonra Tamam'a tıklayın",
    ),
    ("f_mesh_unit", "Unit", "Birim"),
    ("f_mesh_triangles", "Triangles", "Üçgenler"),
    ("f_mesh_state", "Mesh", "Ağ"),
    ("f_mesh_size", "Size", "Boyut"),
    ("mesh_closed", "Closed", "Kapalı"),
    ("mesh_open", "Open (not closed)", "Açık (kapalı değil)"),
    ("unit_mm", "Millimetre (mm)", "Milimetre (mm)"),
    ("unit_m", "Metre (m)", "Metre (m)"),
    ("unit_inch", "Inch (in)", "İnç (in)"),
    ("unit_cm", "Centimetre (cm)", "Santimetre (cm)"),
    ("m_kind_mesh", "Mesh", "Ağ"),
    (
        "m_no_volume_mesh",
        "None: the mesh is not closed",
        "Yok: ağ kapalı değil",
    ),
    // Refusals (a notice; `{}` is what it is about).
    (
        "err_mesh_import_no_file",
        "Use File > Import to read a mesh or points into the part",
        "",
    ),
    (
        "err_import_kind",
        "{} is no mesh, STEP, IGES, IDF or printer path file: nothing was imported.",
        "",
    ),
    (
        "err_import_dxf",
        "{} is a 2D drawing: open a sketch and use Insert DXF or SVG, or a drawing and use Insert DXF.",
        "",
    ),
    (
        "err_import_svg",
        "{} is a 2D picture: open a sketch and use Insert DXF or SVG.",
        "",
    ),
    (
        "err_import_dwg",
        "{} is a DWG file, which is not read: save it as DXF in the program it comes from.",
        "",
    ),
    (
        "err_import_mesh_kind",
        "{} is a mesh of a kind that is not read: save it as STL, PLY or OBJ.",
        "",
    ),
    (
        "err_scan_number",
        "A point of the file is no number: nothing was imported.",
        "",
    ),
    (
        "err_scan_empty",
        "The file holds no points: nothing was imported.",
        "",
    ),
    (
        "err_scan_corner",
        "A face of the file names point {}, which it does not have: nothing was imported.",
        "",
    ),
    (
        "err_scan_line",
        "Line {} of the file cannot be read: nothing was imported.",
        "",
    ),
    (
        "err_scan_head",
        "The head of the file cannot be read ({}): nothing was imported.",
        "",
    ),
    (
        "err_scan_short",
        "The file ends early, at {}: nothing was imported.",
        "",
    ),
    (
        "err_scan_no_skin",
        "No surface goes through the {} points of the file: they are too few, or lie on no skin.",
        "",
    ),
    (
        "err_import_solid_kind",
        "{} is of a kind that is not read: save it as STEP in the program it comes from.",
        "",
    ),
    (
        "err_import_product",
        "Import reads into a part: open the file (File > Open) to make a product of it.",
        "İçe aktarma bir parçaya okur: ürün yapmak için dosyayı açın (Dosya > Aç).",
    ),
    (
        "err_path_no_beads",
        "The path file lays no bead: nothing was imported.",
        "",
    ),
    (
        "err_path_many",
        "The path file is too long to draw: more than 100000 straight pieces. Nothing was imported. {}.",
        "",
    ),
    ("note_path_read", "The path file: {}.", ""),
    (
        "err_stl_empty",
        "The STL file holds no triangles: nothing was imported.",
        "STL dosyasında üçgen yok: hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_stl_not_stl",
        "The file is not an STL file: nothing was imported.",
        "Dosya bir STL dosyası değil: hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_stl_bad_number",
        "The STL file has a number that cannot be read ({}): nothing was imported.",
        "STL dosyasında okunamayan bir sayı var ({}): hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_step_not_step",
        "The file is not a STEP file (ISO 10303-21): nothing was imported.",
        "Dosya bir STEP dosyası (ISO 10303-21) değil: hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_step_syntax",
        "The STEP file cannot be read at {}: nothing was imported.",
        "STEP dosyası şu noktada okunamıyor: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_step_unmapped",
        "The STEP file holds geometry OpenKangal cannot read yet: {}. Nothing was imported.",
        "STEP dosyasında OpenKangal'ın henüz okuyamadığı geometri var: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_step_bad_entity",
        "The STEP file has an entity that does not hold together: {}. Nothing was imported.",
        "STEP dosyasında tutarsız bir varlık var: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_step_bad_geometry",
        "The STEP file has geometry that cannot be built: {}. Nothing was imported.",
        "STEP dosyasında kurulamayan geometri var: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_step_bad_solid",
        "A solid of the STEP file is not closed even after healing: {}. Nothing was imported.",
        "STEP dosyasındaki bir katı onarımdan sonra da kapalı değil: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "note_step_left_out",
        "Not everything of the file is in. {}",
        "",
    ),
    (
        "note_step_lacking",
        "The shapes are in, but look at them: {}",
        "",
    ),
    (
        "err_step_cut_off",
        "The STEP file ends in the middle, at line {}, before a solid is complete: nothing was imported. Get the file again.",
        "",
    ),
    (
        "err_import_too_large",
        "A shape of the file is too large: {}. Nothing was imported. The file may be in another unit than it says.",
        "",
    ),
    (
        "err_mesh_too_large",
        "In this unit the mesh reaches more than 1 km from the origin, too far to work on: choose a smaller unit",
        "",
    ),
    (
        "note_step_healed",
        "The shapes are in. What the file has otherwise: {}",
        "",
    ),
    (
        "err_import_stopped",
        "Stopped: nothing was imported",
        "",
    ),
    (
        "err_step_no_solid",
        "The STEP file holds no solid, surface or curve: nothing was imported.",
        "",
    ),
    (
        "err_import_switched_off",
        "The file holds no solid, and {} surfaces or sets of curves that Tools > Options > Files > Exchange leaves out: nothing was imported.",
        "",
    ),
    (
        "err_step_bad_assembly",
        "The product structure of the STEP file does not hold together: {}. Nothing was imported.",
        "STEP dosyasının ürün yapısı tutarsız: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_iges_not_iges",
        "The file is not an IGES file ({}): nothing was imported.",
        "Dosya bir IGES dosyası değil ({}): hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_iges_syntax",
        "The IGES file cannot be read at {}: nothing was imported.",
        "IGES dosyası şu noktada okunamıyor: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_iges_unmapped",
        "The IGES file holds geometry OpenKangal cannot read yet: {}. Nothing was imported.",
        "IGES dosyasında OpenKangal'ın henüz okuyamadığı geometri var: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_iges_bad_entity",
        "The IGES file has an entity that does not hold together: {}. Nothing was imported.",
        "IGES dosyasında tutarsız bir varlık var: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_iges_bad_geometry",
        "The IGES file has geometry that cannot be built: {}. Nothing was imported.",
        "IGES dosyasında kurulamayan geometri var: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_iges_bad_solid",
        "A body of the IGES file does not hold together even after healing: {}. Nothing was imported.",
        "IGES dosyasındaki bir gövde onarımdan sonra da tutarlı değil: {}. Hiçbir şey içe aktarılmadı.",
    ),
    (
        "err_iges_no_solid",
        "The IGES file holds no solid, surface or curve that is read (it holds {}): nothing was imported.",
        "",
    ),
    (
        "note_iges_left_out",
        "The IGES file was imported without {}.",
        "",
    ),
    (
        "note_iges_left_out_healed",
        "The IGES file was imported without {}",
        "",
    ),
    (
        "err_idf_line",
        "Line {} of the board file is not as its format says: nothing was imported.",
        "",
    ),
    (
        "err_idf_version",
        "The board file is of version {}; version 3.0 is read. Nothing was imported.",
        "",
    ),
    (
        "err_idf_kind",
        "The file is of the kind {}; board files and library files are read. Nothing was imported.",
        "",
    ),
    (
        "err_idf_no_board",
        "{} has parts but no board: open the board file. Nothing was imported.",
        "",
    ),
    (
        "err_idf_outline",
        "The outline of {} does not close or crosses itself: nothing was imported.",
        "",
    ),
    (
        "note_idf_left_out",
        "The board was imported without {}. Parts need the library file (.emp) beside the board file, with their outlines and heights.",
        "",
    ),
    (
        "err_datum_solid_invalid",
        "The stored solid of this feature is damaged: it cannot be rebuilt",
        "Bu özelliğin saklanan katısı bozuk: yeniden oluşturulamıyor",
    ),
];
