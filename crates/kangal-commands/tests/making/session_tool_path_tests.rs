// SPDX-License-Identifier: AGPL-3.0-or-later
//! Programs for a milling machine, driven through the session like a user
//! (docs/design/tool-paths.md): what is written is read back and measured.

use crate::command::{FieldValue, FileRequest};
use crate::parts::{self, click_face};
use crate::session::Session;
use crate::steps::*;
use glam::{DVec2, DVec3, Vec3Swizzles};
use kangal_paths::moves::Move;
use kangal_paths::reader::read;

/// 100 x 60 x 10, the top at z 10.
fn plate() -> Session {
    let mut s = Session::new();
    from_rectangle(&mut s, [(0.0, 0.0), (100.0, 60.0)], "pad", 10.0, false);
    s
}

fn hole(s: &mut Session, (x, y): (f64, f64)) {
    parts::hole(s, DVec3::new(x, y, 10.0), |s| {
        s.set_field("f_hole_diameter", FieldValue::Length(8.0));
    });
    s.click_empty();
}

fn written(s: &mut Session) -> Vec<Move> {
    s.press("f_tpa_write");
    assert_eq!(s.error, None, "{}", s.field_text("f_tpa_said"));
    let Some(FileRequest::Export {
        extension, bytes, ..
    }) = s.cx.file_request.take()
    else {
        panic!("no file");
    };
    assert_eq!(extension, "nc");
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("RUN IT IN AIR FIRST"), "{text}");
    read(&text).expect("it reads back")
}

/// The places the tool cuts at, with the way it came from.
fn cuts(moves: &[Move]) -> Vec<[DVec3; 2]> {
    let mut at = DVec3::ZERO;
    let mut out = Vec::new();
    for m in moves {
        let to = m.end(at);
        if matches!(m, Move::Line { .. } | Move::Arc { .. }) {
            out.push([at, to]);
        }
        at = to;
    }
    out
}

#[test]
fn holes_become_a_program_that_reads_back() {
    let mut s = plate();
    for at in [(80.0, 40.0), (20.0, 20.0), (80.0, 20.0)] {
        hole(&mut s, at);
    }
    assert!(s.run("make_drill_program"));
    click_face(&mut s, DVec3::new(5.0, 5.0, 10.0), false);
    let moves = written(&mut s);
    let holes: Vec<(DVec2, f64)> = (moves.iter())
        .filter_map(|m| match m {
            Move::Hole { at, bottom, .. } => Some((*at, *bottom)),
            _ => None,
        })
        .collect();
    assert_eq!(holes.len(), 3, "{moves:?}");
    // Every one once, wherever the zero is; not farther apart than drawn.
    let gaps: Vec<f64> = holes.windows(2).map(|p| p[0].0.distance(p[1].0)).collect();
    assert!((gaps.iter().sum::<f64>() - 80.0).abs() < 1e-3, "{gaps:?}");
    // A row left out is not drilled.
    let row = FieldValue::List {
        rows: 0,
        selected: Some(0),
    };
    s.set_field("f_dri_holes", row);
    s.press("f_tpa_write");
    assert!(s.error.is_some() || s.cx.file_request.is_none());
}

#[test]
fn an_outline_goes_round_the_plate_at_its_radius() {
    let mut s = plate();
    assert!(s.run("make_mill_program"));
    click_face(&mut s, DVec3::new(5.0, 5.0, 10.0), false);
    s.set_field("f_mil_cutter", FieldValue::Length(10.0));
    s.set_field("f_mil_deep", FieldValue::Length(4.0));
    let moves = written(&mut s);
    let cut = cuts(&moves);
    let deepest = cut.iter().map(|c| c[1].z).fold(0.0, f64::min);
    assert!((deepest + 10.5).abs() < 1e-3, "{deepest}");
    let off = |p: DVec2| {
        let q = p.clamp(DVec2::ZERO, DVec2::new(100.0, 60.0));
        p.distance(q)
    };
    let low = cut.iter().filter(|c| c[0].z < 0.0);
    let beside: Vec<f64> = low.map(|c| off(c[1].xy())).collect();
    assert!(beside.iter().all(|d| *d > 5.0 - 2e-3), "{beside:?}");
    assert!(beside.iter().any(|d| (d - 5.0).abs() < 2e-3), "{beside:?}");
    // Four bridges, 1.5 high, are gone over at full depth.
    let up = |c: &&[DVec3; 2]| c[0].z < -10.0 && (c[1].z + 8.5).abs() < 1e-3;
    // The ramp meets one of them once more on its way back.
    assert!(cut.iter().filter(up).count() >= 4, "{cut:?}");
}

