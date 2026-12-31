// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page of the lists in the material window: friction against partners,
//! and the processes that make parts of the material (docs/design/materials.md,
//! "The window").

use super::rows::{button, table};
use super::values::{number_of, number_text, quality_of, quality_text, QUALITY_TEXTS};
use crate::command::{Cell, Field, Sheet, SheetRow};
use kangal_matdata::{Fitness, FrictionPair, Material, Process, ProcessFit, Unit, Value};

type Refused = Result<(), &'static str>;

pub(super) const FRICTION: &str = "f_matw_friction";
pub(super) const PROCESSES: &str = "f_matw_processes";

/// The chosen row of each table.
#[derive(Default)]
pub(super) struct Pairs {
    pair: Option<usize>,
    process: Option<usize>,
}

fn columns<const N: usize>(names: [&str; N]) -> Vec<String> {
    names.map(String::from).to_vec()
}

fn coefficient(v: &Option<Value>) -> String {
    let v = v
        .as_ref()
        .map(|v| v.in_unit_at(kangal_matdata::ROOM_TEMPERATURE, Unit::One));
    v.and_then(Result::ok).map_or_else(String::new, number_text)
}

/// The coefficient a pair takes its quality and source from.
fn first(p: &FrictionPair) -> Option<&Value> {
    p.sticking.as_ref().or(p.sliding.as_ref())
}

/// `text` as a value in the place of `old`, which gives its marks.
fn typed(old: Option<&Value>, text: &str, unit: Unit) -> Result<Option<Value>, &'static str> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let new = Value::constant(number_of(text)?, unit);
    Ok(Some(match old {
        Some(old) => Value {
            data: new.data,
            unit,
            ..old.clone()
        },
        None => new,
    }))
}

impl Pairs {
    pub fn fields(&self, m: &Material, edit: bool) -> Vec<Field> {
        let (pairs, processes) = (m.friction.len(), m.processes.len());
        vec![
            table(FRICTION, pairs, self.pair),
            button("f_matw_pair_add", edit),
            button("f_matw_pair_remove", edit && pairs > 0),
            table(PROCESSES, processes, self.process),
            button("f_matw_process_add", edit && processes < Process::ALL.len()),
            button("f_matw_process_remove", edit && processes > 0),
        ]
    }

    pub fn select(&mut self, key: &str, row: Option<usize>) {
        match key {
            FRICTION => self.pair = row,
            _ => self.process = row,
        }
    }

    pub fn press(&mut self, m: &mut Material, key: &str) -> Refused {
        /// The chosen row, else the last one.
        fn taken(at: &mut Option<usize>, count: usize) -> Result<usize, &'static str> {
            let last = count.checked_sub(1).ok_or("err_matw_no_row")?;
            Ok(at.take().unwrap_or(last).min(last))
        }
        match key {
            "f_matw_pair_add" => {
                m.friction.push(FrictionPair::default());
                self.pair = Some(m.friction.len() - 1);
            }
            "f_matw_pair_remove" => {
                m.friction.remove(taken(&mut self.pair, m.friction.len())?);
            }
            "f_matw_process_add" => {
                let there = |p: &&Process| m.processes.iter().all(|x| x.process != **p);
                let process = Process::ALL.iter().find(there).ok_or("err_matw_no_row")?;
                m.processes.push(ProcessFit {
                    process: *process,
                    ..ProcessFit::default()
                });
                self.process = Some(m.processes.len() - 1);
            }
            _ => {
                m.processes
                    .remove(taken(&mut self.process, m.processes.len())?);
            }
        }
        Ok(())
    }
}

pub(super) fn sheet(m: &Material, key: &str, edit: bool) -> Sheet {
    match key {
        FRICTION => friction(m, edit),
        _ => processes(m, edit),
    }
}

fn friction(m: &Material, edit: bool) -> Sheet {
    let row = |p: &FrictionPair| {
        let mark = first(p);
        let quality = mark.map_or("", |v| quality_text(v.quality, &v.source));
        let source = mark.map_or("", |v| v.source.as_str());
        SheetRow::of(vec![
            Cell::typed(p.partner.as_str(), edit),
            Cell::typed(p.state.as_str(), edit),
            Cell::typed(coefficient(&p.sticking), edit),
            Cell::typed(coefficient(&p.sliding), edit),
            Cell::chosen(quality, QUALITY_TEXTS, edit && mark.is_some()),
            Cell::typed(source, edit && mark.is_some()),
        ])
    };
    Sheet {
        columns: columns([
            "Against", "Surfaces", "At rest", "Sliding", "Quality", "Source",
        ]),
        rows: m.friction.iter().map(row).collect(),
    }
}

fn processes(m: &Material, edit: bool) -> Sheet {
    let row = |p: &ProcessFit| {
        let wall = p.smallest_wall.as_ref();
        let wall = wall.map(|v| v.in_unit_at(kangal_matdata::ROOM_TEMPERATURE, Unit::Mm));
        let wall = wall
            .and_then(Result::ok)
            .map_or_else(String::new, number_text);
        SheetRow::of(vec![
            Cell::chosen(
                p.process.label(),
                Process::ALL.iter().map(|p| p.label()),
                edit,
            ),
            Cell::chosen(p.fitness.label(), Fitness::ALL.map(Fitness::label), edit),
            Cell::typed(wall, edit),
            Cell::chosen(quality_text(p.quality, &p.source), QUALITY_TEXTS, edit),
            Cell::typed(p.source.as_str(), edit),
        ])
    };
    Sheet {
        columns: columns([
            "Process",
            "Suited",
            "Smallest wall (mm)",
            "Quality",
            "Source",
        ]),
        rows: m.processes.iter().map(row).collect(),
    }
}

/// The user typed `text` into a cell of one of the two tables.
pub(super) fn set(
    m: &mut Material,
    key: &str,
    (row, column): (usize, usize),
    text: &str,
) -> Refused {
    const NO_CELL: &str = "err_field_disabled";
    let trimmed = || text.trim().to_owned();
    if key == FRICTION {
        let p = m.friction.get_mut(row).ok_or(NO_CELL)?;
        match column {
            0 => p.partner = trimmed(),
            1 => p.state = trimmed(),
            2 => p.sticking = typed(first(p), text, Unit::One)?,
            3 => p.sliding = typed(first(p), text, Unit::One)?,
            _ => {
                for v in p.sticking.iter_mut().chain(&mut p.sliding) {
                    match column {
                        4 => v.quality = quality_of(text)?,
                        _ => v.source = trimmed(),
                    }
                }
            }
        }
        return Ok(());
    }
    let p = m.processes.get_mut(row).ok_or(NO_CELL)?;
    match column {
        0 => {
            let named = |p: &&Process| p.label().eq_ignore_ascii_case(text.trim());
            p.process = *Process::ALL.iter().find(named).ok_or("err_matw_choice")?;
        }
        1 => {
            let mut all = Fitness::ALL.into_iter();
            let found = all.find(|f| f.label().eq_ignore_ascii_case(text.trim()));
            p.fitness = found.ok_or("err_matw_choice")?;
        }
        2 => p.smallest_wall = typed(p.smallest_wall.as_ref(), text, Unit::Mm)?,
        3 => p.quality = quality_of(text)?,
        _ => p.source = trimmed(),
    }
    Ok(())
}
