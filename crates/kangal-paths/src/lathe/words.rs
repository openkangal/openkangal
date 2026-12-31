// SPDX-License-Identifier: AGPL-3.0-or-later
//! A program for a lathe and its reader (docs/design/turning-paths.md, "The
//! program"): the words of the open interpreter, X as a diameter, single moves.

use super::speed::Speed;
use super::Step;
use crate::reader::{words, Unread, Why};
use crate::words::{comment, number, Unwritten};
use glam::DVec2;

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub decimals: usize,
    /// The control wants a word (G7) for X as a diameter.
    pub says_diameter: bool,
    /// Which zero, 1 to 6: G54 to G59.
    pub zero: u32,
    pub tool: u32,
    pub coolant: bool,
    /// Lines of the shop at the beginning and the end.
    pub first: String,
    pub last: String,
}

impl Default for Control {
    fn default() -> Self {
        Control {
            decimals: 3,
            says_diameter: true,
            zero: 1,
            tool: 1,
            coolant: true,
            first: String::new(),
            last: String::new(),
        }
    }
}

/// What a program says.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub steps: Vec<Step>,
    pub speed: Option<Speed>,
}

pub fn write(steps: &[Step], name: &str, speed: Speed, c: &Control) -> Result<String, Unwritten> {
    if !(1..=6).contains(&c.zero) {
        return Err(Unwritten::Zero);
    }
    let whole = |s: &Step| {
        let own = match s {
            Step::Rapid(_) => 1.0,
            Step::Cut { feed, .. } => *feed,
            Step::Thread { lead, .. } => *lead,
        };
        s.end().is_finite() && own.is_finite() && own > 0.0
    };
    let sound = match speed {
        Speed::Even { speed, most } => speed > 0.0 && most > 0.0,
        Speed::Turns(n) => n > 0.0,
    };
    if !sound || !steps.iter().all(whole) {
        return Err(Unwritten::Number);
    }
    let mut out = vec![
        format!("({})", comment(name)),
        "(NOT PROVED - RUN IT IN AIR FIRST)".to_owned(),
        "(X IS A DIAMETER)".to_owned(),
        "G21 G18 G90 G95 G40 G80".to_owned(),
    ];
    if c.says_diameter {
        out.push("G7".to_owned());
    }
    out.push(format!("G{}", 53 + c.zero));
    out.extend(c.first.lines().map(str::to_owned));
    out.push(format!("T{} M6", c.tool));
    out.push(match speed {
        Speed::Even { speed, most } => {
            format!("G96 D{} S{} M3", number(most, 0), number(speed, 1))
        }
        Speed::Turns(n) => format!("G97 S{} M3", number(n, 0)),
    });
    out.push(if c.coolant { "M8" } else { "M9" }.to_owned());
    let mut known = [String::new(), String::new(), String::new()];
    for s in steps {
        let to = s.end();
        let own = [number(2.0 * to.y, c.decimals), number(to.x, c.decimals)];
        let mut line = String::new();
        for (k, name) in ["X", "Z"].iter().enumerate() {
            if known[k] != own[k] {
                line += &format!(" {name}{}", own[k]);
                known[k].clone_from(&own[k]);
            }
        }
        if line.is_empty() {
            continue;
        }
        out.push(match s {
            Step::Rapid(_) => format!("G0{line}"),
            Step::Cut { feed, .. } => {
                let feed = number(*feed, 4);
                if known[2] != feed {
                    line += &format!(" F{feed}");
                    known[2] = feed;
                }
                format!("G1{line}")
            }
            Step::Thread { lead, .. } => format!("G33{line} K{}", number(*lead, 4)),
        });
    }
    out.push("M5".to_owned());
    out.push("M9".to_owned());
    out.extend(c.last.lines().map(str::to_owned));
    out.push("M30".to_owned());
    out.retain(|l| !l.trim().is_empty());
    Ok(out.join("\n") + "\n")
}

