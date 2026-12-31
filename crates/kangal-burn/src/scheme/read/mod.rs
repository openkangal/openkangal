// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads a scheme from its text: the sections ELEMENTS, SPECIES, THERMO and REACTIONS, each
//! up to END or the next one, with `!` before what is only said. A wrong digit is the most
//! likely fault there is, so that all is held against the rest while it is read: atoms, heats
//! at the seam of their two bands, steps that stand there twice.

mod heats;
mod steps;

use super::{Scheme, Species, MOST_GASES};
use std::fmt;

/// Why a text is no scheme.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemeError {
    /// Counted from 1, in the file it is about; `None`: the whole.
    pub line: Option<usize>,
    pub why: String,
}

impl fmt::Display for SchemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(n) => write!(f, "line {n}: {}", self.why),
            None => write!(f, "{}", self.why),
        }
    }
}

impl std::error::Error for SchemeError {}

pub(super) fn at(line: usize, why: impl Into<String>) -> SchemeError {
    SchemeError {
        line: Some(line),
        why: why.into(),
    }
}

fn whole(why: impl Into<String>) -> SchemeError {
    SchemeError {
        line: None,
        why: why.into(),
    }
}

/// A line with its number. `raw` keeps its columns.
#[derive(Clone, Copy, Debug)]
pub(super) struct Row<'a> {
    pub n: usize,
    pub raw: &'a str,
}

impl<'a> Row<'a> {
    /// Without what is only said, and without blanks around.
    pub fn text(&self) -> &'a str {
        self.raw.split('!').next().unwrap_or("").trim()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Elements,
    Species,
    Thermo,
    Reactions,
}

/// The section a word begins; the short forms are allowed.
fn begins(word: &str) -> Option<Part> {
    let word = word.to_ascii_uppercase();
    [
        ("ELEMENTS", "ELEM", Part::Elements),
        ("SPECIES", "SPEC", Part::Species),
        ("THERMO", "THER", Part::Thermo),
        ("REACTIONS", "REAC", Part::Reactions),
    ]
    .into_iter()
    .find(|(long, short, _)| word == *long || word == *short)
    .map(|p| p.2)
}

/// The rows of each section, the head with them.
#[derive(Default)]
struct Parted<'a> {
    elements: Vec<Row<'a>>,
    species: Vec<Row<'a>>,
    thermo: Vec<Row<'a>>,
    reactions: Vec<Row<'a>>,
}

fn part<'a>(text: &'a str, into: &mut Parted<'a>) -> Result<(), SchemeError> {
    let mut now: Option<Part> = None;
    for (i, raw) in text.lines().enumerate() {
        let row = Row { n: i + 1, raw };
        let first = row.text().split_whitespace().next().unwrap_or("");
        if first.is_empty() {
            continue;
        }
        if first.eq_ignore_ascii_case("END") {
            now = None;
            continue;
        }
        // A card of heats may begin with any name.
        now = begins(first).or(now);
        match now {
            Some(Part::Elements) => into.elements.push(row),
            Some(Part::Species) => into.species.push(row),
            Some(Part::Thermo) => into.thermo.push(row),
            Some(Part::Reactions) => into.reactions.push(row),
            None => {
                return Err(at(
                    row.n,
                    format!("{first} stands in no section: ELEMENTS, SPECIES, THERMO or REACTIONS"),
                ))
            }
        }
    }
    Ok(())
}

/// The words of a section without its head.
fn words<'a>(rows: &'a [Row<'a>]) -> impl Iterator<Item = (usize, &'a str)> + 'a {
    rows.iter()
        .flat_map(|r| r.text().split_whitespace().map(move |w| (r.n, w)))
        .filter(|(_, w)| begins(w).is_none() && !w.eq_ignore_ascii_case("END"))
}

