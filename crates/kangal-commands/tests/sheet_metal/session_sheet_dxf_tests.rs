// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flat pattern as DXF (docs/design/general-options.md): a bracket with
//! a flange up and one down, read back from the file.

use super::sheet_corner_tests::click_edge;
use super::sheet_options_tests::{plate, volume};
use crate::command::{FieldValue, FileRequest};
use crate::export::dxf_import::DxfDrawing;
use crate::session::Session;
use glam::{DVec2, DVec3};
use kangal_kernel::draw2d::{LineType, Prim};

fn written(s: &mut Session) -> DxfDrawing {
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = s.cx.file_request.take()
    else {
        panic!("no file");
    };
    assert_eq!(extension, "dxf");
    crate::export::dxf_import::read(&bytes).unwrap()
}

fn lines(sheet: &DxfDrawing, line: LineType) -> Vec<[DVec2; 2]> {
    let of = sheet.strokes.iter().filter(|s| s.pen.line == line);
    of.filter_map(|s| match s.prim {
        Prim::Line { a, b } => Some([a, b]),
        _ => None,
    })
    .collect()
}

#[test]
fn a_bracket_goes_to_the_cutter_with_its_bend_lines() {
    let mut s = Session::new();
    // No sheet metal yet: the dialog opens and OK says what is missing.
    assert!(s.run("sm_flat_dxf"));
    s.ok();
    assert_eq!(s.error, Some("err_sm_dxf_no_body"));
    s.cancel();
    plate(&mut s, 120.0, 80.0, 0);
    for (x, reverse) in [(120.0, false), (0.0, true)] {
        s.click_empty();
        assert!(s.run("sm_flange"));
        click_edge(&mut s, DVec3::new(x, 0.0, 2.0), DVec3::new(x, 80.0, 2.0));
        s.set_field("f_sm_flange_length", FieldValue::Length(20.0));
        s.set_field("f_sm_flange_reverse", FieldValue::Bool(reverse));
        s.ok();
        assert_eq!(s.error, None);
    }
    s.click_empty();
    // Two clicks: the command and OK.
    assert!(s.run("sm_flat_dxf"));
    s.ok();
    assert_eq!(s.error, None);
    let sheet = written(&mut s);
    let body = s.cx.build.shapes[0].feature;
    let flat = s.flat_pattern(body).unwrap();
    let outline = lines(&sheet, LineType::Continuous);
    let hi = outline.iter().flatten().fold(DVec2::ZERO, |m, p| m.max(*p));
    assert!(hi.distance(flat.extent()) < 1e-4, "{hi}");
    // The outline alone, as area times thickness, is the sheet's volume up
    // to what the bends stretch.
    assert!((hi.x * hi.y * 2.0 - volume(&s)).abs() < 0.05 * volume(&s));
    let (up, down) = (
        lines(&sheet, LineType::Chain),
        lines(&sheet, LineType::Phantom),
    );
    assert_eq!((up.len(), down.len()), (1, 1));
    // Each stands in the middle of its bend, 20 mm and half a strip in.
    for [a, b] in up.iter().chain(&down) {
        assert!((a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() > 79.9);
        let bend = &flat.part.bends[0];
        let near = a.x.min(hi.x - a.x);
        assert!((near - 20.0 - bend.allowance() / 2.0).abs() < 1e-3);
    }
    let texts = |sheet: &DxfDrawing| {
        let all = sheet.strokes.iter().filter_map(|s| match &s.prim {
            Prim::Text { text, .. } => Some(text.clone()),
            _ => None,
        });
        all.collect::<Vec<_>>()
    };
    assert_eq!(texts(&sheet).len(), 2);
    assert!(texts(&sheet).iter().any(|t| t.starts_with("UP 90")));
    // From the other side the same bend goes down, on the other end.
    assert!(s.run("sm_flat_dxf"));
    s.set_field("f_sm_dxf_turned", FieldValue::Bool(true));
    s.set_field("f_sm_dxf_notes", FieldValue::Bool(false));
    s.ok();
    let turned = written(&mut s);
    assert!(texts(&turned).is_empty());
    let there = lines(&turned, LineType::Phantom)[0][0].x;
    assert!((there - (hi.x - up[0][0].x)).abs() < 1e-3);
}
