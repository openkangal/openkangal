// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `drafting`: Drafting (docs/design/drafting.md): the drawing document,
//! its workbench, File > New Drawing, the sheet commands (New Drawing setup,
//! Sheet Setup, New, Rename, Delete and Activate Sheet) and the view commands
//! (Front, Projection, Isometric, Auxiliary, Section and Detail View, View
//! Properties), Insert DXF, and the dimension and tolerancing commands
//! (Dimensions and its kinds, Dimension Properties, Geometrical Tolerance,
//! Datum Feature) and the annotation commands (Text, Balloon, Roughness Symbol,
//! Axis Line, Center Line, Area Fill, Line, Circle, Arc, Table, Bill of
//! Material, Generate Balloons).

use crate::commands::dim_arrange;
use crate::commands::dim_rows::DimProperties;
use crate::commands::drawing::{NewSheet, SheetCommand, SheetSetup, ViewProperties};
use crate::commands::drawing_annots::{
    AxisTool, GeometryTool, NoteTool, RoughnessTool, Shape, TableTool,
};
use crate::commands::drawing_bills::{BomTool, GenerateBalloons};
use crate::commands::drawing_dims::{DimMode, DimensionTool, GdtTool, ThreadDimTool};
use crate::commands::drawing_edit::{NoteProperties, RenumberBalloons};
use crate::commands::drawing_generate::{GenerateDims, GenerateStep};
use crate::commands::drawing_insert::InsertDxf;
use crate::commands::drawing_marks::{
    ArrowTool, CoordinateTool, DatumTargetTool, HoleTableTool, TableProperties, WeldTool,
};
use crate::commands::drawing_views::{ViewCommand, Which};
use crate::registry::{Cmd, Registrar};
use crate::registry::{Group, Menu, Place};
use crate::workbench::WorkbenchId::Drafting as DRW;

