// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Edit Joint for the law of a command: a formula of `t`, or a
//! table over time or over the command of another joint (docs/design/kinematics.md "Laws").

use crate::command::{Field, FieldValue, ListRow, Sheet};
use crate::i18n::{tr, Lang};
use crate::kinematics::time_table::{Between, Over, TimeTable};
use crate::kinematics::{Drive, Joint, JointId, Motion};
use crate::units::{NumberFormat, Quantity};
use kangal_cmd_base::commands::pair_table::{self, Pairs};

pub(super) const BY: &str = "f_kin_law_by";
pub(super) const TABLE: &str = "f_kin_table";
pub(super) const ADD: &str = "f_kin_table_add";
pub(super) const REMOVE: &str = "f_kin_table_remove";
const WAY: &str = "f_kin_table_way";
const AGAIN: &str = "f_kin_table_again";
pub(super) const NOTE: &str = "f_kin_table_note";
/// The list of the joints a table can go over.
pub(super) const LEAD: &str = "f_kin_table_lead";
/// The last is offered where there is another joint to go over.
const BYS: &[&str] = &["kin_law_formula", "kin_law_table", "kin_law_table_over"];

/// A joint whose command a table can go over: its name and that command.
#[derive(Clone, Debug)]
pub(super) struct Lead {
    pub joint: JointId,
    pub name: String,
    pub drive: Drive,
}

/// Those of the joints `all` a table of `j` can go over.
pub(super) fn leads(all: &[Joint], j: &Joint) -> Vec<Lead> {
    let over = |k: &Joint| k.table.as_ref().and_then(|t| t.over);
    // One that others go over cannot go over another itself.
    if all.iter().filter_map(over).any(|o| o.joint == j.id) {
        return Vec::new();
    }
    let lead = |k: &Joint| {
        Some(Lead {
            joint: k.id,
            name: k.name.clone(),
            drive: k.command?,
        })
    };
    let others = all.iter().filter(|k| k.id != j.id && over(k).is_none());
    others.filter_map(lead).collect()
}

/// The rows of the list of `leads`.
pub(super) fn lead_rows(leads: &[Lead]) -> Vec<ListRow> {
    leads.iter().map(|l| ListRow::plain(&l.name)).collect()
}

/// The table's columns for the command of `j`.
fn pairs(j: &Joint) -> Pairs {
    let (quantity, head) = match j.command.map(|d| d.motion) {
        Some(Motion::Length) => (Quantity::Length, "kin_table_length"),
        _ => (Quantity::Angle, "kin_table_angle"),
    };
    let over = j.table.as_ref().and_then(|t| t.over);
    let (first, name) = match over.map(|o| o.motion) {
        None => (Quantity::Time, "kin_table_time"),
        Some(Motion::Angle) => (Quantity::Angle, "kin_table_lead_angle"),
        Some(Motion::Length) => (Quantity::Length, "kin_table_lead_length"),
    };
    Pairs {
        quantities: [first, quantity],
        heads: [name, head],
    }
}

/// The rows of a joint with a command; those of a formula come from the
/// caller.
pub(super) fn fields(
    j: &Joint,
    leads: &[Lead],
    row: Option<usize>,
    formula: Vec<Field>,
) -> Vec<Field> {
    let field = |key, value| Field { key, value };
    let over = j.table.as_ref().and_then(|t| t.over);
    let selected = usize::from(j.table.is_some()) + usize::from(over.is_some());
    let more = usize::from(!leads.is_empty() || over.is_some());
    let options = &BYS[..2 + more];
    let mut out = vec![field(BY, FieldValue::Choice { options, selected })];
    let Some(t) = &j.table else {
        out.extend(formula);
        return out;
    };
    if let Some(o) = over {
        let list = FieldValue::List {
            rows: leads.len(),
            selected: leads.iter().position(|l| l.joint == o.joint),
        };
        out.push(field(LEAD, list));
    }
    let button = |enabled| FieldValue::Button { enabled };
    let options = Between::LABELS;
    let selected = t.between.index();
    out.extend([
        field(TABLE, pair_table::field(&t.points, row)),
        field(ADD, button(true)),
        field(REMOVE, button(!t.points.is_empty())),
        field(WAY, FieldValue::Choice { options, selected }),
        field(AGAIN, FieldValue::Bool(t.again)),
    ]);
    if t.check().is_err() || t.beyond() > 0.0 {
        out.push(field(NOTE, FieldValue::Text));
    }
    out
}

