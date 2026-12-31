// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a refinement did to the largest stress and displacement: as a chart
//! over the number of elements, and in a sentence (docs/design/
//! solution-quality.md, "Has it settled?").

use crate::analysis::{PassValue, StaticValues};
use crate::command::{Axis, Chart, Series};
use crate::i18n::{tr, Lang};
use crate::picture::Words;
use crate::table::head;
use crate::units::Quantity as Q;
use kangal_analysis::{behaviour, extrapolate, Behaviour, Cause, Watched};

/// A value that changed by less than this in the last step has settled.
const SETTLED_PERCENT: f64 = 3.0;

/// The results that are followed, with their names.
const FOLLOWED: [(&str, Q, fn(&PassValue) -> f64); 2] = [
    ("ana_rep_stress", Q::Pressure, |p| p.max_von_mises),
    ("ana_rep_displacement", Q::Length, |p| p.max_displacement),
];

fn steps(v: &StaticValues, of: fn(&PassValue) -> f64) -> Vec<(usize, Watched)> {
    let step = |p: &PassValue| {
        let watched = Watched {
            value: of(p),
            place: None,
            size: None,
        };
        // Elements stand for the size as nodes do: only their ratio counts.
        (p.elements, watched)
    };
    v.passes.iter().map(step).collect()
}

/// The largest stress over the number of elements; with one mesh there is
/// nothing to draw.
pub(crate) fn chart(v: &StaticValues, words: &Words) -> Option<Chart> {
    if v.passes.len() < 2 {
        return None;
    }
    let (lang, f) = (words.lang, words.format);
    let (name, q, of) = FOLLOWED[0];
    let point = |p: &PassValue| [p.elements as f64, f.to_display(q, of(p))];
    let mut series = vec![Series {
        name: tr(lang, name).to_owned(),
        points: v.passes.iter().map(point).collect(),
    }];
    if let Some(limit) = extrapolate(&steps(v, of)).filter(|e| e.order.is_some()) {
        let ends = [v.passes.first(), v.passes.last()];
        let value = f.to_display(q, limit.value);
        let ends = ends.into_iter().flatten();
        series.push(Series {
            name: tr(lang, "ana_trend_limit").to_owned(),
            points: ends.map(|p| [p.elements as f64, value]).collect(),
        });
    }
    Some(Chart {
        x: Axis {
            title: tr(lang, "ana_rep_elements").to_owned(),
            logarithmic: true,
        },
        y: Axis {
            title: head(tr(lang, name), f, q),
            logarithmic: false,
        },
        series,
    })
}

/// How the largest stress behaves; `None` without a refinement.
pub(crate) fn of_stress(v: &StaticValues) -> Option<Behaviour> {
    let (_, _, of) = FOLLOWED[0];
    (v.passes.len() > 1).then(|| behaviour(&steps(v, of), SETTLED_PERCENT))
}

/// One reason for a stress without a limit, in words.
pub(crate) fn cause(lang: Lang, c: Cause) -> String {
    match c {
        Cause::InnerCorner { degrees } => {
            tr(lang, "ana_cause_corner").replacen("{}", &format!("{degrees:.0}"), 1)
        }
        Cause::SupportBorder => tr(lang, "ana_cause_support").to_owned(),
        Cause::MaterialBorder => tr(lang, "ana_cause_material").to_owned(),
    }
}

/// For each result followed whether it has settled, with the value it goes
/// to; `causes` are the reasons found where the stress is largest.
pub(crate) fn sentences(v: &StaticValues, causes: &[Cause], words: &Words) -> Vec<String> {
    if v.passes.len() < 2 {
        return Vec::new();
    }
    let lang = words.lang;
    let one = |(name, q, of): (&'static str, Q, fn(&PassValue) -> f64)| {
        let steps = steps(v, of);
        let key = match behaviour(&steps, SETTLED_PERCENT) {
            Behaviour::Unknown => "ana_trend_unknown",
            Behaviour::Settled => "ana_trend_settled",
            Behaviour::Changing => "ana_trend_changing",
            Behaviour::Unbounded { .. } => "ana_trend_unbounded",
        };
        let mut text = tr(lang, key).replacen("{}", tr(lang, name), 1);
        if key == "ana_trend_unbounded" && q == Q::Pressure {
            if let Some(c) = causes.first() {
                text += ". ";
                text += &tr(lang, "ana_trend_because").replacen("{}", &cause(lang, *c), 1);
            }
        } else if let Some(limit) = extrapolate(&steps).filter(|e| e.order.is_some()) {
            let value = words.format.result(q, limit.value);
            let band = words.format.result(q, limit.uncertainty);
            let goes = tr(lang, "ana_trend_goes_to");
            text += ". ";
            text += &goes.replacen("{}", &value, 1).replacen("{}", &band, 1);
        }
        text
    };
    FOLLOWED.into_iter().map(one).collect()
}
