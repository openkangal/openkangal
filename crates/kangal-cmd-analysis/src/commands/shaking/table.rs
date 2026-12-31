// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table a response case is shaken by: typed as pairs of numbers, or
//! made as a pulse (docs/design/response-cases.md, "The table").

/// A size at each frequency (Hz) or time (s).
pub(in crate::commands) type Curve = Vec<[f64; 2]>;

/// `20 0.01; 80 0.04`, or two columns of a spreadsheet.
pub(in crate::commands) fn typed(text: &str) -> Result<Curve, &'static str> {
    const BAD: &str = "err_ana_table";
    let apart = |c: char| c.is_whitespace() || c == ';';
    let numbers = text.split(apart).filter(|t| !t.is_empty()).map(|t| {
        // `20, 0.01` is clear; a comma within a number is not.
        let v = t.strip_suffix(',').unwrap_or(t).parse::<f64>();
        v.ok().filter(|v| v.is_finite()).ok_or(BAD)
    });
    let numbers = numbers.collect::<Result<Vec<f64>, _>>()?;
    if numbers.len() % 2 != 0 {
        return Err(BAD);
    }
    Ok(numbers.chunks_exact(2).map(|p| [p[0], p[1]]).collect())
}

/// Most pairs a study holds: they stand in its document.
const MOST: usize = 100_000;

/// A file with a pair in each line, set apart by commas, semicolons, tabs or
/// spaces. Lines before the first pair are taken as its head.
pub(super) fn of_file(text: &str) -> Result<Curve, &'static str> {
    const BAD: &str = "err_ana_table_file";
    let mut out = Curve::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let apart = |c: char| c.is_whitespace() || c == ';' || c == ',';
        let mut parts = line.split(apart).filter(|p| !p.is_empty()).peekable();
        if parts.peek().is_none() {
            continue;
        }
        let own: Result<Vec<f64>, _> = parts.map(str::parse::<f64>).collect();
        match own.as_deref() {
            Ok([x, y]) if x.is_finite() && y.is_finite() => out.push([*x, *y]),
            _ if out.is_empty() => {}
            _ => return Err(BAD),
        }
        if out.len() > MOST {
            return Err("err_ana_table_long");
        }
    }
    match out.is_empty() {
        true => Err(BAD),
        false => Ok(out),
    }
}

/// So many points at most, with the lowest and the highest of each piece.
pub(in crate::commands) fn thinned(curve: &[[f64; 2]], most: usize) -> Curve {
    if curve.len() <= most {
        return curve.to_vec();
    }
    let piece = |own: &[[f64; 2]]| {
        let by = |i: &usize, k: &usize| own[*i][1].total_cmp(&own[*k][1]);
        let low = (0..own.len()).min_by(by).unwrap_or(0);
        let high = (0..own.len()).max_by(by).unwrap_or(0);
        [own[low.min(high)], own[low.max(high)]]
    };
    curve
        .chunks(curve.len().div_ceil(most / 2))
        .flat_map(piece)
        .collect()
}

pub(in crate::commands) fn written(curve: &[[f64; 2]]) -> String {
    let pairs: Vec<String> = curve.iter().map(|[x, y]| format!("{x} {y}")).collect();
    pairs.join("; ")
}

/// How a shaking comes and goes over time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Course {
    /// As the table says; without one it is there at once and stays.
    #[default]
    Table,
    HalfSine,
    Triangle,
    /// Up evenly, down at once.
    Saw,
    Block,
}

impl Course {
    pub const ALL: [Course; 5] = [
        Course::Table,
        Course::HalfSine,
        Course::Triangle,
        Course::Saw,
        Course::Block,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_course_table",
        "ana_course_half_sine",
        "ana_course_triangle",
        "ana_course_saw",
        "ana_course_block",
    ];
}

/// Pieces of a half sine: the area is right within 0.1 %.
const PIECES: usize = 40;

/// A pulse of `length` s that reaches `size`, as a table; none for
/// [`Course::Table`].
pub(super) fn pulse(course: Course, size: f64, length: f64) -> Option<Curve> {
    let rounded = |v: f64| (v * 1e9).round() / 1e9;
    let half_sine = || {
        let point = |i: usize| {
            let part = i as f64 / PIECES as f64;
            let height = size * (part * std::f64::consts::PI).sin();
            [rounded(part * length), rounded(height)]
        };
        (0..=PIECES).map(point).collect()
    };
    Some(match course {
        Course::Table => return None,
        Course::HalfSine => half_sine(),
        Course::Triangle => vec![[0.0, 0.0], [0.5 * length, size], [length, 0.0]],
        Course::Saw => vec![[0.0, 0.0], [length, size], [length, 0.0]],
        Course::Block => vec![[0.0, size], [length, size], [length, 0.0]],
    })
}

