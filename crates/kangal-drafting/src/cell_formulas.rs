// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formulas in the cells of a table (docs/design/drawing-sheets.md, "Tables"):
//! a cell that begins with `=` is worked out from others by their column
//! letter and row number, with + - * /, brackets and SUM, COUNT, MIN and MAX
//! over a stretch of cells. A cell that needs itself, or one that is no
//! number, is refused by its name.

use crate::drafting_symbols::format_number;

/// Why a table cannot be worked out, and the cell it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellFault {
    /// It needs its own value.
    Ring(String),
    /// Its formula cannot be read.
    Formula(String),
    /// It is no number and is needed as one, or is divided by nothing.
    Number(String),
}

impl CellFault {
    /// The text key of the reason.
    pub fn key(&self) -> &'static str {
        match self {
            CellFault::Ring(_) => "err_drw_cell_ring",
            CellFault::Formula(_) => "err_drw_cell_formula",
            CellFault::Number(_) => "err_drw_cell_number",
        }
    }

    pub fn cell(&self) -> &str {
        match self {
            CellFault::Ring(c) | CellFault::Formula(c) | CellFault::Number(c) => c,
        }
    }
}

/// How deep brackets and cells may go into each other.
const DEEP: usize = 200;

/// `B3`, from row and column.
pub fn cell_name(row: usize, col: usize) -> String {
    let letters = crate::drawing::letter(col as u32 + 1);
    format!("{letters}{}", row + 1)
}

/// Row and column of `B3`.
fn cell_place(name: &str) -> Option<(usize, usize)> {
    let split = name.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = name.split_at(split);
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    let col = letters.bytes().try_fold(0usize, |n, b| {
        let b = b.to_ascii_uppercase();
        b.is_ascii_uppercase()
            .then(|| n * 26 + usize::from(b - b'A') + 1)
    })?;
    let row: usize = digits.parse().ok()?;
    Some((row.checked_sub(1)?, col - 1))
}

pub fn is_formula(text: &str) -> bool {
    text.trim_start().starts_with('=')
}

/// Has one of `rows` a formula?
pub fn any(rows: &[Vec<String>]) -> bool {
    rows.iter().flatten().any(|t| is_formula(t))
}

struct Work<'a> {
    rows: &'a [Vec<String>],
    done: Vec<Vec<Option<Result<f64, CellFault>>>>,
    /// The cells being worked out.
    open: Vec<(usize, usize)>,
}

impl Work<'_> {
    fn text(&self, at: (usize, usize)) -> &str {
        let cell = self.rows.get(at.0).and_then(|r| r.get(at.1));
        cell.map_or("", |t| t.trim())
    }

    fn value(&mut self, at: (usize, usize)) -> Result<f64, CellFault> {
        let name = cell_name(at.0, at.1);
        if self.open.contains(&at) {
            return Err(CellFault::Ring(name));
        }
        if let Some(Some(done)) = self.done.get(at.0).and_then(|r| r.get(at.1)) {
            return done.clone();
        }
        let text = self.text(at).to_owned();
        if !is_formula(&text) {
            let number = text.replace(',', ".").parse::<f64>().ok();
            let number = number.filter(|v| v.is_finite());
            return number.ok_or(CellFault::Number(name));
        }
        if self.open.len() >= DEEP {
            return Err(CellFault::Formula(name));
        }
        self.open.push(at);
        let mut read = Reader {
            text: text[1..].as_bytes(),
            at: 0,
            deep: 0,
            name: &name,
        };
        let value = read.whole(self);
        self.open.pop();
        let value = value.and_then(|v| match v.is_finite() {
            true => Ok(v),
            false => Err(CellFault::Number(name.clone())),
        });
        if let Some(cell) = self.done.get_mut(at.0).and_then(|r| r.get_mut(at.1)) {
            *cell = Some(value.clone());
        }
        value
    }
}

/// Reads one formula and works it out on the way.
struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    deep: usize,
    name: &'a str,
}

