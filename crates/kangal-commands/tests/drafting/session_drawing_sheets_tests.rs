// SPDX-License-Identifier: AGPL-3.0-or-later
//! Title blocks and tables read from files, the scale of the first view and
//! the place of new ones (docs/design/drawing-views.md).

use super::drawn_parts::*;
use crate::command::{FieldValue, FileRequest};
use crate::drawing::{Paper, View};
use crate::drawing_view as dv;
use crate::material::{self, Target};
use crate::named_views::NamedView;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use kangal_kernel::draw2d::{Anchor, Pen, Prim, Sheet, Stroke};

/// A company's title block, 170 x 40, as a DXF file.
fn company_block() -> String {
    let pen = Pen::default();
    let mut strokes: Vec<Stroke> = [0.0, 20.0, 40.0]
        .map(|y| Stroke {
            prim: Prim::Line {
                a: v(0.0, y),
                b: v(170.0, y),
            },
            pen,
        })
        .into();
    let fields = [
        (v(2.0, 28.0), "<PartNumber> rev. <Revision>"),
        (v(2.0, 8.0), "<Material> <Mass>"),
        (v(100.0, 28.0), "Scale <Scale>"),
        (v(100.0, 8.0), "Sheet <Sheet> of <Sheets>"),
    ];
    strokes.extend(fields.map(|(at, text)| Stroke {
        prim: Prim::Text {
            at,
            height: 3.5,
            angle: 0.0,
            anchor: Anchor::BottomLeft,
            text: text.into(),
        },
        pen,
    }));
    crate::export::dxf::write(&Sheet {
        size: v(170.0, 40.0),
        strokes,
    })
}

fn rect(v: &View) -> (DVec2, DVec2) {
    dv::sheet_rect(v, dv::extent(v, None))
}

