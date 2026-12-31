// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came out of a diagram, as the study keeps it.

use crate::analysis::{FormCell, FormValues, Weight, BLOCKS};
use kangal_blocks::{Looked, Ran};

/// Pieces of a line that are kept: each with its first, lowest, highest and
/// last point, so that no peak is lost.
const PIECES: usize = 1000;
/// Rows in the table of events.
const ROWS: usize = 500;

fn thinned(times: &[f64], values: &[f64]) -> Vec<[f64; 2]> {
    let all: Vec<[f64; 2]> = times.iter().zip(values).map(|(t, v)| [*t, *v]).collect();
    if all.len() <= 4 * PIECES {
        return all;
    }
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(4 * PIECES);
    for piece in all.chunks(all.len().div_ceil(PIECES)) {
        let by = |a: &&[f64; 2], b: &&[f64; 2]| a[1].total_cmp(&b[1]);
        let places = |p: &[f64; 2]| piece.iter().position(|q| q == p).unwrap_or(0);
        let low = piece.iter().min_by(by).map_or(0, places);
        let high = piece.iter().max_by(by).map_or(0, places);
        let mut own = [0, low, high, piece.len() - 1];
        own.sort_unstable();
        for (k, i) in own.iter().enumerate() {
            if k == 0 || own[k - 1] != *i {
                out.push(piece[*i]);
            }
        }
    }
    out
}

/// Last, smallest and largest value and the mean over time.
fn told(ran: &Ran, line: usize) -> Option<[f64; 4]> {
    let own = ran.lines.get(line)?;
    let last = *own.last()?;
    let low = own.iter().copied().fold(f64::INFINITY, f64::min);
    let high = own.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = ran.times.last()? - ran.times.first()?;
    let steps = ran.times.windows(2).zip(own.windows(2));
    let sum: f64 = steps
        .map(|(t, v)| 0.5 * (t[1] - t[0]) * (v[0] + v[1]))
        .sum();
    let mean = if span > 0.0 { sum / span } else { last };
    Some([last, low, high, mean])
}

fn cell(v: Option<f64>) -> FormCell {
    v.map_or_else(|| "-".to_owned().into(), FormCell::from)
}

pub(super) fn values(of: &Looked) -> FormValues {
    let ran = &of.ran;
    let mut out = FormValues::of(&BLOCKS);
    let events = ran.moments.len() + ran.more;
    out = out.number("events", events as f64);
    if let Some(end) = ran.times.last() {
        out = out.number("ended", *end);
    }
    if let Some([last, low, high, _]) = told(ran, 0) {
        out = out.number("last", last);
        out = out.number("smallest", low).number("largest", high);
    }
    // The nearest to the edge of all loops.
    let gain = of.loops.iter().filter_map(|l| Some(l.1.margins.gain?.0));
    let gain = gain.min_by(|a, b| a.ln().abs().total_cmp(&b.ln().abs()));
    let phase = of.loops.iter().filter_map(|l| Some(l.1.margins.phase?.0));
    let phase = phase.min_by(|a, b| a.abs().total_cmp(&b.abs()));
    for (id, v) in [("gain_margin", gain), ("phase_margin", phase)] {
        if let Some(v) = v {
            out = out.number(id, v);
        }
    }
    let lines = of.names.iter().enumerate();
    let row = |(i, name): (usize, &String)| -> Option<Vec<FormCell>> {
        let all = told(ran, i)?;
        let cells = all.map(FormCell::from);
        Some([name.clone().into()].into_iter().chain(cells).collect())
    };
    let rows: Vec<Vec<FormCell>> = lines.filter_map(row).collect();
    if !rows.is_empty() {
        out = out.table("lines", rows);
        let line = |(name, v): (&String, &Vec<f64>)| (name.clone(), thinned(&ran.times, v));
        out = out.chart(
            "course",
            of.names.iter().zip(&ran.lines).map(line).collect(),
        );
    }
    if !ran.moments.is_empty() {
        let row = |m: &kangal_blocks::Moment| -> Vec<FormCell> {
            vec![m.t.into(), m.block.clone().into(), m.what.to_owned().into()]
        };
        out = out.table("events", ran.moments.iter().take(ROWS).map(row).collect());
    }
    if !of.loops.is_empty() {
        out = with_loops(out, of);
    }
    if !of.found.is_empty() {
        out = with_found(out, of);
    }
    said(out, of, events)
}

