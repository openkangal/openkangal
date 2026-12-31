// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables over time a described kind asks for, as rows of its dialog and
//! of the report (docs/patterns/study-kinds.md, "Tables over time").

use super::given_courses::TableCourses;
use super::shaking::{typed, written};
use crate::analysis::{Analysis, CourseForm, Input, Study, StudyKind};
use crate::command::{Axis, Chart, Field, FieldValue, ListRow, Series};
use crate::i18n::{tr, Lang};
use std::collections::BTreeMap;

pub(super) type Tables = BTreeMap<String, Vec<[f64; 2]>>;

/// The tables while their study is set up. One that is no longer asked for
/// stays until OK, should the user go back to it.
#[derive(Default)]
pub(super) struct Courses(Tables, TableCourses);

fn asked(kind: StudyKind, key: &str) -> Option<&'static CourseForm> {
    kind.courses().find(|c| c.key == key)
}

impl Courses {
    /// Those of study `own`, or none yet, with what networks could give.
    pub(super) fn of(a: &Analysis, kind: StudyKind, own: Option<&Study>) -> Courses {
        let tables = own.map(|s| s.courses.clone()).unwrap_or_default();
        Courses(tables, TableCourses::of(a, kind, own))
    }

    /// What goes into a study of `kind` from networks.
    pub(super) fn inputs(&self, kind: StudyKind) -> Vec<Input> {
        self.1.inputs(kind)
    }

    /// The rows of list `key`; `None`: it is none of these.
    pub(super) fn list(&self, key: &str, lang: Lang) -> Option<Vec<ListRow>> {
        self.1.list(key, lang)
    }

    pub(super) fn select(&mut self, key: &str, row: Option<usize>) -> bool {
        self.1.select(key, row)
    }

    pub(super) fn set(&mut self, key: &str, value: &FieldValue) {
        self.1.set(key, value);
    }

    /// The tables as they go into a study of `kind`.
    pub(super) fn tables(&self, kind: StudyKind) -> Tables {
        let own = |c: &CourseForm| {
            let table = self.0.get(c.setting)?;
            Some((c.setting.to_owned(), table.clone()))
        };
        kind.courses().filter_map(own).collect()
    }

    fn table(&self, c: &CourseForm) -> &[[f64; 2]] {
        self.0.get(c.setting).map_or(&[][..], Vec::as_slice)
    }

    pub(super) fn push_rows(&self, kind: StudyKind, out: &mut Vec<Field>) {
        for c in kind.courses() {
            self.1.push_rows(c, out);
            if self.1.gives(c) {
                continue;
            }
            out.push(Field {
                key: c.key,
                value: FieldValue::Edit,
            });
            if !self.table(c).is_empty() {
                out.push(Field {
                    key: c.chart,
                    value: FieldValue::Chart,
                });
            }
        }
    }

    pub(super) fn text(&self, kind: StudyKind, key: &str) -> Option<String> {
        asked(kind, key).map(|c| written(self.table(c)))
    }

    /// The user typed `text` into row `key`; false when it is another's.
    pub(super) fn set_text(
        &mut self,
        kind: StudyKind,
        key: &str,
        text: &str,
    ) -> Result<bool, &'static str> {
        let Some(c) = asked(kind, key) else {
            return Ok(false);
        };
        let table = typed(text)?;
        if table.is_empty() {
            self.0.remove(c.setting);
        } else if c.takes(&table) {
            self.0.insert(c.setting.to_owned(), table);
        } else {
            return Err("err_ana_course");
        }
        Ok(true)
    }

    /// The diagram of row `key`, when it is one of these.
    pub(super) fn chart(&self, kind: StudyKind, key: &str, lang: Lang) -> Option<Chart> {
        let c = kind.courses().find(|c| c.chart == key)?;
        Some(diagram(c, self.table(c), lang))
    }
}

/// A table as a diagram.
fn diagram(c: &CourseForm, table: &[[f64; 2]], lang: Lang) -> Chart {
    let [x, y] = c.axes.map(|key| Axis {
        title: tr(lang, key).to_owned(),
        logarithmic: false,
    });
    Chart {
        x,
        y,
        series: vec![Series {
            name: String::new(),
            points: table.to_vec(),
        }],
    }
}

/// A table in one line.
pub(crate) fn in_line(table: &[[f64; 2]]) -> String {
    written(table)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, CREEP_LIFE};

    #[test]
    fn a_table_is_kept_only_where_it_is_asked_for() {
        let usual = Filled::usual(&CREEP_LIFE);
        let kind = StudyKind::Form(usual.with("heat", 1.0).unwrap());
        let mut own = Courses::default();
        let key = "f_ana_course_heat";
        assert_eq!(own.set_text(kind, key, "0 20; 2 650; 8 650"), Ok(true));
        assert_eq!(
            own.set_text(kind, key, "2 650; 1 650"),
            Err("err_ana_course")
        );
        assert_eq!(
            own.set_text(kind, "f_ana_course_loads", "0 1; 1 1"),
            Ok(false)
        );
        assert_eq!(own.text(kind, key).unwrap(), "0 20; 2 650; 8 650");
        assert_eq!(own.tables(kind).len(), 1);
        assert!(own.tables(StudyKind::Form(usual)).is_empty());
        let mut rows = Vec::new();
        own.push_rows(kind, &mut rows);
        assert_eq!(rows.len(), 2);
    }
}
