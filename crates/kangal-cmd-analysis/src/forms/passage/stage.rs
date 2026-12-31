// SPDX-License-Identifier: AGPL-3.0-or-later
//! What several rows of blades gave together, and at several speeds: the numbers of the
//! stage, a table of its rows and the lines of its map.

use super::outcome::{
    asked, efficiency, fields, graded, head, map, percent, MapPoint, FOUND, FRICTION, SEEN,
};
use super::{read, HOURS};
use crate::analysis::{FormCell, FormValues, SolvedBody, Values, Weight, PASSAGE};
use crate::engines::{Computed, Parts};
use crate::units::{NumberFormat, Quantity};
use kangal_analysis::flow::{
    Balance, BalanceOf, Grade, RingCase, RingPoint, RowSeen, RowsOutcome, RowsPoint,
};

/// The point at the flow of the study: at its own speed, of a gas the last one.
fn point(case: &RingCase, flow: f64, points: &[RowsPoint]) -> usize {
    let last = points.len().saturating_sub(1);
    if case.pressed.is_some() {
        return last;
    }
    let first = points.iter().position(|p| p.part == 1.0).unwrap_or(0);
    first + asked(points[first..].iter().map(|p| p.flow), flow)
}

/// The rise from the total pressure in front to the plain one behind, Pa.
fn rise_static(p: &RowsPoint) -> f64 {
    match (p.rows.first(), p.rows.last()) {
        (Some(a), Some(b)) => b.rise_static + b.total[0] - a.total[0],
        _ => f64::NAN,
    }
}

/// `speed`: of the study, 1/min.
fn values(case: &RingCase, speed: f64, flow: f64, out: &RowsOutcome) -> FormValues {
    let density = case.fluid.density;
    let own = point(case, flow, &out.points);
    let row = |p: &RowsPoint| {
        let leaves = p.rows.last().map_or(0.0, |r| r.leaves_at);
        vec![
            FormCell::from(p.flow * HOURS),
            FormCell::from(p.rise),
            FormCell::from(head(p.rise, density)),
            FormCell::from(p.power),
            efficiency(p.efficiency),
            FormCell::from(leaves),
        ]
    };
    let mut v = FormValues::of(&PASSAGE)
        .table("points", out.points.iter().map(row).collect())
        .first_shown(own);
    let Some(p) = out.points.get(own) else {
        return v;
    };
    let one = |(n, (seen, r)): (usize, (&RowSeen, &RingPoint))| {
        vec![
            FormCell::from((n + 1) as f64),
            FormCell::from(f64::from(seen.blades)),
            FormCell::from(seen.speed * 30.0 / std::f64::consts::PI),
            FormCell::from(r.power),
            FormCell::from(r.rise),
            efficiency(r.efficiency),
            FormCell::from(r.leaves_at),
        ]
    };
    let rows = out.rows.iter().zip(&p.rows).enumerate().map(one).collect();
    let fastest = out
        .rows
        .iter()
        .map(|r| r.tip_speed)
        .fold(0.0, kangal_field::larger);
    v = v
        .table("rows", rows)
        .number("rise", p.rise)
        .number("rise_static", rise_static(p))
        .number("head", head(p.rise, density))
        .number("power", p.power)
        .number("efficiency", percent(p.efficiency))
        .number("leaves_at", p.rows.last().map_or(f64::NAN, |r| r.leaves_at))
        .number("thrust", p.rows.iter().map(|r| r.thrust).sum())
        .number("tip_speed", 1e3 * fastest);
    v = read::by_rows(v, &p.rows.iter().collect::<Vec<_>>());
    let ends = p.rows.first().zip(p.rows.last());
    if let Some((a, b)) = ends.and_then(|(a, b)| a.pressed.zip(b.pressed)) {
        v = v
            .number("mass", p.mass)
            .number("ratio", p.ratio.unwrap_or(f64::NAN))
            .number("warmer", b.total[1][1] - a.total[0][1])
            .number(
                "heat",
                p.rows
                    .iter()
                    .filter_map(|r| r.pressed)
                    .map(|g| g.heat)
                    .sum(),
            );
        let points = out.points.iter().map(|p| MapPoint {
            speed: p.part * speed.abs(),
            mass: p.mass,
            ratio: p.ratio.unwrap_or(f64::NAN),
            power: p.power,
            efficiency: p.efficiency,
        });
        v = map(v, &points.collect::<Vec<_>>());
    }
    let mut lines: Vec<(f64, Vec<&RowsPoint>)> = Vec::new();
    for p in &out.points {
        match lines.last_mut().filter(|l| l.0 == p.part) {
            Some(l) => l.1.push(p),
            None => lines.push((p.part, vec![p])),
        }
    }
    if lines.iter().any(|l| l.1.len() > 1) {
        let drawn = |of: &dyn Fn(&RowsPoint) -> Option<f64>| {
            let line = |(part, all): &(f64, Vec<&RowsPoint>)| {
                let points = all.iter().filter_map(|p| Some([p.flow * HOURS, of(p)?]));
                let mut points: Vec<[f64; 2]> = points.collect();
                points.sort_by(|a, b| a[0].total_cmp(&b[0]));
                (format!("{:.0} 1/min", part * speed.abs()), points)
            };
            lines.iter().map(line).collect()
        };
        v = v
            .chart("rises", drawn(&|p| Some(p.rise)))
            .chart("efficiencies", drawn(&|p| p.efficiency.map(|e| 100.0 * e)));
    }
    said(v, p, out)
}