/// The steps of a program; a word it does not know is refused.
pub fn read(text: &str) -> Result<Read, Unread> {
    let mut out = Read {
        steps: Vec::new(),
        speed: None,
    };
    let (mut at, mut feed, mut mode) = (DVec2::ZERO, 0.0, None);
    for (k, line) in text.lines().enumerate() {
        let fail = |what: Why| Unread { line: k + 1, what };
        let own = words(line).map_err(fail)?;
        let of = |c: char| own.iter().rev().find(|w| w.0 == c).map(|w| w.1);
        let lacks = |c: char| fail(Why::Lacks(c));
        for &(c, v) in &own {
            match (c, v) {
                ('G', 0.0 | 1.0 | 33.0) => mode = Some(v),
                ('G', 96.0) => {
                    out.speed = Some(Speed::Even {
                        speed: of('S').ok_or(lacks('S'))?,
                        most: of('D').ok_or(lacks('D'))?,
                    });
                }
                ('G', 97.0) => out.speed = Some(Speed::Turns(of('S').ok_or(lacks('S'))?)),
                ('G', 7.0 | 18.0 | 21.0 | 40.0 | 80.0 | 90.0 | 95.0) => {}
                ('G', v) if (54.0..=59.0).contains(&v) && v.fract() == 0.0 => {}
                ('M', 3.0 | 5.0 | 6.0 | 7.0 | 8.0 | 9.0 | 30.0) => {}
                ('F', v) => feed = v,
                ('N' | 'T' | 'S' | 'D' | 'X' | 'Z' | 'K', _) => {}
                (c, v) => return Err(fail(Why::Word(format!("{c}{v}")))),
            }
        }
        if of('X').is_none() && of('Z').is_none() {
            continue;
        }
        let to = DVec2::new(of('Z').unwrap_or(at.x), of('X').map_or(at.y, |x| 0.5 * x));
        out.steps.push(match mode {
            Some(0.0) => Step::Rapid(to),
            Some(1.0) if feed > 0.0 => Step::Cut { to, feed },
            Some(1.0) => return Err(lacks('F')),
            Some(_) => Step::Thread {
                to,
                lead: of('K').ok_or(lacks('K'))?,
            },
            None => return Err(lacks('G')),
        });
        at = to;
    }
    Ok(out)
}

/// The first place at which `read` is another way than `meant`, both as they are
/// written with so many decimals.
pub fn differs(meant: &[Step], read: &[Step], decimals: usize) -> Option<usize> {
    // What does not move the last decimal is not written.
    let told = |all: &[Step]| {
        let one = |s: &Step| {
            let to = s.end();
            let (kind, own) = match s {
                Step::Rapid(_) => (0, 0.0),
                Step::Cut { feed, .. } => (1, *feed),
                Step::Thread { lead, .. } => (2, *lead),
            };
            let at = [2.0 * to.y, to.x].map(|v| number(v, decimals));
            (at, kind, number(own, 4))
        };
        let mut out: Vec<([String; 2], i32, String)> = all.iter().map(one).collect();
        out.dedup_by(|a, b| a.0 == b.0);
        out
    };
    let (a, b) = (told(meant), told(read));
    let first = a.iter().zip(&b).position(|(a, b)| a != b);
    first.or_else(|| (a.len() != b.len()).then_some(a.len().min(b.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_reads_back_and_x_is_a_diameter() {
        let cut = |z: f64, r: f64| Step::Cut {
            to: DVec2::new(z, r),
            feed: 0.15,
        };
        let steps = [
            Step::Rapid(DVec2::new(2.0, 32.0)),
            Step::Rapid(DVec2::new(2.0, 12.3456)),
            cut(-40.0, 12.3456),
            cut(-39.5, 12.8456),
            Step::Thread {
                to: DVec2::new(-60.0, 12.8456),
                lead: 1.5,
            },
        ];
        let even = Speed::Even {
            speed: 180.0,
            most: 2500.0,
        };
        let text = write(&steps, "shaft", even, &Control::default()).unwrap();
        assert!(text.contains("G0 X64 Z2") && text.contains("G96 D2500 S180"));
        let found = read(&text).unwrap();
        assert_eq!(found.speed, Some(even));
        assert_eq!(differs(&steps, &found.steps, 3), None);
        assert_eq!(differs(&steps[..4], &found.steps, 3), Some(4));
        assert!(read("G1 X10").is_err() && read("G2 X10 Z5").is_err());
        assert!(write(&steps, "", Speed::Turns(0.0), &Control::default()).is_err());
    }
}
