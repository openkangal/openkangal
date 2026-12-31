// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of the view beyond the basic ones: styles, camera, named
//! views, settings, the live section (docs/design/view-display.md). None of
//! them may change the part.

use crate::command::{FieldValue, ViewMode, ViewRequest};
use crate::common::products::top_face;
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use crate::view_settings::{CameraState, Faces, Layout, Lights, ViewSettings};
use glam::{DQuat, DVec2, DVec3};

/// A hollow housing: 80 x 50 x 30, wall 2, open at the top, with a bore of
/// radius 6 through its floor.
fn housing() -> Session {
    let mut s = Session::new();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let p = [(0.0, 0.0), (80.0, 0.0), (80.0, 50.0), (0.0, 50.0)].map(|(x, y)| DVec2::new(x, y));
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    sk.add(SketchEntity::Circle {
        center: DVec2::new(20.0, 25.0),
        radius: 6.0,
    });
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(30.0));
    s.ok();
    let (f, top) = top_face(&s);
    assert!(s.run("shell"));
    s.set_field("f_shell_inside", FieldValue::Length(2.0));
    s.click_sub(f, SubRef::Face(top), false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.click_empty();
    s.cx.view_requests.clear();
    s
}

fn camera() -> CameraState {
    CameraState {
        target: DVec3::new(40.0, 25.0, 15.0),
        rot: DQuat::from_rotation_x(-0.6),
        height: 150.0,
        perspective: false,
    }
}

#[test]
fn new_styles_are_choices_of_the_view_mode() {
    let mut s = housing();
    let state = s.cx.doc.state.clone();
    s.run("measure_between");
    for (id, mode) in [
        ("view_shading_sharp", ViewMode::ShadingSharpEdges),
        ("view_hidden_removed", ViewMode::HiddenLinesRemoved),
        ("view_material_edges", ViewMode::MaterialWithEdges),
        ("view_custom", ViewMode::Custom),
    ] {
        assert!(s.run(id));
        assert_eq!(s.cx.display.mode, mode);
        assert_eq!(s.checked(id), Some(true));
        assert_eq!(s.checked("view_shading_edges"), Some(false));
        assert_eq!(
            s.active_id(),
            Some("measure_between"),
            "the command goes on"
        );
    }
    s.run("view_hidden_removed");
    assert_eq!(s.cx.render_style().faces, Faces::Hiding);
    assert_eq!(s.cx.doc.state, state, "not part of the document");
}

#[test]
fn the_custom_style_dialog_shows_and_takes_back() {
    let mut s = housing();
    assert!(s.run("view_custom_style"));
    assert_eq!(s.cx.display.mode, ViewMode::Custom, "what is made is shown");
    s.set_field(
        "v_isos",
        FieldValue::Integer {
            value: 3,
            min: 0,
            max: 20,
        },
    );
    assert_eq!(s.cx.view.custom.isos, 3, "at once");
    s.cancel();
    assert_eq!(s.cx.view.custom.isos, 0);
    assert_eq!(s.cx.display.mode, ViewMode::ShadingWithEdges);
    // OK keeps it, for the front end to store.
    s.run("view_custom_style");
    s.set_field("v_smooth_edges", FieldValue::Bool(false));
    assert_eq!(s.take_options_change(), None, "not before OK");
    s.ok();
    let stored = s.take_options_change().expect("a change to store");
    assert!(!ViewSettings::of(&stored).custom.smooth_edges);
    assert_eq!(s.take_options_change(), None, "once");
    // The Options window has the same value.
    s.run("options");
    let row = s.dialog_row("v_smooth_edges").expect("a row");
    assert_eq!(row.value, FieldValue::Bool(false));
    s.set_field("v_smooth_edges", FieldValue::Bool(true));
    s.set_field("v_ground", FieldValue::Bool(true));
    s.ok();
    assert!(s.cx.view.custom.smooth_edges && s.cx.view.ground);
    // A command that switches it changes the option.
    s.run("view_ground");
    let stored = s.take_options_change().expect("a change to store");
    assert!(!ViewSettings::of(&stored).ground);
}

#[test]
fn turning_and_zooming_ask_the_view() {
    let mut s = housing();
    let state = s.cx.doc.state.clone();
    let mut ask = |id: &str| -> ViewRequest {
        s.cx.view_requests.clear();
        assert!(s.run(id), "{id}");
        assert_eq!(s.cx.view_requests.len(), 1, "{id}");
        s.cx.view_requests[0]
    };
    assert_eq!(ask("view_previous"), ViewRequest::Previous);
    assert_eq!(ask("view_next"), ViewRequest::Next);
    let step = 15f64.to_radians();
    assert_eq!(
        ask("view_turn_right"),
        ViewRequest::TurnView {
            axis: DVec3::Y,
            angle: step
        }
    );
    assert!(matches!(ask("view_zoom_in"), ViewRequest::Zoom(k) if k > 1.0));
    assert!(matches!(ask("view_zoom_out"), ViewRequest::Zoom(k) if k < 1.0));
    for id in [
        "view_turn_left",
        "view_turn_up",
        "view_turn_down",
        "view_roll_left",
        "view_roll_right",
        "view_reverse",
    ] {
        assert!(matches!(ask(id), ViewRequest::TurnView { .. }), "{id}");
    }
    assert_eq!(s.cx.doc.state, state);
}

