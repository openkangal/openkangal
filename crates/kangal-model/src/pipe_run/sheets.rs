// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of parts of a pipe run, and what is cut from which bar.

use super::{PipeCorners, PipeRun, Worked};
use kangal_pipe::laid;
use std::fmt::Write;

/// Lengths nearer than this are one, mm.
const SAME: f64 = 0.05;

/// Pipes that are cut and bent alike.
struct Cut {
    length: f64,
    bends: usize,
    count: usize,
}

/// Parted by commas: what is needed, how often, and how long it is cut.
pub fn parts(data: &PipeRun, worked: &Worked) -> String {
    let (size, walked) = (&worked.size, &worked.walked);
    let mut out = String::from("Part,Size,Material,Length mm,Count\n");
    let mut row = |what: &str, material: &str, length: Option<f64>, count: usize| {
        if count > 0 {
            let length = length.map_or_else(String::new, |l| format!("{l:.1}"));
            let words = [what, size.name.as_str(), material].map(quoted).join(",");
            let _ = writeln!(out, "{words},{length},{count}");
        }
    };
    let cuts = cuts(worked);
    for c in &cuts {
        let what = match c.bends {
            0 => size.word().to_owned(),
            n => format!("{} with bends: {n}", size.word()),
        };
        row(&what, &size.material, Some(c.length), c.count);
    }
    if !worked.run.bent {
        let kind = match data.corners {
            PipeCorners::Short => "Short elbow",
            _ => "Long elbow",
        };
        for (turn, count) in turns(worked) {
            let what = format!("{kind} {}\u{b0}", turn as f64 / 100.0);
            row(&what, &size.material, None, count);
        }
    }
    let counts = &walked.counts;
    row("Flange", &size.material, None, counts.flanges);
    row("Gasket", "", None, counts.gaskets);
    let bolts = match size.bolts.as_str() {
        "" => "Bolt set".to_owned(),
        words => format!("Bolt set: {words}"),
    };
    row(&bolts, "", None, counts.bolt_sets);
    let mut named: Vec<(&str, usize)> = Vec::new();
    for item in data.items.iter().filter(|i| !i.name.is_empty()) {
        match named.iter_mut().find(|n| n.0 == item.name) {
            Some(n) => n.1 += 1,
            None => named.push((item.name.as_str(), 1)),
        }
    }
    for (name, count) in named {
        row(name, "", None, count);
    }
    // A duct or tray is joined as its maker says.
    let joint = if size.is_flat() { "Joint" } else { "Weld" };
    row(joint, "", None, counts.welds);
    row("Holder", "", None, worked.held.holders.len());
    let _ = writeln!(out, "\nAlong its middle mm,{:.1}", walked.middle);
    if !worked.held.holders.is_empty() {
        let _ = writeln!(out, "\nHolder,Leg,From its first point mm,x mm,y mm,z mm");
    }
    for (n, h) in worked.held.holders.iter().enumerate() {
        let [x, y, z] = worked.at(h.spot).to_array();
        let (leg, at) = (h.spot.leg + 1, h.spot.at);
        let _ = writeln!(out, "{},{leg},{at:.1},{x:.1},{y:.1},{z:.1}", n + 1);
    }
    let mut pieces = Vec::new();
    for c in &cuts {
        pieces.extend(vec![c.length; c.count]);
    }
    let bars = laid(&pieces, size.stock, data.saw).unwrap_or_default();
    if !bars.is_empty() {
        let _ = writeln!(out, "\nBar of {:.0} mm,Pieces mm,Rest mm", size.stock);
    }
    for (n, bar) in bars.iter().enumerate() {
        let lengths = bar.pieces.iter().map(|l| format!("{l:.1}"));
        let lengths = lengths.collect::<Vec<_>>().join(" ");
        let _ = writeln!(out, "{},{lengths},{:.1}", n + 1, bar.rest);
    }
    out
}

/// The longest first.
fn cuts(worked: &Worked) -> Vec<Cut> {
    let mut out: Vec<Cut> = Vec::new();
    for piece in &worked.walked.pieces {
        for &length in piece.cut.iter().filter(|l| **l > 0.0) {
            let like = |c: &&mut Cut| (c.length - length).abs() < SAME && c.bends == piece.bends;
            match out.iter_mut().find(like) {
                Some(c) => c.count += 1,
                None => out.push(Cut {
                    length,
                    bends: piece.bends,
                    count: 1,
                }),
            }
        }
    }
    out.sort_by(|a, b| b.length.total_cmp(&a.length));
    out
}

/// The turns of the elbows in hundredths of a degree, and how many there are.
fn turns(worked: &Worked) -> Vec<(i64, usize)> {
    let mut out: Vec<(i64, usize)> = Vec::new();
    for c in worked.walked.corners.iter().filter(|c| c.turn > 0.0) {
        let turn = (100.0 * c.turn.to_degrees()).round() as i64;
        match out.iter_mut().find(|t| t.0 == turn) {
            Some(t) => t.1 += 1,
            None => out.push((turn, 1)),
        }
    }
    out
}

fn quoted(text: &str) -> String {
    match text.contains([',', '"', '\n']) {
        true => format!("\"{}\"", text.replace('"', "\"\"")),
        false => text.to_owned(),
    }
}
