// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tube of radii 100 and 120 with closed ends under a pressure of 10 inside,
//! split by hand, and sums of made-up tensors.

use super::*;
use crate::rules::Rules;

/// Only the products the tests write: numbers, `S`, `k` and `Pm`.
fn product(text: &str, n: &Names) -> Result<f64, String> {
    let one = |t: &str| match t.trim() {
        "S" => Ok(n.strength),
        "k" => Ok(n.k),
        "Pm" => Ok(n.pm),
        t => t.parse().map_err(|_| format!("what is {t}?")),
    };
    text.split('*').map(one).product()
}

fn rules(number: &str, more: &str) -> Rules {
    Rules::read(&format!(
        r#"{{"name": "test", "number": "{number}",
        "S": {{"steel": {{"T": [20, 300], "S": [{0}, {0}]}}}},
        "cases": [{{"name": "design", "k": 1}}],
        "checks": [
            {{"take": "Pm", "limit": "k*S"}},
            {{"take": "PL", "limit": "1.5*k*S"}},
            {{"take": "PL+Pb", "limit": "1.5*k*S"}},
            {{"take": "P+Q", "limit": "3*S", "range": true}}
        ]{more}}}"#,
        250.0 / 1.5
    ))
    .unwrap()
}

/// xx through the wall, yy around, zz along; the splits of the closed solution.
fn pressure() -> LoadCase {
    let around = 4.966_903;
    // The bending of the stress through the wall, which the strict way leaves
    // out: any number.
    let start = [-3.0, around, 0.0, 0.0, 0.0, 0.0];
    LoadCase {
        group: "pressure".into(),
        secondary: false,
        mean: [-4.545_455, 50.0, 22.727_273, 0.0, 0.0, 0.0],
        bending: [start, start.map(|v| -v)],
        celsius: 20.0,
    }
}

fn warmth() -> LoadCase {
    LoadCase {
        group: "warmth".into(),
        secondary: true,
        mean: [0.0, 120.0, 120.0, 0.0, 0.0, 0.0],
        bending: [[0.0; 6]; 2],
        celsius: 20.0,
    }
}

fn wall(loads: &[LoadCase]) -> Wall<'_> {
    Wall {
        material: "steel",
        at_change: false,
        thickness: 20.0,
        loads,
        at_rest: true,
    }
}

fn close(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} instead of {b}");
}

#[test]
fn a_tube_under_pressure_is_sorted_as_by_hand() {
    let loads = [pressure()];
    let all = judge(&rules("shear", ""), "design", &wall(&loads), &product).unwrap();
    let titles: Vec<&str> = all.iter().map(|f| f.check.as_str()).collect();
    assert_eq!(titles, ["Pm", "PL+Pb", "P+Q"]);
    close(all[0].value, 54.5455, 1e-3);
    close(all[1].value, 59.5124, 1e-3);
    for (f, share) in all.iter().zip([0.3273, 0.2380, 0.1190]) {
        close(f.share(), share, 1e-4);
        assert!(!f.at_end);
    }
    close(1.0 / all[0].share(), 3.056, 1e-3);
    let mises = judge(&rules("mises", ""), "design", &wall(&loads), &product).unwrap();
    close(mises[0].value, 47.2377, 1e-3);
    close(mises[1].value, 51.5990, 1e-3);
}

#[test]
fn a_range_is_that_of_tensors_over_all_pairs() {
    // One state with the pressure alone, one with both.
    let sums = r#", "sums": [
        {"name": "a", "factors": {"pressure": 1}},
        {"name": "b", "factors": {"pressure": 1, "warmth": 1}}]"#;
    let loads = [pressure(), warmth()];
    let r = rules("shear", sums);
    let all = judge(&r, "design", &wall(&loads), &product).unwrap();
    close(all[2].value, 179.512, 1e-3);
    close(all[2].limit, 500.0, 1e-9);
    assert_eq!(all[2].sum, "b: pressure + warmth - 0");
    // Warmth counts for the range alone.
    close(all[0].value, 54.5455, 1e-3);
    // Without the empty state only the warmth comes and goes.
    let busy = Wall {
        at_rest: false,
        ..wall(&loads)
    };
    let all = judge(&r, "design", &busy, &product).unwrap();
    close(all[2].value, 120.0, 1e-9);
}

