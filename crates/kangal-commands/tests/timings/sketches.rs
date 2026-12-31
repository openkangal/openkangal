// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long the tools of the Sketcher take in the sketches of whole parts:
//! those of the `.kpart` files in the folder `KANGAL_PARTS`, and a long profile
//! made here. Half a second is the most a step may take.

use crate::command::FieldValue;
use crate::constrain::Drag;
use crate::doc::{FeatureId, FeatureKind};
use crate::session::Session;
use crate::sketch::{ConstraintKind, Ref, SketchEntity};
use glam::DVec2;
use std::time::Instant;

const MOST: f64 = 500.0;

struct Times(Vec<(String, f64)>);

impl Times {
    fn of<T>(&mut self, what: &str, run: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let out = run();
        let ms = start.elapsed().as_secs_f64() * 1e3;
        println!("  {ms:9.1} ms  {what}");
        self.0.push((what.to_owned(), ms));
        out
    }
}

/// Goes through the tools in the open sketch `id`.
fn measure(s: &mut Session, id: FeatureId, times: &mut Times) {
    times.of("open the sketch", || s.activate(id));
    if s.cx.active_sketch != Some(id) {
        println!("  not opened: {:?} {:?}", s.error, s.notice);
        return;
    }
    let sketch = s.cx.doc.sketch(id).expect("a sketch").clone();
    println!(
        "  {} elements, {} constraints",
        sketch.elements.len(),
        sketch.constraints.len()
    );
    let grab = sketch.elements.iter().find_map(|e| match e.curve {
        SketchEntity::Line { b, .. } if !sketch.is_linked(e.id) => Some((Ref::end(e.id), b)),
        SketchEntity::Circle { center, .. } if !sketch.is_linked(e.id) => {
            Some((Ref::center(e.id), center))
        }
        _ => None,
    });
    if let Some((point, at)) = grab {
        s.click_empty();
        s.drag_start();
        times.of("one step of a drag", || {
            s.drag(&[Drag {
                point,
                to: at + DVec2::new(0.3, 0.2),
            }]);
        });
        times.of("end of the drag", || s.drag_end());
        s.run("undo");
    }
    let sized = |k: &ConstraintKind| {
        matches!(
            k,
            ConstraintKind::Length { .. } | ConstraintKind::Radius { .. }
        )
    };
    let dimension = sketch.constraints.iter().find(|c| sized(&c.kind));
    if let Some((c, value)) = dimension.and_then(|c| Some((c.id, c.kind.value()?))) {
        s.edit_constraint(c);
        s.set_field("f_value", FieldValue::Length(value * 1.01));
        times.of("OK of a dimension", || s.ok());
        s.cancel();
        s.run("undo");
    }
    let elements: Vec<_> = sketch.elements.iter().map(|e| e.id).collect();
    let select = |s: &mut Session| {
        s.click_empty();
        for e in &elements {
            s.click_element(*e, true);
        }
    };
    times.of("select everything", || select(s));
    for command in [
        "auto_constraint",
        "edit_multi_constraint",
        "sketch_pattern",
        "translate",
        "mirror",
        "offset",
    ] {
        select(s);
        times.of(&format!("window of {command}"), || s.run(command));
        s.cancel();
    }
    s.click_empty();
    times.of("sketch analysis", || s.run("sketch_analysis"));
    s.cancel();
    times.of("leave the sketch", || s.run("exit_sketch"));
}

/// A comb of `teeth` teeth, constrained and dimensioned.
fn comb(teeth: usize) -> (Session, FeatureId) {
    let mut s = Session::new();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("in the Sketcher");
    let mut at = vec![DVec2::ZERO];
    for i in 0..teeth {
        let x = 4.0 * i as f64;
        for (dx, y) in [(0.0, 10.0), (2.0, 10.0), (2.0, 5.0), (4.0, 5.0)] {
            at.push(DVec2::new(x + dx, y));
        }
    }
    at.push(DVec2::new(4.0 * teeth as f64, 0.0));
    let sketch = s.cx.doc.sketch_mut(id).expect("the sketch");
    let lines: Vec<_> = (0..at.len())
        .map(|i| {
            let (a, b) = (at[i], at[(i + 1) % at.len()]);
            sketch.add(SketchEntity::Line { a, b })
        })
        .collect();
    for (i, line) in lines.iter().enumerate() {
        let next = lines[(i + 1) % lines.len()];
        sketch.constrain(ConstraintKind::Coincident {
            a: Ref::end(*line),
            b: Ref::start(next),
        });
        let (a, b) = (at[i], at[(i + 1) % at.len()]);
        let line = Ref::curve(*line);
        sketch.constrain(if a.x == b.x {
            ConstraintKind::Vertical { line }
        } else {
            ConstraintKind::Horizontal { line }
        });
        // The last two sides follow from the others.
        if i + 2 < lines.len() {
            let value = a.distance(b);
            sketch.constrain(ConstraintKind::Length { line, value });
        }
    }
    s.refresh();
    s.run("exit_sketch");
    (s, id)
}

#[test]
#[ignore = "measures; run in release"]
fn the_sketch_speed_of_whole_parts() {
    let mut times = Times(Vec::new());
    for teeth in [10, 40] {
        println!("comb of {teeth} teeth");
        let (mut s, id) = comb(teeth);
        measure(&mut s, id, &mut times);
    }
    let folder = std::env::var("KANGAL_PARTS").unwrap_or_default();
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    for path in files.map(|f| f.path()) {
        if path.extension().is_none_or(|e| e != "kpart") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let mut s = Session::new();
        println!("{}", path.display());
        if !times.of("open the file", || s.opened(&text, None)) {
            continue;
        }
        let sketches = s.cx.doc.state.features.iter();
        let sized = sketches.filter_map(|f| match &f.kind {
            FeatureKind::Sketch(sk) => Some((sk.elements.len(), f.id)),
            _ => None,
        });
        if let Some((_, id)) = sized.max() {
            measure(&mut s, id, &mut times);
        }
    }
    let slow: Vec<_> = times.0.iter().filter(|(_, ms)| *ms > MOST).collect();
    println!("above {MOST} ms: {slow:#?}");
}
