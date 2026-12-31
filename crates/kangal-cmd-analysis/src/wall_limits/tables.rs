// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the checks of walls gave, as tables and words.

use super::Checked;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::i18n::tr;
use crate::picture::Words;
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;
use kangal_walls::{Bending, Found, OneNumber, Rules, Stress};

/// Tells `Checked` in the words of the user.
pub(crate) struct Told<'a> {
    pub(crate) checked: &'a Checked,
    pub(crate) rules: &'a Rules,
    pub(crate) words: &'a Words<'a>,
}

impl Told<'_> {
    fn t(&self, key: &'static str) -> &'static str {
        tr(self.words.lang, key)
    }

    /// Every check at every line, counted from 1, the fullest first.
    fn all(&self) -> Vec<(usize, &Found)> {
        let mut out: Vec<(usize, &Found)> = Vec::new();
        for (i, line) in self.checked.lines.iter().enumerate() {
            if let Ok(at) = line {
                out.extend(at.found.iter().map(|f| (i + 1, f)));
            }
        }
        out.sort_by(|a, b| b.1.share().total_cmp(&a.1.share()));
        out
    }

    /// The line of the fullest check, from 0.
    pub(crate) fn worst_line(&self) -> Option<usize> {
        self.all().first().map(|(line, _)| line - 1)
    }

    pub(crate) fn table(&self) -> Table {
        let f = self.words.format;
        let heads = vec![
            self.t("wall_col_check").to_owned(),
            self.t("wall_col_line").to_owned(),
            self.t("wall_col_sum").to_owned(),
            self.t("wall_col_end").to_owned(),
            head(self.t("wall_col_value"), f, Q::Pressure),
            head(self.t("wall_col_limit"), f, Q::Pressure),
            format!("{} (%)", self.t("wall_col_share")),
            self.t("wall_col_grow").to_owned(),
        ];
        let row = |(line, found): &(usize, &Found)| {
            let end = match found.at_end {
                true => "wall_at_end",
                false => "wall_at_start",
            };
            vec![
                Cell::text(found.check.clone()),
                Cell::of(f, Q::Real, *line as f64),
                Cell::text(found.sum.clone()),
                Cell::text(self.t(end)),
                Cell::of(f, Q::Pressure, found.value),
                Cell::of(f, Q::Pressure, found.limit),
                Cell::percent(found.share()),
                match found.value > 0.0 {
                    true => Cell::of(f, Q::Real, found.limit / found.value),
                    false => Cell::text("-"),
                },
            ]
        };
        let rows = self.all().iter().map(row).collect();
        Table { heads, rows }
    }

    /// The parts of every load at line `i`, from 0, as one number each.
    pub(crate) fn parts(&self, i: usize) -> Table {
        let Some(Ok(at)) = self.checked.lines.get(i) else {
            return Table::default();
        };
        let f = self.words.format;
        let stress = |key| head(self.t(key), f, Q::Pressure);
        let heads = vec![
            self.t("wall_col_load").to_owned(),
            stress("ana_membrane"),
            stress("wall_col_bent_start"),
            stress("wall_col_bent_end"),
            stress("wall_col_peak_start"),
            stress("wall_col_peak_end"),
            head(self.t("wall_col_warm"), f, Q::Temperature),
        ];
        let add = |a: &Stress, b: &Stress, times: f64| -> Stress {
            std::array::from_fn(|i| a[i] + times * b[i])
        };
        let of = |s: &Stress| Cell::of(f, Q::Pressure, self.rules.number.of(s));
        let row = |(l, total): (&kangal_walls::LoadCase, &[Stress; 2])| {
            let counted = |end: usize| add(&l.mean, &self.rules.bending.of(&l.bending[end]), 1.0);
            // The peak is what the whole split leaves over.
            let peak = |end: usize| {
                let joined = add(&l.mean, &l.bending[end], 1.0);
                add(&total[end], &joined, -1.0)
            };
            vec![
                Cell::text(l.group.clone()),
                of(&l.mean),
                of(&counted(0)),
                of(&counted(1)),
                of(&peak(0)),
                of(&peak(1)),
                Cell::of(f, Q::Temperature, l.celsius + ZERO_CELSIUS),
            ]
        };
        let rows = at.read.loads.iter().zip(&at.read.total);
        let rows = rows.map(row).collect();
        Table { heads, rows }
    }

    /// How it went: the fullest check, or that nothing was checked.
    pub(crate) fn verdict(&self) -> Option<String> {
        let all = self.all();
        let (line, found) = all.first()?;
        let key = match found.share() <= 1.0 {
            true => "wall_holds",
            false => "wall_too_much",
        };
        let percent = format!("{:.1}", 100.0 * found.share());
        let filled = [percent, found.check.clone(), line.to_string()];
        let text = self.t(key).to_owned();
        Some(filled.iter().fold(text, |t, v| t.replacen("{}", v, 1)))
    }

    /// Whose limits they are and how the numbers are made.
    pub(crate) fn by(&self) -> String {
        let number = match self.rules.number {
            OneNumber::Mises => "wall_by_mises",
            OneNumber::Shear => "wall_by_shear",
        };
        let bending = match self.rules.bending {
            Bending::Strict => "wall_by_strict",
            Bending::All => "wall_by_all",
        };
        let name = [self.rules.name.trim(), self.rules.edition.trim()];
        let name: Vec<&str> = name.into_iter().filter(|t| !t.is_empty()).collect();
        format!(
            "{}. {} {}",
            name.join(", "),
            self.t(number),
            self.t(bending)
        )
    }

    /// What is doubtful or left out, each once.
    pub(crate) fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (i, line) in self.checked.lines.iter().enumerate() {
            let line_name = format!("{} {}", self.t("wall_col_line"), i + 1);
            match line {
                Err(why) => out.push(format!("{line_name}: {why}")),
                Ok(at) => {
                    let doubts = at.read.doubts.iter();
                    out.extend(doubts.map(|d| format!("{line_name}: {}", self.t(d))));
                    if at.found.is_empty() {
                        out.push(format!("{line_name}: {}", self.t("wall_no_check")));
                    }
                }
            }
        }
        if !self.checked.missing.is_empty() {
            let names = self.checked.missing.join(", ");
            out.push(self.t("wall_missing").replacen("{}", &names, 1));
        }
        out
    }
}
