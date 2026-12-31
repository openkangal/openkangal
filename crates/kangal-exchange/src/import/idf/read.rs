// SPDX-License-Identifier: AGPL-3.0-or-later
//! The lines of a board file and of a library file as what they say.

use super::{BoardFile, Files, Library, Placed, Shape};
use crate::import::ImportError;
use glam::DVec2;
use kangal_kernel::profile::Curve2;
use std::f64::consts::PI;

/// mm in a thousandth of an inch.
const THOU: f64 = 0.0254;
/// Holes that are part of the wiring: a board has hundreds of them, and no
/// neighbour needs them.
const WIRING: [&str; 2] = ["VIA", "PIN"];

/// The last point of a loop this close to its first is that point, mm: files
/// have few digits.
const CLOSE: f64 = 1e-3;

type Read<T> = Result<T, ImportError>;

/// A line of the file in fields; blanks inside quotes belong to a field.
fn fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line.trim_start();
    while !rest.is_empty() {
        let (own, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        out.push(own.to_owned());
        rest = after.trim_start();
    }
    out
}

/// The lines that say something, with their numbers from 1.
struct Lines<'a> {
    all: std::iter::Peekable<Box<dyn Iterator<Item = (usize, &'a str)> + 'a>>,
}

impl<'a> Lines<'a> {
    fn of(text: &'a str) -> Lines<'a> {
        let all = (text.lines().enumerate())
            .map(|(n, l)| (n + 1, l.trim()))
            .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'));
        let all: Box<dyn Iterator<Item = (usize, &'a str)> + 'a> = Box::new(all);
        Lines {
            all: all.peekable(),
        }
    }

    /// The next line of a section; `None` at its end.
    fn within(&mut self) -> Option<(usize, Vec<String>)> {
        let ends = |l: &(usize, &str)| l.1.get(..4).is_some_and(|k| k.eq_ignore_ascii_case(".END"));
        if self.all.next_if(ends).is_some() {
            return None;
        }
        self.all.next().map(|(n, l)| (n, fields(l)))
    }

    /// The name of the next section of this file, with its line; `None` before
    /// the header of another file.
    fn section(&mut self) -> Option<(usize, String)> {
        let goes_on = |l: &(usize, &str)| !l.1.eq_ignore_ascii_case(".HEADER");
        let (line, own) = self.all.next_if(goes_on)?;
        let name = fields(own).swap_remove(0);
        Some((line, name.to_ascii_uppercase()))
    }

    /// Goes past the end of a section nobody reads.
    fn skip(&mut self) {
        while self.within().is_some() {}
    }
}

fn wrong(line: usize) -> ImportError {
    ImportError::new("err_idf_line", line.to_string())
}

fn number(line: usize, all: &[String], n: usize) -> Read<f64> {
    let own = all.get(n).and_then(|t| t.parse::<f64>().ok());
    own.filter(|v| v.is_finite()).ok_or_else(|| wrong(line))
}

fn unit(line: usize, name: Option<&String>) -> Read<f64> {
    match name.map(|n| n.to_ascii_uppercase()).as_deref() {
        Some("MM") => Ok(1.0),
        Some("THOU" | "THO") => Ok(THOU),
        _ => Err(wrong(line)),
    }
}

/// Loops as their points come in: each point ends a piece of the loop.
#[derive(Default)]
struct Loops {
    curves: Vec<Curve2>,
    label: Option<String>,
    first: DVec2,
    from: Option<DVec2>,
}

impl Loops {
    fn add(&mut self, line: usize, own: &[String], unit: f64) -> Read<()> {
        let mut to = unit * DVec2::new(number(line, own, 1)?, number(line, own, 2)?);
        let sweep = number(line, own, 3)?;
        if self.label.as_ref() != own.first() {
            self.label = own.first().cloned();
            self.first = to;
            self.from = None;
        } else if to.distance(self.first) < CLOSE {
            to = self.first;
        }
        // The first point of a loop, or the same once more.
        let from = self.from.replace(to).filter(|f| *f != to);
        self.curves.extend(from.map(|from| piece(from, to, sweep)));
        Ok(())
    }
}

/// From `a` to `b`: straight, on an arc that turns by `sweep` degrees, or the
/// whole circle about `a` through `b`.
fn piece(a: DVec2, b: DVec2, sweep: f64) -> Curve2 {
    if sweep == 0.0 {
        return Curve2::Line { a, b };
    }
    if sweep.abs() >= 360.0 {
        let radius = a.distance(b);
        return Curve2::Circle { center: a, radius };
    }
    // The centre is to the left of the middle of the chord.
    let off = 0.5 / (0.5 * sweep.to_radians()).tan();
    let center = 0.5 * (a + b) + off * (b - a).perp();
    let (start, end) = if sweep > 0.0 { (a, b) } else { (b, a) };
    Curve2::Arc { center, start, end }
}

/// The lowest and the highest corner of the box round `curves`.
fn bounds(curves: &[Curve2]) -> Option<[DVec2; 2]> {
    let mut all = Vec::new();
    for c in curves {
        match *c {
            Curve2::Line { a, b } => all.extend([a, b]),
            Curve2::Circle { center, radius } => {
                let r = DVec2::splat(radius);
                all.extend([center - r, center + r]);
            }
            Curve2::Arc { center, start, end } => {
                all.extend([start, end]);
                let r = center.distance(start);
                let from = (start - center).to_angle();
                let turns = ((end - center).to_angle() - from).rem_euclid(2.0 * PI);
                // Where it is furthest along an axis.
                for k in 0..4 {
                    let at = 0.5 * PI * f64::from(k);
                    if (at - from).rem_euclid(2.0 * PI) < turns {
                        all.push(center + r * DVec2::from_angle(at));
                    }
                }
            }
            _ => {}
        }
    }
    let low = all.iter().copied().reduce(DVec2::min)?;
    let high = all.iter().copied().reduce(DVec2::max)?;
    (high.x > low.x && high.y > low.y).then_some([low, high])
}

/// Reads a board file, a library file, or several of them one after the other.
pub fn read(text: &str) -> Read<Files> {
    let mut lines = Lines::of(text);
    let mut out = Files::default();
    while let Some((at, header)) = lines.all.next() {
        if !header.eq_ignore_ascii_case(".HEADER") {
            return Err(wrong(at));
        }
        let (line, kind) = lines.within().ok_or_else(|| wrong(at))?;
        let version = number(line, &kind, 1)?;
        if version != 3.0 {
            return Err(ImportError::new("err_idf_version", version.to_string()));
        }
        match kind[0].to_ascii_uppercase().as_str() {
            "BOARD_FILE" => {
                let (line, own) = lines.within().ok_or_else(|| wrong(line))?;
                let mut board = BoardFile {
                    name: own.first().cloned().unwrap_or_default(),
                    ..BoardFile::default()
                };
                let unit = unit(line, own.get(1))?;
                lines.skip();
                sections(&mut lines, unit, &mut board)?;
                if board.outline.is_empty() {
                    return Err(wrong(at));
                }
                out.board = Some(board);
            }
            "LIBRARY_FILE" => {
                lines.skip();
                library(&mut lines, &mut out.library)?;
            }
            // A panel of several boards.
            other => return Err(ImportError::new("err_idf_kind", other.to_owned())),
        }
    }
    match out.board.is_some() || !out.library.is_empty() {
        true => Ok(out),
        false => Err(wrong(1)),
    }
}

fn sections(lines: &mut Lines, unit: f64, out: &mut BoardFile) -> Read<()> {
    while let Some((at, section)) = lines.section() {
        match section.as_str() {
            ".BOARD_OUTLINE" => {
                let (line, own) = lines.within().ok_or_else(|| wrong(at))?;
                out.thickness = unit * number(line, &own, 0)?;
                let mut loops = Loops::default();
                while let Some((line, own)) = lines.within() {
                    loops.add(line, &own, unit)?;
                }
                out.outline = loops.curves;
            }
            ".DRILLED_HOLES" => {
                while let Some((line, own)) = lines.within() {
                    let is = |w: &&str| own.get(5).is_some_and(|t| t.eq_ignore_ascii_case(w));
                    if WIRING.iter().any(|w| is(w)) {
                        out.wiring += 1;
                        continue;
                    }
                    let center = DVec2::new(number(line, &own, 1)?, number(line, &own, 2)?);
                    out.outline.push(Curve2::Circle {
                        center: unit * center,
                        radius: 0.5 * unit * number(line, &own, 0)?,
                    });
                }
            }
            ".PLACEMENT" => {
                while let Some((line, what)) = lines.within() {
                    let (next, own) = lines.within().ok_or_else(|| wrong(line))?;
                    out.placed.extend(placed(line, what, next, &own, unit)?);
                }
            }
            _ => lines.skip(),
        }
    }
    Ok(())
}

/// The two lines of a part; none when it is not placed yet.
fn placed(
    line: usize,
    what: Vec<String>,
    next: usize,
    own: &[String],
    unit: f64,
) -> Read<Option<Placed>> {
    let [geometry, kind, name] = <[String; 3]>::try_from(what).map_err(|_| wrong(line))?;
    let is = |n: usize, word: &str| own.get(n).is_some_and(|t| t.eq_ignore_ascii_case(word));
    if is(5, "UNPLACED") {
        return Ok(None);
    }
    if !is(4, "TOP") && !is(4, "BOTTOM") {
        return Err(wrong(next));
    }
    Ok(Some(Placed {
        kind: (geometry, kind),
        name,
        at: unit * DVec2::new(number(next, own, 0)?, number(next, own, 1)?),
        lifted: unit * number(next, own, 2)?,
        turned: number(next, own, 3)?.to_radians(),
        below: is(4, "BOTTOM"),
    }))
}

fn library(lines: &mut Lines, out: &mut Library) -> Read<()> {
    while let Some((at, kind)) = lines.section() {
        if kind != ".ELECTRICAL" && kind != ".MECHANICAL" {
            lines.skip();
            continue;
        }
        let (line, own) = lines.within().ok_or_else(|| wrong(at))?;
        let unit = unit(line, own.get(2))?;
        let height = unit * number(line, &own, 3)?;
        let mut loops = Loops::default();
        let mut said = Shape::default();
        let mut most = None;
        while let Some((line, own)) = lines.within() {
            if !own[0].eq_ignore_ascii_case("PROP") {
                loops.add(line, &own, unit)?;
                continue;
            }
            // Values are free text: one that is no number says nothing.
            let value = number(line, &own, 2).ok().filter(|v| *v > 0.0);
            match own.get(1).map(|n| n.to_ascii_uppercase()).as_deref() {
                Some("POWER_OPR") => said.power = value.map(|v| 1e-3 * v),
                Some("POWER_MAX") => most = value.map(|v| 1e-3 * v),
                Some("THETA_JB") => said.to_board = value,
                Some("THETA_JC") => said.to_case = value,
                _ => {}
            }
        }
        let shape = Shape {
            bounds: bounds(&loops.curves).ok_or_else(|| wrong(line))?,
            outline: loops.curves,
            height,
            power: said.power.or(most),
            ..said
        };
        let [name, kind] = [0, 1].map(|n| own[n].clone());
        out.insert((name, kind), shape);
    }
    Ok(())
}