#[test]
fn a_pocket_keeps_out_of_its_island() {
    let mut s = plate();
    // A pocket 80 x 40, 4 deep, and a block 10 x 10 left standing in it.
    from_rectangle(&mut s, [(10.0, 10.0), (90.0, 50.0)], "pocket", 10.0, true);
    let floor = |s: &Session| {
        let tris = s.cx.build.shapes[0].mesh.tris.iter();
        let up = tris.filter(|t| t.normal.z > 0.999);
        up.map(|t| t.p[0].z).fold(f64::MAX, f64::min)
    };
    // Through: put a floor of 6 back in, and the block on it.
    from_rectangle(&mut s, [(10.0, 10.0), (90.0, 50.0)], "pad", 6.0, false);
    from_rectangle(&mut s, [(45.0, 25.0), (55.0, 35.0)], "pad", 10.0, false);
    assert!((floor(&s) - 6.0).abs() < 1e-6);
    assert!(s.run("make_mill_program"));
    click_face(&mut s, DVec3::new(15.0, 15.0, 6.0), false);
    let pocket = FieldValue::Choice {
        options: &[],
        selected: 2,
    };
    s.set_field("f_mil_kind", pocket);
    let moves = written(&mut s);
    let cut = cuts(&moves);
    assert!(!cut.is_empty());
    for c in cut.iter().filter(|c| c[1].z < 0.0) {
        let p = c[1].xy();
        assert!(c[1].z > -4.0 - 1e-3);
        // The cutter of 6 stays 3 from the walls and from the block.
        let wall = (p - DVec2::splat(10.0)).min(DVec2::new(90.0, 50.0) - p);
        assert!(wall.min_element() > 3.0 - 2e-3, "{c:?}");
        let near = p.clamp(DVec2::new(45.0, 25.0), DVec2::new(55.0, 35.0));
        assert!(p.distance(near) > 3.0 - 2e-3, "{c:?}");
    }
    // A cutter that does not fit is refused in words.
    s.set_field("f_mil_cutter", FieldValue::Length(45.0));
    assert!(s.field_text("f_tpa_said").contains("does not fit"));
    s.press("f_tpa_write");
    assert!(s.error.is_some());
}

#[test]
fn a_top_is_cut_flat_down_to_the_face() {
    let mut s = plate();
    assert!(s.run("make_mill_program"));
    click_face(&mut s, DVec3::new(5.0, 5.0, 10.0), false);
    let flat = FieldValue::Choice {
        options: &[],
        selected: 4,
    };
    s.set_field("f_mil_kind", flat);
    // Without raw metal above there is nothing to do.
    assert!(s.field_text("f_tpa_said").contains("nothing to cut"));
    s.set_field("f_mil_raw", FieldValue::Length(2.0));
    let moves = written(&mut s);
    let cut = cuts(&moves);
    let lowest = cut.iter().map(|c| c[1].z).fold(f64::MAX, f64::min);
    assert!(lowest.abs() < 1e-3, "{lowest}");
    // Down only beside the part.
    for c in cut.iter().filter(|c| c[1].z < c[0].z - 1e-6) {
        assert!(c[1].x < -3.0 || c[1].x > 103.0, "{c:?}");
    }
}

