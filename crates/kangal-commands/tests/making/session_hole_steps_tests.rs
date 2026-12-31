// SPDX-License-Identifier: AGPL-3.0-or-later
//! Own Steps of the Drill Program, driven like a user (docs/design/
//! tool-paths.md): kinds of holes, each with its own list.

use crate::command::{FieldValue, FileRequest};
use crate::parts::{self, click_face};
use crate::session::Session;
use crate::steps::*;
use glam::DVec3;
use kangal_paths::moves::{Cycle, Move};
use kangal_paths::reader::read;

const TOP: f64 = 10.0;

/// 120 x 60 x 10 with six holes of 8 and four threads M8.
fn plate() -> Session {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (120.0, 60.0)], "pad", TOP, false);
    let mut threads = Vec::new();
    for k in 0..10 {
        let (row, place) = (k / 6, k % 6);
        let at = DVec3::new(10.0 + 20.0 * place as f64, 20.0 + 20.0 * row as f64, TOP);
        let id = parts::hole(&mut s, at, |s| {
            s.set_field("f_hole_diameter", FieldValue::Length(8.0));
        });
        threads.extend((row == 1).then_some(id));
    }
    s.click_empty();
    for f in &mut s.cx.doc.state.features {
        if let crate::doc::FeatureKind::Hole(h) = &mut f.kind {
            if threads.contains(&f.id) {
                h.thread.threaded = true;
                h.diameter = 6.8;
                h.thread.diameter = 8.0;
                h.thread.pitch = 1.25;
                h.thread.depth = 6.0;
            }
        }
    }
    s.rebuild();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s
}

/// Of each tool in the program: its number, and its holes with cycle and
/// bottom.
fn tools(s: &mut Session) -> Vec<(u32, Vec<(Cycle, f64)>)> {
    s.press("f_tpa_write");
    assert_eq!(s.error, None, "{}", s.field_text("f_tpa_said"));
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no file");
    };
    let mut out = Vec::new();
    for m in read(&String::from_utf8(bytes).unwrap()).expect("it reads back") {
        match m {
            Move::Tool { number, .. } => out.push((number, Vec::new())),
            Move::Hole { cycle, bottom, .. } => {
                out.last_mut()
                    .expect("a tool first")
                    .1
                    .push((cycle, bottom));
            }
            _ => {}
        }
    }
    out
}

#[test]
fn ten_holes_of_two_kinds_get_their_own_steps() {
    let mut s = plate();
    assert!(s.run("make_drill_program"));
    click_face(&mut s, DVec3::new(3.0, 3.0, TOP), false);
    let counts = |all: &[(u32, Vec<(Cycle, f64)>)]| {
        let each = all.iter().map(|t| t.1.len());
        each.collect::<Vec<_>>()
    };
    // Without lists: a drill for each size, then the tap.
    let usual = tools(&mut s);
    assert_eq!(counts(&usual), [4, 6, 4]);

    s.set_field_text(
        "f_dri_steps",
        "Bolts = M8: centre 4, drill, tap; 8 plain: centre 3, drill 5, drill",
    );
    let said = s.field_text("f_tpa_said");
    assert!(said.starts_with("10 holes, 6 tools"), "{said}");
    let own = tools(&mut s);
    assert_eq!(counts(&own), [4, 4, 4, 6, 6, 6]);
    let numbers: Vec<u32> = own.iter().map(|t| t.0 - own[0].0).collect();
    assert_eq!(numbers, [0, 1, 2, 3, 4, 5]);
    // The centres are half as deep as wide, the tap goes as the thread does.
    let bottom = |k: usize| own[k].1[0].1;
    assert!((bottom(0) + 2.0).abs() < 1e-3 && (bottom(3) + 1.5).abs() < 1e-3);
    assert!((bottom(2) + 6.0).abs() < 1e-3);
    assert_eq!(own[2].1[0].0, Cycle::Tap);
    // The table names the list of each kind.
    let rows = s.list_rows("f_dri_holes");
    assert_eq!(rows.len(), 2);

    // A hole no list fits is told and made as before.
    s.set_field_text("f_dri_steps", "8 plain: centre 3, drill");
    let said = s.field_text("f_tpa_said");
    assert!(said.contains("4 holes fit no list"), "{said}");
    assert_eq!(counts(&tools(&mut s)), [6, 6, 4, 4]);

    // A list the holes cannot take makes nothing, and says why.
    s.set_field_text("f_dri_steps", "8 plain: drill, tap");
    let said = s.field_text("f_tpa_said");
    assert!(said.contains("no thread"), "{said}");
    s.press("f_tpa_write");
    assert_eq!(s.error, Some("err_dri_steps_tap"));
    assert!(s.cx.file_request.is_none());

    // Emptied it is the program of before.
    s.set_field_text("f_dri_steps", "");
    assert_eq!(tools(&mut s), usual);
}
