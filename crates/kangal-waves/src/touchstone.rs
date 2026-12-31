// SPDX-License-Identifier: AGPL-3.0-or-later
//! Scattering parameters as a text file other programs read: the format
//! "Touchstone", version 1.1 (EIA/IBIS Open Forum, Touchstone File Format
//! Specification, 2009). A file has one reference resistance; it ends in
//! `.s1p`, `.s2p`, ... after the number of its ports.

use crate::scatter::Scattering;
use crate::sweep::SweepPoint;
use crate::vector::ONE;
use crate::{frequency, Matrix, WaveError};
use faer::c64;
use std::fmt::Write as _;

/// Pairs of numbers in a line at most, of three and more ports.
const PAIRS: usize = 4;

/// What a file says.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// ohm.
    pub resistance: f64,
    /// Hz, and the parameters by rows.
    pub points: Vec<(f64, Matrix)>,
}

/// The file with the modes `names` of `points`, all referred to
/// `resistance`. Where a mode has no voltage, as in a hollow guide, its
/// parameters stay referred to its own wave, and a comment says so.
/// Frequencies at which one of them does not go through are left out.
pub fn write(
    names: &[String],
    points: &[SweepPoint],
    resistance: f64,
) -> Result<String, WaveError> {
    let n = names.len();
    let mut out = String::new();
    let _ = writeln!(out, "! Scattering parameters of {n} ports");
    for (i, name) in names.iter().enumerate() {
        // A comment ends with its line.
        let name = name.replace(['\r', '\n'], " ");
        let _ = writeln!(out, "! Port {}: {name}", i + 1);
    }
    let line = |p: &SweepPoint| {
        p.modes
            .iter()
            .all(|m| m.as_ref().is_some_and(|m| m.is_line))
    };
    let lines = points.iter().all(line);
    if !lines {
        let text = "! The parameters refer to the wave of each port, not to the resistance below";
        let _ = writeln!(out, "{text}");
    }
    let _ = writeln!(out, "# HZ S RI R {resistance}");
    for p in points
        .iter()
        .filter(|p| p.scattering.there.iter().all(|t| *t))
    {
        let s = match lines {
            true => {
                let refer = vec![ONE / resistance; n];
                let y = p.scattering.admittance.clone();
                Scattering::from_admittance(y, refer, vec![true; n])?.s
            }
            false => p.scattering.s.clone(),
        };
        line_of(&mut out, frequency(p.wave_number), &s);
    }
    Ok(out)
}

fn line_of(out: &mut String, hertz: f64, s: &Matrix) {
    let n = s.size;
    let _ = write!(out, "{hertz:.6}");
    let mut in_line = 0;
    for i in 0..n {
        // Of three and more ports every row starts a line.
        if n > 2 && i > 0 {
            out.push_str("\n ");
            in_line = 0;
        }
        for j in 0..n {
            // Of two ports the columns come first.
            let v = if n == 2 { s.at(j, i) } else { s.at(i, j) };
            if n > 2 && in_line == PAIRS {
                out.push_str("\n ");
                in_line = 0;
            }
            let _ = write!(out, " {:.12e} {:.12e}", v.re, v.im);
            in_line += 1;
        }
    }
    out.push('\n');
}

