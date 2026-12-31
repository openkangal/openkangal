// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of a path file, line by line.

use super::arcs::Arc;
use super::{Bead, Path, THREAD};
use glam::DVec3;
use std::collections::BTreeMap;

const INCH: f64 = 25.4;
/// Two layers are further apart than this, mm.
const LAYER: f64 = 0.02;
/// Commands that change how much or how fast without saying it in the moves.
const CHANGES: [&str; 2] = ["M220", "M221"];

/// `letter` and its number, for all words of a line.
fn words(line: &str) -> Vec<(char, f64)> {
    // What follows is a remark or a check sum; what stands in brackets too.
    let end = line.find([';', '*']).unwrap_or(line.len());
    let mut own = line[..end].to_owned();
    while let (Some(a), Some(b)) = (own.find('('), own.find(')')) {
        if a > b {
            break;
        }
        own.replace_range(a..=b, " ");
    }
    let mut out = Vec::new();
    let mut rest = own.trim_start();
    while let Some(letter) = rest.chars().next() {
        rest = rest[letter.len_utf8()..].trim_start();
        if !letter.is_ascii_alphabetic() {
            continue;
        }
        let is_part = |c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '+');
        let long = rest.find(|c: char| !is_part(c)).unwrap_or(rest.len());
        // A letter alone names an axis: `G92 E`.
        let value = rest[..long].parse().unwrap_or(0.0);
        out.push((letter.to_ascii_uppercase(), value));
        rest = rest[long..].trim_start();
    }
    out
}

/// The thickness of the thread, when a remark names it.
fn thread_in(line: &str) -> Option<f64> {
    let remark = line.split_once(';')?.1.to_ascii_lowercase();
    let after = remark
        .split_once("filament_diameter")
        .or_else(|| remark.split_once("filament diameter"))?
        .1;
    let digits = after.find(|c: char| c.is_ascii_digit())?;
    let own = &after[digits..];
    let end = own.find(|c: char| !(c.is_ascii_digit() || c == '.'));
    let value: f64 = own[..end.unwrap_or(own.len())].parse().ok()?;
    (0.2..=20.0).contains(&value).then_some(value)
}

struct Reader {
    out: Path,
    unknown: BTreeMap<String, usize>,
    /// Where the nozzle is, mm, and what the file calls that place.
    at: DVec3,
    named: DVec3,
    /// What the file says the thread has reached.
    pushed: f64,
    /// Drawn back and not yet pushed again.
    owed: f64,
    /// mm for a number of the file.
    unit: f64,
    is_absolute: bool,
    thread_is_absolute: bool,
    /// The same as M82 or M83 said it, not G90 or G91.
    said: Option<bool>,
    /// Its numbers are mm³, not mm.
    by_volume: bool,
    /// mm/s
    speed: f64,
    /// The heights beads were laid at, rising.
    layers: Vec<f64>,
    height: Option<f64>,
}

pub(super) fn read(text: &str) -> Path {
    let told = text.lines().find_map(thread_in);
    let mut r = Reader {
        out: Path {
            beads: Vec::new(),
            laid: 0,
            time: 0.0,
            thread: told.unwrap_or(THREAD),
            is_told: told.is_some(),
            unknown: Vec::new(),
            is_doubtful: false,
        },
        unknown: BTreeMap::new(),
        at: DVec3::ZERO,
        named: DVec3::ZERO,
        pushed: 0.0,
        owed: 0.0,
        unit: 1.0,
        is_absolute: true,
        thread_is_absolute: true,
        said: None,
        by_volume: false,
        speed: 0.0,
        layers: Vec::new(),
        height: None,
    };
    for line in text.lines() {
        let mut all = words(line);
        // The number of the line.
        all.retain(|w| w.0 != 'N');
        r.line(&all);
    }
    r.out.unknown = r.unknown.into_iter().collect();
    r.out
}

impl Reader {
    fn line(&mut self, all: &[(char, f64)]) {
        // A line without a command goes on with a move in some files; that is
        // rare in those of printers, and is not guessed.
        let Some(&(letter @ ('G' | 'M'), number)) = all.first() else {
            return;
        };
        let words = &all[1..];
        let get = |w: char| words.iter().find(|x| x.0 == w).map(|x| x.1);
        // G92.1 is another command than G92.
        match (letter, (number * 10.0).round() as i64) {
            ('G', 0 | 10) => self.moves(&get, None),
            ('G', 20) => self.moves(&get, Some(true)),
            ('G', 30) => self.moves(&get, Some(false)),
            ('G', 40) => {
                let ms = get('P').map(|p| 1e-3 * p);
                self.out.time += get('S').or(ms).unwrap_or(0.0).max(0.0);
            }
            ('G', 200) => self.unit = INCH,
            ('G', 210) => self.unit = 1.0,
            // To its end stops: there its numbers begin.
            ('G', 280) => {
                let is_all = ['X', 'Y', 'Z'].iter().all(|w| get(*w).is_none());
                for (axis, w) in ['X', 'Y', 'Z'].into_iter().enumerate() {
                    if is_all || get(w).is_some() {
                        self.at[axis] = 0.0;
                        self.named[axis] = 0.0;
                    }
                }
            }
            ('G', 900) => self.counts(true),
            ('G', 910) => self.counts(false),
            ('G', 920) => self.renames(&get, words.is_empty()),
            ('M', 820 | 830) => {
                self.thread_is_absolute = number < 82.5;
                self.said = Some(self.thread_is_absolute);
            }
            ('M', 2000) => {
                self.by_volume = get('D').is_some_and(|d| d > 0.0);
                if let Some(d) = get('D').filter(|d| *d > 0.0) {
                    (self.out.thread, self.out.is_told) = (d, true);
                }
            }
            // Other machine commands heat, blow and tell; they move nothing.
            ('G', _) => self.not_followed(letter, number),
            (_, _) if CHANGES.contains(&format!("{letter}{number}").as_str()) => {
                self.not_followed(letter, number);
            }
            _ => {}
        }
    }

