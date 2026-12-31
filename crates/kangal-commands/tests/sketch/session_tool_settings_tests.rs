// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings window of a running tool: the mode row of a family, switched
//! and cycled while the tool runs and remembered per user, and Profile's
//! segment row.

use crate::command::FieldValue;
use crate::ribbon::RibbonPins;
use crate::session::{Session, MODE_ROW};
use crate::sketch::SketchEntity;
use crate::workbench::family;
use glam::DVec2;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn sketcher() -> Session {
    let mut s = Session::new();
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.cx.active_sketch.is_some());
    s
}

fn curves(s: &Session) -> Vec<SketchEntity> {
    s.cx.doc
        .sketch(s.cx.active_sketch.unwrap())
        .unwrap()
        .elements
        .iter()
        .map(|e| e.curve.clone())
        .collect()
}

/// The options and the selected index of row `key` of the settings window.
fn choice(s: &Session, key: &str) -> Option<(&'static [&'static str], usize)> {
    match s.tool_settings()?.field(key)?.value {
        FieldValue::Choice { options, selected } => Some((options, selected)),
        _ => None,
    }
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    let (options, _) = choice(s, key).expect("the row exists");
    s.set_field(key, FieldValue::Choice { options, selected });
}

#[test]
fn rows_in_more_are_found_like_shown_rows() {
    use crate::command::{Field, ToolSettings};
    let settings = ToolSettings {
        rows: vec![Field {
            key: "a",
            value: FieldValue::Bool(true),
        }],
        more: vec![Field {
            key: "b",
            value: FieldValue::Number(3.0),
        }],
    };
    assert!(!settings.is_empty());
    assert_eq!(settings.field("b").unwrap().value, FieldValue::Number(3.0));
    assert!(settings.field("c").is_none());
    assert!(ToolSettings::default().is_empty());
}

#[test]
fn circle_rectangle_and_arc_show_their_family_as_the_mode_row() {
    let mut s = sketcher();
    for (id, fam) in [
        ("circle", "fam_circle"),
        ("circle_3pt", "fam_circle"),
        ("rectangle_oriented", "fam_rectangle"),
        ("arc_3pt", "fam_arc"),
    ] {
        assert!(s.run(id));
        let settings = s.tool_settings().expect("a settings window");
        assert_eq!(settings.rows[0].key, MODE_ROW, "the mode row comes first");
        let commands = family(fam).unwrap().commands;
        let (options, selected) = choice(&s, MODE_ROW).unwrap();
        assert_eq!(options, commands);
        assert_eq!(options[selected], id);
        assert!(settings.more.is_empty());
    }
    // A tool without settings, no tool, a command with a dialog: no window.
    s.run("circle_tritangent");
    assert!(s.tool_settings().is_none());
    s.cancel();
    assert!(s.tool_settings().is_none());
    s.run("exit_sketch");
    s.run("pad");
    assert!(s.dialog().is_some());
    assert!(s.tool_settings().is_none());
}

#[test]
fn switching_the_mode_keeps_the_tool_running_and_the_drawing() {
    let mut s = sketcher();
    s.run("rectangle");
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(40.0, 20.0), 0.0);
    assert_eq!(curves(&s).len(), 4);
    // Double-click on the button: Circle repeats until Esc.
    assert!(s.run_sticky("circle"));
    s.point(v(60.0, 0.0), 0.0);
    // Switch to Three Point Circle in the middle of the circle.
    choose(&mut s, MODE_ROW, 1);
    assert_eq!(s.active_id(), Some("circle_3pt"), "the tool goes on");
    assert_eq!(s.sticky(), Some("circle_3pt"), "and keeps repeating");
    assert_eq!(curves(&s).len(), 4, "the drawing is kept");
    s.point(v(60.0, 0.0), 0.0);
    s.point(v(70.0, 10.0), 0.0);
    s.point(v(80.0, 0.0), 0.0);
    let made = curves(&s);
    assert_eq!(made.len(), 5);
    match made[4].clone() {
        SketchEntity::Circle { center, radius } => {
            assert!(center.distance(v(70.0, 0.0)) < 1e-9, "{center:?}");
            assert!((radius - 10.0).abs() < 1e-9);
        }
        other => panic!("not a circle: {other:?}"),
    }
    assert_eq!(s.active_id(), Some("circle_3pt"), "sticky: again");
    // The family button shows the mode used last.
    let circles = family("fam_circle").unwrap();
    assert_eq!(s.ribbon.current(circles), "circle_3pt");
    // Not a mode of the running tool: refused, nothing changes.
    assert!(!s.switch_mode("rectangle"));
    assert_eq!(s.active_id(), Some("circle_3pt"));
    s.cancel();
    assert!(!s.switch_mode("circle"));
    assert_eq!(s.active_id(), None);
}

#[test]
fn the_cycle_key_moves_through_the_modes_and_the_last_is_remembered() {
    let mut s = sketcher();
    s.run("arc");
    let arcs = family("fam_arc").unwrap();
    let mut seen = vec![s.active_id().unwrap()];
    for _ in 0..3 {
        assert!(s.cycle_mode());
        seen.push(s.active_id().unwrap());
    }
    assert_eq!(seen, ["arc", "arc_3pt", "arc_3pt_limits", "arc"]);
    assert!(s.cycle_mode());
    assert_eq!(s.ribbon.current(arcs), "arc_3pt");
    // Kept per user: the stored preference brings it back after a restart.
    let stored = s.ribbon.to_json();
    let mut t = sketcher();
    t.ribbon = RibbonPins::from_json(&stored);
    assert_eq!(t.ribbon.current(arcs), "arc_3pt");
    // No tool, or a tool without settings: the key does nothing.
    s.cancel();
    assert!(!s.cycle_mode());
    s.run("line");
    assert!(!s.cycle_mode());
    assert_eq!(s.active_id(), Some("line"));
}

#[test]
fn profile_segments_are_the_type_row_of_its_settings_window() {
    let mut s = sketcher();
    s.run("profile");
    let settings = s.tool_settings().unwrap();
    assert_eq!(settings.rows.len(), 1);
    let (options, selected) = choice(&s, "profile_segment").unwrap();
    assert_eq!(
        options,
        ["profile_line", "profile_tangent_arc", "profile_arc_3pt"]
    );
    assert_eq!(selected, 0);
    s.point(v(0.0, 0.0), 0.0);
    s.point(v(30.0, 0.0), 0.0);
    // Through the window: a tangent arc next; Profile goes on.
    choose(&mut s, "profile_segment", 1);
    assert_eq!(s.active_id(), Some("profile"));
    assert_eq!(s.checked("profile_tangent_arc"), Some(true));
    s.point(v(30.0, 20.0), 0.0);
    assert!(matches!(curves(&s)[1], SketchEntity::Arc { .. }));
    assert_eq!(choice(&s, "profile_segment").unwrap().1, 0, "Line again");
    // The cycle key and the option commands use the same row.
    assert!(s.cycle_mode());
    assert_eq!(s.checked("profile_tangent_arc"), Some(true));
    assert!(s.run("profile_arc_3pt"));
    assert_eq!(choice(&s, "profile_segment").unwrap().1, 2);
    assert_eq!(s.active_id(), Some("profile"));
    s.cancel();
    assert!(!s.enabled("profile_line"), "only while Profile runs");
}