/// Reads a file of `ports` ports.
pub fn read(text: &str, ports: usize) -> Result<Table, String> {
    let (mut unit, mut form, mut resistance) = (1e9, "MA".to_owned(), 50.0);
    let mut numbers: Vec<f64> = Vec::new();
    let mut has_options = false;
    for line in text.lines() {
        let line = line.split('!').next().unwrap_or("").trim();
        if let Some(options) = line.strip_prefix('#') {
            // Only the first one counts.
            if std::mem::replace(&mut has_options, true) {
                continue;
            }
            let mut words = options.split_whitespace().map(str::to_uppercase);
            while let Some(w) = words.next() {
                match w.as_str() {
                    "HZ" => unit = 1.0,
                    "KHZ" => unit = 1e3,
                    "MHZ" => unit = 1e6,
                    "GHZ" => unit = 1e9,
                    "S" => {}
                    "RI" | "MA" | "DB" => form = w,
                    "R" => {
                        let next = words.next().and_then(|r| r.parse().ok());
                        resistance = next.ok_or("no number after R")?;
                    }
                    _ => return Err(format!("the option {w} is not read")),
                }
            }
            continue;
        }
        for w in line.split_whitespace() {
            numbers.push(w.parse().map_err(|_| format!("{w} is no number"))?);
        }
    }
    let each = 1 + 2 * ports * ports;
    if ports == 0 || numbers.is_empty() || numbers.len() % each != 0 {
        return Err(format!("it does not hold the parameters of {ports} ports"));
    }
    let value = |a: f64, b: f64| match form.as_str() {
        "RI" => c64::new(a, b),
        "DB" => c64::from_polar(10f64.powf(a / 20.0), b.to_radians()),
        _ => c64::from_polar(a, b.to_radians()),
    };
    let point = |own: &[f64]| {
        let s = Matrix::of(ports, |i, j| {
            let (i, j) = if ports == 2 { (j, i) } else { (i, j) };
            let at = 1 + 2 * (i * ports + j);
            value(own[at], own[at + 1])
        });
        (own[0] * unit, s)
    };
    Ok(Table {
        resistance,
        points: numbers.chunks(each).map(point).collect(),
    })
}

/// Reads a file whose number of ports is not told: the least with which all
/// numbers have a place and the frequencies rise.
pub fn read_unnamed(text: &str) -> Result<Table, String> {
    const MOST: usize = 32;
    let fits = |n: usize| {
        let t = read(text, n).ok()?;
        let rises = t.points.windows(2).all(|w| w[0].0 < w[1].0);
        rises.then_some(t)
    };
    let known = (1..=MOST).find_map(fits);
    known.ok_or_else(|| "it holds no table of scattering parameters".into())
}

/// A table as a file.
pub fn write_table(table: &Table) -> String {
    let mut out = format!("# HZ S RI R {}\n", table.resistance);
    for (f, s) in &table.points {
        line_of(&mut out, *f, s);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wave_number;

    fn point(n: usize, f: f64) -> SweepPoint {
        let admittance = Matrix::of(n, |i, j| {
            c64::new(
                0.01 * (1 + i.min(j)) as f64,
                if i == j { 0.02 } else { -0.003 },
            )
        });
        let refer = vec![ONE / 50.0; n];
        SweepPoint {
            wave_number: wave_number(f),
            modes: vec![None; n],
            scattering: Scattering::from_admittance(admittance, refer, vec![true; n]).unwrap(),
        }
    }

    #[test]
    fn what_is_written_is_read() {
        for n in 1..=5 {
            let names: Vec<String> = (0..n).map(|i| format!("Port.{i}\n# x")).collect();
            let all = [point(n, 1e9), point(n, 2.5e9)];
            let text = write(&names, &all, 50.0).unwrap();
            assert_eq!(text.lines().filter(|l| l.starts_with('#')).count(), 1);
            let back = read(&text, n).unwrap();
            assert_eq!(back.points.len(), 2);
            assert_eq!(read_unnamed(&text).unwrap(), back);
            assert_eq!(read(&write_table(&back), n).unwrap(), back);
            for (p, (f, s)) in all.iter().zip(&back.points) {
                assert!((f - frequency(p.wave_number)).abs() < 1.0);
                assert!(s.off(&p.scattering.s) < 1e-11);
            }
        }
    }

    #[test]
    fn two_ports_stand_by_columns_and_other_forms_are_read() {
        let text = "! a line\n# GHz S DB R 75\n1 -20 0 -3 90 -40 0 -20 180 ! end\n";
        let t = read(text, 2).unwrap();
        assert_eq!((t.resistance, t.points[0].0), (75.0, 1e9));
        let s = &t.points[0].1;
        assert!((s.at(1, 0).im - 0.7079).abs() < 1e-4);
        assert!((s.at(0, 1).re - 0.01).abs() < 1e-12);
        assert!((s.at(1, 1).re + 0.1).abs() < 1e-12);
        assert!(read(text, 3).is_err());
        assert!(read("# GHz Z RI R 50\n1 1 1", 1).is_err());
    }
}
