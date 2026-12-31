// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables and words of Who Warms Whom.

use crate::analysis::{FormCell, FormValues, Settings, Study, Weight, WHO_WARMS_WHOM};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::engines::heat_whom::{WarmPlace, Whom};

/// Of what its limit leaves over the air, a body that uses more is told of.
const NEAR: f64 = 0.9;

/// A body held against its limit, K.
#[derive(Debug, PartialEq)]
struct Held {
    name: String,
    /// The warmest place, or the inside of the component it is.
    warm: f64,
    limit: f64,
    /// Of what the limit leaves over the air, the part used; above 1 when the
    /// limit is below the air.
    share: f64,
    /// The two heats that warm it most, K.
    by: Vec<(String, f64)>,
}

fn cell(v: f64) -> FormCell {
    v.into()
}

fn text(v: &str) -> FormCell {
    v.to_owned().into()
}

fn celsius(kelvin: f64) -> f64 {
    kelvin - ZERO_CELSIUS
}

/// K each heat brings to `place`.
fn rises(whom: &Whom, place: &WarmPlace) -> Vec<f64> {
    let both = place.by.iter().zip(&whom.heats);
    both.map(|(by, heat)| by * heat.power).collect()
}

fn held(whom: &Whom, n: usize, asked: &Settings, air: f64) -> Option<Held> {
    if !asked.is_on("limited") {
        return None;
    }
    let place = &whom.bodies[n];
    let mut rises = rises(whom, place);
    for (rise, heat) in rises.iter_mut().zip(&whom.heats) {
        if heat.inside == Some(n) {
            *rise += asked.get("inside") * heat.power;
        }
    }
    let within: f64 = whom
        .heats
        .iter()
        .filter(|h| h.inside == Some(n))
        .map(|h| h.power)
        .sum();
    let warm = place.warm + asked.get("inside") * within;
    let limit = asked.get("limit");
    let share = match limit > air {
        true => (warm - air) / (limit - air),
        false => f64::INFINITY,
    };
    let mut by: Vec<(String, f64)> = (whom.heats.iter().zip(rises))
        .map(|(heat, rise)| (heat.name.clone(), rise))
        .collect();
    by.sort_by(|a, b| b.1.total_cmp(&a.1));
    by.truncate(2);
    Some(Held {
        name: place.name.clone(),
        warm,
        limit,
        share,
        by,
    })
}

fn row(h: &Held) -> Vec<FormCell> {
    let mut out = vec![
        text(&h.name),
        cell(h.warm),
        cell(h.limit),
        cell(h.limit - h.warm),
        match h.share.is_finite() {
            true => cell(100.0 * h.share),
            false => text(""),
        },
    ];
    for n in 0..2 {
        match h.by.get(n) {
            Some((name, rise)) => out.extend([text(name), cell(*rise)]),
            None => out.extend([text(""), text("")]),
        }
    }
    out
}

fn said(mut out: FormValues, h: &Held) -> FormValues {
    let rest = h.limit - h.warm;
    let by = h.by.first().map_or_else(String::new, |(name, rise)| {
        format!("; most of it from {name}, {rise:.1} K")
    });
    let at = format!("{} is at {:.1} \u{b0}C", h.name, celsius(h.warm));
    if rest < 0.0 {
        out = out.say(
            Weight::Critical,
            format!("{at}, {:.1} K over its limit{by}.", -rest),
        );
    } else if h.share > NEAR {
        out = out.say(
            Weight::Warning,
            format!("{at}, only {rest:.1} K below its limit{by}."),
        );
    }
    out
}