/// The root of the area under a density that is straight in a diagram with
/// logarithmic axes: g for g²/Hz.
pub(super) fn level(density: &[[f64; 2]]) -> f64 {
    let area = |w: &[[f64; 2]]| {
        let ([x0, y0], [x1, y1]) = (w[0], w[1]);
        if x1 <= x0 {
            return 0.0;
        }
        let slope = (y1 / y0).ln() / (x1 / x0).ln();
        if (slope + 1.0).abs() < 1e-9 {
            y0 * x0 * (x1 / x0).ln()
        } else {
            (y1 * x1 - y0 * x0) / (slope + 1.0)
        }
    };
    density.windows(2).map(area).sum::<f64>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{E, PI};

    #[test]
    fn pairs_are_typed_or_pasted() {
        let two = vec![[20.0, 0.01], [80.0, 0.04]];
        assert_eq!(typed("20 0.01; 80 0.04"), Ok(two.clone()));
        assert_eq!(typed("20\t0.01\r\n80\t0.04\r\n"), Ok(two.clone()));
        assert_eq!(typed("20, 0.01; 80, 0.04"), Ok(two.clone()));
        assert_eq!(typed(&written(&two)), Ok(two));
        assert_eq!(typed(" "), Ok(Vec::new()));
        // Two numbers or one with a comma? It is not guessed.
        assert!(typed("20,5 1").is_err());
        assert!(typed("20 0.01 80").is_err() && typed("20 x").is_err());
    }

    #[test]
    fn a_file_may_have_a_head() {
        let two = vec![[0.0, -1.5], [0.001, 2.0]];
        assert_eq!(
            of_file("time,pressure\ns,Pa\n0,-1.5\n0.001,2\n"),
            Ok(two.clone())
        );
        assert_eq!(of_file("\u{feff}0 -1.5\r\n\r\n1e-3\t2"), Ok(two.clone()));
        assert_eq!(of_file("0; -1.5\n0.001; 2"), Ok(two));
        assert!(of_file("0,1\n1,2,3").is_err() && of_file("nothing").is_err());
        let long = "0 1\n".repeat(MOST + 1);
        assert_eq!(of_file(&long), Err("err_ana_table_long"));
    }

    #[test]
    fn a_long_curve_is_thinned_to_its_ends() {
        let wave: Curve = (0..10_000)
            .map(|i| [f64::from(i), f64::from(i % 100)])
            .collect();
        let thin = thinned(&wave, 200);
        assert_eq!(thin.len(), 200);
        assert!(thin.chunks(2).all(|p| p[0][1] == 0.0 && p[1][1] == 99.0));
        assert_eq!(thinned(&wave[..3], 200), wave[..3]);
    }

    #[test]
    fn a_pulse_has_its_area() {
        let area = |c: Course| {
            let points = pulse(c, 50.0, 0.011).unwrap();
            let of = |w: &[[f64; 2]]| 0.5 * (w[0][1] + w[1][1]) * (w[1][0] - w[0][0]);
            points.windows(2).map(of).sum::<f64>()
        };
        let block = 50.0 * 0.011;
        assert!((area(Course::HalfSine) / (block * 2.0 / PI) - 1.0).abs() < 1e-3);
        assert!((area(Course::Triangle) - 0.5 * block).abs() < 1e-9);
        assert!((area(Course::Saw) - 0.5 * block).abs() < 1e-9);
        assert!((area(Course::Block) - block).abs() < 1e-9);
    }

    #[test]
    fn a_density_has_its_level() {
        // Flat: the root of height times width.
        assert!((level(&[[20.0, 0.04], [120.0, 0.04]]) - 2.0).abs() < 1e-12);
        // y = x and y = 1 / x.
        assert!((level(&[[1.0, 1.0], [3.0, 3.0]]) - 2.0).abs() < 1e-12);
        assert!((level(&[[1.0, 1.0], [E, 1.0 / E]]) - 1.0).abs() < 1e-9);
    }
}
