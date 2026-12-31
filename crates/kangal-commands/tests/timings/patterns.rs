// SPDX-License-Identifier: AGPL-3.0-or-later
//! Patterned parts: builds and edits of the parametric plate, the flange, the
//! housing and two stress variants of them (the plate as a panel with 10 x 10
//! holes, the flange with 60 bolt holes), printed as a table.

use crate::complex::*;
use crate::parts::*;
use kangal_core::doc::FeatureId;
use kangal_core::session::Session;
use std::time::Instant;

/// One measured step: what, seconds, features the update ran.
struct Row(String, f64, u64);

struct Table(Vec<Row>);

impl Table {
    fn time<T>(&mut self, s: &mut Session, what: &str, f: impl FnOnce(&mut Session) -> T) -> T {
        let runs = s.update_runs();
        let t = Instant::now();
        let r = f(s);
        let dt = t.elapsed().as_secs_f64();
        let runs = s.update_runs() - runs;
        eprintln!("[time] {what}: {dt:.3} s, {runs} features run");
        self.0.push(Row(what.into(), dt, runs));
        r
    }

    fn print(&self) {
        eprintln!("| step | s | features run |");
        eprintln!("|---|---|---|");
        for Row(what, dt, runs) in &self.0 {
            eprintln!("| {what} | {dt:.3} | {runs} |");
        }
    }
}

fn set_param(s: &mut Session, name: &str, text: &str) {
    let r = s.resolve_param(name).expect("the parameter");
    s.set_parameter(&r, text)
        .unwrap_or_else(|e| panic!("{name} = {text}: {e:?}"));
    assert!(s.cx.build.errors.is_empty(), "{name} = {text}");
}

/// Edits one row of a feature through its dialog.
fn edit(s: &mut Session, f: FeatureId, set: impl FnOnce(&mut Session)) {
    s.click_empty();
    s.activate(f);
    set(s);
    ok(s, "edit");
    assert!(s.cx.build.errors.is_empty());
}

fn undo_redo(s: &mut Session, steps: usize) {
    for _ in 0..steps {
        assert!(s.run("undo"));
    }
    for _ in 0..steps {
        assert!(s.run("redo"));
    }
}

/// The parametric plate as a perforated panel: 210 x 210, holes in 10 x 10
/// (N = 10, the second direction 10 instances spaced (H - 2 M) / 9).
fn panel(s: &mut Session) -> Plate {
    let p = plate(s);
    set_param(s, "W", "210");
    set_param(s, "H", "210");
    set_param(s, "N", "10");
    s.click_empty();
    s.activate(p.pattern);
    integer(s, "f_pat_instances2", 10);
    formula_row(s, "f_pat_spacing2", "(H - 2 * M) / 9");
    ok(s, "panel pattern");
    assert!(s.cx.build.errors.is_empty());
    p
}

/// The flange with 60 bolt holes d 3 about the hub.
fn flange60(s: &mut Session) -> Flange {
    let f = flange(s);
    edit(s, f.hole, |s| length(s, "f_hole_diameter", 3.0));
    edit(s, f.pattern, |s| integer(s, "f_cp_instances", 60));
    f
}

#[test]
#[ignore = "timing harness: run with --ignored --nocapture"]
fn pattern_timings_parts() {
    let mut t = Table(Vec::new());

    let mut s = Session::new();
    let p = t.time(&mut s, "plate build", plate);
    for (name, value, back) in [
        ("W", "200", "120"),
        ("H", "100", "80"),
        ("T", "16", "10"),
        ("D", "12", "8"),
        ("N", "6", "4"),
        ("M", "12", "10"),
    ] {
        t.time(&mut s, &format!("plate {name} = {value}"), |s| {
            set_param(s, name, value)
        });
        t.time(&mut s, &format!("plate {name} = {back}"), |s| {
            set_param(s, name, back)
        });
    }
    t.time(&mut s, "plate undo + redo of 12 changes", |s| {
        undo_redo(s, 12)
    });
    let _ = p;

    let mut s = Session::new();
    let f = t.time(&mut s, "flange build", flange);
    t.time(&mut s, "flange pattern count 6 -> 8", |s| {
        edit(s, f.pattern, |s| integer(s, "f_cp_instances", 8))
    });
    t.time(&mut s, "flange hole d 9 -> 10", |s| {
        edit(s, f.hole, |s| length(s, "f_hole_diameter", 10.0))
    });
    t.time(&mut s, "flange undo + redo of 2", |s| undo_redo(s, 2));

    let mut s = Session::new();
    let h = t.time(&mut s, "housing build", housing);
    t.time(&mut s, "housing boss spacing 80 -> 78", |s| {
        edit(s, h.boss_pattern, |s| length(s, "f_pat_spacing1", 78.0))
    });
    t.time(&mut s, "housing hole d 3 -> 3.5", |s| {
        edit(s, h.hole, |s| length(s, "f_hole_diameter", 3.5))
    });
    t.time(&mut s, "housing undo + redo of 2", |s| undo_redo(s, 2));

    t.print();
}

#[test]
#[ignore = "timing harness: run with --ignored --nocapture"]
fn pattern_timings_stress() {
    let mut t = Table(Vec::new());

    let mut s = Session::new();
    t.time(&mut s, "panel 10 x 10 build", panel);
    t.time(&mut s, "panel D = 9", |s| set_param(s, "D", "9"));
    t.time(&mut s, "panel N = 9", |s| set_param(s, "N", "9"));
    t.time(&mut s, "panel undo + redo of 2", |s| undo_redo(s, 2));

    let mut s = Session::new();
    let f = t.time(&mut s, "flange 60 build", flange60);
    t.time(&mut s, "flange 60 hole d 3 -> 3.5", |s| {
        edit(s, f.hole, |s| length(s, "f_hole_diameter", 3.5))
    });
    t.time(&mut s, "flange 60 count 60 -> 48", |s| {
        edit(s, f.pattern, |s| integer(s, "f_cp_instances", 48))
    });

    t.print();
}