#[test]
fn look_at_takes_the_clicked_point() {
    let mut s = housing();
    let (f, top) = top_face(&s);
    assert!(s.run("view_look_at"));
    s.cx.view_requests.clear();
    let at = DVec3::new(1.0, 20.0, 30.0);
    s.click_sub_at(f, SubRef::Face(top), at, false);
    assert_eq!(s.cx.view_requests, vec![ViewRequest::LookAt(at)]);
    assert_eq!(s.active_id(), None);
}

#[test]
fn turn_about_axis_turns_as_often_as_asked() {
    let mut s = housing();
    let bore = s.cx.build.shapes[0]
        .solid
        .faces
        .iter()
        .position(|f| f.plane().is_none())
        .expect("the bore");
    let f = s.cx.build.shapes[0].feature;
    assert!(s.run("view_turn_about"));
    s.click_sub(f, SubRef::Face(bore), false);
    s.set_field("vt_angle", FieldValue::Angle(0.5));
    s.cx.view_requests.clear();
    s.press("vt_on");
    s.press("vt_on");
    s.press("vt_back");
    let angles: Vec<f64> = (s.cx.view_requests.iter())
        .map(|r| match *r {
            ViewRequest::TurnAbout {
                origin,
                axis,
                angle,
            } => {
                assert!((axis.z.abs() - 1.0).abs() < 1e-12, "along the bore");
                assert!((origin.truncate() - DVec2::new(20.0, 25.0)).length() < 1e-9);
                angle
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(angles, vec![0.5, 0.5, -0.5]);
    assert_eq!(s.active_id(), Some("view_turn_about"));
}

#[test]
fn named_views_are_kept_with_the_part() {
    let mut s = housing();
    s.cx.camera = Some(camera());
    // One with a section, one without.
    s.run("view_section");
    s.set_field("sec_offset", FieldValue::Length(-20.0));
    s.ok();
    assert!(s.run("view_named"));
    s.press("nv_add");
    s.run("view_section_on");
    s.set_field_text("nv_name", "Outside");
    s.press("nv_add");
    let names = |s: &Session| -> Vec<String> {
        (s.cx.doc.state.views.iter())
            .map(|v| v.name.clone())
            .collect()
    };
    assert_eq!(names(&s), ["View.1", "Outside"]);
    // A click on the first row takes that view, its section with it.
    s.cx.view_requests.clear();
    s.set_field(
        "nv_list",
        FieldValue::List {
            rows: 2,
            selected: Some(0),
        },
    );
    assert!(matches!(s.cx.view_requests[..], [ViewRequest::Camera(c)] if c.height == 150.0));
    assert!(s.cx.view.section.cuts());
    s.set_field_text("nv_name", "Bore, cut");
    assert_eq!(names(&s), ["Bore, cut", "Outside"]);
    s.press("nv_delete");
    assert_eq!(names(&s), ["Outside"]);
    s.ok();
    s.run("undo");
    assert_eq!(names(&s), ["Bore, cut", "Outside"], "a step of its own");
}

#[test]
fn view_toggles_are_checked() {
    let mut s = housing();
    let state = s.cx.doc.state.clone();
    for id in [
        "view_magnifier",
        "view_ground",
        "view_depth_effect",
        "view_frame_time",
        "view_full_screen",
        "view_section_on",
        "view_fly",
    ] {
        assert_eq!(s.checked(id), Some(false), "{id}");
        assert!(s.run(id));
        assert_eq!(s.checked(id), Some(true), "{id}");
        assert!(s.run(id));
        assert_eq!(s.checked(id), Some(false), "{id}");
    }
    assert_eq!(s.checked("view_layout_one"), Some(true));
    s.run("view_layout_four");
    assert_eq!(s.cx.view.layout, Layout::Four);
    assert_eq!(s.checked("view_layout_one"), Some(false));
    assert_eq!(s.cx.doc.state, state);
}

#[test]
fn smoothness_is_one_choice_of_four() {
    let steps = [
        "view_smooth_fast",
        "view_smooth_automatic",
        "view_smooth_fine",
        "view_smooth_finest",
    ];
    let mut s = housing();
    let state = s.cx.doc.state.clone();
    let on = |s: &Session| -> Vec<&str> {
        let on = |id: &&str| s.checked(id) == Some(true);
        steps.into_iter().filter(on).collect()
    };
    assert_eq!(on(&s), ["view_smooth_automatic"], "smooth by itself");
    for id in steps {
        assert!(s.run(id));
        assert_eq!(on(&s), [id]);
    }
    // The page shows the same choice, and the numbers only where they count.
    s.run("view_accuracy");
    assert!(!s.field_enabled("v_facets") && !s.field_enabled("v_sag"));
    let choice = |selected| FieldValue::Choice {
        options: &[],
        selected,
    };
    s.set_field("v_accuracy", choice(5));
    assert!(s.field_enabled("v_sag"));
    assert!(on(&s).is_empty(), "a number is none of the steps");
    s.cancel();
    assert_eq!(on(&s), ["view_smooth_finest"]);
    assert_eq!(s.cx.doc.state, state, "nothing of the part changed");
}

#[test]
fn settings_are_kept_and_reset() {
    let mut s = housing();
    assert!(s.run("view_lighting"));
    assert!(!s.field_enabled("v_depth_strength"), "nothing fades yet");
    s.set_field("v_depth", FieldValue::Bool(true));
    assert!(s.field_enabled("v_depth_strength"));
    s.set_field(
        "v_lights",
        FieldValue::Choice {
            options: &[],
            selected: 2,
        },
    );
    assert_eq!(s.cx.view.lights, Lights::Two);
    s.press("v_reset");
    assert_eq!(s.cx.view, ViewSettings::default());
    s.set_field("v_ground", FieldValue::Bool(true));
    s.ok();
    assert!(s.cx.view.ground);
    // Cancel of another page leaves this one's values.
    for id in ["view_appearance", "view_camera", "view_accuracy"] {
        assert!(s.run(id), "{id}");
        s.cancel();
        assert!(s.cx.view.ground, "{id}");
    }
}

#[test]
fn a_section_cuts_and_stays_for_the_next_command() {
    let mut s = housing();
    let state = s.cx.doc.state.clone();
    assert!(s.run("view_section"));
    let cut = s.cx.view.section.cuts[0];
    assert_eq!(cut.at(), DVec3::new(40.0, 25.0, 15.0), "through the middle");
    // Dragged live, then recorded as one drag.
    s.drag_live(0, DVec3::new(5.0, 0.0, 0.0));
    assert_eq!(s.cx.view.section.cuts[0].offset, 5.0);
    s.drag_live(0, DVec3::new(-5.0, 0.0, 0.0));
    s.drag_handle(0, DVec3::new(8.0, 3.0, 0.0));
    assert_eq!(s.cx.view.section.cuts[0].offset, 8.0);
    // Cancel puts back that there was none.
    s.cancel();
    assert!(!s.cx.view.section.cuts());
    // Measuring inside: the section stays when Measure starts.
    s.run("view_section");
    s.set_field(
        "sec_place",
        FieldValue::Choice {
            options: &[],
            selected: 1,
        },
    );
    assert!(s.run("measure_between"));
    assert!(s.cx.view.section.cuts());
    assert_eq!(s.cx.view.section.cuts[0].normal, DVec3::Y);
    s.cancel();
    // Section again goes on with the planes as they are.
    s.run("view_section");
    s.set_field("sec_cut_2", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.cx.view.section.active().count(), 2);
    s.run("view_section_on");
    assert!(!s.cx.view.section.cuts());
    assert_eq!(s.cx.doc.state, state, "only the picture is cut");
}

/// View > Theme and Background: both rows in one group, and one store of the theme behind it, the menu and the Customize window.
#[test]
fn the_background_and_the_theme_are_chosen_in_one_place() {
    use crate::interface::theme::Theme;
    let mut s = Session::new();
    let choose = |s: &mut Session, key: &str, at: usize| {
        let row = s.dialog_row(key).unwrap_or_else(|| panic!("no row {key}"));
        let FieldValue::Choice { options, .. } = row.value else {
            panic!("{key} is a list");
        };
        s.set_field(
            key,
            FieldValue::Choice {
                options,
                selected: at,
            },
        );
    };
    let chosen = |s: &Session| match s.dialog_row("o_theme").unwrap().value {
        FieldValue::Choice { selected, .. } => selected,
        other => panic!("{other:?}"),
    };
    assert!(s.run("view_background"));
    assert_eq!(s.active_id(), Some("view_background"));
    assert_eq!(chosen(&s), 0, "same as the background");
    let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    let at = keys.iter().position(|k| *k == "og_background").unwrap();
    assert_eq!(keys[at + 1..at + 3], ["o_theme", "o_background"]);
    choose(&mut s, "o_background", 1);
    assert_eq!(s.theme(), Theme::Dark, "not before OK");
    s.ok();
    assert_eq!(s.theme(), Theme::Light);
    assert!(s.run("view_background"));
    choose(&mut s, "o_theme", 1);
    s.ok();
    assert_eq!(s.theme(), Theme::Dark);
    assert_eq!(s.interface().choice("theme"), "dark");
    assert!(!s.options().to_json().contains("theme"), "stored once");
    // What the menu and Customize set is what the page shows.
    assert!(s.run("theme_high_contrast"));
    assert!(s.run("view_background"));
    assert_eq!(chosen(&s), 3);
    s.cancel();
    assert_eq!(s.theme(), Theme::HighContrast);
    // Found by the words people look for.
    for (word, id) in [
        ("theme", "theme_background"),
        ("dark", "theme_dark"),
        ("light", "theme_light"),
        ("background", "view_background"),
    ] {
        let hits = crate::tool_search::search(&s, word);
        assert!(hits.iter().any(|h| h.id == id), "{word}: {hits:?}");
    }
}