/// A hole with a countersink and a tapped one: drills, then the cone, then
/// the tap with the feed of its pitch.
#[test]
fn tops_and_threads_follow_the_drills() {
    use crate::doc::{FeatureKind, HoleType};
    let mut s = plate();
    hole(&mut s, (20.0, 20.0));
    hole(&mut s, (80.0, 20.0));
    let mut seen = 0;
    for f in &mut s.cx.doc.state.features {
        let FeatureKind::Hole(h) = &mut f.kind else {
            continue;
        };
        seen += 1;
        if seen == 1 {
            h.kind = HoleType::Countersunk;
            h.head_diameter = 12.0;
            h.head_angle = 90f64.to_radians();
        } else {
            h.thread.threaded = true;
            h.diameter = 6.8;
            h.thread.diameter = 8.0;
            h.thread.pitch = 1.25;
            h.thread.depth = 6.0;
        }
    }
    s.rebuild();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(s.run("make_drill_program"));
    click_face(&mut s, DVec3::new(5.0, 5.0, 10.0), false);
    let moves = written(&mut s);
    let mut tools = Vec::new();
    for m in &moves {
        match m {
            Move::Tool { turns, .. } => tools.push((*turns, Vec::new())),
            Move::Hole {
                cycle,
                bottom,
                feed,
                ..
            } => {
                let last = tools.last_mut().expect("a tool first");
                last.1.push((*cycle, *bottom, *feed));
            }
            _ => {}
        }
    }
    assert_eq!(tools.len(), 4, "{moves:?}");
    // The cone: 6 deep for a top of 12.
    let (_, sunk) = &tools[2];
    assert!((sunk[0].1 + 6.0).abs() < 1e-3, "{sunk:?}");
    let (turns, tapped) = &tools[3];
    assert_eq!(tapped[0].0, kangal_paths::moves::Cycle::Tap);
    assert!((tapped[0].1 + 6.0).abs() < 1e-3);
    assert!(
        (tapped[0].2 - turns * 1.25).abs() < 0.1,
        "{tapped:?} {turns}"
    );
}

#[test]
fn a_kept_path_is_marked_when_the_part_changed() {
    let mut s = plate();
    hole(&mut s, (20.0, 20.0));
    hole(&mut s, (80.0, 40.0));
    assert!(s.run("make_drill_program"));
    click_face(&mut s, DVec3::new(5.0, 5.0, 10.0), false);
    s.set_field("f_tpa_speed", FieldValue::Number(33.0));
    let depth = s.cx.doc.undo_depth();
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
    // Written and read again the part still has it.
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(t.cx.doc.state.shop, s.cx.doc.state.shop);

    let state = |s: &Session| s.list_rows("f_pal_list")[0].text.clone().unwrap();
    assert!(s.run("make_path_list"));
    assert!(state(&s).ends_with("up to date"), "{}", state(&s));
    s.ok();
    hole(&mut s, (50.0, 30.0));
    assert!(s.run("make_path_list"));
    assert!(state(&s).contains("out of date"), "{}", state(&s));
    // Opened it has its values again; OK keeps it for the part of now.
    s.press("f_pal_open");
    assert_eq!(s.active_id(), Some("make_drill_program"));
    let speed = |s: &Session| {
        let rows = s.dialog().unwrap();
        rows.into_iter()
            .find(|f| f.key == "f_tpa_speed")
            .unwrap()
            .value
    };
    assert_eq!(speed(&s), FieldValue::Number(33.0));
    assert!(s.field_text("f_tpa_said").starts_with("3 holes"));
    s.ok();
    assert_eq!(s.cx.doc.state.shop.paths.len(), 1);
    assert!(s.run("make_path_list"));
    assert!(state(&s).ends_with("up to date"), "{}", state(&s));
    s.press("f_pal_away");
    assert!(s.cx.doc.state.shop.paths.is_empty());
}
