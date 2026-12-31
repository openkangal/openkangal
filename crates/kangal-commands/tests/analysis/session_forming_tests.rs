// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forming study and Blank Estimate in the window
//! (docs/design/sheet-forming.md): a strip bent between two posts by a punch,
//! and the blank of a cup.

use crate::analysis::{FormCell, FormValues, Values};
use crate::analysis_state::Status;
use crate::bars::analyse;
use crate::bolted_joint::{click_at, steel};
use crate::command::FieldValue;
use crate::common::products::{circle, pad, product_of, rectangle, top_face};
use crate::common::studies::begin_study;
use crate::naming::SubRef;
use crate::rotor_tests::solution_of;
use crate::session::Session;
use crate::static_case_tests::accepted;
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// Half length, half width and thickness of the strip, mm.
const STRIP: [f64; 3] = [20.0, 3.0, 1.0];
/// Where the posts begin, from the middle.
const GAP: f64 = 11.0;
const STROKE: f64 = 2.0;

fn block(s: &mut Session, half: [f64; 2], height: f64) {
    let corner = DVec2::from(half);
    pad(s, false, rectangle(-corner, corner), height);
    steel(s);
}

fn strip(s: &mut Session) {
    block(s, [STRIP[0], STRIP[1]], STRIP[2]);
}

fn punch(s: &mut Session) {
    block(s, [6.0, 6.0], 10.0);
}

fn post(s: &mut Session) {
    block(s, [6.0, 6.0], 10.0);
}

fn values(ws: &mut Workspace) -> FormValues {
    match solution_of(ws).values {
        Values::Form(v) => v,
        other => panic!("{other:?}"),
    }
}

/// A load of the case on the faces at `places`.
fn pick(ws: &mut Workspace, command: &str, places: &[(DVec3, DVec3)]) {
    assert!(ws.run(command));
    for (at, normal) in places {
        click_at(ws, *at, *normal);
    }
    ws.ok();
    accepted(ws);
}

/// The strip with its tools in a Forming study, all said but nothing computed.
fn bending() -> Workspace {
    let middle = GAP + 6.0;
    let (mut ws, _) = product_of(
        &[("Strip", strip), ("Punch", punch), ("Post", post)],
        &[
            "/work/parts/Strip.kpart",
            "/work/parts/Punch.kpart",
            "/work/parts/Post.kpart",
            "/work/parts/Post.kpart",
        ],
        &[
            DVec3::ZERO,
            // Above the strip: the case brings it down.
            DVec3::new(0.0, 0.0, 4.0),
            DVec3::new(-middle, 0.0, -10.0),
            DVec3::new(middle, 0.0, -10.0),
        ],
    );
    assert!(ws.run("new_analysis"));
    ws.ok();
    accepted(&ws);
    assert!(ws.disabled_reason("ana_forming_die").is_some());
    assert!(begin_study(&mut ws, "ana_case_forming"));
    ws.set_field("f_ana_forming_stroke", FieldValue::Length(STROKE));
    ws.set_field("f_ana_forming_size", FieldValue::Length(2.0));
    ws.set_field("f_ana_forming_limit", FieldValue::Number(0.2));
    let shapes = FieldValue::Integer {
        value: 3,
        min: 1,
        max: 100,
    };
    ws.set_field("f_ana_forming_shapes", shapes);
    ws.ok();
    accepted(&ws);
    assert!(matches!(ws.analysis_status(), Some(Status::Incomplete(_))));

    let up = DVec3::Z;
    pick(&mut ws, "ana_forming_blank", &[(STRIP[2] * up, up)]);
    pick(&mut ws, "ana_forming_punch", &[(4.0 * up, -up)]);
    let posts = [-1.0, 1.0].map(|s| {
        [
            (DVec3::new(s * middle, 0.0, 0.0), up),
            (DVec3::new(s * GAP, 0.0, -5.0), -s * DVec3::X),
        ]
    });
    pick(&mut ws, "ana_forming_die", &posts.concat());
    ws
}

fn choose(ws: &mut Workspace, key: &'static str, selected: usize) {
    let fields = ws.dialog().unwrap();
    let own = fields.iter().find(|f| f.key == key);
    let Some(FieldValue::Choice { options, .. }) = own.map(|f| f.value.clone()) else {
        panic!("{key} is no choice");
    };
    ws.set_field(key, FieldValue::Choice { options, selected });
}

/// A line of typed points brakes the ends of the strip, another cuts them off.
#[test]
fn a_strip_is_held_by_beads_and_trimmed() {
    let mut ws = bending();
    let free = values(&mut ws);
    assert!(ws.run("ana_forming_bead"));
    choose(&mut ws, "f_ana_forming_line", 1);
    ws.set_field_text("f_ana_forming_points", "15 -4 0; 15 4 0");
    choose(&mut ws, "f_ana_bead_holds", 1);
    ws.set_field("f_ana_bead_hold", FieldValue::Number(20.0));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_forming_cut"));
    choose(&mut ws, "f_ana_forming_line", 1);
    ws.set_field_text("f_ana_forming_points", "-13 -9 0; 13 -9 0; 13 9 0; -13 9 0");
    ws.ok();
    accepted(&ws);
    let held = values(&mut ws);
    println!("{:?} {:?}", free.numbers, held.numbers);
    let of = |v: &FormValues, id: &str| v.numbers[id][0];
    assert!(of(&held, "punch_force") > of(&free, "punch_force"));
    assert!(of(&held, "sprung") > 0.0);
    assert_eq!(held.tables["depths"].len(), 5);
    let back = crate::doc::Document::read(&ws.document_text()).unwrap();
    assert_eq!(back.analysis(), ws.cx.doc.analysis());
}

