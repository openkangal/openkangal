// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Save As with an exchange type (docs/design/save-as-types.md):
//! a STEP, IGES or STL copy of a realistic part and of a product, with the
//! material and colour where the format carries them; the document keeps
//! its own file.

use crate::command::FileRequest;
use crate::common::products::{insert, saved_parts, Disk};
use crate::import::step;
use crate::material::{self, Target};
use crate::workspace::Workspace;
use kangal_kernel::measure::solid_properties;

const HOUSING: &str = include_str!("../../../kangal-core/tests/fixtures/gearbox_housing.kpart");
const HOME: &str = "/work/Gearbox.kpart";

/// The gearbox housing (shell, draft, fillets) opened from its file, in
/// Steel, then changed (a colour on one face) so it is unsaved.
fn housing() -> Workspace {
    let mut ws = Workspace::empty();
    assert!(ws.opened(HOUSING, Some(HOME.into())));
    let steel = material::builtin("Steel").unwrap();
    material::apply(&mut ws.cx.doc, &[Target::Part], Some(&steel));
    ws.refresh();
    assert!(ws.cx.doc.is_modified());
    ws
}

fn volume(s: &kangal_kernel::brep::Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

/// Save As, then the place the user chose in the dialog.
fn save_as(ws: &mut Workspace, location: &str) -> Option<Vec<u8>> {
    assert!(ws.run("save_as"));
    assert_eq!(
        ws.take_file_request(),
        Some(FileRequest::Save { location: None })
    );
    assert!(ws.is_save_type(location), "{location}");
    ws.save_as_type(location)
}

#[test]
fn save_as_step_writes_a_copy_and_keeps_the_document() {
    let mut ws = housing();
    let want = volume(&ws.cx.build.shapes[0].solid);
    let types: Vec<&str> = ws.save_types().iter().map(|t| t.name).collect();
    assert_eq!(types, ["save_type_step", "save_type_iges", "save_type_stl"]);
    assert!(!ws.is_save_type("/out/copy.kpart"));

    let bytes = save_as(&mut ws, "/out/Gearbox.stp").unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    crate::test_support::check_part21(&text).unwrap();
    assert!(text.contains("AUTOMOTIVE_DESIGN"), "AP214 by default");
    assert!(text.contains("MATERIAL_DESIGNATION('Steel',"));
    let m = step::read(&bytes, "Gearbox.stp").unwrap();
    let got = volume(&m.parts[0].solid);
    assert!((got - want).abs() < 1e-6 * want, "{got} {want}");
    // No colour of its own: the material's colour is the body's.
    let steel = material::builtin("Steel").unwrap();
    assert_eq!(m.parts[0].look.body, Some(steel.color));
    assert_eq!(m.parts[0].look.material.as_deref(), Some("Steel"));

    // The document is still its own file, still unsaved; the status bar
    // names the copy.
    assert_eq!(ws.location.as_deref(), Some(HOME));
    assert_eq!(ws.cx.doc.state.name, "Gearbox");
    assert!(ws.cx.doc.is_modified());
    assert!(
        ws.status_text.as_deref().unwrap().contains("Gearbox.stp"),
        "{:?}",
        ws.status_text
    );

    // AP242 when the options say so.
    ws.cx.options.step_ap242 = true;
    let bytes = save_as(&mut ws, "/out/Gearbox.step").unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("AP242_MANAGED_MODEL_BASED_3D_ENGINEERING"));
}

#[test]
fn save_as_iges_and_stl_write_the_part_with_its_colour() {
    let mut ws = housing();
    let want = volume(&ws.cx.build.shapes[0].solid);
    let steel = material::builtin("Steel").unwrap();

    let iges = save_as(&mut ws, "/out/Gearbox.igs").unwrap();
    let text = String::from_utf8(iges.clone()).unwrap();
    // A colour definition (314) named after the material.
    assert!(text.contains("314,"), "a colour definition");
    assert!(text.contains("5HSteel"), "named after the material");
    let (m, _) = crate::import::read_brep(
        crate::import::FileKind::Iges,
        &iges,
        "g.igs",
        Default::default(),
        &|_| (),
    )
    .unwrap()
    .unwrap();
    let got = volume(&m.parts[0].solid);
    assert!((got - want).abs() < 1e-6 * want, "{got} {want}");
    assert_eq!(m.parts[0].look.body, Some(steel.color));

    let stl = save_as(&mut ws, "/out/Gearbox.stl").unwrap();
    let n = u32::from_le_bytes(stl[80..84].try_into().unwrap()) as usize;
    assert!(n > 1000);
    assert_eq!(stl.len(), 84 + 50 * n, "binary STL");
    assert!(ws.cx.doc.is_modified());
}

