// SPDX-License-Identifier: AGPL-3.0-or-later
//! A condensed part as one text: matrix files one after the other, each
//! complete in itself from its line `%%MatrixMarket` to the next one, and
//! named by the comment `% name:` under it. Other programs take the matrices,
//! this one takes all of it back.

use crate::bending::Place;
use crate::market::{matrix_text, read_matrix, read_table, table_text};
use crate::{Bending, CondenseError, Full, StateForm};

/// What is kept of a condensed part; units: N, mm, t, s, rad.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stored {
    /// Its places, each with its name and where it is: the first unknowns,
    /// three ways and three turns of each.
    pub places: Vec<(String, [f64; 3])>,
    pub stiffness: Full,
    pub mass: Full,
    pub damping: Full,
    /// The part of the critical damping `damping` was made with.
    pub ratio: f64,
    pub bending: Option<Bending>,
    /// For other programs; it is not read back.
    pub state: Option<StateForm>,
}

const START: &str = "%%MatrixMarket";
const NAME: &str = "% name:";
const PLACE: &str = "% place:";

fn unreadable() -> CondenseError {
    CondenseError::Unreadable("it is no condensed part".into())
}

/// The numbers of a row as an array of fixed length.
fn few<const N: usize>(row: &[f64]) -> Result<[f64; N], CondenseError> {
    row.try_into().map_err(|_| unreadable())
}

/// Triples one after the other.
fn threes(row: &[f64], count: usize) -> Result<Vec<[f64; 3]>, CondenseError> {
    if row.len() != 3 * count {
        return Err(unreadable());
    }
    row.chunks_exact(3).map(few).collect()
}

impl Stored {
    pub fn text(&self) -> String {
        let named = |name: &str| format!("name: {name}");
        let units = "N, mm, t, s, rad";
        let rows = "rows: three ways and three turns of each place, then the motions";
        let mut out = String::new();
        for (name, m) in [
            ("stiffness", &self.stiffness),
            ("mass", &self.mass),
            ("damping", &self.damping),
        ] {
            let notes = [named(name), units.into(), rows.into()];
            out += &matrix_text(m, &notes);
        }
        let mut notes = vec![named("places")];
        let names = self.places.iter().map(|p| p.0.lines().next().unwrap_or(""));
        notes.extend(names.map(|n| format!("place: {n}")));
        let at: Vec<Vec<f64>> = self.places.iter().map(|p| p.1.to_vec()).collect();
        out += &table_text(&at, 3, &notes);
        let mut table = |name: &str, rows: &[Vec<f64>], columns: usize| {
            out += &table_text(rows, columns, &[named(name)]);
        };
        table("damping ratio", &[vec![self.ratio]], 1);
        if let Some(b) = &self.bending {
            let n = b.squares.len();
            let mut body = vec![b.mass];
            body.extend(b.centre);
            body.extend(b.inertia.iter().flatten());
            table("body", &[body], 13);
            table("squares", &[b.squares.clone()], n);
            let nine =
                |all: &[[f64; 9]]| -> Vec<Vec<f64>> { all.iter().map(|m| m.to_vec()).collect() };
            table("first sums", &nine(&b.first), 9);
            table("second sums", &nine(&b.second), 9);
            let fulls =
                |all: &[Full]| -> Vec<Vec<f64>> { all.iter().map(|m| m.values.clone()).collect() };
            table("pulls", &fulls(&b.pulls), n * n);
            for p in &b.places {
                table("place at", &[p.at.to_vec()], 3);
                table("place ways", &[p.ways.concat()], 3 * n);
                table("place turns", &[p.turns.concat()], 3 * n);
                table("place nearer", &fulls(&p.nearer), n * n);
            }
        }
        if let Some(s) = &self.state {
            table("state A", &s.a, s.states);
            table("state B", &s.b, s.pushed.len());
            table("state C", &s.c, s.states);
            table("state D", &s.d, s.pushed.len());
        }
        out
    }

    pub fn read(text: &str) -> Result<Stored, CondenseError> {
        let mut starts: Vec<usize> = text.match_indices(START).map(|m| m.0).collect();
        starts.push(text.len());
        let mut parts = Vec::new();
        for w in starts.windows(2) {
            let own = &text[w[0]..w[1]];
            let name = own.lines().find_map(|l| l.strip_prefix(NAME));
            parts.push((name.unwrap_or_default().trim(), own));
        }
        let all = |name: &'static str| {
            let own = parts.iter().filter(move |p| p.0 == name);
            own.map(|p| p.1)
        };
        let one = |name: &'static str| all(name).next().ok_or_else(unreadable);
        let table = |name: &'static str| read_table(one(name)?);
        let matrix = |name: &'static str| read_matrix(one(name)?);

        let at = one("places")?;
        let names = at.lines().filter_map(|l| l.strip_prefix(PLACE));
        let names: Vec<String> = names.map(|n| n.trim().to_owned()).collect();
        let at = read_table(at)?;
        if names.len() != at.len() {
            return Err(unreadable());
        }
        let places = names.into_iter().zip(&at);
        let places: Vec<(String, [f64; 3])> = places
            .map(|(n, at)| Ok((n, few(at)?)))
            .collect::<Result<_, CondenseError>>()?;
        let mut out = Stored {
            stiffness: matrix("stiffness")?,
            mass: matrix("mass")?,
            damping: matrix("damping")?,
            ratio: few::<1>(&table("damping ratio")?.concat())?[0],
            places,
            bending: None,
            state: None,
        };
        let size = out.mass.size;
        let same = out.stiffness.size == size && out.damping.size == size;
        if !same || size < 6 * out.places.len() {
            return Err(unreadable());
        }
        if all("body").next().is_none() {
            return Ok(out);
        }
        let row = |name: &'static str| table(name)?.pop().ok_or_else(unreadable);
        let body: [f64; 13] = few(&row("body")?)?;
        let squares = row("squares")?;
        let n = squares.len();
        let nine = |name: &'static str| -> Result<Vec<[f64; 9]>, CondenseError> {
            table(name)?.iter().map(|r| few(r)).collect()
        };
        let fulls = |rows: Vec<Vec<f64>>| -> Result<Vec<Full>, CondenseError> {
            let one = |values: Vec<f64>| match values.len() == n * n {
                true => Ok(Full { size: n, values }),
                false => Err(unreadable()),
            };
            rows.into_iter().map(one).collect()
        };
        let mut bent = Vec::with_capacity(out.places.len());
        let of = all("place at").zip(all("place ways"));
        let of = of.zip(all("place turns").zip(all("place nearer")));
        for ((at, ways), (turns, nearer)) in of {
            let line = |text: &str| read_table(text)?.pop().ok_or_else(unreadable);
            bent.push(Place {
                at: few(&line(at)?)?,
                ways: threes(&line(ways)?, n)?,
                turns: threes(&line(turns)?, n)?,
                nearer: fulls(read_table(nearer)?)?,
            });
        }
        let (first, second) = (nine("first sums")?, nine("second sums")?);
        if (first.len(), second.len(), bent.len()) != (n, n * n, out.places.len()) {
            return Err(unreadable());
        }
        out.bending = Some(Bending {
            mass: body[0],
            centre: [body[1], body[2], body[3]],
            inertia: [0, 1, 2].map(|r| [0, 1, 2].map(|c| body[4 + 3 * r + c])),
            squares,
            slowed: 0,
            first,
            second,
            pulls: fulls(table("pulls")?)?,
            places: bent,
            shapes: Vec::new(),
        });
        Ok(out)
    }
}