fn apart(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> bool {
    a.1.x <= b.0.x || b.1.x <= a.0.x || a.1.y <= b.0.y || b.1.y <= a.0.y
}

#[test]
fn a_title_block_and_a_table_come_from_files() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    housing(&mut ws);
    let steel = material::builtin("Steel").unwrap();
    material::apply(&mut ws.cx.doc, &[Target::Part], Some(&steel));
    ws.cx.doc.state.properties.part_number = Some("HSG-040".into());
    ws.cx.doc.state.properties.revision = Some("B".into());
    ws.refresh();
    let part = ws.active_document().unwrap();
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    front(&mut ws, 0, "1:2");
    let kg = housing_volume() * 7850e-9;
    // The built-in block says the material and the mass too.
    let mass = format!("{kg:.3} kg");
    let said = texts(&ws);
    assert!(said.contains(&"Steel".to_owned()), "{said:?}");
    assert!(said.contains(&mass), "{mass}: {said:?}");

    assert!(ws.run("drw_sheet_template"));
    assert_eq!(ws.take_file_request(), Some(FileRequest::Import));
    assert!(ws.import_filter().1.contains(&"dxf"));
    assert!(ws.import_file("C:/frames/company.dxf", company_block().as_bytes()));
    ok(&mut ws);
    let said = texts(&ws);
    for want in [
        "HSG-040 rev. B".to_owned(),
        format!("Steel {mass}"),
        "Scale 1:1".to_owned(),
        "Sheet 1 of 1".to_owned(),
    ] {
        assert!(said.contains(&want), "{want}: {said:?}");
    }
    // A new sheet has it too, and the file is not needed any more.
    assert!(ws.run("drw_new_sheet"));
    if ws.active_id().is_some() {
        ok(&mut ws);
    }
    assert!(texts(&ws).contains(&"Sheet 2 of 2".to_owned()));
    round_trip(&ws);
    // The first sheet with another one: the window lists what there is.
    let template = |ws: &Workspace, k: usize| {
        let d = ws.cx.doc.drawing().unwrap();
        d.sheets[k].template.as_ref().map(|t| t.name.clone())
    };
    let row = |k: usize, rows: usize| crate::command::FieldValue::List {
        rows,
        selected: Some(k),
    };
    assert!(ws.run("drw_sheet_template"));
    assert_eq!(ws.take_file_request(), None);
    ws.press("f_drw_template_open");
    assert_eq!(ws.take_file_request(), Some(FileRequest::Import));
    assert!(ws.import_file("C:/frames/small.dxf", company_block().as_bytes()));
    choose(&mut ws, "f_drw_template_sheets", 2);
    ok(&mut ws);
    assert_eq!(template(&ws, 0).as_deref(), Some("company.dxf"));
    assert_eq!(template(&ws, 1).as_deref(), Some("small.dxf"));
    // Sheet 2 is active: the built-in one there, then the company's again.
    for (k, name) in [(0, None), (1, Some("company.dxf"))] {
        assert!(ws.run("drw_sheet_template"));
        ws.set_field("f_drw_template", row(k, 3));
        choose(&mut ws, "f_drw_template_sheets", 1);
        ok(&mut ws);
        assert_eq!(template(&ws, 1).as_deref(), name);
        assert_eq!(template(&ws, 0).as_deref(), Some("company.dxf"));
    }
    // Another revision, material and mass reach it by Update.
    let dwg = ws.active_document().unwrap();
    ws.activate_document(part);
    let aluminium = material::builtin("Aluminium 6061-T6").unwrap();
    material::apply(&mut ws.cx.doc, &[Target::Part], Some(&aluminium));
    ws.refresh();
    ws.activate_document(dwg);
    let d = ws.cx.doc.drawing().unwrap();
    let first = d.sheets[0].id;
    ws.click(crate::drawing::item(first), false);
    assert!(ws.run("drw_activate_sheet"));
    if ws.active_id().is_some() {
        ok(&mut ws);
    }
    let light = housing_volume() * aluminium.density * 1e-9;
    let said = texts(&ws);
    let start = format!("Aluminium 6061-T6 {:.1}", light * 1000.0);
    assert!(
        said.iter().any(|t| t.starts_with(&start)),
        "{start}: {said:?}"
    );

    // A table: semicolons, a quoted cell with one in it.
    assert!(ws.run("drw_table_file"));
    assert_eq!(ws.take_file_request(), Some(FileRequest::Import));
    assert!(ws.import_filter().1.contains(&"csv"));
    let csv = "Size;Bore;Note\n40;Ø40 H7;\"ground; Ra 0,8\"\n50;Ø50 H7;\n";
    assert!(ws.import_file("sizes.csv", csv.as_bytes()));
    assert!(ws.drawing_point(v(40.0, 270.0)));
    assert!(ws.active_id().is_none(), "{:?}", ws.error);
    let said = texts(&ws);
    for want in ["Bore", "Ø50 H7", "ground; Ra 0,8"] {
        assert!(said.iter().any(|t| t == want), "{want}: {said:?}");
    }
    round_trip(&ws);
}

/// The table follows its file: a changed one is told and taken by Update; a
/// file that is gone changes nothing; the following can be ended.
#[test]
fn a_table_of_a_file_in_a_network_is_read_by_update_only() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    let at = r"\\server\tables\sizes.csv";
    assert!(ws.run("drw_table_file"));
    ws.take_file_request();
    assert!(ws.import_file(at, b"Size;Bore\n40;H7\n"));
    ok(&mut ws);
    // Nor is one on this computer, before it is asked for.
    let near = ws
        .document_text()
        .replace(r"\\\\server\\tables\\", "C:/tables/");
    let mut opened = Workspace::empty();
    assert!(opened.opened(&near, None));
    assert!(opened.linked_files_to_read(false).is_empty());
    assert!(opened.linked_files_to_read(true).is_empty());
    assert!(opened.run("update"));
    assert_eq!(opened.linked_files_to_read(false), ["C:/tables/sizes.csv"]);
    let mut opened = Workspace::empty();
    assert!(opened.opened(&ws.document_text(), None));
    assert!(opened.linked_files_to_read(true).is_empty());
    assert_eq!(opened.notice.take(), Some("note_links_waiting"));
    assert!(texts(&opened).contains(&"H7".to_owned()), "its kept rows");
    // Update reads it, and what it says now is taken at once.
    assert!(opened.run("update"));
    assert_eq!(opened.linked_files_to_read(false), [at]);
    opened.linked_file(at, Some(b"Size;Bore\n40;H8\n"));
    assert!(texts(&opened).contains(&"H8".to_owned()));
    assert!(opened.linked_files_to_read(true).is_empty(), "asked once");
}

