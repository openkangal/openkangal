// SPDX-License-Identifier: AGPL-3.0-or-later
//! The section REACTIONS: a line with the reaction and its three numbers, and lines below it
//! that say more. What is not understood is refused by its name, never passed over.

use super::super::rates::{Arrhenius, Back, FallOff, Step, Third, Troe};
use super::super::Species;
use super::{at, begins, number, Row, SchemeError};

/// cal/(mol K)
const CALORIES: f64 = 1.987_204_259;
/// J in a calorie.
const JOULES: f64 = 4.184;
/// J in an electron volt, for a mol.
const VOLTS: f64 = 96_485.332;
/// So far off a reaction may be with its atoms.
const ROUNDED: f64 = 1e-3;

/// What the numbers of the file are in.
#[derive(Clone, Copy)]
struct Units {
    /// K in one of its energies.
    energy: f64,
    /// Its amounts count particles and not mol.
    particles: bool,
}

fn units(row: &Row) -> Result<Units, SchemeError> {
    let mut out = Units {
        energy: 1.0 / CALORIES,
        particles: false,
    };
    for word in row.text().split_whitespace().skip(1) {
        match word.to_ascii_uppercase().as_str() {
            "CAL/MOLE" | "CAL/MOL" | "MOLES" | "MOLE" => {}
            "KCAL/MOLE" | "KCAL/MOL" => out.energy = 1e3 / CALORIES,
            "JOULES/MOLE" | "J/MOLE" | "J/MOL" => out.energy = 1.0 / JOULES / CALORIES,
            "KJOULES/MOLE" | "KJOU/MOLE" | "KJ/MOLE" | "KJ/MOL" => {
                out.energy = 1e3 / JOULES / CALORIES;
            }
            "KELVINS" | "KELVIN" => out.energy = 1.0,
            "EVOLTS" => out.energy = VOLTS / JOULES / CALORIES,
            "MOLECULES" | "MOLEC" => out.particles = true,
            other => {
                return Err(at(row.n, format!("the unit {other} is not known")));
            }
        }
    }
    Ok(out)
}

/// `three` for amounts in mol/m³; `order`: how many of them are multiplied.
fn rate(three: [f64; 3], order: f64, units: Units) -> Arrhenius {
    // 1 mol/m³ is 1e-6 mol/cm³.
    let mut one = 1e-6f64;
    if units.particles {
        one *= 6.022_140_76e23;
    }
    Arrhenius {
        factor: three[0] * one.powf(order - 1.0),
        power: three[1],
        cold: three[2] * units.energy,
    }
}

/// The other gas a reaction needs, as its line writes it.
#[derive(Clone, Debug, PartialEq)]
enum Other {
    None,
    /// `+M`
    Any,
    /// `(+M)`, or one gas alone by its place.
    FallOff(Option<usize>),
}

struct Side {
    /// Sorted, each gas once.
    gases: Vec<(usize, f64)>,
    other: Other,
}

fn side(n: usize, text: &str, gases: &[Species]) -> Result<Side, SchemeError> {
    let mut text = text.to_owned();
    let mut other = Other::None;
    if let Some(from) = text.find("(+") {
        let to = text[from..].find(')').map(|i| from + i);
        let to = to.ok_or_else(|| at(n, "a bracket is not closed"))?;
        let name = text[from + 2..to].trim().to_owned();
        other = Other::FallOff(match name.as_str() {
            "M" => None,
            name => Some(place(gases, name).ok_or_else(|| unknown(n, name))?),
        });
        text.replace_range(from..=to, "");
    }
    let mut all: Vec<(usize, f64)> = Vec::new();
    for term in text.split('+').map(str::trim) {
        if term.is_empty() {
            return Err(at(n, "a gas is missing beside a +"));
        }
        if term == "M" {
            if other != Other::None {
                return Err(at(n, "M stands there twice"));
            }
            other = Other::Any;
            continue;
        }
        let (g, count) = counted(gases, term).ok_or_else(|| unknown(n, term))?;
        match all.iter_mut().find(|o| o.0 == g) {
            Some(o) => o.1 += count,
            None => all.push((g, count)),
        }
    }
    all.sort_by_key(|o| o.0);
    Ok(Side { gases: all, other })
}

fn unknown(n: usize, name: &str) -> SchemeError {
    at(n, format!("the gas {name} is not among the SPECIES"))
}

fn place(gases: &[Species], name: &str) -> Option<usize> {
    gases.iter().position(|g| g.name == name)
}

/// `OH`, `2OH`, `0.5 O2`: a name may begin with a digit too, so the whole goes first.
fn counted(gases: &[Species], term: &str) -> Option<(usize, f64)> {
    if let Some(g) = place(gases, term) {
        return Some((g, 1.0));
    }
    let ends = term.char_indices().skip(1).map(|c| c.0);
    let split = ends.take_while(|i| {
        let head = &term[..*i];
        head.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    });
    // The longest number a name is left behind of.
    let found = split.filter_map(|i| {
        let count = term[..i].parse::<f64>().ok().filter(|c| *c > 0.0)?;
        Some((place(gases, term[i..].trim())?, count))
    });
    found.last()
}

