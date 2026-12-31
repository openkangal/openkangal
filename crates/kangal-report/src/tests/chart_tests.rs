// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ticks, chart drawings and the values behind them.

use crate::chart::Scale;
use crate::{Axis, BarChart, ColourScale, LineChart, Numbers, Quantity, UnitSystem, Value};

const METRIC: Numbers = Numbers {
    system: UnitSystem::Metric,
    digits: 4,
};

fn scale(values: &[f64], log: bool, zero: bool) -> Scale {
    Scale::over(values.iter().copied(), log, zero, 5)
}

fn labels(s: &Scale) -> Vec<&str> {
    s.ticks.iter().map(|(_, label)| label.as_str()).collect()
}

#[test]
fn ticks_stand_at_round_numbers_around_the_data() {
    let s = scale(&[0.0, 118.2], false, false);
    assert_eq!(labels(&s), ["0", "25", "50", "75", "100", "125"]);
    assert_eq!((s.lo, s.hi, s.at(62.5)), (0.0, 125.0, 0.5));

    let s = scale(&[3.0, 4.0], false, false);
    assert_eq!(labels(&s), ["3.0", "3.2", "3.4", "3.6", "3.8", "4.0"]);

    let s = scale(&[-30.0, 70.0], false, false);
    assert_eq!((s.lo, s.hi), (-40.0, 80.0));
    assert_eq!(labels(&s)[0], "−40");

    // Bars start at zero even when the data is far from it.
    assert_eq!(scale(&[95.0, 100.0], false, true).lo, 0.0);
    assert_eq!(scale(&[-100.0, -95.0], false, true).hi, 0.0);
}

#[test]
fn large_and_small_values_share_a_power_of_ten() {
    let axis = Axis::new("Displacement", Quantity::Length);
    let s = scale(&[0.0, 0.000345], false, false);
    assert_eq!(labels(&s), ["0", "100", "200", "300", "400"]);
    assert_eq!(s.title(&axis, &METRIC), "Displacement [10⁻⁶\u{a0}mm]");

    let s = scale(&[0.0, 210000.0], false, false);
    assert_eq!(labels(&s), ["0", "50", "100", "150", "200", "250"]);
    assert_eq!(s.power, 3);
}

#[test]
fn a_constant_is_not_drawn_as_noise() {
    let s = scale(&[5.0, 5.0000000001], false, false);
    assert_eq!((s.lo, s.hi), (0.0, 5.0));
    let s = scale(&[0.0, 0.0], false, false);
    assert_eq!((s.lo, s.hi), (0.0, 1.0));
}

#[test]
fn logarithmic_axes_span_whole_decades() {
    let s = scale(&[20.0, 3000.0], true, false);
    assert_eq!(labels(&s), ["10", "100", "1000", "10000"]);
    assert!((s.at(1000.0) - 2.0 / 3.0).abs() < 1e-12);
    let s = scale(&[0.5, 1.0], true, false);
    assert_eq!(labels(&s), ["0.1", "0.2", "0.5", "1"]);
    let s = scale(&[1e-6, 1e-5], true, false);
    assert_eq!(labels(&s), ["10⁻⁶", "2×10⁻⁶", "5×10⁻⁶", "10⁻⁵"]);
}

#[test]
fn a_line_chart_shows_every_series_and_limit() {
    let chart = LineChart::new(
        "Stress along the fillet",
        Axis::new("Distance", Quantity::Length),
        Axis::new("Stress", Quantity::Stress),
    )
    .series("Coarse", vec![[0.0, 10.0], [10.0, 90.0]])
    .series("Fine", vec![[0.0, 12.0], [10.0, 100.0]])
    .reference("Yield strength", 250.0);
    let svg = chart.svg(&METRIC);
    for text in [
        "Distance [mm]",
        "Stress [MPa]",
        "Coarse",
        "Fine",
        "Yield strength 250\u{a0}MPa",
        ">250</text>",
        "stroke-dasharray",
    ] {
        assert!(svg.contains(text), "{text} is missing");
    }
    assert_eq!(svg.matches("stroke-linejoin").count(), 2);
    assert!(!svg.contains("NaN") && !svg.contains("inf"));

    let table = chart.table();
    assert_eq!(table.columns.len(), 3);
    assert_eq!(table.rows[1][2], Value::Computed(100.0, Quantity::Stress));
}

#[test]
fn lines_with_places_of_their_own_make_one_row_per_point() {
    let chart = LineChart::new(
        "Convergence",
        Axis::new("Elements", Quantity::None).log(),
        Axis::new("Error", Quantity::Share).log(),
    )
    .series("Linear", vec![[100.0, 0.2], [1000.0, 0.05]])
    .series("Parabolic", vec![[150.0, 0.02]]);
    let table = chart.table();
    assert_eq!(table.rows.len(), 3);
    assert_eq!(table.rows[2][0], Value::text("Parabolic"));
    assert!(!chart.svg(&METRIC).contains("NaN"));
}

#[test]
fn bars_lie_down_when_their_names_are_long() {
    let axis = Axis::new("Force", Quantity::Force);
    let short = BarChart::new("a", "Support", vec!["A".into(), "B".into()], axis.clone())
        .series("Reaction", vec![Some(300.0), Some(-100.0)]);
    let svg = short.svg(&METRIC);
    // Upright bars end with a rise or fall to the base line, lying ones with a run along it.
    let ends = |svg: &str, step: char| {
        svg.lines().filter(|l| l.contains("<title>")).all(|l| {
            l.split('Z').next().unwrap().rfind(['H', 'V'])
                == l.split('Z').next().unwrap().rfind(step)
        })
    };
    assert!(ends(&svg, 'V'));
    assert!(svg.contains(">−100</text>") && svg.contains(">300</text>"));

    let names: Vec<String> = (0..12)
        .map(|i| format!("Mounting face number {i} of the bracket"))
        .collect();
    let long = BarChart::new("b", "Support", names, axis).series("Reaction", vec![Some(5.0); 12]);
    assert!(ends(&long.svg(&METRIC), 'H'));
}

#[test]
fn a_colour_scale_uses_the_colours_of_the_picture() {
    let scale = ColourScale {
        label: "von Mises stress".into(),
        quantity: Quantity::Stress,
        min: 0.0,
        max: 100.0,
        colours: vec![[0, 0, 255], [255, 0, 0]],
        bands: Some(2),
        labels: Vec::new(),
    };
    assert_eq!(scale.colour(0.5), [128, 0, 128]);
    let svg = scale.svg(&METRIC);
    assert!(svg.contains("#0000ff") && svg.contains("#ff0000"));
    for text in [
        "von Mises stress [MPa]",
        ">0</text>",
        ">50.00</text>",
        ">100.0</text>",
    ] {
        assert!(svg.contains(text), "{text} is missing");
    }
}
