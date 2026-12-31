// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a builder of blades reads (docs/design/blade-passage.md): angles, totals and losses by
//! shares of the flow, the pressure round the blades, and whether the jets of holes lie on the
//! wall.

use crate::analysis::{FormCell, FormValues, Line, Weight};
use kangal_analysis::flow::{HolesSeen, RingPoint, ShareSide};
use std::f64::consts::TAU;

/// Push of a jet over that of the gas beside it: below the first it lies on the wall, above
/// the second it is gone.
const LIES: f64 = 0.4;
const GONE: f64 = 0.8;
/// Larger cells than this part of the diameter smear a jet.
const SMEARS: f64 = 1.0 / 3.0;

/// Power and flow of a wheel by its diameter and turns a second. `density`: kg/m³, `radius`:
/// mm, `speed`: rad/s. They mean nothing for a gas that is pressed together.
pub(super) fn numbers(
    v: FormValues,
    density: f64,
    radius: f64,
    speed: f64,
    p: &RingPoint,
) -> FormValues {
    let (n, d) = (speed.abs() / TAU, 2e-3 * radius);
    if p.pressed.is_some() || n == 0.0 || d <= 0.0 {
        return v;
    }
    v.number("power_number", p.power / (density * n.powi(3) * d.powi(5)))
        .number("flow_number", p.flow / (n * d.powi(3)))
}

fn number(v: f64) -> FormCell {
    if v.is_finite() {
        FormCell::from(v)
    } else {
        FormCell::from("-".to_owned())
    }
}

/// The tables and the curves of all rows.
pub(super) fn by_rows(mut v: FormValues, rows: &[&RingPoint]) -> FormValues {
    let mut shares = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    let mut holes = Vec::new();
    for (n, p) in rows.iter().enumerate() {
        let part = 100.0 / p.shares.len().max(1) as f64;
        let warm = |s: &ShareSide| match p.pressed {
            Some(_) => number(s.total[1]),
            None => number(f64::NAN),
        };
        for (k, s) in p.shares.iter().enumerate() {
            let (a, b) = (&s.before, &s.behind);
            shares.push(vec![
                FormCell::from((n + 1) as f64),
                FormCell::from(part * (k as f64 + 0.5)),
                number(1e3 * a.radius),
                number(1e3 * b.radius),
                number(a.total[0]),
                number(b.total[0]),
                warm(a),
                warm(b),
                number(a.angle()),
                number(b.angle()),
                number(a.turned()),
                number(b.turned()),
                number(s.slows),
                number(s.loss),
            ]);
        }
        for l in &p.loading {
            for (side, points) in ["ahead", "other side"].iter().zip(&l.sides) {
                let row = match rows.len() {
                    1 => String::new(),
                    _ => format!("Row {}, ", n + 1),
                };
                let name = format!("{row}{:.0} %, {side}", 100.0 * l.height);
                let points = points.iter().map(|[x, y]| [100.0 * x, *y]);
                lines.push((name, points.collect()));
            }
        }
        holes.extend(p.holes.iter().map(hole_row));
    }
    if !shares.is_empty() {
        v = v.table("shares", shares);
    }
    if !holes.is_empty() {
        v = v.table("holes", holes);
    }
    let is_drawn = lines.iter().any(|l| l.1.len() > 1);
    if !is_drawn {
        return v;
    }
    let gas = rows.iter().any(|p| p.pressed.is_some());
    v.chart(
        if gas {
            "round_blade_mach"
        } else {
            "round_blade"
        },
        lines,
    )
}

fn hole_row(h: &HolesSeen) -> Vec<FormCell> {
    vec![
        FormCell::from(h.name.clone()),
        FormCell::from(f64::from(h.count)),
        number(h.mass),
        number(h.blowing),
        number(h.push),
        number(h.slot),
        number(h.cells),
    ]
}

/// Do the jets lie on the wall, and are the cells fine enough for them?
pub(super) fn holes_said(mut v: FormValues, rows: &[&RingPoint]) -> FormValues {
    for h in rows.iter().flat_map(|p| &p.holes) {
        let (weight, does) = if h.push < LIES {
            (Weight::Good, "the jets lie on the wall")
        } else if h.push <= GONE {
            (Weight::Warning, "the jets lift off the wall and come back")
        } else {
            (
                Weight::Critical,
                "the jets leave the wall and hardly cool it",
            )
        };
        v = v.say(
            weight,
            format!("{}: {does} (momentum ratio {:.2}).", h.name, h.push),
        );
        if h.cells > SMEARS {
            let text = format!(
                "{}: a cell is {:.1} times the diameter of a hole. What the jets bring is whole, but \
                 they are smeared; to see them single take cells of a third of the diameter.",
                h.name, h.cells
            );
            v = v.say(Weight::Note, text);
        }
        if h.choked > 0 {
            let text = format!(
                "{}: on each blade {} holes would need more than the speed of sound. Take more or \
                 larger ones, or less gas.",
                h.name, h.choked
            );
            v = v.say(Weight::Warning, text);
        }
        if h.shut > 0 {
            let text = format!(
                "{}: on each blade {} holes meet more pressure than there is behind them: nothing \
                 comes out, and the hot gas would enter.",
                h.name, h.shut
            );
            v = v.say(Weight::Critical, text);
        }
    }
    v
}
