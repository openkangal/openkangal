// SPDX-License-Identifier: AGPL-3.0-or-later
//! EULUMDAT: one value on each line, in a fixed order. That symmetry 3 starts
//! at 270 degrees, and that the factor of line 24 multiplies, was not found in
//! an open source and is not proved by a file of a real lamp.

use super::{rows, LampFile, NoLamp};

/// Lines before the sets of lamps.
const HEAD: usize = 26;
/// Lines of a set of lamps, and shares for rooms behind them.
const SET: usize = 6;
const SHARES: usize = 10;

fn number(text: &str) -> Option<f64> {
    let v = text.trim().replace(',', ".").parse::<f64>().ok()?;
    v.is_finite().then_some(v)
}

fn count(line: Option<&&str>, most: f64) -> Option<usize> {
    let v = line.and_then(|l| number(l))?;
    (v.fract() == 0.0 && (0.0..=most).contains(&v)).then_some(v as usize)
}

pub(super) fn is_one(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().take(HEAD).collect();
    let at = |line: usize, most: f64| count(lines.get(line - 1), most);
    lines.len() == HEAD
        && at(3, 4.0).is_some()
        && at(4, 721.0).is_some_and(|n| n > 0)
        && at(6, 361.0).is_some_and(|n| n > 1)
        && at(26, 20.0).is_some_and(|n| n > 0)
}

pub(super) fn read(text: &str) -> Result<LampFile, NoLamp> {
    let lines: Vec<&str> = text.lines().collect();
    let one = |line: usize| {
        lines
            .get(line - 1)
            .and_then(|l| number(l))
            .ok_or(NoLamp::Broken)
    };
    let whole = |line: usize, most: f64| count(lines.get(line - 1), most).ok_or(NoLamp::Broken);
    let (symmetry, all, angles) = (whole(3, 4.0)?, whole(4, 721.0)?, whole(6, 361.0)?);
    let (out, factor) = (one(23)?, one(24)?);
    let sets = whole(26, 20.0)?;
    let (mut lumens, mut watts) = (0.0, 0.0);
    for s in 0..sets {
        lumens += one(HEAD + s * SET + 3)?;
        watts += one(HEAD + s * SET + 6)?;
    }
    let first = HEAD + sets * SET + SHARES + 1;
    let many = |from: usize, count: usize| -> Result<Vec<f64>, NoLamp> {
        (from..from + count).map(one).collect()
    };
    let planes = many(first, all)?;
    let own = many(first + all, angles)?;
    let stored = match symmetry {
        0 => all,
        1 => 1,
        2 | 3 => all / 2 + 1,
        _ => all / 4 + 1,
    };
    let mut candela = many(first + all + angles, stored * angles)?;
    // For 1000 lm of the lamps.
    let times = factor * lumens / 1000.0;
    candela.iter_mut().for_each(|v| *v *= times);
    let mut turns = match symmetry {
        1 => vec![0.0],
        3 => {
            // From 270 over 0 to 90: the same as from 270 back to 90.
            let step = 180.0 / (stored - 1).max(1) as f64;
            (0..stored).map(|i| 270.0 - step * i as f64).collect()
        }
        _ => planes.get(..stored).ok_or(NoLamp::Broken)?.to_vec(),
    };
    if symmetry == 3 {
        turns.reverse();
        let from_back = candela.chunks_exact(angles).rev().flatten();
        candela = from_back.copied().collect();
    }
    // A last plane at 360 would be the first one again.
    if symmetry == 0 && turns.len() > 1 && turns[turns.len() - 1] > 360.0 - 1e-6 {
        turns.pop();
        candela.truncate(turns.len() * angles);
    }
    Ok(LampFile {
        rows: rows(&turns, &own, &candela),
        lumens: (lumens > 0.0 && out > 0.0).then_some(0.01 * out * lumens),
        watts,
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::measured::{tests::made, Measured};
    use super::super::*;

    /// 8 half planes all around, 2000 lm of the lamps.
    fn file(symmetry: usize, stored: &[f64]) -> String {
        let mut lines: Vec<String> = vec!["maker".into(), "1".into(), symmetry.to_string()];
        lines.extend(["8", "45", "19", "5"].map(String::from));
        lines.extend(["r", "n", "a", "f", "d"].map(String::from));
        lines.extend(["600", "100", "80", "600", "100", "0", "0", "0", "0"].map(String::from));
        lines.extend(["100", "78,5", "1", "0", "1"].map(String::from));
        lines.extend(["1", "tube", "2000", "840", "80", "30"].map(String::from));
        lines.extend((0..10).map(|_| "0.5".to_string()));
        lines.extend((0..8).map(|i| (45 * i).to_string()));
        lines.extend((0..19).map(|i| (5 * i).to_string()));
        for c in stored {
            let times = 1.0 + 0.5 * (2.0 * c).to_radians().cos();
            // For 1000 lm, so half of it.
            let v = |i: i32| 500.0 * (5.0 * f64::from(i)).to_radians().cos() * times;
            lines.extend((0..19).map(|i| format!("{:.4}", v(i)).replace('.', ",")));
        }
        lines.join("\r\n") + "\r\n"
    }

    #[test]
    fn every_symmetry_gives_the_same_lamp() {
        let whole: Vec<f64> = (0..8).map(|i| 45.0 * f64::from(i)).collect();
        let known = Measured::of(&made()).unwrap();
        for (symmetry, stored) in [
            (0, whole.clone()),
            (2, whole[..5].to_vec()),
            (3, vec![270.0, 315.0, 0.0, 45.0, 90.0]),
            (4, whole[..3].to_vec()),
        ] {
            let text = file(symmetry, &stored);
            assert!(is_one(&text));
            let f = read(&text).unwrap();
            assert_eq!(f.watts, 30.0);
            assert!((f.lumens.unwrap() - 1570.0).abs() < 1e-9);
            let m = Measured::of(&f.rows).unwrap();
            assert_eq!(m.planes(), 9, "{symmetry}");
            assert!((m.lumens() - 3139.597).abs() < 0.01, "{symmetry}");
            for turn in 0..8 {
                let at = [0.785 * f64::from(turn), 0.6];
                assert!((m.at(at[0], at[1]) - known.at(at[0], at[1])).abs() < 0.01);
            }
        }
        let round = read(&file(1, &[45.0])).unwrap();
        assert_eq!(round.rows.len(), 19);
        assert!(read(&file(4, &[0.0])).is_err());
    }
}
