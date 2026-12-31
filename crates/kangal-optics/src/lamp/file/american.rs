// SPDX-License-Identifier: AGPL-3.0-or-later
//! LM-63: words, a line `TILT=`, then numbers in a fixed order, divided into
//! lines anyhow.

use super::{rows, LampFile, NoLamp};

pub(super) fn is_one(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().starts_with("TILT="))
}

struct Numbers<'a>(std::iter::Filter<std::str::Split<'a, fn(char) -> bool>, fn(&&str) -> bool>);

impl Numbers<'_> {
    fn one(&mut self) -> Result<f64, NoLamp> {
        let v = self.0.next().and_then(|t| t.parse::<f64>().ok());
        v.filter(|v| v.is_finite()).ok_or(NoLamp::Broken)
    }

    fn many(&mut self, count: usize) -> Result<Vec<f64>, NoLamp> {
        (0..count).map(|_| self.one()).collect()
    }

    fn count(&mut self) -> Result<usize, NoLamp> {
        let v = self.one()?;
        let sound = v.fract() == 0.0 && (1.0..=100_000.0).contains(&v);
        sound.then_some(v as usize).ok_or(NoLamp::Broken)
    }
}

fn is_apart(c: char) -> bool {
    c.is_whitespace() || c == ','
}

pub(super) fn read(text: &str) -> Result<LampFile, NoLamp> {
    let mut lines = text.split_inclusive('\n');
    let mut from = 0;
    let tilt = loop {
        let line = lines.next().ok_or(NoLamp::Broken)?;
        from += line.len();
        if let Some(what) = line.trim_start().strip_prefix("TILT=") {
            break what.trim();
        }
    };
    let all = text[from..].split(is_apart as fn(char) -> bool);
    let full: fn(&&str) -> bool = |t| !t.is_empty();
    let mut n = Numbers(all.filter(full));
    match tilt {
        "NONE" => {}
        "INCLUDE" => {
            // How the light changes with the tilt: the lamp is taken as it
            // was measured.
            n.one()?;
            let count = n.count()?;
            n.many(2 * count)?;
        }
        _ => return Err(NoLamp::Tilt),
    }
    let lamps = n.one()?;
    let each = n.one()?;
    let times = n.one()?;
    let (angles, planes) = (n.count()?, n.count()?);
    let kind = n.one()?;
    // The unit and the three sizes: the lamp shines from the faces picked.
    n.many(4)?;
    let ballast = n.one()?;
    n.one()?;
    let watts = n.one()?;
    if kind != 1.0 {
        return Err(NoLamp::Angles);
    }
    if angles.saturating_mul(planes) > 1_000_000 {
        return Err(NoLamp::Broken);
    }
    let (angles, planes) = (n.many(angles)?, n.many(planes)?);
    let mut candela = n.many(angles.len() * planes.len())?;
    candela.iter_mut().for_each(|v| *v *= times * ballast);
    Ok(LampFile {
        rows: rows(&planes, &angles, &candela),
        // Those of the bare lamps: how much of them comes out it does not say.
        lumens: None,
        watts: if lamps > 0.0 && each != 0.0 {
            watts
        } else {
            0.0
        },
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::measured::{tests::made, Measured};
    use super::super::*;

    fn file(tilt: &str, kind: u8) -> String {
        let all = made();
        let mut text = format!("IESNA:LM-63-2002\r\n[TEST] made\r\nTILT={tilt}\r\n");
        if tilt == "INCLUDE" {
            text += "1\r\n2\r\n0 90\r\n1 .9\r\n";
        }
        text += &format!("1 3000 2 19 3 {kind} 2 .1 .6 0\r\n.5 1 30\r\n");
        let angles: Vec<String> = all[..19].iter().map(|r| r[1].to_string()).collect();
        text += &(angles.join(" ") + "\r\n0 45 90\r\n");
        for r in &all {
            text += &format!("{}\r\n", r[2]);
        }
        text
    }

    #[test]
    fn a_file_of_a_quarter_is_read() {
        for tilt in ["NONE", "INCLUDE"] {
            let f = read(&file(tilt, 1)).unwrap();
            assert_eq!((f.rows.len(), f.watts), (57, 30.0));
            let m = Measured::of(&f.rows).unwrap();
            assert!((m.lumens() - 3139.597).abs() < 2e-3);
        }
        assert_eq!(read(&file("NONE", 2)), Err(NoLamp::Angles));
        assert_eq!(read(&file("other.tlt", 1)), Err(NoLamp::Tilt));
        let cut = file("NONE", 1);
        assert_eq!(read(&cut[..cut.len() - 20]), Err(NoLamp::Broken));
        assert!(!is_one("0 0 100; 0 90 5"));
    }
}