/// Moments that do not balance, in words: the power of a turning row and the moment on a
/// standing one are no better than this.
fn unbalanced(p: &RowsPoint) -> Vec<String> {
    // What walls blow in brings a moment of its own, which is not counted.
    let blown = |b: &Balance| {
        let gas = p.rows[b.row].pressed;
        b.between == BalanceOf::WallsAndSwirl && gas.is_some_and(|g| g.blown != 0.0)
    };
    // The bound is that for the power of a single wheel: both are read off the same walls.
    let all = p.balances().into_iter();
    all.filter(|b| b.off > FOUND && !blown(b))
        .map(|b| moment_said(&b))
        .collect()
}

/// A number in a sentence.
fn short(v: f64) -> String {
    NumberFormat::default().result(Quantity::Real, v)
}

fn moment_said(b: &Balance) -> String {
    let (row, off) = (b.row + 1, 100.0 * b.off);
    match b.between {
        BalanceOf::WallsAndSwirl => format!(
            "Row {row}: its walls turn the fluid with {} N·m, but the swirl behind it less that \
             in front needs {} N·m, {off:.0} % of the largest moment off. Do not trust its \
             moment and power closer than that; take smaller cells.",
            short(b.found),
            short(b.wanted)
        ),
        BalanceOf::Rows => format!(
            "Row {row} gets a swirl of {} N·m, but row {} lets {} N·m go: {off:.0} % of the \
             largest moment is off between them. The moments and the power from row {row} on are \
             wrong by about as much.",
            short(b.found),
            b.row,
            short(b.wanted)
        ),
    }
}

fn said(mut v: FormValues, p: &RowsPoint, out: &RowsOutcome) -> FormValues {
    if !p.agree {
        let text = format!(
            "The rows do not agree yet: what one hands on and the next takes still differ by \
             {:.1} %. Such points lie beyond what the rows can do together, or need more even \
             cells.",
            100.0 * p.off
        );
        v = v.say(Weight::Critical, text);
    }
    let worst = p.rows.iter().map(|r| r.quality.grade).max();
    v = graded(v, worst.unwrap_or(Grade::Doubtful));
    let off = out.points.iter().filter(|p| !p.agree).count();
    if off > 0 && out.points.len() > 1 {
        let text = format!(
            "{off} of {} points are left out of the map: their rows do not agree.",
            out.points.len()
        );
        v = v.say(Weight::Note, text);
    }
    for text in unbalanced(p) {
        v = v.say(Weight::Warning, text);
    }
    v = read::holes_said(v, &p.rows.iter().collect::<Vec<_>>());
    for n in &out.notes {
        v = v.say(Weight::Warning, n.clone());
    }
    v
}

pub(super) fn computed(
    case: &RingCase,
    speed: f64,
    flow: f64,
    mut out: RowsOutcome,
    bodies: Vec<SolvedBody>,
) -> Computed {
    let values = Values::Form(values(case, speed, flow, &out));
    let mut notes = vec![
        SEEN.to_owned(),
        FRICTION.to_owned(),
        "BalanceOf two rows only the means over the turn go on, by the height: single wakes are \
         taken as mixed, and swirls of the flow begin anew in every row"
            .to_owned(),
    ];
    for p in &out.points {
        for (n, r) in p.rows.iter().enumerate() {
            let doubts = r.quality.doubts.iter();
            notes.extend(doubts.map(|d| format!("Row {}, {:.4} m³/h: {d}", n + 1, p.flow * HOURS)));
        }
    }
    let steps = std::mem::take(&mut out.points).into_iter();
    let steps = steps.map(|p| (p.flow * HOURS, p.on_skin, p.room, p.walls));
    Computed {
        values,
        elements: out.rows.iter().map(|r| r.cells).sum(),
        meshes: Vec::new(),
        parts: Parts {
            bodies,
            joints: Vec::new(),
            notes,
        },
        fields: fields(out.skins, steps),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text names the row, both moments and how far they are apart.
    #[test]
    fn a_lost_moment_is_told_with_its_numbers() {
        let of = |between| Balance {
            row: 1,
            between,
            wanted: 0.083,
            found: 0.060,
            off: 0.277,
        };
        let gap = moment_said(&of(BalanceOf::Rows));
        assert!(
            gap.contains("Row 2 gets") && gap.contains("row 1 lets"),
            "{gap}"
        );
        for text in [gap, moment_said(&of(BalanceOf::WallsAndSwirl))] {
            let has = |part: &str| text.contains(part);
            assert!(has("28 %") && has("0.06") && has("0.083"), "{text}");
        }
    }
}