pub fn register(r: &mut Registrar) {
    r.settings(crate::settings::ROWS);
    r.strings(crate::settings::TEXTS);
    // New Drawing makes a document: the workspace runs it
    // (workspace_drawing.rs), then opens the setup dialog on it.
    r.command(Cmd::new("new_drawing").without_document());
    r.command(
        Cmd::new("drw_new_drawing")
            .on(DRW)
            .create(|_| Box::new(SheetSetup::new_drawing())),
    );
    r.command(
        Cmd::new("drw_sheet_setup")
            .on(DRW)
            .create(|_| Box::new(SheetSetup::sheet_setup())),
    );
    r.command(
        Cmd::new("drw_new_sheet")
            .on(DRW)
            .create(|_| Box::new(NewSheet)),
    );
    r.command(
        Cmd::new("drw_rename_sheet")
            .on(DRW)
            .create(|_| Box::new(SheetCommand::rename())),
    );
    r.command(
        Cmd::new("drw_delete_sheet")
            .on(DRW)
            .create(|_| Box::new(SheetCommand::delete())),
    );
    r.command(
        Cmd::new("drw_activate_sheet")
            .on(DRW)
            .create(|_| Box::new(SheetCommand::activate())),
    );
    r.command(
        Cmd::new("drw_front_view")
            .on(DRW)
            .create(|_| Box::new(ViewCommand::new(Which::Front))),
    );
    r.command(
        Cmd::new("drw_projection_view")
            .on(DRW)
            .create(|_| Box::new(ViewCommand::new(Which::Projection))),
    );
    r.command(
        Cmd::new("drw_isometric_view")
            .on(DRW)
            .create(|_| Box::new(ViewCommand::new(Which::Isometric))),
    );
    r.command(
        Cmd::new("drw_auxiliary_view")
            .on(DRW)
            .create(|_| Box::new(ViewCommand::new(Which::Auxiliary))),
    );
    r.command(
        Cmd::new("drw_section_view")
            .on(DRW)
            .create(|_| Box::new(ViewCommand::new(Which::Section))),
    );
    r.command(
        Cmd::new("drw_detail_view")
            .on(DRW)
            .create(|_| Box::new(ViewCommand::new(Which::Detail))),
    );
    r.command(
        Cmd::new("drw_view_properties")
            .on(DRW)
            .create(|_| Box::new(ViewProperties::new())),
    );
    r.command(
        Cmd::new("drw_insert_dxf")
            .on(DRW)
            .create(|_| Box::new(InsertDxf::new())),
    );
    r.command(
        Cmd::new("drw_dimension")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Auto))),
    );
    r.command(
        Cmd::new("drw_dim_chained")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Chained))),
    );
    r.command(
        Cmd::new("drw_dim_cumulated")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Cumulated))),
    );
    r.command(
        Cmd::new("drw_dim_stacked")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Stacked))),
    );
    r.command(
        Cmd::new("drw_dim_angle")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Angle))),
    );
    r.command(
        Cmd::new("drw_dim_radius")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Radius))),
    );
    r.command(
        Cmd::new("drw_dim_diameter")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Diameter))),
    );
    r.command(
        Cmd::new("drw_dim_chamfer")
            .on(DRW)
            .create(|_| Box::new(DimensionTool::new(DimMode::Chamfer))),
    );
    r.command(
        Cmd::new("drw_dim_thread")
            .on(DRW)
            .create(|_| Box::new(ThreadDimTool::new())),
    );
    r.command(
        Cmd::new("drw_dim_properties")
            .on(DRW)
            .create(|_| Box::new(DimProperties::new())),
    );
    r.command(
        Cmd::new("drw_line_up")
            .on(DRW)
            .create(|_| Box::new(dim_arrange::LineUp::new())),
    );
    r.command(
        Cmd::new("drw_copy_format")
            .on(DRW)
            .create(|_| Box::new(dim_arrange::CopyFormat::new())),
    );
    r.command(
        Cmd::new("drw_gdt")
            .on(DRW)
            .create(|_| Box::new(GdtTool::frame())),
    );
    r.command(
        Cmd::new("drw_datum_feature")
            .on(DRW)
            .create(|_| Box::new(GdtTool::datum())),
    );
    r.command(
        Cmd::new("drw_text")
            .on(DRW)
            .create(|_| Box::new(NoteTool::text())),
    );
    r.command(
        Cmd::new("drw_balloon")
            .on(DRW)
            .create(|_| Box::new(NoteTool::balloon())),
    );
    r.command(
        Cmd::new("drw_roughness")
            .on(DRW)
            .create(|_| Box::new(RoughnessTool::new())),
    );
    r.command(
        Cmd::new("drw_axis_line")
            .on(DRW)
            .create(|_| Box::new(AxisTool::axis())),
    );
    r.command(
        Cmd::new("drw_center_line")
            .on(DRW)
            .create(|_| Box::new(AxisTool::center())),
    );
    r.command(
        Cmd::new("drw_area_fill")
            .on(DRW)
            .create(|_| Box::new(GeometryTool::new(Shape::AreaFill))),
    );
    r.command(
        Cmd::new("drw_line")
            .on(DRW)
            .create(|_| Box::new(GeometryTool::new(Shape::Line))),
    );
    r.command(
        Cmd::new("drw_circle")
            .on(DRW)
            .create(|_| Box::new(GeometryTool::new(Shape::Circle))),
    );
    r.command(
        Cmd::new("drw_arc")
            .on(DRW)
            .create(|_| Box::new(GeometryTool::new(Shape::Arc))),
    );
    r.command(
        Cmd::new("drw_table")
            .on(DRW)
            .create(|_| Box::new(TableTool::new())),
    );
    r.command(
        Cmd::new("drw_bom")
            .on(DRW)
            .create(|_| Box::new(BomTool::new())),
    );
    r.command(
        Cmd::new("drw_note_properties")
            .on(DRW)
            .create(|_| Box::new(NoteProperties::new())),
    );
    r.command(
        Cmd::new("drw_renumber_balloons")
            .on(DRW)
            .create(|_| Box::new(RenumberBalloons::new())),
    );
    r.command(
        Cmd::new("drw_generate_balloons")
            .on(DRW)
            .create(|_| Box::new(GenerateBalloons::new())),
    );
    r.command(
        Cmd::new("drw_generate_dimensions")
            .on(DRW)
            .create(|_| Box::new(GenerateDims::new())),
    );
    r.command(
        Cmd::new("drw_generate_dimensions_step")
            .on(DRW)
            .create(|_| Box::new(GenerateStep::new())),
    );
    r.command(
        Cmd::new("drw_text_leader")
            .on(DRW)
            .create(|_| Box::new(NoteTool::text_with_leader())),
    );
    r.command(
        Cmd::new("drw_flag_note")
            .on(DRW)
            .create(|_| Box::new(NoteTool::flag_note())),
    );
    r.command(
        Cmd::new("drw_arrow")
            .on(DRW)
            .create(|_| Box::new(ArrowTool::default())),
    );
    r.command(
        Cmd::new("drw_datum_target")
            .on(DRW)
            .create(|_| Box::new(DatumTargetTool::new())),
    );
    r.command(
        Cmd::new("drw_weld")
            .on(DRW)
            .create(|_| Box::new(WeldTool::new())),
    );
    r.command(
        Cmd::new("drw_coord_dim")
            .on(DRW)
            .create(|_| Box::new(CoordinateTool::default())),
    );
    r.command(
        Cmd::new("drw_hole_table")
            .on(DRW)
            .create(|_| Box::new(HoleTableTool::default())),
    );
    r.command(
        Cmd::new("drw_table_properties")
            .on(DRW)
            .create(|_| Box::new(TableProperties::default())),
    );
    r.workbench(DRW, "wb_drafting", None, 40);
    r.group(Group {
        name: "tb_drw_views",
        place: Place::Ribbon(DRW, "tab_drafting"),
        order: 10,
        large: &[
            "drw_front_view",
            "drw_projection_view",
            "drw_section_view",
            "drw_detail_view",
        ],
        small: &[
            "drw_isometric_view",
            "drw_auxiliary_view",
            "drw_break_view",
            "drw_limit_view",
            "drw_breakout_view",
            "drw_view_properties",
        ],
    });
    r.item("tb_drw_views", 10, "drw_front_view");
    r.item("tb_drw_views", 20, "drw_projection_view");
    r.item("tb_drw_views", 30, "drw_section_view");
    r.item("tb_drw_views", 40, "drw_detail_view");
    r.item("tb_drw_views", 50, "drw_isometric_view");
    r.item("tb_drw_views", 55, "drw_unfolded_view");
    r.item("tb_drw_views", 60, "drw_auxiliary_view");
    r.item("tb_drw_views", 62, "drw_break_view");
    r.item("tb_drw_views", 64, "drw_limit_view");
    r.item("tb_drw_views", 66, "drw_breakout_view");
    r.item("tb_drw_views", 70, "drw_view_properties");
    r.group(Group {
        name: "tb_drw_sheets",
        place: Place::Ribbon(DRW, "tab_drafting"),
        order: 20,
        large: &["drw_new_sheet"],
        small: &[
            "drw_sheet_setup",
            "drw_rename_sheet",
            "drw_delete_sheet",
            "drw_activate_sheet",
            "drw_insert_dxf",
            "drw_sheet_template",
        ],
    });
    r.item("tb_drw_sheets", 10, "drw_new_sheet");
    r.item("tb_drw_sheets", 20, "drw_sheet_setup");
    r.item("tb_drw_sheets", 30, "drw_rename_sheet");
    r.item("tb_drw_sheets", 40, "drw_delete_sheet");
    r.item("tb_drw_sheets", 50, "drw_activate_sheet");
    r.item("tb_drw_sheets", 60, "drw_insert_dxf");
    r.item("tb_drw_sheets", 70, "drw_sheet_template");
    r.group(Group {
        name: "tb_drw_dimensions",
        place: Place::Ribbon(DRW, "tab_drafting"),
        order: 30,
        large: &["drw_dimension", "drw_dim_chained", "fam_drw_generate"],
        small: &[
            "drw_dim_cumulated",
            "drw_dim_stacked",
            "drw_dim_angle",
            "drw_dim_radius",
            "drw_dim_diameter",
            "fam_drw_dim_more",
        ],
    });
    for (order, id) in [
        "drw_dimension",
        "drw_dim_chained",
        "drw_dim_cumulated",
        "drw_dim_stacked",
        "drw_dim_angle",
        "drw_dim_radius",
        "drw_dim_diameter",
        "drw_dim_chamfer",
        "drw_dim_thread",
        "drw_coord_dim",
        "drw_dim_slope",
        "drw_dim_taper",
        "drw_dim_curve",
        "drw_generate_dimensions",
        "drw_generate_dimensions_step",
    ]
    .into_iter()
    .enumerate()
    {
        r.item("tb_drw_dimensions", 10 * (order as u32 + 1), id);
    }
    // The dimensions asked for less often share a button.
    r.family(
        "tb_drw_dimensions",
        crate::workbench::Family {
            name: "fam_drw_dim_more",
            commands: &[
                "drw_dim_chamfer",
                "drw_dim_thread",
                "drw_coord_dim",
                "drw_dim_slope",
                "drw_dim_taper",
                "drw_dim_curve",
            ],
        },
    );
    // Dimension Generation: one button.
    r.family(
        "tb_drw_dimensions",
        crate::workbench::Family {
            name: "fam_drw_generate",
            commands: &["drw_generate_dimensions", "drw_generate_dimensions_step"],
        },
    );
    r.group(Group {
        name: "tb_drw_tolerancing",
        place: Place::Ribbon(DRW, "tab_drafting"),
        order: 40,
        large: &["drw_gdt"],
        small: &[
            "drw_datum_feature",
            "drw_datum_target",
            "drw_dim_properties",
            "drw_note_properties",
        ],
    });
    r.item("tb_drw_tolerancing", 10, "drw_gdt");
    r.item("tb_drw_tolerancing", 20, "drw_datum_feature");
    // Datum Target beside Datum Feature (its small list order).
    r.item("tb_drw_tolerancing", 25, "drw_datum_target");
    r.item("tb_drw_tolerancing", 30, "drw_dim_properties");
    r.item("tb_drw_tolerancing", 32, "drw_line_up");
    r.item("tb_drw_tolerancing", 34, "drw_copy_format");
    r.item("tb_drw_tolerancing", 40, "drw_note_properties");
    r.group(Group {
        name: "tb_drw_annotations",
        place: Place::Ribbon(DRW, "tab_drafting"),
        order: 50,
        large: &["fam_drw_text", "drw_balloon", "drw_weld"],
        small: &[
            "drw_roughness",
            "drw_axis_line",
            "drw_center_line",
            "drw_area_fill",
            "drw_arrow",
        ],
    });
    for (order, id) in [
        "drw_text",
        "drw_text_leader",
        "drw_flag_note",
        "drw_balloon",
        "drw_roughness",
        "drw_axis_line",
        "drw_center_line",
        "drw_area_fill",
        "drw_weld",
        "drw_arrow",
    ]
    .into_iter()
    .enumerate()
    {
        r.item("tb_drw_annotations", 10 * (order as u32 + 1), id);
    }
    // Text, Text with Leader, Flag Note on one button.
    r.family(
        "tb_drw_annotations",
        crate::workbench::Family {
            name: "fam_drw_text",
            commands: &["drw_text", "drw_text_leader", "drw_flag_note"],
        },
    );
    r.group(Group {
        name: "tb_drw_geometry",
        place: Place::Ribbon(DRW, "tab_drafting"),
        order: 60,
        large: &["drw_line"],
        small: &["drw_circle", "drw_arc"],
    });
    r.item("tb_drw_geometry", 10, "drw_line");
    r.item("tb_drw_geometry", 20, "drw_circle");
    r.item("tb_drw_geometry", 30, "drw_arc");
    r.group(Group {
        name: "tb_drw_tables",
        place: Place::Ribbon(DRW, "tab_drafting"),
        order: 70,
        large: &["drw_bom"],
        small: &[
            "drw_generate_balloons",
            "drw_renumber_balloons",
            "drw_table",
            "drw_table_file",
            "drw_hole_table",
            "drw_table_properties",
        ],
    });
    r.item("tb_drw_tables", 50, "drw_hole_table");
    r.item("tb_drw_tables", 60, "drw_table_properties");
    r.item("tb_drw_tables", 10, "drw_bom");
    r.item("tb_drw_tables", 20, "drw_generate_balloons");
    r.item("tb_drw_tables", 30, "drw_renumber_balloons");
    r.item("tb_drw_tables", 40, "drw_table");
    r.item("tb_drw_tables", 45, "drw_table_file");
    r.menu(Menu::File, 16, "new_drawing");
    r.item("tb_no_document", 16, "new_drawing");
    r.help(crate::help::drafting::ENTRIES);
    super::drafting_views::register(r);
    super::drafting_editing::register(r);
    super::drafting_parts::register(r);
    super::drafting_sheets::register(r);
    super::drafting_shop::register(r);
    super::drafting_pdf::register(r);
    r.strings(TEXT);
    r.strings(super::drafting_options::TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("wb_drafting", "Drafting", "Teknik Resim"),
    ("tab_drafting", "DRAFTING", "TEKNİK RESİM"),
    ("tb_drw_views", "VIEWS", "GÖRÜNÜŞLER"),
    ("tb_drw_sheets", "SHEETS", "PAFTALAR"),
    ("new_drawing", "New Drawing", "Yeni Teknik Resim"),
    (
        "start_new_drawing",
        "Opens a new drawing",
        "Yeni bir teknik resim açar",
    ),
    ("drw_new_drawing", "New Drawing", "Yeni Teknik Resim"),
    ("drw_sheet_setup", "Sheet Setup", "Pafta Ayarları"),
    ("drw_new_sheet", "New Sheet", "Yeni Pafta"),
    (
        "drw_rename_sheet",
        "Rename Sheet",
        "Paftayı Yeniden Adlandır",
    ),
    ("drw_delete_sheet", "Delete Sheet", "Paftayı Sil"),
    (
        "drw_activate_sheet",
        "Activate Sheet",
        "Paftayı Etkinleştir",
    ),
    ("drw_front_view", "Front View", "Ön Görünüş"),
    ("drw_projection_view", "Projection View", "İzdüşüm Görünüşü"),
    ("drw_isometric_view", "Isometric View", "İzometrik Görünüş"),
    ("drw_auxiliary_view", "Auxiliary View", "Yardımcı Görünüş"),
    ("drw_section_view", "Section View", "Kesit Görünüşü"),
    ("drw_detail_view", "Detail View", "Detay Görünüşü"),
    (
        "drw_view_properties",
        "View Properties",
        "Görünüş Özellikleri",
    ),
    ("drw_insert_dxf", "Insert DXF", "DXF Ekle"),
    // Prompts.
    (
        "prompt_drw_sheet_setup",
        "Choose the standard, the paper format and the orientation",
        "Standardı, kâğıt boyutunu ve yönlendirmeyi seçin",
    ),
    (
        "prompt_drw_new_sheet",
        "A new sheet is added",
        "Yeni bir pafta eklenir",
    ),
    (
        "prompt_drw_sheet",
        "Select a sheet in the tree",
        "Ağaçta bir pafta seçin",
    ),
    (
        "prompt_drw_front_view",
        "Select a plane or a planar face in a 3D window, or choose a plane of the document",
        "Bir 3B pencerede bir düzlem veya düzlemsel yüz seçin ya da belgenin bir düzlemini seçin",
    ),
    (
        "prompt_drw_pick_view",
        "Select a view on the sheet or in the tree",
        "Paftada veya ağaçta bir görünüş seçin",
    ),
    (
        "prompt_drw_cut_line",
        "Click the two ends of the cut line in the view, or type them",
        "Görünüşte kesit çizgisinin iki ucunu tıklayın veya yazın",
    ),
    (
        "prompt_drw_detail_circle",
        "Click the centre of the detail circle, then a point of it, or type them",
        "Detay dairesinin merkezini, sonra üzerinde bir noktayı tıklayın veya yazın",
    ),
    (
        "prompt_drw_choose_dxf",
        "Choose the DXF file to insert",
        "Eklenecek DXF dosyasını seçin",
    ),
    (
        "prompt_drw_place_block",
        "Click where the lower left corner of the drawing goes, or OK to centre it",
        "Çizimin sol alt köşesinin geleceği yeri tıklayın veya ortalamak için Tamam'a basın",
    ),
    // Dialog rows.
    ("f_drw_standard", "Standard", "Standart"),
    ("f_drw_paper", "Format", "Boyut"),
    ("f_drw_orientation", "Orientation", "Yönlendirme"),
    ("f_drw_projection", "Projection method", "İzdüşüm yöntemi"),
    ("f_drw_scale", "Scale", "Ölçek"),
    ("f_drw_sheet", "Sheet", "Pafta"),
    ("f_drw_name", "Name", "Ad"),
    ("f_drw_view", "View", "Görünüş"),
    ("f_drw_hidden_lines", "Hidden lines", "Gizli çizgiler"),
    ("f_drw_axes", "Axis lines", "Eksen çizgileri"),
    ("f_drw_center_marks", "Centre marks", "Merkez işaretleri"),
    ("f_drw_threads", "Threads", "Diş gösterimi"),
    ("f_drw_parent", "Parent view", "Ana görünüş"),
    ("f_drw_source", "Document", "Belge"),
    ("f_drw_reference", "Plane", "Düzlem"),
    ("f_drw_plane", "Plane of the document", "Belgenin düzlemi"),
    ("f_drw_direction", "Seen from", "Bakış yönü"),
    ("f_drw_angle", "Line angle", "Çizgi açısı"),
    ("f_drw_flip", "Reverse direction", "Yönü ters çevir"),
    ("f_drw_from_x", "Start X", "Başlangıç X"),
    ("f_drw_from_y", "Start Y", "Başlangıç Y"),
    ("f_drw_to_x", "End X", "Bitiş X"),
    ("f_drw_to_y", "End Y", "Bitiş Y"),
    ("f_drw_center_x", "Centre X", "Merkez X"),
    ("f_drw_center_y", "Centre Y", "Merkez Y"),
    ("f_drw_radius", "Radius", "Yarıçap"),
    // Choices.
    ("drw_iso", "ISO", "ISO"),
    ("drw_paper_a0", "A0 ISO", "A0 ISO"),
    ("drw_paper_a1", "A1 ISO", "A1 ISO"),
    ("drw_paper_a2", "A2 ISO", "A2 ISO"),
    ("drw_paper_a3", "A3 ISO", "A3 ISO"),
    ("drw_paper_a4", "A4 ISO", "A4 ISO"),
    ("drw_landscape", "Landscape", "Yatay"),
    ("drw_portrait", "Portrait", "Dikey"),
    ("drw_first_angle", "First angle (ISO)", "Birinci açı (ISO)"),
    ("drw_third_angle", "Third angle", "Üçüncü açı"),
    ("drw_dir_left", "Left", "Sol"),
    ("drw_dir_right", "Right", "Sağ"),
    ("drw_dir_top", "Top", "Üst"),
    ("drw_dir_bottom", "Bottom", "Alt"),
    ("drw_dir_rear", "Rear", "Arka"),
    ("drw_plane_xy", "XY plane", "XY düzlemi"),
    ("drw_plane_yz", "YZ plane", "YZ düzlemi"),
    ("drw_plane_zx", "ZX plane", "ZX düzlemi"),
    // Tree.
    (
        "drw_source_missing",
        "{} was not found (looked in {})",
        "{} bulunamadı ({} içinde arandı)",
    ),
    (
        "drw_view_out_of_date",
        "{} has changed: Update projects the view again",
        "{} değişti: Güncelle görünüşü yeniden izdüşürür",
    ),
    // Refusals.
    (
        "err_drw_no_drawing",
        "The active document is not a drawing",
        "Etkin belge bir teknik resim değil",
    ),
    ("err_drw_no_sheet", "Select a sheet", "Bir pafta seçin"),
    ("err_drw_no_view", "Select a view", "Bir görünüş seçin"),
    (
        "err_drw_no_parent",
        "Select the view to start from",
        "Başlanacak görünüşü seçin",
    ),
    (
        "err_drw_no_source",
        "Open a part or a product to draw",
        "Çizilecek bir parça veya ürün açın",
    ),
    (
        "err_drw_reference",
        "The picked element is not a plane",
        "Seçilen öğe bir düzlem değil",
    ),
    (
        "err_drw_line",
        "The two points of the line are the same",
        "Çizginin iki noktası aynı",
    ),
    (
        "err_drw_radius",
        "The radius must be greater than 0",
        "Yarıçap 0'dan büyük olmalı",
    ),
    (
        "err_drw_scale",
        "Type a scale greater than 0, as 1:2, 2:1 or 0.5",
        "0'dan büyük bir ölçek yazın, örneğin 1:2, 2:1 veya 0.5",
    ),
    ("err_drw_name_empty", "Type a name", "Bir ad yazın"),
    (
        "err_drw_name_taken",
        "That name is already used on the sheet",
        "Bu ad paftada zaten kullanılıyor",
    ),
    (
        "err_drw_no_dxf",
        "Choose a DXF file first",
        "Önce bir DXF dosyası seçin",
    ),
    (
        "err_drw_import_kind",
        "{} is not a DXF file: a drawing inserts DXF files",
        "{} bir DXF dosyası değil: teknik resme DXF dosyaları eklenir",
    ),
    (
        "err_drw_dxf_read",
        "The DXF file could not be read ({})",
        "DXF dosyası okunamadı ({})",
    ),
    (
        "err_drw_last_sheet",
        "A drawing keeps at least one sheet",
        "Bir teknik resimde en az bir pafta kalır",
    ),
    // File checks.
    (
        "chk_drawing_no_sheet",
        "The drawing has no sheet{}",
        "Teknik resmin paftası yok{}",
    ),
    (
        "chk_drawing_id",
        "The id {} is used twice or is not below next_id",
        "{} kimliği iki kez kullanılmış veya next_id değerinden küçük değil",
    ),
    (
        "chk_drawing_style",
        "A line width or letter height of the drawing's style is out of range",
        "",
    ),
    (
        "chk_drawing_scale",
        "{} has a scale that is not greater than 0",
        "{} ölçeği 0'dan büyük değil",
    ),
    (
        "chk_drawing_active",
        "The active sheet {} is not in the drawing",
        "Etkin pafta {} teknik resimde yok",
    ),
    (
        "chk_drawing_sheet_name",
        "The sheet name {} is used twice",
        "{} pafta adı iki kez kullanılmış",
    ),
    (
        "chk_drawing_parent",
        "{} is made from a view that is not in the drawing",
        "{} teknik resimde olmayan bir görünüşten yapılmış",
    ),
    (
        "chk_drawing_source",
        "{} shows a document that is not in the list of documents",
        "{} belge listesinde olmayan bir belgeyi gösteriyor",
    ),
    (
        "chk_drawing_frame",
        "The frame of {} is not made of unit axes square to each other",
        "{} çerçevesinin eksenleri birim ve birbirine dik değil",
    ),
    (
        "chk_drawing_detail",
        "The circle of {} has no radius",
        "{} dairesinin yarıçapı yok",
    ),
    (
        "chk_drawing_link",
        "The document {} is listed twice",
        "{} belgesi iki kez listelenmiş",
    ),
    ("tb_drw_annotations", "ANNOTATIONS", "AÇIKLAMALAR"),
    ("tb_drw_geometry", "GEOMETRY", "GEOMETRİ"),
    ("tb_drw_tables", "TABLES", "TABLOLAR"),
    ("drw_text", "Text", "Metin"),
    ("drw_balloon", "Balloon", "Balon"),
    ("drw_roughness", "Roughness Symbol", "Pürüzlülük Sembolü"),
    ("drw_axis_line", "Axis Line", "Eksen Çizgisi"),
    ("drw_center_line", "Center Line", "Merkez Çizgisi"),
    ("drw_area_fill", "Area Fill", "Alan Doldurma"),
    ("drw_line", "Line", "Çizgi"),
    ("drw_circle", "Circle", "Daire"),
    ("drw_arc", "Arc", "Yay"),
    ("drw_table", "Table", "Tablo"),
    ("drw_bom", "Bill of Material", "Malzeme Listesi"),
    (
        "drw_generate_balloons",
        "Generate Balloons",
        "Balonları Oluştur",
    ),
    (
        "prompt_drw_text_pick",
        "Click where the text goes, or an edge first for a leader",
        "Metnin yerini tıklayın veya ok çizgisi için önce bir kenarı tıklayın",
    ),
    (
        "prompt_drw_balloon_pick",
        "Click the edge the balloon points at",
        "Balonun gösterdiği kenarı tıklayın",
    ),
    (
        "prompt_drw_note_place",
        "Click where it goes, or OK",
        "Yerini tıklayın veya Tamam'a basın",
    ),
    (
        "prompt_drw_rough_pick",
        "Click the edge of the surface",
        "Yüzeyin kenarını tıklayın",
    ),
    (
        "prompt_drw_rough_side",
        "Click the side the symbol stands on, or OK",
        "Sembolün duracağı tarafı tıklayın veya Tamam'a basın",
    ),
    (
        "prompt_drw_axis_pick",
        "Click the two lines of the cylinder",
        "Silindirin iki çizgisini tıklayın",
    ),
    (
        "prompt_drw_center_pick",
        "Click a circle or arc",
        "Bir daire veya yay tıklayın",
    ),
    ("prompt_drw_center", "Click the centre", "Merkezi tıklayın"),
    (
        "prompt_drw_radius_point",
        "Click a point of the circle",
        "Dairenin bir noktasını tıklayın",
    ),
    (
        "prompt_drw_arc_start",
        "Click where the arc starts",
        "Yayın başlangıcını tıklayın",
    ),
    (
        "prompt_drw_arc_end",
        "Click where the arc ends (counter-clockwise)",
        "Yayın bitişini tıklayın (saat yönünün tersine)",
    ),
    (
        "prompt_drw_line_point",
        "Click the two ends of the line",
        "Çizginin iki ucunu tıklayın",
    ),
    (
        "prompt_drw_fill_corner",
        "Click the corners; the first again or OK closes the area",
        "Köşeleri tıklayın; ilk köşe yeniden veya Tamam alanı kapatır",
    ),
    (
        "prompt_drw_table_place",
        "Click where the table's upper left corner goes, or OK",
        "Tablonun sol üst köşesinin yerini tıklayın veya Tamam'a basın",
    ),
    (
        "prompt_drw_product_view",
        "Click a view of a product",
        "Bir ürünün görünüşünü tıklayın",
    ),
    (
        "prompt_drw_bom_place",
        "Click where the list's lower left corner goes, or OK to put it on the title block",
        "Listenin sol alt köşesinin yerini tıklayın veya antet üstüne koymak için Tamam'a basın",
    ),
    ("f_drw_text", "Text", "Metin"),
    ("f_drw_balloon_text", "Number", "Numara"),
    ("f_drw_rough_process", "Process", "İşlem"),
    ("drw_rough_any", "Any process", "Herhangi bir işlem"),
    ("drw_rough_removal", "Material removed", "Talaş kaldırılır"),
    (
        "drw_rough_no_removal",
        "Material not removed",
        "Talaş kaldırılmaz",
    ),
    ("f_drw_rough_a", "Requirement", "Gereksinim"),
    ("f_drw_rough_c", "Method", "Yöntem"),
    ("f_drw_rough_all_around", "All around", "Tüm çevre"),
    ("f_drw_points", "Points", "Noktalar"),
    ("f_drw_fill", "Fill", "Dolgu"),
    ("drw_fill_hatch", "Hatching", "Tarama"),
    ("drw_fill_solid", "Solid", "Dolu"),
    ("f_drw_fill_angle", "Angle", "Açı"),
    ("f_drw_fill_spacing", "Spacing", "Aralık"),
    ("f_drw_table_rows", "Rows", "Satırlar"),
    ("f_drw_table_cols", "Columns", "Sütunlar"),
    (
        "f_drw_table_cells",
        "Contents (| between cells, ; between rows)",
        "İçerik (hücreler arasında |, satırlar arasında ;)",
    ),
    (
        "f_drw_table_header",
        "First row is a header",
        "İlk satır başlık",
    ),
    ("f_drw_product_view", "Product view", "Ürün görünüşü"),
    ("err_drw_text_empty", "Enter the text", "Metni girin"),
    (
        "err_drw_note_target",
        "Click the edge it points at first",
        "Önce gösterdiği kenarı tıklayın",
    ),
    (
        "err_drw_points",
        "Click the points first",
        "Önce noktaları tıklayın",
    ),
    (
        "err_drw_product_view",
        "No view of an open product on the sheet",
        "Paftada açık bir ürünün görünüşü yok",
    ),
    (
        "err_drw_no_balloons",
        "Every component of the view already has its balloon",
        "Görünüşteki her bileşenin balonu zaten var",
    ),
    ("tb_drw_dimensions", "DIMENSIONS", "ÖLÇÜLER"),
    ("tb_drw_tolerancing", "TOLERANCING", "TOLERANSLAR"),
    ("drw_dimension", "Dimensions", "Ölçüler"),
    ("drw_dim_chained", "Chained Dimensions", "Zincir Ölçüler"),
    (
        "drw_dim_cumulated",
        "Cumulated Dimensions",
        "Birikimli Ölçüler",
    ),
    ("drw_dim_stacked", "Stacked Dimensions", "Paralel Ölçüler"),
    ("drw_dim_angle", "Angle Dimension", "Açı Ölçüsü"),
    ("drw_dim_radius", "Radius Dimension", "Yarıçap Ölçüsü"),
    ("drw_dim_diameter", "Diameter Dimension", "Çap Ölçüsü"),
    ("drw_dim_chamfer", "Chamfer Dimension", "Pah Ölçüsü"),
    (
        "drw_dim_properties",
        "Dimension Properties",
        "Ölçü Özellikleri",
    ),
    ("drw_gdt", "Geometrical Tolerance", "Geometrik Tolerans"),
    ("drw_datum_feature", "Datum Feature", "Referans Elemanı"),
    (
        "prompt_drw_dim_pick",
        "Click the edges to dimension in a view",
        "Bir görünüşte ölçülecek kenarları tıklayın",
    ),
    (
        "prompt_drw_dim_place",
        "Click where the dimension goes, another edge to add it, or OK",
        "Ölçünün yerini, eklemek için başka bir kenarı tıklayın veya Tamam'a basın",
    ),
    (
        "prompt_drw_pick_dim",
        "Click a dimension",
        "Bir ölçü tıklayın",
    ),
    (
        "prompt_drw_gdt_pick",
        "Click the edge or dimension it applies to",
        "Uygulanacağı kenarı veya ölçüyü tıklayın",
    ),
    (
        "prompt_drw_gdt_place",
        "Click where it goes, or OK",
        "Yerini tıklayın veya Tamam'a basın",
    ),
    ("f_drw_dim_refs", "Picked", "Seçilen"),
    ("f_drw_dim_orientation", "Orientation", "Yön"),
    ("drw_dim_auto", "Automatic", "Otomatik"),
    ("drw_dim_horizontal", "Horizontal", "Yatay"),
    ("drw_dim_vertical", "Vertical", "Dikey"),
    ("drw_dim_aligned", "Aligned", "Hizalı"),
    ("f_drw_dim", "Dimension", "Ölçü"),
    ("f_drw_dim_prefix", "Prefix", "Ön ek"),
    (
        "f_drw_dim_value",
        "Value (empty: measured)",
        "Değer (boş: ölçülen)",
    ),
    ("f_drw_dim_suffix", "Suffix", "Son ek"),
    ("f_drw_tolerance", "Tolerance", "Tolerans"),
    ("drw_tol_none", "None", "Yok"),
    ("drw_tol_symmetric", "Plus-minus", "Artı-eksi"),
    ("drw_tol_deviations", "Deviations", "Sapmalar"),
    ("drw_tol_limits", "Limits", "Sınırlar"),
    ("drw_tol_class", "ISO 286 fit", "ISO 286 geçme"),
    ("f_drw_tol_value", "Tolerance value", "Tolerans değeri"),
    ("f_drw_tol_upper", "Upper", "Üst"),
    ("f_drw_tol_lower", "Lower", "Alt"),
    ("f_drw_tol_class", "Class or fit", "Sınıf veya geçme"),
    ("f_drw_tol_values", "Write the deviations", "Sapmaları yaz"),
    ("f_drw_dim_arrow", "Arrows", "Oklar"),
    ("drw_arrow_open", "Open", "Açık"),
    ("drw_arrow_filled", "Filled", "Dolu"),
    ("drw_arrow_closed", "Closed", "Kapalı"),
    ("drw_arrow_oblique", "Oblique", "Eğik çizgi"),
    ("drw_arrow_dot", "Dot", "Nokta"),
    ("drw_arrow_none", "None", "Yok"),
    (
        "f_drw_gdt_characteristic",
        "Characteristic",
        "Karakteristik",
    ),
    ("f_drw_gdt_value", "Tolerance", "Tolerans"),
    (
        "f_drw_gdt_diameter",
        "Cylindrical zone (Ø)",
        "Silindirik bölge (Ø)",
    ),
    ("f_drw_gdt_datums", "Datums", "Referanslar"),
    ("f_drw_datum_letter", "Letter", "Harf"),
    ("drw_gdt_straightness", "Straightness", "Doğrusallık"),
    ("drw_gdt_flatness", "Flatness", "Düzlemsellik"),
    ("drw_gdt_roundness", "Roundness", "Dairesellik"),
    ("drw_gdt_cylindricity", "Cylindricity", "Silindiriklik"),
    ("drw_gdt_line_profile", "Profile of a line", "Çizgi profili"),
    (
        "drw_gdt_surface_profile",
        "Profile of a surface",
        "Yüzey profili",
    ),
    ("drw_gdt_parallelism", "Parallelism", "Paralellik"),
    ("drw_gdt_perpendicularity", "Perpendicularity", "Diklik"),
    ("drw_gdt_angularity", "Angularity", "Açısallık"),
    ("drw_gdt_position", "Position", "Konum"),
    ("drw_gdt_concentricity", "Concentricity", "Eş merkezlilik"),
    ("drw_gdt_symmetry", "Symmetry", "Simetri"),
    (
        "drw_gdt_circular_runout",
        "Circular run-out",
        "Dairesel salgı",
    ),
    ("drw_gdt_total_runout", "Total run-out", "Toplam salgı"),
    ("drw_out_absent", "not found: {}", ""),
    (
        "drw_out_behind",
        "not up to date with what it shows: {}",
        "",
    ),
    (
        "drw_out_apart",
        "{} dimensions measure between parts shown moved apart",
        "",
    ),
    (
        "drw_out_lost",
        "{} dimensions or annotations lost what they measure",
        "",
    ),
    (
        "drw_welds_gone",
        "{} welding symbols stand for a weld that is gone or runs nowhere any more",
        "",
    ),
    (
        "drw_dims_lost",
        "{} dimensions or annotations lost their geometry",
        "{} ölçü veya açıklama geometrisini kaybetti",
    ),
    (
        "err_drw_dim_refs",
        "Pick what to dimension first",
        "Önce ölçülecek elemanı seçin",
    ),
    ("err_drw_no_dim", "Pick a dimension", "Bir ölçü seçin"),
    (
        "err_drw_tol_number",
        "The tolerance must be a number",
        "Tolerans bir sayı olmalı",
    ),
    (
        "err_drw_tol_order",
        "The upper value must not be below the lower",
        "Üst değer alttan küçük olamaz",
    ),
    (
        "err_drw_tol_class",
        "Not an ISO 286 class or fit (H7, g6, H7/g6)",
        "ISO 286 sınıfı veya geçmesi değil (H7, g6, H7/g6)",
    ),
    (
        "err_drw_gdt_attach",
        "Pick the edge or dimension it applies to",
        "Uygulanacağı kenarı veya ölçüyü seçin",
    ),
    (
        "err_drw_gdt_value",
        "Enter the tolerance value",
        "Tolerans değerini girin",
    ),
    (
        "err_drw_datum_letter",
        "The datum letter must be letters only",
        "Referans harfi yalnızca harflerden oluşmalı",
    ),
    // Generate Dimensions.
    (
        "fam_drw_generate",
        "Dimension Generation",
        "Dimension Generation",
    ),
    (
        "drw_generate_dimensions",
        "Generate Dimensions",
        "Generate Dimensions",
    ),
    (
        "drw_generate_dimensions_step",
        "Generate Dimensions Step by Step",
        "Generate Dimensions Step by Step",
    ),
    (
        "prompt_drw_gen_views",
        "Select the views to dimension (none: every view of the sheet), then OK",
        "Select the views to dimension (none: every view of the sheet), then OK",
    ),
    (
        "prompt_drw_gen_step",
        "Next keeps the dimension shown, Skip drops it; OK stops",
        "Next keeps the dimension shown, Skip drops it; OK stops",
    ),
    ("f_drw_gen_views", "Views", "Views"),
    (
        "f_drw_gen_sketch",
        "Sketch constraints",
        "Sketch constraints",
    ),
    ("f_drw_gen_features", "Feature values", ""),
    (
        "f_drw_gen_parts",
        "Dimensions of the parts of a product",
        "",
    ),
    ("f_drw_gen_lengths", "Lengths", ""),
    ("f_drw_gen_rounds", "Radii, diameters and chamfers", ""),
    ("f_drw_gen_angles", "Angles", ""),
    ("f_drw_gen_hidden", "Also on hidden edges", ""),
    ("f_drw_gen_overall", "Sizes over all", ""),
    (
        "f_drw_gen_holds",
        "Also construction and centres of arcs",
        "",
    ),
    ("f_drw_gen_current", "Dimension", "Dimension"),
    ("f_drw_gen_kept", "Kept", "Kept"),
    ("f_drw_gen_left", "Left", "Left"),
    ("f_drw_gen_next", "Next", "Next"),
    ("f_drw_gen_skip", "Skip", "Skip"),
    (
        "err_drw_gen_no_part",
        "No view of the sheet shows a part or product with dimensions",
        "",
    ),
    (
        "note_drw_generated",
        "{} dimensions generated",
        "{} dimensions generated",
    ),
    ("note_drw_generated_why", "Dimensions generated: {}", ""),
    ("drw_gen_given", "given already: {}", ""),
    (
        "drw_gen_start",
        "nothing drawn stands for the zero they are measured from, so the others start at the face of: {}",
        "",
    ),
    ("drw_gen_no_edge", "no edge stands for an end of: {}", ""),
    ("drw_gen_hidden", "only on hidden edges: {}", ""),
    ("drw_gen_not_shown", "true size in no view: {}", ""),
    (
        "drw_gen_holds",
        "only holding the sketch (construction, centres of arcs): {}",
        "",
    ),
    (
        "drw_gen_no_room",
        "no free place on the sheet, move the views apart and run again: {}",
        "",
    ),
    (
        "drw_gen_tolerance",
        "measured from another face, so without the tolerance: {}",
        "",
    ),
    // Dimension picks and thread dimensions.
    ("fam_drw_dim_more", "More Dimensions", "More Dimensions"),
    ("drw_dim_thread", "Thread Dimension", "Thread Dimension"),
    (
        "prompt_drw_dim_thread",
        "Click the thin line of a cosmetic thread in a view",
        "Click the thin line of a cosmetic thread in a view",
    ),
    ("f_drw_thread_hint", "Thread", "Thread"),
    (
        "err_drw_no_thread",
        "Click the thin line of a cosmetic thread (View Properties: Threads)",
        "Click the thin line of a cosmetic thread (View Properties: Threads)",
    ),
    ("f_drw_gdt_modifier", "Modifier", "Modifier"),
    // Editing placed items, Area Fill by area, balloons.
    (
        "drw_note_properties",
        "Annotation Properties",
        "Annotation Properties",
    ),
    (
        "prompt_drw_pick_note",
        "Click a text, balloon, symbol, tolerance frame or area fill on the sheet",
        "Click a text, balloon, symbol, tolerance frame or area fill on the sheet",
    ),
    ("f_drw_note", "Annotation", "Annotation"),
    ("f_drw_note_kind", "Contents", "Contents"),
    (
        "info_drw_note_nothing",
        "Nothing to edit: drag it to move it",
        "Nothing to edit: drag it to move it",
    ),
    (
        "err_drw_no_note",
        "Click an annotation first",
        "Click an annotation first",
    ),
    (
        "drw_renumber_balloons",
        "Renumber Balloons",
        "Renumber Balloons",
    ),
    (
        "prompt_drw_renumber",
        "Pick the views whose balloons are numbered again (none: the whole sheet)",
        "Pick the views whose balloons are numbered again (none: the whole sheet)",
    ),
    ("f_drw_renumber_order", "Order", "Order"),
    (
        "drw_renum_clockwise",
        "Clockwise round each view",
        "Clockwise round each view",
    ),
    (
        "drw_renum_rows",
        "By rows, left to right",
        "By rows, left to right",
    ),
    (
        "drw_renum_bom",
        "Bill of material rows",
        "Bill of material rows",
    ),
    (
        "err_drw_none_to_renumber",
        "There are no balloons to number",
        "There are no balloons to number",
    ),
    (
        "note_drw_renumbered",
        "{} balloons renumbered",
        "{} balloons renumbered",
    ),
    ("f_drw_fill_by", "Fill by", "Fill by"),
    (
        "drw_fill_by_area",
        "Area clicked inside",
        "Area clicked inside",
    ),
    ("drw_fill_by_corners", "Corners", "Corners"),
    (
        "prompt_drw_fill_inside",
        "Click inside a closed area of a view or the sheet",
        "Click inside a closed area of a view or the sheet",
    ),
    (
        "err_drw_no_region",
        "No closed area there: click inside edges that close",
        "No closed area there: click inside edges that close",
    ),
    ("drw_gdt_mod_none", "None", "None"),
    (
        "drw_gdt_mod_max",
        "Maximum material (M)",
        "Maximum material (M)",
    ),
    (
        "drw_gdt_mod_least",
        "Least material (L)",
        "Least material (L)",
    ),
    (
        "chk_drawing_attach",
        "The tolerance {} points at nothing known",
        "{} toleransı bilinen bir şeyi göstermiyor",
    ),
    ("fam_drw_text", "Text", "Text"),
    ("drw_text_leader", "Text with Leader", "Text with Leader"),
    (
        "drw_flag_note",
        "Flag Note with Leader",
        "Flag Note with Leader",
    ),
    ("drw_arrow", "Arrow", "Arrow"),
    ("drw_datum_target", "Datum Target", "Datum Target"),
    ("drw_weld", "Welding Symbol", "Welding Symbol"),
    (
        "drw_coord_dim",
        "Coordinate Dimension",
        "Coordinate Dimension",
    ),
    ("drw_hole_table", "Hole Table", "Hole Table"),
    (
        "drw_table_properties",
        "Table Properties",
        "Table Properties",
    ),
    (
        "prompt_drw_leader_pick",
        "Click the edge the leader points to",
        "Click the edge the leader points to",
    ),
    (
        "prompt_drw_arrow_tail",
        "Click where the arrow starts",
        "Click where the arrow starts",
    ),
    (
        "prompt_drw_arrow_head",
        "Click where the arrow head goes",
        "Click where the arrow head goes",
    ),
    (
        "prompt_drw_weld_pick",
        "Click the edge of the joint",
        "Click the edge of the joint",
    ),
    (
        "prompt_drw_weld_place",
        "Click where the reference line goes, or OK",
        "Click where the reference line goes, or OK",
    ),
    (
        "prompt_drw_coord_pick",
        "Click a vertex or a circle centre of a view",
        "Click a vertex or a circle centre of a view",
    ),
    (
        "prompt_drw_hole_view",
        "Select the view whose holes are listed",
        "Select the view whose holes are listed",
    ),
    (
        "prompt_drw_hole_origin",
        "Click the vertex the positions are measured from",
        "Click the vertex the positions are measured from",
    ),
    (
        "prompt_drw_table_pick",
        "Click a bill of material",
        "Click a bill of material",
    ),
    (
        "err_drw_coord_target",
        "Click a vertex or a circle centre first",
        "Click a vertex or a circle centre first",
    ),
    (
        "err_drw_hole_view",
        "Select a view made from a part or product first",
        "Select a view made from a part or product first",
    ),
    (
        "err_drw_no_holes",
        "The view shows no hole end on",
        "The view shows no hole end on",
    ),
    (
        "err_drw_no_bom",
        "Click a bill of material first",
        "Click a bill of material first",
    ),
    ("f_drw_text_frame", "Frame", "Frame"),
    ("drw_frame_none", "None", "None"),
    ("drw_frame_rectangle", "Rectangle", "Rectangle"),
    (
        "drw_frame_rounded",
        "Rounded rectangle",
        "Rounded rectangle",
    ),
    ("drw_frame_circle", "Circle", "Circle"),
    ("drw_frame_flag", "Flag", "Flag"),
    ("f_drw_rough_leader", "On a leader", "On a leader"),
    ("f_drw_bom_recap", "Recapitulation", "Recapitulation"),
    (
        "f_drw_bom_shown",
        "Columns (Source = Title : width, ...)",
        "",
    ),
    ("f_drw_bom_levels", "Rows of all levels", ""),
    ("f_drw_bom_order", "Order", ""),
    ("drw_bom_tree", "As in the product", ""),
    ("drw_bom_given", "By number", ""),
    ("drw_bom_part", "By part number", ""),
    (
        "err_drw_bom_closed",
        "Open the product of the view first: its rows are not known",
        "",
    ),
    ("f_drw_bom_split", "Rows in one piece (0: all)", ""),
    ("f_drw_bom_down", "Header on top", ""),
    (
        "err_drw_bom_width",
        "A column width is a length above 0, in mm",
        "",
    ),
    (
        "err_drw_bom_column",
        "Name what the column shows, before the = sign",
        "",
    ),
    (
        "f_drw_bom_columns",
        "Added columns (comma separated)",
        "Added columns (comma separated)",
    ),
    (
        "f_drw_bom_cells",
        "Added texts (Part number | text | ...)",
        "Added texts (Part number | text | ...)",
    ),
    ("f_drw_table", "Table", "Table"),
    ("f_drw_datum_target_label", "Label", "Label"),
    ("f_drw_datum_target_area", "Area size", "Area size"),
    (
        "f_drw_datum_target_diameter",
        "Area diameter",
        "Area diameter",
    ),
    ("f_drw_weld_seam", "Weld of the product, number (0: typed here)", ""),
    ("err_drw_weld_seam", "The product of this view has no weld with this number, or one the drawings have no sign for", ""),
    ("f_drw_weld_kind", "Weld", "Weld"),
    ("f_drw_weld_side", "Side", "Side"),
    ("f_drw_weld_size", "Size", "Size"),
    ("f_drw_weld_length", "Length", "Length"),
    ("f_drw_weld_finish", "Finish", "Finish"),
    (
        "f_drw_weld_all_around",
        "Weld all around",
        "Weld all around",
    ),
    ("f_drw_weld_field", "Field weld", "Field weld"),
    ("f_drw_weld_tail", "Process (tail)", "Process (tail)"),
    ("drw_weld_fillet", "Fillet", "Fillet"),
    ("drw_weld_square", "Square butt", "Square butt"),
    ("drw_weld_v", "Single V butt", "Single V butt"),
    ("drw_weld_bevel", "Single bevel butt", "Single bevel butt"),
    ("drw_weld_spot", "Spot", "Spot"),
    ("drw_weld_arrow_side", "Arrow side", "Arrow side"),
    ("drw_weld_other_side", "Other side", "Other side"),
    ("drw_weld_both_sides", "Both sides", "Both sides"),
    ("drw_weld_finish_none", "None", "None"),
    ("drw_weld_flush", "Flush", "Flush"),
    ("drw_weld_convex", "Convex", "Convex"),
    ("drw_weld_concave", "Concave", "Concave"),
    ("f_drw_hole_view", "View", "View"),
    ("f_drw_hole_origin", "Origin", "Origin"),
];