impl Reader<'_> {
    fn fault(&self) -> CellFault {
        CellFault::Formula(self.name.to_owned())
    }

    fn peek(&mut self) -> Option<u8> {
        while self.text.get(self.at) == Some(&b' ') {
            self.at += 1;
        }
        self.text.get(self.at).copied()
    }

    fn takes(&mut self, c: u8) -> bool {
        let is = self.peek() == Some(c);
        self.at += usize::from(is);
        is
    }

    fn needs(&mut self, c: u8) -> Result<(), CellFault> {
        match self.takes(c) {
            true => Ok(()),
            false => Err(self.fault()),
        }
    }

    fn whole(&mut self, w: &mut Work) -> Result<f64, CellFault> {
        let v = self.sum(w)?;
        match self.peek() {
            None => Ok(v),
            Some(_) => Err(self.fault()),
        }
    }

    fn sum(&mut self, w: &mut Work) -> Result<f64, CellFault> {
        let mut v = self.product(w)?;
        loop {
            if self.takes(b'+') {
                v += self.product(w)?;
            } else if self.takes(b'-') {
                v -= self.product(w)?;
            } else {
                return Ok(v);
            }
        }
    }

    fn product(&mut self, w: &mut Work) -> Result<f64, CellFault> {
        let mut v = self.single(w)?;
        loop {
            if self.takes(b'*') {
                v *= self.single(w)?;
            } else if self.takes(b'/') {
                v /= self.single(w)?;
            } else {
                return Ok(v);
            }
        }
    }

    fn single(&mut self, w: &mut Work) -> Result<f64, CellFault> {
        self.deep += 1;
        if self.deep > DEEP {
            return Err(self.fault());
        }
        let v = self.one(w);
        self.deep -= 1;
        v
    }

    fn one(&mut self, w: &mut Work) -> Result<f64, CellFault> {
        if self.takes(b'-') {
            return Ok(-self.single(w)?);
        }
        if self.takes(b'(') {
            let v = self.sum(w)?;
            self.needs(b')')?;
            return Ok(v);
        }
        let word = self.word();
        if word.is_empty() {
            return Err(self.fault());
        }
        if word.as_bytes()[0].is_ascii_alphabetic() {
            if self.takes(b'(') {
                let v = self.over_cells(w, &word.to_ascii_uppercase())?;
                self.needs(b')')?;
                return Ok(v);
            }
            let at = cell_place(&word).ok_or_else(|| self.fault())?;
            return w.value(at);
        }
        word.parse().map_err(|_| self.fault())
    }

    /// The next letters, digits and points.
    fn word(&mut self) -> String {
        self.peek();
        let from = self.at;
        while (self.text.get(self.at)).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'.') {
            self.at += 1;
        }
        String::from_utf8_lossy(&self.text[from..self.at]).into_owned()
    }

    /// `B1:B4`, or several of these with commas; cells with a text are passed
    /// over, as a heading in the column is.
    fn over_cells(&mut self, w: &mut Work, what: &str) -> Result<f64, CellFault> {
        let mut found = Vec::new();
        loop {
            let from = self.word();
            let from = cell_place(&from).ok_or_else(|| self.fault())?;
            let to = if self.takes(b':') {
                let to = self.word();
                cell_place(&to).ok_or_else(|| self.fault())?
            } else {
                from
            };
            // Beyond the table there is nothing to look at.
            let last = w.rows.iter().map(Vec::len).max().unwrap_or(0);
            let rows = from.0.min(to.0)..(from.0.max(to.0) + 1).min(w.rows.len());
            for r in rows {
                for c in from.1.min(to.1)..(from.1.max(to.1) + 1).min(last) {
                    match w.value((r, c)) {
                        Ok(v) => found.push(v),
                        Err(CellFault::Number(_)) if !is_formula(w.text((r, c))) => {}
                        Err(e) => return Err(e),
                    }
                }
            }
            if !self.takes(b',') {
                break;
            }
        }
        let best = |f: fn(f64, f64) -> f64| {
            let nothing = CellFault::Number(self.name.to_owned());
            found.iter().copied().reduce(f).ok_or(nothing)
        };
        match what {
            "SUM" => Ok(found.iter().sum()),
            "COUNT" => Ok(found.len() as f64),
            "MIN" => best(f64::min),
            "MAX" => best(f64::max),
            _ => Err(self.fault()),
        }
    }
}

/// `rows` with their formulas worked out, and what is wrong with those that
/// cannot be: these say `?` and the name of the cell at fault.
pub fn worked_out(rows: &[Vec<String>]) -> (Vec<Vec<String>>, Vec<CellFault>) {
    let mut work = Work {
        rows,
        done: rows.iter().map(|r| vec![None; r.len()]).collect(),
        open: Vec::new(),
    };
    let mut faults: Vec<CellFault> = Vec::new();
    let mut out = rows.to_vec();
    for (r, row) in out.iter_mut().enumerate() {
        for (c, text) in row.iter_mut().enumerate() {
            if !is_formula(text) {
                continue;
            }
            *text = match work.value((r, c)) {
                Ok(v) => format_number(v, 0.001, '.'),
                Err(e) => {
                    let said = format!("? {}", e.cell());
                    if !faults.contains(&e) {
                        faults.push(e);
                    }
                    said
                }
            };
        }
    }
    (out, faults)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(cells: &[&str]) -> Vec<Vec<String>> {
        // In column B, below each other.
        let row = |t: &&str| vec![String::new(), (*t).to_owned()];
        cells.iter().map(row).collect()
    }

    fn column(cells: &[&str]) -> Vec<String> {
        let (out, _) = worked_out(&rows(cells));
        out.into_iter().map(|mut r| r.remove(1)).collect()
    }

    #[test]
    fn cells_are_worked_out_from_others() {
        assert_eq!(
            column(&["12", "=B1*2.5", "=SUM(B1:B2)"]),
            ["12", "30", "42"]
        );
        assert_eq!(column(&["=B2+1", "=B3*2", "4"]), ["9", "8", "4"]);
        let many = ["Mass", "2", "3.5", "=SUM(B1:B3)", "=count(B1:B3)"];
        assert_eq!(column(&many)[3..], ["5.5", "2"]);
        let more = ["7", "=-(B1-3)/2", "=MAX(B1:B2)", "=MIN(B1,B2)"];
        assert_eq!(column(&more)[1..], ["-2", "7", "-2"]);
    }

    #[test]
    fn a_ring_is_told_by_its_cell() {
        let all = rows(&["12", "=B1*2.5", "=SUM(B1:B2)", "=B3+B4"]);
        let (out, faults) = worked_out(&all);
        assert_eq!(faults, [CellFault::Ring("B4".into())]);
        assert_eq!(out[3][1], "? B4");
        assert_eq!(out[2][1], "42");
    }

    #[test]
    fn what_cannot_be_read_is_refused() {
        let of = |t: &str| worked_out(&rows(&["steel", t])).1;
        assert_eq!(of("=B1+1"), [CellFault::Number("B1".into())]);
        assert_eq!(of("=1/0"), [CellFault::Number("B2".into())]);
        for bad in [
            "=", "=2+", "=(2", "=SUM(", "=SUM(2)", "=2 3", "=FOO(B1)", "=\u{e9}",
        ] {
            assert_eq!(of(bad), [CellFault::Formula("B2".into())], "{bad}");
        }
        assert!(of("").is_empty());
    }
}
