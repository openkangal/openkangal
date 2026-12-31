// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grating Orders study: the grooves of a face, all alike.

use super::super::given::{condition, refused};
use super::{asked, cell, colours, numbers, PERCENT};
use crate::analysis::{FormCell, FormValues, Line, Settings, Weight, LIGHT_GRATING};
use crate::engines::{Job, Outcome};
use kangal_analysis::AnalysisError;
use kangal_optics::grooves::{Grating, Grooves, Outline, Shares, MOST_ORDERS, SLICES};
use kangal_optics::layers::Swing;
use kangal_response::Complex;

const NM: f64 = 1000.0;
/// A share may still change by this when twice as many orders are in the sum.
const NEAR: f64 = 1e-3;
/// More than this is told.
const UNSURE: f64 = 5e-3;
const POINTS: usize = 41;

fn grating(s: &Settings) -> Grating {
    let below = Complex::new(s.get("behind"), s.get("behind_loss"));
    let above = s.get("before");
    let grooves = Grooves {
        outline: match s.chosen("outline") {
            "saw" => Outline::Saw,
            "tooth" => Outline::Tooth,
            "round" => Outline::Round,
            _ => Outline::Bars(s.get("filled") / PERCENT),
        },
        deep: NM * s.get("deep"),
        above,
        below,
    };
    Grating {
        period: NM * s.get("period"),
        above,
        below,
        layers: grooves.layers(SLICES),
        angle: s.get("angle"),
    }
}

/// The angle of an order in a medium of the index `n`.
fn angle(along: f64, n: f64) -> f64 {
    let sin = along / n;
    if sin.abs() < 1.0 {
        sin.asin()
    } else {
        f64::NAN
    }
}

fn rows(g: &Grating, both: &[Shares; 2]) -> Vec<Vec<FormCell>> {
    let mut all: Vec<(i32, f64)> = both
        .iter()
        .flat_map(|s| s.orders.iter().map(|o| (o.number, o.along)))
        .collect();
    all.sort_by_key(|o| o.0);
    all.dedup_by_key(|o| o.0);
    let of = |(number, along): (i32, f64)| {
        let part = |i: usize, on: bool| {
            let own = both[i].of(number);
            own.map_or(0.0, |o| PERCENT * if on { o.on } else { o.back })
        };
        let gets_in = if g.below.im == 0.0 {
            angle(along, g.below.re)
        } else {
            f64::NAN
        };
        vec![
            f64::from(number).into(),
            cell(angle(along, g.above)),
            cell(gets_in),
            part(0, false).into(),
            part(1, false).into(),
            part(0, true).into(),
            part(1, true).into(),
        ]
    };
    all.into_iter().map(of).collect()
}

/// Of one order, the mean of both swings: thrown back and let through.
fn of_order(both: &[Shares; 2], number: i32) -> [f64; 2] {
    let own = both.iter().filter_map(|s| s.of(number));
    own.fold([0.0; 2], |s, o| {
        [s[0] + 0.5 * PERCENT * o.back, s[1] + 0.5 * PERCENT * o.on]
    })
}

pub(super) fn compute(job: &Job) -> Outcome {
    let s = asked(job, &LIGHT_GRATING)?;
    let order = s.get("order");
    if order != order.round() {
        return Err(condition("an order is a whole number"));
    }
    let (order, nm) = (order as i32, s.get("main"));
    let g = grating(&s);
    let stopped = || crate::progress::cancelled();
    let settled = |swing| g.settled(nm, swing, NEAR, &stopped).map_err(refused);
    let both = [settled(Swing::Across)?, settled(Swing::Within)?];
    let total = 0.5 * PERCENT * (both[0].total() + both[1].total());
    let [back, on] = of_order(&both, order);
    let sure = both
        .iter()
        .map(|s| s.changed)
        .fold(f64::NEG_INFINITY, f64::max);
    let mut out = FormValues::of(&LIGHT_GRATING)
        .number("on", on)
        .number("back", back)
        .number("taken", PERCENT - total)
        .number("sure", PERCENT * sure)
        .table("orders", rows(&g, &both));
    if sure > UNSURE {
        out = out.say(
            Weight::Warning,
            format!(
                "The shares still change by {:.1} % when more orders are in the sum: take them as rough.",
                PERCENT * sure
            ),
        );
    }
    if both.iter().all(|s| s.of(order).is_none()) {
        out = out.say(
            Weight::Warning,
            format!("There is no order {order} at this wavelength and angle."),
        );
    }
    if g.below.im > 0.0 {
        out = out.say(
            Weight::Note,
            "What is let through goes into the body and is swallowed there.",
        );
    }
    out = out.say(
        Weight::Note,
        "An order above 0 leans towards x, the way the outline is drawn; the light comes square to the grooves.",
    );
    if s.is_on("over_colours") {
        out = out.chart("colours", over(job, &s, &g, order, &both)?);
    }
    numbers(out)
}

/// The order asked for over the wavelengths.
fn over(
    job: &Job,
    s: &Settings,
    g: &Grating,
    order: i32,
    at_main: &[Shares; 2],
) -> Result<Vec<Line>, AnalysisError> {
    let [mut back, mut on] = [Vec::new(), Vec::new()];
    let all = colours(s, POINTS)?;
    for (i, nm) in all.iter().enumerate() {
        if !job.telling.part(i as f64 / all.len() as f64, 1) {
            return Err(AnalysisError::Stopped);
        }
        // Half as many orders were known to do.
        let one = |k: usize| {
            let longer = s.get("main") / nm;
            let q = (0.5 * at_main[k].sum as f64 * longer.max(1.0)).ceil() as usize;
            g.shares(*nm, Swing::BOTH[k], q.clamp(4, MOST_ORDERS))
        };
        let both = [one(0).map_err(refused)?, one(1).map_err(refused)?];
        let [b, o] = of_order(&both, order);
        back.push([*nm, b]);
        on.push([*nm, o]);
    }
    Ok(vec![("back".to_owned(), back), ("through".to_owned(), on)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn the_settings_make_the_grating_they_name() {
        let usual = Filled::usual(&LIGHT_GRATING);
        let saw = usual.with("outline", 1.0).unwrap().settings;
        assert_eq!(grating(&saw).layers.len(), SLICES);
        let g = grating(&usual.settings);
        assert_eq!((g.period, g.layers.len()), (1000.0, 1));
        let both = [Swing::Across, Swing::Within].map(|w| g.shares(550.0, w, 8).unwrap());
        let rows = rows(&g, &both);
        // To both sides alike when light comes upright.
        assert_eq!(rows.len() % 2, 1);
        let [_, one] = of_order(&both, 1);
        let [_, other] = of_order(&both, -1);
        assert!((one - other).abs() < 1e-9 && one > 1.0);
        assert!(angle(1.2, 1.0).is_nan());
    }
}