#[test]
fn at_a_change_of_shape_the_bending_goes_with_the_range() {
    let loads = [pressure()];
    let at = Wall {
        at_change: true,
        ..wall(&loads)
    };
    let all = judge(&rules("shear", ""), "design", &at, &product).unwrap();
    let titles: Vec<&str> = all.iter().map(|f| f.check.as_str()).collect();
    assert_eq!(titles, ["PL", "P+Q"]);
    close(all[0].share(), 54.5455 / 250.0, 1e-4);
}

fn plain(group: &str, mean: [f64; 3]) -> LoadCase {
    let [x, y, z] = mean;
    LoadCase {
        group: group.into(),
        secondary: false,
        mean: [x, y, z, 0.0, 0.0, 0.0],
        bending: [[0.0; 6]; 2],
        celsius: 20.0,
    }
}

#[test]
fn sums_count_groups_and_try_both_factors() {
    let loads = [
        plain("own", [10.0, 40.0, 0.0]),
        plain("use", [5.0, 60.0, 0.0]),
        plain("wind", [0.0, -30.0, 20.0]),
    ];
    let one = r#", "sums": [{"name": "s", "for": "Pm",
        "factors": {"own": 1.35, "use": 1.5, "wind": 0.9, "snow": 2}}]"#;
    let all = judge(&rules("shear", one), "design", &wall(&loads), &product).unwrap();
    close(all[0].value, 99.0, 1e-9);
    assert_eq!(all.len(), 1, "a sum for one check alone");
    // The wind takes away here: without it the stress is larger.
    let both = one.replace("\"wind\": 0.9", "\"wind\": [0, 0.9]");
    let all = judge(&rules("shear", &both), "design", &wall(&loads), &product).unwrap();
    close(all[0].value, 144.0, 1e-9);
    assert_eq!(all[0].sum, "s: 1.35 own + 1.5 use");
    assert_eq!(missing_groups(&rules("shear", one), &loads), ["snow"]);
}

#[test]
fn a_limit_that_is_not_there_is_an_error() {
    let mut hot = pressure();
    hot.celsius = 340.0;
    let loads = [hot];
    let r = rules("mises", "");
    let told = |w: &Wall, case: &str| judge(&r, case, w, &product).unwrap_err();
    let w = wall(&loads);
    assert_eq!(
        told(&w, "design").to_string(),
        "no limit of \"steel\" for 340 \u{b0}C in the file"
    );
    assert_eq!(told(&w, "fire"), JudgeError::NoCase("fire".into()));
    let brass = Wall {
        material: "brass",
        ..w
    };
    assert_eq!(
        told(&brass, "design"),
        JudgeError::NoMaterial("brass".into())
    );
}

#[test]
fn a_check_of_ones_own_has_formulas_on_both_sides() {
    let own = r#", "own": [{"name": "firm", "value": "2*Pm", "limit": "0.5*S"},
        {"name": "odd", "value": "2*Pm", "limit": "what"}]"#;
    let loads = [pressure()];
    let r = rules("shear", own);
    let why = judge(&r, "design", &wall(&loads), &product).unwrap_err();
    assert_eq!(
        why,
        JudgeError::Formula("what".into(), "what is what?".into())
    );
    let mut r = r;
    r.own.pop();
    let all = judge(&r, "design", &wall(&loads), &product).unwrap();
    close(all[3].value, 109.0909, 1e-3);
    close(all[3].limit, 83.3333, 1e-3);
    // At a change of shape there is no such mean.
    let at = Wall {
        at_change: true,
        ..wall(&loads)
    };
    let all = judge(&r, "design", &at, &product).unwrap();
    assert!(all.iter().all(|f| f.check != "firm"));
}