#[test]
fn a_product_saves_as_one_step_file_and_stays_unsaved() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    insert(
        &mut ws,
        &disk,
        &["/work/parts/Bracket.kpart", "/work/parts/Bolt.kpart"],
    );
    let types: Vec<&str> = ws.save_types().iter().map(|t| t.name).collect();
    assert_eq!(types, ["save_type_step"]);
    assert!(!ws.is_save_type("/out/a.igs"), "a product is STEP only");
    let bytes = save_as(&mut ws, "/out/Assy.stp").unwrap();
    let m = step::read(&bytes, "Assy.stp").unwrap();
    assert_eq!(m.parts.len(), 2);
    assert_eq!(m.instances.len(), 2);
    // Nothing of the product was saved: its save chain stopped.
    assert_eq!(ws.take_file_request(), None);
    assert!(ws.document(top).unwrap().location.is_none());
}

#[test]
fn a_drawing_has_no_exchange_type() {
    let mut ws = Workspace::empty();
    ws.new_drawing();
    assert!(ws.cx.doc.is_drawing());
    assert!(ws.save_types().is_empty());
    assert!(!ws.is_save_type("/out/d.stp"));
}

/// A product holding a sub-product and a part, saved as STEP, opens again as a
/// product holding a product document and a part: the nesting, the instance
/// names and the placements come back.
#[test]
fn a_step_assembly_with_a_sub_product_opens_as_nested_products() {
    use crate::product::Placement;
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    assert!(ws.run("new_product"));
    insert(
        &mut ws,
        &disk,
        &["/work/parts/Bracket.kpart", "/work/parts/Bolt.kpart"],
    );
    disk.save_as.push("/work/asm/Sub.kproduct".into());
    assert!(ws.run("save"));
    disk.serve(&mut ws);
    assert!(ws.run("new_product"));
    let top = ws.active_document().unwrap();
    insert(
        &mut ws,
        &disk,
        &["/work/asm/Sub.kproduct", "/work/parts/Shaft.kpart"],
    );
    // The shaft moved.
    let shaft = ws.components(top)[1].id;
    let mut p = Placement::IDENTITY;
    p.translation = [100.0, 0.0, 5.0];
    ws.cx
        .doc
        .product_mut()
        .unwrap()
        .component_mut(shaft)
        .unwrap()
        .placement = p;
    ws.sync_products();
    let want: Vec<String> = ws
        .components(top)
        .iter()
        .map(|c| c.instance.clone())
        .collect();
    let bytes = save_as(&mut ws, "/out/Top.stp").unwrap();

    let mut other = Workspace::empty();
    assert!(other.open_foreign("Top.stp", &bytes), "{:?}", other.notice);
    let opened = other.active_document().unwrap();
    let rows = other.components(opened);
    let top_rows: Vec<_> = rows.iter().filter(|c| c.parent.is_none()).collect();
    assert_eq!(top_rows.len(), 2, "{rows:?}");
    let kinds: Vec<&str> = top_rows.iter().map(|c| c.kind).collect();
    assert!(
        kinds.contains(&"product") && kinds.contains(&"part"),
        "{kinds:?}"
    );
    let names: Vec<String> = top_rows.iter().map(|c| c.instance.clone()).collect();
    for n in &want {
        assert!(names.contains(n), "{n} in {names:?}");
    }
    let moved = top_rows.iter().find(|c| c.kind == "part").unwrap();
    let t = moved.placement.translation;
    assert!(
        (t[0] - 100.0).abs() < 1e-9 && (t[2] - 5.0).abs() < 1e-9,
        "{t:?}"
    );
    // The sub-product is a document of its own with its two parts.
    let sub = top_rows.iter().find(|c| c.kind == "product").unwrap();
    let sub_doc = sub.document.expect("open");
    assert_eq!(other.components(sub_doc).len(), 2);
    let kinds = |k| other.documents().iter().filter(|d| d.kind == k).count();
    assert_eq!(kinds(crate::workspace::DocumentKind::Product), 2);
    assert_eq!(kinds(crate::workspace::DocumentKind::Part), 3);
}
