// SPDX-License-Identifier: AGPL-3.0-or-later
//! Winding study: from its settings to the band and its numbers.

use super::{failed, numbers, PERCENT};
use crate::analysis::{FormValues, Settings, Weight, WINDING};
use crate::engines::{Job, Outcome};
use crate::forms::sought::settings;
use kangal_analysis::AnalysisError;
use kangal_wound::{bands_needed, grip, on_cylinder, patterns, Band, End, Netting};

/// Points of the charts between the opening and the cylinder, and rows of the table.
const POINTS: usize = 200;
const ROWS: usize = 10;
const PATTERNS: usize = 5;
/// A band may lie on its neighbour by so much.
const OVERLAP: f64 = 0.05;
/// A heap at the opening, over its radius, that changes the shape for the next layer.
const HEAP: f64 = 0.1;

/// Openings that are not alike need a fibre that is held aside.
fn check_alike(s: &Settings, band: &Band) -> Result<(), AnalysisError> {
    let other = s.get("other");
    if other == 0.0 || other == band.opening {
        return Ok(());
    }
    let there = Band {
        opening: other,
        ..*band
    };
    there.check().map_err(failed)?;
    let length = s.get("length");
    let text = match length > 0.0 {
        true => format!(
            "openings of {} and {other} mm need another angle at each end: on the cylinder the \
             fibre has to be held aside by a friction of at least {:.3}. Only fibres that lie \
             freely are computed: make both openings alike, or wind each end with a layer of \
             its own",
            band.opening,
            grip(band.cylinder, length, [band.angle(), there.angle()])
        ),
        false => "openings that are not alike need a cylinder between them, on which friction \
                  turns the fibre"
            .to_owned(),
    };
    Err(AnalysisError::Condition(text))
}

fn told(s: &Settings) -> Result<FormValues, AnalysisError> {
    let radius = s.get("radius");
    let band = Band {
        cylinder: radius,
        opening: s.get("opening"),
        width: s.get("band"),
    };
    band.check().map_err(failed)?;
    check_alike(s, &band)?;
    let layer = s.get("layer");
    let (angle, end) = (
        band.angle(),
        match s.chosen("ends") {
            "flat" => End::Flat,
            "ellipse" => End::Dome(s.get("high")),
            _ => End::Dome(radius),
        },
    );
    // From the opening out, closer together where it changes fast.
    let at = |k: usize| {
        let part = (k as f64 / POINTS as f64).powi(2);
        band.opening + (radius - band.opening) * part
    };
    let degrees = |r: f64| band.mean_angle(r).map_or(90.0, f64::to_degrees);
    let radii: Vec<f64> = (0..=POINTS).map(at).collect();
    let line = |of: &dyn Fn(f64) -> f64| {
        let points = radii.iter().map(|r| [*r, of(*r)]).collect();
        vec![(String::new(), points)]
    };
    let rows = (0..=ROWS).map(|k| {
        let r = at(k * POINTS / ROWS);
        vec![
            r.into(),
            degrees(r).into(),
            (layer * band.thicker(r)).into(),
        ]
    });
    let turn = 2.0 * on_cylinder(radius, s.get("length"), angle)
        + 2.0 * end.turn(radius, band.middle()).map_err(failed)?;
    let needed = bands_needed(radius, band.width, angle);
    let found = patterns(needed, turn, PATTERNS);
    let shown = found.iter().map(|p| {
        vec![
            f64::from(p.bands).into(),
            f64::from(p.steps).into(),
            f64::from(p.beside_after).into(),
            p.more.to_degrees().into(),
            (p.overlap / PERCENT).into(),
        ]
    });
    let (thickest_at, times) = band.thickest();
    let mut out = FormValues::of(&WINDING)
        .number("angle", angle.to_degrees())
        .number("thickest", layer * times)
        .number("bands", needed)
        .table("patterns", shown.collect())
        .table("by_radius", rows.collect())
        .chart("thickness", line(&|r| layer * band.thicker(r)))
        .chart("angle", line(&degrees))
        .say(
            Weight::Note,
            format!(
                "On the way over the ends the layer grows from {layer} mm to {:.3} mm at \
                 {thickest_at:.2} mm from the axis, one width of the band from the opening; at \
                 the opening itself it is thin.",
                layer * times
            ),
        );
    if let Some(p) = found.first() {
        let text = format!(
            "The bands fill the body with {} bands when each circuit turns by {:.3} degrees more \
             than the free way does.",
            p.bands,
            p.more.to_degrees()
        );
        out = out.say(Weight::Note, text);
        if p.overlap > OVERLAP {
            let text = format!(
                "Its bands lie {:.1} % on each other: change the width of the band a little.",
                p.overlap / PERCENT
            );
            out = out.say(Weight::Warning, text);
        }
    }
    if layer * times > HEAP * band.opening {
        out = out.say(
            Weight::Warning,
            "The heap at the opening is large against the opening: the next layer lies on \
             another shape than the one before.",
        );
    }
    let pressure = s.get("pressure");
    if pressure > 0.0 {
        let n = Netting::of(pressure, radius, s.get("strength"), angle).map_err(failed)?;
        out = out.number("helical", n.helical).number("hoop", n.hoop).say(
            Weight::Warning,
            "The first size of a vessel takes all load by the fibres and knows no bending \
                 where an end meets the cylinder: judge it by a Thin Part study and by tests.",
        );
    }
    Ok(out.say(
        Weight::Note,
        "Both openings are alike, and the fibre lies as a stretched string: one held aside by \
         friction is not in it.",
    ))
}

pub(super) fn compute(job: &Job) -> Outcome {
    numbers(told(&settings(job, &WINDING)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn a_layer_tells_its_angle_its_heap_and_its_patterns() {
        let usual = Filled::usual(&WINDING);
        let v = told(&usual.settings).unwrap();
        assert!(v.fits(&WINDING));
        assert!((v.numbers["angle"][0] - 14.4775).abs() < 1e-3);
        assert!((v.numbers["thickest"][0] - 8.139_264).abs() < 1e-5);
        assert_eq!(v.tables["patterns"].len(), 5);
        assert!(!v.numbers.contains_key("hoop"));
        let vessel = usual.with("pressure", 70.0).unwrap();
        let v = told(&vessel.settings).unwrap();
        assert!(v.fits(&WINDING) && v.numbers["hoop"][0] > v.numbers["helical"][0]);
        let wide = usual.with("opening", 95.0).unwrap();
        assert!(told(&wide.settings).is_err());
        let unlike = usual.with("other", 30.0).unwrap();
        let why = told(&unlike.settings).unwrap_err().to_string();
        // 100 (1/0.25 - 1/0.35) / 500.
        assert!(why.contains("0.229"), "{why}");
    }
}