#[test]
fn a_strip_is_bent_between_posts() {
    let mut ws = bending();
    let v = values(&mut ws);
    println!("{:?} {:?}", v.numbers, v.said);
    let of = |id: &str| v.numbers[id][0];
    // Bending hardly changes the thickness.
    assert!((0.9..=1.0).contains(&of("thinnest")), "{}", of("thinnest"));
    assert!(of("punch_force") > 0.0);
    assert!(of("sprung") > 0.0 && of("sprung") < STROKE);
    assert!(v.said.iter().any(|s| s.text.contains("there and back")));
    assert!(of("necking") < 1.0);
    // Flat, two on the way, at the bottom, and let go.
    let depths = &v.tables["depths"];
    assert_eq!(depths.len(), 5);
    let last = &depths[depths.len() - 1][0];
    assert!(matches!(last, FormCell::Text(t) if t == "let go"));
    let limits = &v.charts["limits"];
    assert_eq!(limits.len(), 2, "the limit and the sheet");
}

/// The outside of a cup of 20 by 10: laid flat it is the disc of the closed
/// form (docs/design/sheet-forming.md, "Tests") for the middle of its sheet.
#[test]
fn a_cup_is_laid_flat() {
    let (radius, height, thick) = (10.0, 10.0, 1.0);
    let mut ws = Workspace::empty();
    assert!(ws.run("new"));
    pad(&mut ws, false, circle(DVec2::ZERO, radius), height);
    steel(&mut ws);
    analyse(&mut ws);
    assert!(begin_study(&mut ws, "ana_case_blank"));
    ws.set_field("f_ana_blank_thickness", FieldValue::Length(thick));
    ws.set_field("f_ana_forming_size", FieldValue::Length(2.0));
    ws.set_field("f_ana_forming_limit", FieldValue::Number(0.2));
    ws.ok();
    accepted(&ws);
    assert!(ws.run("ana_formed_faces"));
    // All but the top: the bottom and the side.
    let (feature, top) = top_face(&ws);
    let count = ws.cx.build.shapes[0].solid.faces.len();
    for face in (0..count).filter(|f| *f != top) {
        ws.click_sub(feature, SubRef::Face(face), false);
    }
    ws.ok();
    accepted(&ws);
    let v = values(&mut ws);
    println!("{:?} {:?}", v.numbers, v.said);
    let own = radius - 0.5 * thick;
    let out = (1.0 + 1.5 * (height - 0.5 * thick) / own).powf(2.0 / 3.0);
    let area = PI * (out * own).powi(2);
    let of = |id: &str| v.numbers[id][0];
    assert!((of("area") / area - 1.0).abs() < 0.1, "{}", of("area"));
    // A round blank is as wide as long.
    let round = (4.0 * of("area") / PI).sqrt();
    assert!((of("length") / round - 1.0).abs() < 0.03);
    assert!((of("width") / round - 1.0).abs() < 0.03);
    assert!(v.tables["outline"].len() > 10);
}

/// With the tools corrected once: the sheet as they close on it, and that in the
/// drawn ones, are apart by what the study says.
#[test]
fn the_sheet_between_corrected_tools_goes_into_its_part() {
    let mut ws = bending();
    let ana = ws.active_document().unwrap();
    crate::fatigue_tests::edit(&mut ws);
    ws.set_field("f_ana_forming_correct", FieldValue::Bool(true));
    let once = FieldValue::Integer {
        value: 1,
        min: 1,
        max: 6,
    };
    ws.set_field("f_ana_forming_rounds", once);
    ws.ok();
    accepted(&ws);
    let moved = values(&mut ws).numbers["tools_moved"][0];
    let mut made = Vec::new();
    for times in [0.0, 1.0] {
        assert!(ws.activate_document(ana));
        assert!(ws.run("ana_against_warp"));
        let rows = ws.dialog().unwrap();
        assert!(rows.iter().all(|f| f.key != "f_ana_against_as"));
        ws.set_field("f_ana_against_times", FieldValue::Number(times));
        ws.ok();
        accepted(&ws);
        ws.sync_products();
        assert_eq!(ws.error, None);
        let mut open = ws.documents().into_iter();
        let strip = open.find(|d| d.name.contains("Strip")).unwrap().id;
        assert!(ws.activate_document(strip));
        let sheet = ws.cx.doc.state.features.iter().find_map(|f| match &f.kind {
            crate::doc::FeatureKind::Mesh(m) => Some(m.mesh.clone()),
            _ => None,
        });
        made.push(sheet.expect("the sheet between the tools"));
        // The study is about the part as it was.
        assert!(ws.run("undo"));
        ws.sync_products();
    }
    let deepest = made[1].vertices.iter().map(|p| p.z);
    let deepest = deepest.fold(f64::INFINITY, f64::min);
    assert!(made[1].is_closed() && deepest < -0.5 * STROKE, "{deepest}");
    let both = made[0].vertices.iter().zip(&made[1].vertices);
    let apart = both.map(|(a, b)| a.distance(*b)).fold(0.0, f64::max);
    assert!((apart - moved).abs() < 1e-9, "{apart} for {moved}");
}
