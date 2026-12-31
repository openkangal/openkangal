// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is written out of a bundle: the table of its wires and the bundle laid
//! flat in true size.

use super::{CableBundle, Worked};
use kangal_cable::{lay_round, FlatRun, Net, NotFlat, Run};
use std::fmt::Write;

/// White round the drawing, mm.
const EDGE: f64 = 20.0;

/// The wires with their ways and lengths, parted by commas.
pub fn lengths(data: &CableBundle, worked: &Worked) -> String {
    let mut out = String::from("Wire,From,To,Group,Diameter mm,Way,Length mm,Cut to mm\n");
    for (w, found) in data.wires.iter().zip(&worked.wires) {
        let words = [&w.name, &w.from, &w.to, &w.group].map(|t| quoted(t));
        let _ = write!(out, "{},{}", words.join(","), w.diameter);
        let _ = match &found.way {
            Some(way) => writeln!(
                out,
                ",{},{:.1},{:.1}",
                quoted(&way_words(data, w.from.as_str(), &way.runs)),
                way.length,
                found.cut
            ),
            None => writeln!(out, ",no way,,"),
        };
    }
    out.push_str("\nRun,Diameter mm,Length mm,Least radius mm,Wires,Turns of tape,Tape mm\n");
    for run in &worked.runs {
        let radius = match run.least.0 {
            r if r < 1e6 => format!("{r:.1}"),
            _ => "straight".into(),
        };
        let tape = run.tape.map_or_else(
            || ",".to_owned(),
            |[turns, length]| format!("{turns:.1},{length:.0}"),
        );
        let _ = writeln!(
            out,
            "{},{:.2},{:.1},{radius},{},{tape}",
            quoted(&run.name),
            run.diameter,
            run.length,
            run.wires.len()
        );
    }
    out
}

/// The points a way passes: `A, C, D`.
fn way_words(data: &CableBundle, from: &str, runs: &[usize]) -> String {
    let mut at = from;
    let mut names = vec![at];
    for r in runs {
        let run = &data.runs[*r];
        at = if run.from == at { &run.to } else { &run.from };
        names.push(at);
    }
    names.join(" ")
}

fn quoted(text: &str) -> String {
    match text.contains([',', '"', '\n']) {
        true => format!("\"{}\"", text.replace('"', "\"\"")),
        false => text.to_owned(),
    }
}

/// The bundle laid flat from the point `root`, as a picture whose units are
/// millimetres. On failure the key of the reason.
pub fn flat(data: &CableBundle, worked: &Worked, root: usize) -> Result<String, &'static str> {
    // Points without a run are left out.
    let used: Vec<usize> = (0..worked.points.len())
        .filter(|p| !worked.points[*p].1.is_empty())
        .collect();
    let number = |p: usize| used.iter().position(|u| *u == p);
    let run = |r: &Run| {
        let [a, b] = r.ends;
        Some(Run {
            ends: [number(a)?, number(b)?],
            ..r.clone()
        })
    };
    let net = Net {
        nodes: used.len(),
        runs: worked.net.runs.iter().filter_map(run).collect(),
    };
    if used.is_empty() {
        return Err("err_cable_no_run");
    }
    let root = number(root).unwrap_or(0);
    let laid = lay_round(&net, root, data.board_radius).map_err(|e| match e {
        NotFlat::Loop => "err_cable_flat_loop",
        NotFlat::Parted => "err_cable_flat_parted",
        NotFlat::Short(_) => "err_cable_flat_short",
        NotFlat::Crossed => "err_cable_flat_crossed",
    })?;
    let drawn: Vec<[f64; 2]> = laid.runs.iter().flat_map(FlatRun::points).collect();
    let bound = |k: usize, pick: fn(f64, f64) -> f64| {
        let all = drawn.iter().map(|p| p[k]);
        all.reduce(pick).unwrap_or(0.0)
    };
    let low = [bound(0, f64::min), bound(1, f64::min)];
    let high = [bound(0, f64::max), bound(1, f64::max)];
    let [wide, tall] = [0, 1].map(|k| high[k] - low[k] + 2.0 * EDGE);
    // The picture counts downwards.
    let place = |p: [f64; 2]| [p[0] - low[0] + EDGE, high[1] - p[1] + EDGE];
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{wide:.3}mm" height="{tall:.3}mm" viewBox="0 0 {wide:.3} {tall:.3}">"#
    );
    out.push('\n');
    for (flat, run) in laid.runs.iter().zip(&worked.runs) {
        let [a, b] = [flat.bent_to, flat.end].map(place);
        if flat.turn != 0.0 {
            let ([x, y], r) = (place(flat.start), data.board_radius);
            let _ = writeln!(
                out,
                r##"<path d="M{x:.3} {y:.3}A{r:.3} {r:.3} 0 0 {} {:.3} {:.3}" fill="none" stroke="#888" stroke-width="{:.3}" stroke-linecap="round"/>"##,
                u8::from(flat.turn < 0.0),
                a[0],
                a[1],
                run.diameter
            );
        }
        let _ = writeln!(
            out,
            r##"<line x1="{:.3}" y1="{:.3}" x2="{:.3}" y2="{:.3}" stroke="#888" stroke-width="{:.3}" stroke-linecap="round"/>"##,
            a[0], a[1], b[0], b[1], run.diameter
        );
        let _ = writeln!(
            out,
            r#"<text x="{:.3}" y="{:.3}" font-size="4">{:.0} mm, D {:.1}</text>"#,
            0.5 * (a[0] + b[0]) + 2.0,
            0.5 * (a[1] + b[1]) - 0.5 * run.diameter - 1.0,
            run.length,
            run.diameter
        );
    }
    for (n, p) in used.iter().enumerate() {
        let [x, y] = place(laid.nodes[n]);
        let name = data.points[*p].name.replace('&', "&amp;");
        let name = name.replace('<', "&lt;");
        let _ = writeln!(
            out,
            r#"<circle cx="{x:.3}" cy="{y:.3}" r="1.5"/><text x="{:.3}" y="{:.3}" font-size="6">{name}</text>"#,
            x + 3.0,
            y + 6.0
        );
    }
    out.push_str("</svg>\n");
    Ok(out)
}