/// The numbers of each system, and what it makes of its input.
fn with_found(mut out: FormValues, of: &Looked) -> FormValues {
    let mut rows: Vec<Vec<FormCell>> = Vec::new();
    let mut lines = Vec::new();
    for (name, beat, own) in &of.found {
        let own = match own {
            Ok(own) => own,
            Err(why) => {
                out = out.say(Weight::Warning, format!("{name}: {why}"));
                continue;
            }
        };
        let mut row = |what: String, v: f64| {
            rows.push(vec![name.clone().into(), what.into(), v.into()]);
        };
        row("fit over the last third, %".into(), own.fit);
        for (id, all) in [("a", &own.a), ("b", &own.b)] {
            for (i, v) in all.iter().enumerate() {
                row(format!("{id}{}", i + 1), *v);
            }
        }
        for (i, tau) in own.times(*beat).into_iter().enumerate() {
            match tau {
                Some(tau) => row(format!("time number {}, s", i + 1), tau),
                None => row(format!("size of pole {}", i + 1), {
                    let [re, im] = own.poles[i];
                    re.hypot(im)
                }),
            }
        }
        row("mean of the input".into(), own.means[0]);
        row("mean of the output".into(), own.means[1]);
        let times: Vec<f64> = (0..own.run.len()).map(|k| k as f64 * beat).collect();
        lines.push((name.clone(), thinned(&times, &own.run)));
        out = out.say(
            Weight::Note,
            format!(
                "{name}: y + a1 y1 + ... = b1 u + ..., the first u {} beats of {beat} s ago, both \
                 without their means. Noise in the output is counted for, noise in the input is \
                 not.",
                own.late
            ),
        );
    }
    if rows.is_empty() {
        return out;
    }
    out.table("found", rows).chart("found", lines)
}

fn with_loops(out: FormValues, of: &Looked) -> FormValues {
    let row = |(name, bode): &(String, kangal_blocks::Bode)| -> Vec<FormCell> {
        let m = bode.margins;
        vec![
            name.clone().into(),
            cell(m.gain.map(|g| g.0)),
            cell(m.gain.map(|g| g.1)),
            cell(m.phase.map(|p| p.0)),
            cell(m.phase.map(|p| p.1)),
        ]
    };
    let line = |all: fn(&kangal_blocks::Bode) -> &Vec<f64>| {
        let own = of.loops.iter();
        let points = own.map(|(name, b)| (name.clone(), thinned(&b.turns, all(b))));
        points.collect::<Vec<_>>()
    };
    out.table("margins", of.loops.iter().map(row).collect())
        .chart("gain", line(|b| &b.gain))
        .chart("phase", line(|b| &b.phase))
}

fn said(mut out: FormValues, of: &Looked, events: usize) -> FormValues {
    let ran = &of.ran;
    if ran.ended {
        let end = ran.times.last().copied().unwrap_or(0.0);
        out = out.say(
            Weight::Note,
            format!("a packed model wanted the end at {end:.4} s"),
        );
    }
    if events > ROWS {
        out = out.say(
            Weight::Note,
            format!("{events} events; the table has the first {ROWS}"),
        );
    }
    for (name, bode) in &of.loops {
        if !bode.still.is_empty() {
            let still = bode.still.join(", ");
            out = out.say(
                Weight::Warning,
                format!("gain and phase of {name} count without {still}: they only change from moment to moment"),
            );
        }
        out = match (bode.margins.gain, bode.margins.phase) {
            (None, None) => out.say(
                Weight::Note,
                format!("the gain of {name} never comes to 1 nor its phase to -180 degrees: it has no margins"),
            ),
            _ => out.say(
                Weight::Note,
                format!("the margins of {name} hold near the state the run ended in, without limits and sticking; whether the loop is stable shows its course"),
            ),
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_line_keeps_its_peaks() {
        let times: Vec<f64> = (0..100_000).map(f64::from).collect();
        let mut line = vec![0.0; times.len()];
        (line[54_321], line[70_000]) = (9.0, -3.0);
        let own = thinned(&times, &line);
        assert!(own.len() <= 4 * PIECES);
        assert!(own.contains(&[54_321.0, 9.0]) && own.contains(&[70_000.0, -3.0]));
        assert!(own.windows(2).all(|w| w[0][0] <= w[1][0]));
        let ran = Ran {
            times: vec![0.0, 1.0, 1.0, 3.0],
            lines: vec![vec![0.0, 2.0, 5.0, 5.0]],
            ..Ran::default()
        };
        assert_eq!(told(&ran, 0), Some([5.0, 0.0, 5.0, 11.0 / 3.0]));
    }
}