    fn not_followed(&mut self, letter: char, number: f64) {
        *self.unknown.entry(format!("{letter}{number}")).or_insert(0) += 1;
    }

    /// G90 and G91 count for the thread too, until it is told by itself again.
    fn counts(&mut self, is_absolute: bool) {
        self.is_absolute = is_absolute;
        self.thread_is_absolute = is_absolute;
    }

    /// The place and the thread get other numbers; nothing moves.
    fn renames(&mut self, get: &dyn Fn(char) -> Option<f64>, is_all: bool) {
        for (axis, w) in ['X', 'Y', 'Z'].into_iter().enumerate() {
            if let Some(v) = get(w).or(is_all.then_some(0.0)) {
                self.named[axis] = v * self.unit;
            }
        }
        if let Some(v) = get('E').or(is_all.then_some(0.0)) {
            self.pushed = v * self.thread_unit();
        }
    }

    fn thread_unit(&self) -> f64 {
        // A volume is mm³ in every file.
        match self.by_volume {
            true => 1.0,
            false => self.unit,
        }
    }

    /// `arc`: clockwise or not; `None`: straight.
    fn moves(&mut self, get: &dyn Fn(char) -> Option<f64>, arc: Option<bool>) {
        if let Some(f) = get('F').filter(|f| *f > 0.0) {
            self.speed = f * self.unit / 60.0;
        }
        let mut way = DVec3::ZERO;
        for (axis, w) in ['X', 'Y', 'Z'].into_iter().enumerate() {
            if let Some(v) = get(w) {
                let v = v * self.unit;
                way[axis] = match self.is_absolute {
                    true => v - self.named[axis],
                    false => v,
                };
            }
        }
        let fed = get('E').map_or(0.0, |v| {
            let v = v * self.thread_unit();
            match self.thread_is_absolute {
                true => v - self.pushed,
                false => v,
            }
        });
        let (from, to) = (self.at, self.at + way);
        self.at = to;
        self.named += way;
        self.pushed += fed;
        let arc = arc.and_then(|is_clockwise| match get('R') {
            Some(r) => Arc::with(from, to, r * self.unit, is_clockwise),
            None => {
                let to_centre = ['I', 'J'].map(|w| get(w).unwrap_or(0.0) * self.unit);
                let centre = from + DVec3::new(to_centre[0], to_centre[1], 0.0);
                let is_arc = to_centre != [0.0; 2];
                is_arc.then(|| Arc::about(from, to, centre, is_clockwise))
            }
        });
        let length = arc.map_or(way.length(), |a| a.length());
        if self.speed > 0.0 {
            let far = if length > 0.0 { length } else { fed.abs() };
            self.out.time += far / self.speed;
        }
        // What was drawn back is pushed again before anything comes out.
        let out = match fed < 0.0 {
            true => {
                self.owed -= fed;
                0.0
            }
            false => {
                let back = self.owed.min(fed);
                self.owed -= back;
                fed - back
            }
        };
        if length <= 0.0 || out <= 0.0 {
            return;
        }
        let is_as_said = self.said.is_none_or(|s| s == self.thread_is_absolute);
        self.out.is_doubtful |= !is_as_said;
        let volume = match self.by_volume {
            true => out,
            false => out * std::f64::consts::FRAC_PI_4 * self.out.thread.powi(2),
        };
        // A path that rises while it lays has no layers: what was found holds.
        let height = match (to.z - from.z).abs() < 1e-9 {
            true => self.height_at(to.z),
            false => self.height,
        };
        let points = arc.map_or_else(|| vec![from, to], |a| a.points());
        let whole: f64 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
        self.out.laid += 1;
        self.out.beads.extend(points.windows(2).filter_map(|w| {
            let part = w[0].distance(w[1]) / whole;
            (part > 0.0).then_some(Bead {
                ends: [w[0], w[1]],
                volume: volume * part,
                height,
            })
        }));
    }

    /// How high a bead at `z` is: down to the layer below, or to the plate.
    fn height_at(&mut self, z: f64) -> Option<f64> {
        let near = |l: &f64| (l - z).abs() < LAYER;
        if self.layers.last().is_some_and(near) {
            return self.height;
        }
        let below = self.layers.partition_point(|l| *l < z - LAYER);
        let under = below.checked_sub(1).map_or(0.0, |k| self.layers[k]);
        self.height = Some(z - under).filter(|h| *h > LAYER);
        if !self.layers.get(below).is_some_and(near) {
            self.layers.insert(below, z);
        }
        self.height
    }
}