#[test]
fn a_table_follows_its_file_until_told_otherwise() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    let at = "C:/tables/sizes.csv";
    assert!(ws.run("drw_table_file"));
    ws.take_file_request();
    assert!(ws.import_file(at, b"Size;Bore\n40;H7\n"));
    ok(&mut ws);
    assert!(ws.linked_files_to_read(false).is_empty(), "just read");
    assert_eq!(ws.linked_files_to_read(true), [at]);
    ws.linked_file(at, Some(b"Size;Bore\n40;H7\n"));
    assert!(!ws.drawing_out_of_date());
    // Another program writes a row more.
    ws.linked_file(at, Some(b"Size;Bore\n40;H7\n50;H8\n"));
    assert_eq!(ws.notice, Some("note_drw_table_changed"));
    assert!(ws.drawing_out_of_date());
    assert!(!texts(&ws).contains(&"H8".to_owned()), "not before Update");
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("update"));
    assert!(texts(&ws).contains(&"H8".to_owned()));
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    assert!(!ws.drawing_out_of_date());
    round_trip(&ws);
    assert_eq!(ws.linked_files_to_read(false), [at], "Update reads again");
    ws.linked_file(at, None);
    assert_eq!(ws.notice.take(), Some("note_drw_table_unreadable"));
    assert!(!ws.drawing_out_of_date());
    // No longer: the rows can be typed, and the file says nothing.
    let id = ws.cx.doc.drawing().unwrap().active().tables[0].id;
    ws.cx.selection = vec![crate::command::SelItem::Feature(crate::drawing::item(id))];
    assert!(ws.run("drw_table_properties"));
    let shown = |ws: &Workspace, key: &str| ws.dialog().unwrap().iter().any(|f| f.key == key);
    assert!(!shown(&ws, "f_drw_table_lines"));
    ws.set_field("f_drw_table_follows", FieldValue::Bool(false));
    assert!(shown(&ws, "f_drw_table_lines"));
    ok(&mut ws);
    assert!(ws.linked_files_to_read(true).is_empty());
    assert!(texts(&ws).contains(&"H8".to_owned()), "it keeps its rows");
}

#[test]
fn the_first_view_gets_a_scale_that_fits() {
    // 400 long on an A4 sheet.
    let mut ws = drawing_of(stepped_shaft);
    ws.cx.doc.drawing_mut().unwrap().active_mut().paper = Paper::A4;
    let id = front(&mut ws, 2, "");
    let v = view(&ws, id);
    let sheet = ws.cx.doc.drawing().unwrap().active().clone();
    assert!(v.scale < 1.0);
    assert_eq!(sheet.scale, v.scale, "the title block says it");
    // The views beside it go on the paper with it, clear of each other.
    for direction in [0, 2] {
        run_on(&mut ws, "drw_projection_view", id);
        choose(&mut ws, "f_drw_direction", direction);
        ok(&mut ws);
    }
    let views: Vec<View> = ws.cx.doc.drawing().unwrap().views().cloned().collect();
    assert_eq!(views.len(), 3);
    let size = sheet.size();
    for (i, a) in views.iter().enumerate() {
        let (lo, hi) = rect(a);
        assert!(
            lo.min_element() >= 0.0 && hi.cmple(size).all(),
            "{}",
            a.name
        );
        for b in &views[..i] {
            assert!(apart(rect(a), rect(b)), "{} on {}", a.name, b.name);
        }
    }

    // A part that fits keeps the sheet's scale, unless it is asked to fill
    // the sheet: a small one is then enlarged.
    let mut ws = drawing_of(crate::common::products::bolt);
    let id = front(&mut ws, 2, "");
    assert_eq!(view(&ws, id).scale, 1.0);
    assert!(ws.run("undo"));
    assert!(ws.run("drw_front_view"));
    choose(&mut ws, "f_drw_plane", 2);
    tick(&mut ws, "f_drw_fit");
    ok(&mut ws);
    let v = last_view(&ws);
    let sheet = ws.cx.doc.drawing().unwrap().active().clone();
    let bolt = DVec3::new(16.0, 36.0, 16.0);
    assert_eq!(v.scale, dv::fitting_scale(bolt, dv::free_size(&sheet)));
    assert!(v.scale >= 2.0, "{}", v.scale);
}