/// The keyword of a line below a reaction with what stands between its strokes; a line of
/// helping gases has many of them.
fn told(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut parts = text.split('/');
    while let Some(name) = parts.next() {
        let name = name.trim().to_ascii_uppercase();
        let own = parts.next().unwrap_or("").trim().to_owned();
        if !name.is_empty() {
            out.push((name, own));
        }
    }
    out
}

fn numbers(n: usize, text: &str) -> Result<Vec<f64>, SchemeError> {
    let one = |w: &str| number(w).ok_or_else(|| at(n, format!("{w} is no number")));
    text.split_whitespace().map(one).collect()
}

fn three(n: usize, text: &str, of: &str) -> Result<[f64; 3], SchemeError> {
    numbers(n, text)?
        .try_into()
        .map_err(|_| at(n, format!("{of} takes three numbers")))
}

/// A step while the lines below it are read.
struct Open {
    n: usize,
    step: Step,
    other: Other,
    /// How many amounts go together in its rate forth and back, without other gas.
    orders: [f64; 2],
    helps: Vec<f64>,
    low: Option<Arrhenius>,
    shape: Option<Troe>,
    /// It is said to stand there twice.
    doubled: bool,
}

impl Open {
    fn more(
        &mut self,
        row: &Row,
        units: Units,
        gases: &[Species],
        remarks: &mut Vec<String>,
    ) -> Result<(), SchemeError> {
        let n = row.n;
        let text = row.text();
        let word = text.split(|c: char| c == '/' || c.is_whitespace()).next();
        let word = word.unwrap_or("").to_ascii_uppercase();
        if matches!(word.as_str(), "DUP" | "DUPLICATE") {
            self.doubled = true;
            return Ok(());
        }
        for (name, own) in told(text) {
            match name.as_str() {
                "LOW" => {
                    if !matches!(self.other, Other::FallOff(_)) {
                        return Err(at(n, "LOW belongs to a reaction with (+M)"));
                    }
                    self.low = Some(rate(three(n, &own, "LOW")?, self.orders[0] + 1.0, units));
                }
                "TROE" => {
                    let v = numbers(n, &own)?;
                    let (share, third, first, second) = match v[..] {
                        [a, b, c] => (a, b, c, None),
                        [a, b, c, d] => (a, b, c, Some(d)),
                        _ => return Err(at(n, "TROE takes three or four numbers")),
                    };
                    if third == 0.0 || first == 0.0 {
                        return Err(at(n, "the temperatures of TROE are not 0"));
                    }
                    self.shape = Some(Troe {
                        share,
                        third,
                        first,
                        second,
                    });
                }
                "REV" => {
                    let own = three(n, &own, "REV")?;
                    if self.step.back == Back::None {
                        return Err(at(n, "REV belongs to a reaction that goes back"));
                    }
                    let extra = f64::from(u8::from(self.other == Other::Any));
                    self.step.back = Back::Own(rate(own, self.orders[1] + extra, units));
                }
                "SRI" | "HIGH" | "PLOG" | "CHEB" | "TCHEB" | "PCHEB" | "LT" | "RLT" | "FORD"
                | "RORD" | "UNITS" | "XSMI" | "MOME" | "JAN" | "FIT1" | "TDEP" | "EXCI" => {
                    return Err(at(
                        n,
                        format!(
                            "{name} is not known here, and leaving it out would change the rate"
                        ),
                    ));
                }
                gas => {
                    let times = number(&own).ok_or_else(|| {
                        at(
                            n,
                            format!(
                                "{gas} is neither a word of such files nor a gas with a number"
                            ),
                        )
                    })?;
                    if self.other == Other::None {
                        return Err(at(n, "helping gases belong to a reaction with M"));
                    }
                    match place(gases, gas) {
                        Some(g) => self.helps[g] = times,
                        None => {
                            let said = format!(
                                "Helping gases that are not among the SPECIES are left out: {gas}."
                            );
                            if !remarks.contains(&said) {
                                remarks.push(said);
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn closed(self) -> Result<(usize, Step, bool), SchemeError> {
        let mut step = self.step;
        step.third = match self.other {
            Other::None => Third::None,
            Other::Any => Third::Any(self.helps),
            Other::FallOff(only) => {
                let low = self
                    .low
                    .ok_or_else(|| at(self.n, format!("{} has (+M) and no line LOW", step.text)))?;
                let helps = match only {
                    None => self.helps,
                    Some(g) => (0..self.helps.len())
                        .map(|i| f64::from(u8::from(i == g)))
                        .collect(),
                };
                if !(step.forth.factor > 0.0 && low.factor > 0.0) {
                    return Err(at(self.n, "a rate that falls off is above 0"));
                }
                Third::FallOff(
                    FallOff {
                        low,
                        shape: self.shape,
                    },
                    helps,
                )
            }
        };
        Ok((self.n, step, self.doubled))
    }
}

/// The line of a reaction: its text and its three numbers.
fn begin(row: &Row, units: Units, gases: &[Species]) -> Result<Open, SchemeError> {
    let n = row.n;
    let words: Vec<&str> = row.text().split_whitespace().collect();
    let cut = words.len().saturating_sub(3);
    let own = numbers(n, &words[cut..].join(" ")).ok();
    let own: Option<[f64; 3]> = own.and_then(|v| v.try_into().ok());
    let own = own.ok_or_else(|| at(n, "a reaction ends with three numbers: A, b and E"))?;
    let text = words[..cut].join("").to_ascii_uppercase();
    let (sign, back) = match () {
        _ if text.contains("<=>") => ("<=>", Back::Balance),
        _ if text.contains("=>") => ("=>", Back::None),
        _ if text.contains('=') => ("=", Back::Balance),
        _ => return Err(at(n, "a reaction has =, <=> or => between its sides")),
    };
    let (left, right) = text.split_once(sign).unwrap_or(("", ""));
    let (left, right) = (side(n, left, gases)?, side(n, right, gases)?);
    if left.other != right.other {
        return Err(at(n, "M stands on one side alone"));
    }
    let order = |s: &Side| s.gases.iter().map(|g| g.1).sum::<f64>();
    let orders = [order(&left), order(&right)];
    let extra = f64::from(u8::from(left.other == Other::Any));
    Ok(Open {
        n,
        step: Step {
            forth: rate(own, orders[0] + extra, units),
            text,
            takes: left.gases,
            makes: right.gases,
            back,
            third: Third::None,
        },
        other: left.other,
        orders,
        helps: vec![1.0; gases.len()],
        low: None,
        shape: None,
        doubled: false,
    })
}

pub(super) fn read(
    rows: &[Row],
    elements: &[(String, f64)],
    gases: &[Species],
    remarks: &mut Vec<String>,
) -> Result<Vec<Step>, SchemeError> {
    let mut now = Units {
        energy: 1.0 / CALORIES,
        particles: false,
    };
    let mut all: Vec<(usize, Step, bool)> = Vec::new();
    let mut open: Option<Open> = None;
    for row in rows {
        let text = row.text();
        let first = text.split_whitespace().next().unwrap_or("");
        if begins(first).is_some() {
            now = units(row)?;
            continue;
        }
        if text.contains('=') {
            if let Some(done) = open.replace(begin(row, now, gases)?) {
                all.push(done.closed()?);
            }
            continue;
        }
        let of = open
            .as_mut()
            .ok_or_else(|| at(row.n, format!("{first} stands before the first reaction")))?;
        of.more(row, now, gases, remarks)?;
    }
    if let Some(done) = open {
        all.push(done.closed()?);
    }
    for (n, step, _) in &all {
        keeps_atoms(*n, step, elements, gases)?;
    }
    twice(&all)?;
    Ok(all.into_iter().map(|s| s.1).collect())
}

fn keeps_atoms(
    n: usize,
    step: &Step,
    elements: &[(String, f64)],
    gases: &[Species],
) -> Result<(), SchemeError> {
    for (e, (name, _)) in elements.iter().enumerate() {
        let left: f64 = step.changes().map(|(g, m)| m * gases[g].atoms[e]).sum();
        if left.abs() > ROUNDED {
            return Err(at(
                n,
                format!("{} does not keep its atoms of {name}", step.text),
            ));
        }
    }
    Ok(())
}

/// Steps that stand there twice without saying so.
fn twice(all: &[(usize, Step, bool)]) -> Result<(), SchemeError> {
    let kind = |t: &Third| match t {
        Third::None => 0,
        Third::Any(_) => 1,
        Third::FallOff(..) => 2,
    };
    let same = |a: &Step, b: &Step| {
        let turned = a.back != Back::None || b.back != Back::None;
        kind(&a.third) == kind(&b.third)
            && ((a.takes == b.takes && a.makes == b.makes)
                || (turned && a.takes == b.makes && a.makes == b.takes))
    };
    for (i, (n, step, doubled)) in all.iter().enumerate() {
        let first = all[..i].iter().find(|o| same(&o.1, step));
        let Some((before, other, also)) = first else {
            continue;
        };
        // One gas alone may help beside all of them.
        let helps_unlike = match (&other.third, &step.third) {
            (Third::Any(a), Third::Any(b)) | (Third::FallOff(_, a), Third::FallOff(_, b)) => a != b,
            _ => false,
        };
        if !(*doubled && *also) && !helps_unlike {
            return Err(at(
                *n,
                format!(
                    "{} stands in line {before} already: write DUPLICATE below both if that is \
                     meant",
                    step.text
                ),
            ));
        }
    }
    Ok(())
}