/// What is to be said of the table of `j`.
pub(super) fn note(j: &Joint, f: &NumberFormat, lang: Lang) -> String {
    let Some(t) = &j.table else {
        return String::new();
    };
    if let Err(why) = t.check() {
        return tr(lang, why).to_owned();
    }
    let far = f.result(pairs(j).quantities[1], t.beyond());
    tr(lang, "kin_table_beyond").replacen("{}", &far, 1)
}

pub(super) fn sheet(j: &Joint, f: &NumberFormat, lang: Lang) -> Sheet {
    let points = j.table.as_ref().map_or(&[][..], |t| &t.points);
    pairs(j).sheet(points, f, lang)
}

pub(super) fn lines(j: &Joint, f: &NumberFormat) -> String {
    let points = j.table.as_ref().map_or(&[][..], |t| &t.points);
    pairs(j).lines(points, f)
}

/// The place of the row after `text` was typed into it.
pub(super) fn type_in(
    j: &mut Joint,
    at: (usize, usize),
    text: &str,
    f: &NumberFormat,
) -> Result<Option<usize>, &'static str> {
    let pairs = pairs(j);
    match &mut j.table {
        Some(t) => pairs.type_in(&mut t.points, at, text, f),
        None => Ok(None),
    }
}

/// A table pasted into the joint; it makes one of a formula.
pub(super) fn paste(j: &mut Joint, text: &str, f: &NumberFormat) -> Result<(), &'static str> {
    if j.command.is_none() {
        return Ok(());
    }
    let points = pairs(j).read(text, f)?;
    j.table.get_or_insert_with(TimeTable::default).points = points;
    Ok(())
}

/// Row `row` of the list of `leads` is chosen: the table goes over that joint.
pub(super) fn choose_lead(j: &mut Joint, leads: &[Lead], row: Option<usize>) {
    let (Some(lead), Some(own)) = (row.and_then(|r| leads.get(r)), j.command) else {
        return;
    };
    let over = j.table.as_ref().and_then(|t| t.over);
    match (&mut j.table, over) {
        // The rows stay where they mean the same.
        (Some(t), Some(o)) if o.motion == lead.drive.motion => {
            t.over = Some(Over {
                joint: lead.joint,
                ..o
            });
        }
        (table, _) => *table = Some(TimeTable::first_over(lead.joint, lead.drive, own)),
    }
}

/// One of [`fields`] changed; false when it is none of them.
pub(super) fn set(j: &mut Joint, leads: &[Lead], key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (BY, FieldValue::Choice { selected, .. }) => {
            let was = j.table.as_ref().is_some_and(|t| t.over.is_some());
            if *selected == 2 {
                if !was {
                    choose_lead(j, leads, Some(0));
                }
                return true;
            }
            j.table = match (*selected, j.command) {
                (1, Some(d)) => {
                    let own = j.table.take().filter(|_| !was);
                    Some(own.unwrap_or_else(|| TimeTable::first(d.motion, [d.lower, d.upper])))
                }
                _ => None,
            };
        }
        (WAY, FieldValue::Choice { selected, .. }) => {
            if let Some(t) = &mut j.table {
                t.between = Between::ALL[(*selected).min(Between::ALL.len() - 1)];
            }
        }
        (AGAIN, FieldValue::Bool(on)) => {
            if let Some(t) = &mut j.table {
                t.again = *on;
            }
        }
        _ => return false,
    }
    true
}