pub(super) fn read(text: &str, other: &str) -> Result<Scheme, SchemeError> {
    let mut all = Parted::default();
    part(text, &mut all)?;
    let mut beside = Parted::default();
    part(other, &mut beside).map_err(|e| SchemeError {
        why: format!("the file of the heats: {}", e.why),
        ..e
    })?;
    let mut elements: Vec<(String, f64)> = Vec::new();
    for (n, word) in words(&all.elements) {
        let (name, mass) = element(n, word)?;
        if elements.iter().all(|e| e.0 != name) {
            elements.push((name, mass));
        }
    }
    let mut names: Vec<(usize, String)> = Vec::new();
    for (n, word) in words(&all.species) {
        let name = word.to_ascii_uppercase();
        if names.iter().all(|o| o.1 != name) {
            names.push((n, name));
        }
    }
    if elements.is_empty() || names.is_empty() || all.reactions.is_empty() {
        return Err(whole(
            "a scheme has the sections ELEMENTS, SPECIES and REACTIONS, and one of them is missing",
        ));
    }
    if names.len() > MOST_GASES {
        return Err(whole(format!(
            "it has {} gases; {MOST_GASES} are followed at most",
            names.len()
        )));
    }
    let mut remarks = Vec::new();
    // What the scheme says itself goes before the second file.
    let own = heats::read(&all.thermo, &elements, &names)?;
    let more = heats::read(&beside.thermo, &elements, &names).map_err(|e| SchemeError {
        why: format!("the file of the heats: {}", e.why),
        ..e
    })?;
    let mut gases: Vec<Species> = Vec::new();
    for (n, name) in &names {
        let found = own.iter().chain(&more).find(|g| g.name == *name);
        let found = found.ok_or_else(|| {
            at(
                *n,
                format!("the heats of {name} are missing: give the file that has them too"),
            )
        })?;
        gases.push(found.clone());
    }
    for g in &gases {
        let off = heats::seam(g);
        if off > heats::ROUGH {
            remarks.push(format!(
                "The two bands of the heats of {} are {:.1} % apart where they meet.",
                g.name,
                100.0 * off
            ));
        }
    }
    let steps = steps::read(&all.reactions, &elements, &gases, &mut remarks)?;
    if steps.is_empty() {
        return Err(whole("it has no reaction"));
    }
    Ok(Scheme {
        elements,
        gases,
        steps,
        remarks,
    })
}

/// g/mol
const MASSES: [(&str, f64); 24] = [
    ("H", 1.007_94),
    ("D", 2.014_102),
    ("HE", 4.002_602),
    ("LI", 6.941),
    ("B", 10.811),
    ("C", 12.011),
    ("N", 14.006_74),
    ("O", 15.9994),
    ("F", 18.998_403),
    ("NE", 20.1797),
    ("NA", 22.989_768),
    ("MG", 24.305),
    ("AL", 26.981_539),
    ("SI", 28.0855),
    ("P", 30.973_762),
    ("S", 32.066),
    ("CL", 35.4527),
    ("AR", 39.948),
    ("K", 39.0983),
    ("CA", 40.078),
    ("FE", 55.847),
    ("BR", 79.904),
    ("KR", 83.80),
    ("I", 126.904_47),
];

/// `O` or `D/2.014/`.
fn element(n: usize, word: &str) -> Result<(String, f64), SchemeError> {
    let mut parts = word.split('/');
    let name = parts.next().unwrap_or("").to_ascii_uppercase();
    let typed = parts.next().filter(|p| !p.is_empty());
    let mass = match typed {
        Some(v) => number(v).filter(|v| *v > 0.0),
        None => MASSES.iter().find(|m| m.0 == name).map(|m| m.1),
    };
    let mass = mass.ok_or_else(|| {
        at(
            n,
            format!("the mass of the element {name} is not known: write it as {name}/12.3/"),
        )
    })?;
    Ok((name, 1e-3 * mass))
}

/// A number as such files write it: `1.5E+03`, `1.5E 03`, `1.5D3`.
pub(super) fn number(text: &str) -> Option<f64> {
    let own: String = (text.chars().filter(|c| !c.is_whitespace()))
        .map(|c| if matches!(c, 'd' | 'D') { 'E' } else { c })
        .collect();
    // Rust reads "inf" and "nan" too.
    let plain = own.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '+'));
    let v: f64 = own.parse().ok().filter(|_| plain)?;
    v.is_finite().then_some(v)
}
