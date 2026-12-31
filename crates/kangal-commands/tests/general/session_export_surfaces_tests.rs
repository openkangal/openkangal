// SPDX-License-Identifier: AGPL-3.0-or-later
//! Export of a part that is not all solids (docs/design/step-export.md, "Left
//! out"): surfaces go into a mesh file, and what a file is without is said
//! with its reason.

use crate::command::{FieldValue, FileRequest};
use crate::common::plates::{field, id_of, pad_of, v};
use crate::doc::FeatureId;
use crate::export::Format;
use crate::session::Session;
use crate::sketch::SketchEntity;
use kangal_kernel::brep::BodyKind;

fn sketch(s: &mut Session, curve: SketchEntity) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.unwrap();
    s.cx.doc.sketch_mut(id).unwrap().add(curve);
    assert!(s.run("exit_sketch"));
    s.click_empty();
    id
}

fn done(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap()
}

/// A block, a wall of 30 by 20 beside it, and the rim of the wall.
fn part() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    pad_of(&mut s, 20.0, 10.0, 5.0, None);
    let (a, b) = (v(40.0, 0.0), v(70.0, 0.0));
    let line = sketch(&mut s, SketchEntity::Line { a, b });
    s.click(line, false);
    assert!(s.run("gsd_extrude"));
    s.set_field("f_gsd_limit1", FieldValue::Length(20.0));
    let wall = done(&mut s);
    assert!(s.run("gsd_boundary"));
    s.click(wall, false);
    let rim = done(&mut s);
    let kind = |id| s.cx.build.shape(id).unwrap().solid.kind();
    assert_eq!(kind(wall), Some(BodyKind::Sheet));
    assert_eq!(kind(rim), Some(BodyKind::Wire));
    (s, wall, rim)
}

fn export(s: &mut Session, format: Format, picked: Option<FeatureId>) -> Option<Vec<u8>> {
    s.click_empty();
    assert!(s.run("export"));
    let selected = Format::ALL.iter().position(|f| *f == format).unwrap();
    let options = &[];
    s.set_field("f_format", FieldValue::Choice { selected, options });
    if let Some(id) = picked {
        s.click(id, false);
    }
    s.status_text = None;
    s.ok();
    match s.cx.file_request.take() {
        Some(FileRequest::Export { bytes, .. }) => Some(bytes),
        _ => None,
    }
}

fn name(s: &Session, id: FeatureId) -> String {
    s.cx.doc.feature(id).unwrap().name.clone()
}

#[test]
fn a_mesh_file_takes_surfaces_and_says_which_curves_it_is_without() {
    let (mut s, wall, rim) = part();
    // 12 triangles of the block and two of the wall.
    let bytes = export(&mut s, Format::StlBinary, None).unwrap();
    assert_eq!(bytes[80..84], 14u32.to_le_bytes());
    let said = s.status_text.clone().expect("what is left out");
    assert!(said.contains(&name(&s, rim)), "{said}");
    assert!(!said.contains(&name(&s, wall)), "{said}");
    // The surface alone.
    let bytes = export(&mut s, Format::StlBinary, Some(wall)).unwrap();
    assert_eq!(bytes[80..84], 2u32.to_le_bytes());
    assert_eq!(s.status_text, None, "nothing that was wanted is missing");
    let text = export(&mut s, Format::StlAscii, None).unwrap();
    let text = String::from_utf8(text).unwrap();
    assert!(text.contains(&name(&s, wall)), "{text}");
    // Curves alone make no mesh: that is what the refusal says.
    assert_eq!(export(&mut s, Format::StlBinary, Some(rim)), None);
    assert_eq!(s.error, Some("err_export_only_curves"));
    assert_eq!(field(&s, "f_export_without"), FieldValue::Text);
    assert!(s.field_text("f_export_without").contains(&name(&s, rim)));
    s.cancel();
}

#[test]
fn an_exact_file_takes_curves_and_hidden_bodies_are_named() {
    let (mut s, wall, _) = part();
    for format in [Format::Iges, Format::Step] {
        assert!(export(&mut s, format, None).is_some());
        assert_eq!(s.status_text, None, "{format:?}");
    }
    s.click(wall, false);
    assert!(s.run("hide_show"));
    for format in [Format::Obj, Format::ThreeMf, Format::Iges, Format::Step] {
        assert!(export(&mut s, format, None).is_some());
        let said = s.status_text.clone().unwrap_or_default();
        assert!(said.contains(&name(&s, wall)), "{format:?}: {said}");
    }
}
