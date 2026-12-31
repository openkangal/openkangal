// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands for work with several studies (docs/design/
//! study-projects.md): what differs between two of them, and one or a chain
//! of them kept as a template and used again from a small form.

pub mod compare;
pub mod insert;
pub mod save;

use crate::analysis::{Asked, StudyTemplate};
use crate::command::{Cx, Field, FieldValue, Request};
use crate::i18n::Lang;
use crate::leaf_words;

pub(crate) const COMPARE: &str = "ana_compare_studies";
pub(crate) const SAVE: &str = "ana_template_save";
pub(crate) const INSERT: &str = "ana_template_insert";

fn dialog() -> Request {
    Request {
        pick: None,
        point: false,
        dialog: true,
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn list(rows: usize, selected: Option<usize>) -> FieldValue {
    FieldValue::List { rows, selected }
}

fn table(rows: usize) -> FieldValue {
    FieldValue::Table {
        rows,
        selected: None,
    }
}

/// Keeps `t` for the other open analyses, over an older one of its name.
fn remember(cx: &mut Cx, t: StudyTemplate) {
    let kept = &mut cx.memory.study_templates;
    kept.retain(|o| o.name != t.name);
    kept.push(t);
}

/// What the form calls `asked` when nobody gave it a name: `Pressure.1
/// value`, `Frequency.1 modes`.
fn usual_name(t: &StudyTemplate, asked: &Asked, lang: Lang) -> String {
    let Some(study) = t.chain.study(asked.study) else {
        return asked.path.clone();
    };
    let restraint = study.restraints.iter().find(|r| Some(r.id) == asked.item);
    let load = study.loads.iter().find(|l| Some(l.id) == asked.item);
    let own = match (asked.item, restraint, load) {
        (None, ..) => leaf_words::name(&study.kind, &asked.path, lang),
        (_, Some(r), _) => leaf_words::name(&r.what, &asked.path, lang),
        (_, _, Some(l)) => leaf_words::name(&l.what, &asked.path, lang),
        _ => leaf_words::name(t.chain.mesh_of(study), &asked.path, lang),
    };
    match t.item_name(asked) {
        "" => format!("{} {own}", study.name),
        item => format!("{item} {own}"),
    }
}