/// `ids`: the names of the bodies in the list of `study`.
pub(super) fn values(study: &Study, whom: &Whom, ids: &[String]) -> FormValues {
    let form = study.kind.form();
    let air = form.map_or(ZERO_CELSIUS, |f| f.settings.get("air"));
    let list = WHO_WARMS_WHOM.list.as_ref();
    let asked = |n: usize| {
        let id = ids.get(n)?;
        Some(list?.settings_of(&study.entries, id))
    };
    let all = (0..whom.bodies.len()).filter_map(|n| held(whom, n, &asked(n)?, air));
    let mut limits: Vec<Held> = all.collect();
    limits.sort_by(|a, b| b.share.total_cmp(&a.share));

    let places = whom.bodies.iter().chain(&whom.entries);
    let mut table = Vec::new();
    let mut strongest = f64::NEG_INFINITY;
    for place in places {
        for ((by, heat), rise) in place.by.iter().zip(&whom.heats).zip(rises(whom, place)) {
            strongest = kangal_field::larger(strongest, *by);
            table.push(vec![
                text(&place.name),
                text(&heat.name),
                cell(*by),
                cell(heat.power),
                cell(rise),
            ]);
        }
        // What the walls and films bring by themselves.
        table.push(vec![
            text(&place.name),
            text("Without these heats"),
            text(""),
            text(""),
            cell(place.without - air),
        ]);
    }
    let warmest = whom.bodies.iter().map(|b| b.warm);
    let warmest = warmest.fold(f64::NEG_INFINITY, kangal_field::larger);
    let mut out = FormValues::of(&WHO_WARMS_WHOM)
        .number("highest", warmest)
        .number("strongest", strongest)
        .table("limits", limits.iter().map(row).collect())
        .table("whom", table);
    if let Some(first) = limits.first() {
        let least = limits.iter().map(|h| h.limit - h.warm);
        out = out
            .number("share", 100.0 * first.share)
            .number("reserve", least.fold(f64::INFINITY, f64::min));
    }
    for h in &limits {
        out = said(out, h);
    }
    out = match limits.is_empty() {
        true => out.say(
            Weight::Note,
            "No body has a limit: give those that have one theirs in the list of the study.",
        ),
        false if limits.iter().all(|h| h.share <= NEAR) => {
            out.say(Weight::Good, "Every body with a limit is well below it.")
        }
        false => out,
    };
    match whom.is_even {
        true => out.say(
            Weight::Note,
            "The warmth grows evenly with the heats: K for each W times other powers, added up, \
             tells the temperatures for these too.",
        ),
        false => out.say(
            Weight::Warning,
            "A film, a material or radiation follows the temperature, so K for each W holds near \
             this state only: compute again when a power changes by more than a fifth.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::ListForm;
    use crate::analysis_fields::Fields;
    use crate::engines::heat_whom::OneHeat;

    /// The bar held at 0 at one end with heats at 30 and 80 mm.
    fn bar() -> Whom {
        let place = |name: &str, by: [f64; 2], warm: f64| WarmPlace {
            name: name.into(),
            warm: 300.0 + warm,
            without: 300.0,
            by: by.to_vec(),
        };
        let heat = |name: &str, power: f64, body: usize| OneHeat {
            name: name.into(),
            power,
            inside: Some(body),
        };
        Whom {
            bodies: vec![
                place("Near", [1.5, 1.5], 10.5),
                place("Far", [1.5, 4.0], 15.5),
            ],
            entries: Vec::new(),
            heats: vec![heat("Heat.1", 5.0, 0), heat("Heat.2", 2.0, 1)],
            is_even: true,
            elements: 1,
            fields: Fields::default(),
        }
    }

    fn asked(limit: f64, inside: f64) -> Settings {
        let list: &ListForm = WHO_WARMS_WHOM.list.as_ref().unwrap();
        let mut out = Settings::usual(list.settings);
        for (id, v) in [("limited", 1.0), ("limit", limit), ("inside", inside)] {
            out = out.with(id, v).unwrap();
        }
        out
    }

    #[test]
    fn a_body_against_its_limit() {
        let h = held(&bar(), 1, &asked(320.0, 0.0), 300.0).unwrap();
        assert!((h.share - 0.775).abs() < 1e-12);
        assert_eq!(h.by[0], ("Heat.2".to_owned(), 8.0));
        assert_eq!(h.by[1], ("Heat.1".to_owned(), 7.5));
        // Inside a component that makes 2 W behind 3 K/W it is 6 K warmer.
        let h = held(&bar(), 1, &asked(320.0, 3.0), 300.0).unwrap();
        assert!((h.warm - 321.5).abs() < 1e-12);
        assert_eq!(h.by[0].1, 14.0);
        let v = said(FormValues::of(&WHO_WARMS_WHOM), &h);
        assert_eq!(v.said[0].weight, Weight::Critical);
    }
}