#[test]
fn a_new_view_keeps_clear_of_tables_and_dimensions() {
    let mut ws = drawing_of(housing);
    let main = front(&mut ws, 0, "1:2");
    // A table where the view from the left would go.
    let (_, hi) = rect(&view(&ws, main));
    assert!(ws.run("drw_table"));
    assert!(ws.drawing_point(hi + v(10.0, 0.0)));
    let table = ws.cx.doc.drawing().unwrap().active().tables[0].rect(&Default::default());
    run_on(&mut ws, "drw_projection_view", main);
    ok(&mut ws);
    let left = last_view(&ws);
    assert!(apart(rect(&left), table), "{:?} {table:?}", rect(&left));
    assert!(apart(rect(&left), rect(&view(&ws, main))));
}

#[test]
fn the_front_view_brings_the_others_along() {
    let mut ws = drawing_of(housing);
    let depth = ws.cx.doc.undo_depth();
    assert!(ws.run("drw_front_view"));
    choose(&mut ws, "f_drw_plane", 2);
    choose(&mut ws, "f_drw_with", 4);
    ok(&mut ws);
    let d = ws.cx.doc.drawing().unwrap().clone();
    let views: Vec<View> = d.views().cloned().collect();
    let names: Vec<&str> = views.iter().map(|v| v.name.as_str()).collect();
    let wanted = [
        "Front view",
        "Left view",
        "Right view",
        "Top view",
        "Bottom view",
        "Rear view",
        "Isometric view",
    ];
    assert_eq!(names, wanted);
    let size = d.active().size();
    for (i, a) in views.iter().enumerate() {
        let (lo, hi) = rect(a);
        println!("{} 1:{} {lo} {hi}", a.name, 1.0 / a.scale);
        assert_eq!(a.scale, views[0].scale, "{}", a.name);
        assert!(!a.cache.edges.is_empty(), "{} is projected", a.name);
        assert!(
            lo.min_element() >= 0.0 && hi.cmple(size).all(),
            "{}",
            a.name
        );
        for b in &views[..i] {
            assert!(apart(rect(a), rect(b)), "{} on {}", a.name, b.name);
        }
    }
    // Lined up with the front view: in its row, or in its column.
    let at = |k: usize| views[k].position();
    for k in [1, 2, 5] {
        assert!((at(k).y - at(0).y).abs() < 1e-9, "{}", names[k]);
    }
    for k in [3, 4] {
        assert!((at(k).x - at(0).x).abs() < 1e-9, "{}", names[k]);
    }
    assert_eq!(ws.cx.doc.undo_depth(), depth + 1);
    assert!(ws.run("undo"));
    assert_eq!(ws.cx.doc.drawing().unwrap().views().count(), 0);
}

#[test]
fn the_front_view_looks_as_a_named_view_does() {
    let mut ws = drawing_of(|s| {
        housing(s);
        // From above, the model's y to the right.
        let turn = glam::DQuat::from_rotation_z(-std::f64::consts::FRAC_PI_2);
        s.cx.doc.state.views.push(NamedView {
            name: "Lid".into(),
            target: [0.0; 3],
            rotation: turn.to_array(),
            height: 200.0,
            perspective: false,
            cuts: Vec::new(),
            corner: false,
            arrangement: None,
            brings: None,
            extra: Default::default(),
        });
    });
    assert!(ws.run("drw_front_view"));
    let lid = FieldValue::List {
        rows: 1,
        selected: Some(0),
    };
    ws.set_field("f_drw_named", lid);
    ok(&mut ws);
    let f = last_view(&ws).frame.view_frame();
    assert!(f.x.distance(DVec3::Y) < 1e-12, "{}", f.x);
    assert!(f.y.distance(-DVec3::X) < 1e-12, "{}", f.y);
}

/// The material of a title block is that of the bodies, whether it was given
/// to the part or to a body.
#[test]
fn a_title_block_says_the_material_given_to_a_body() {
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    housing(&mut ws);
    let body = ws.cx.build.shapes[0].feature;
    let steel = material::builtin("Steel").unwrap();
    material::apply(&mut ws.cx.doc, &[Target::Body(body)], Some(&steel));
    ws.refresh();
    assert_eq!(ws.cx.doc.state.properties.material, None);
    assert!(ws.run("new_drawing"));
    ok(&mut ws);
    front(&mut ws, 0, "1:2");
    let said = texts(&ws);
    assert!(said.contains(&"Steel".to_owned()), "{said:?}");
}
