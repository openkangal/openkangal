// SPDX-License-Identifier: AGPL-3.0-or-later
//! The material window as a dialog (docs/design/materials.md, "The window"):
//! which part of the window answers for each row.

use super::curves::NUMBERS;
use super::pairs::{self, FRICTION, PROCESSES};
use super::special::{self, Of, BREAKS_ROWS, LAW_ROWS};
use super::values::Subject;
use super::{chart, files, rows, suitability, values};
use super::{Done, Find, MaterialWindow, On, Used};
use super::{FILES_NOW, LIBRARY_FILE, POINTS, PROJECT_FILE};
use crate::command::{
    Chart, Command, Cx, DialogColumns, Dot, Field, FieldValue, FileRequest, Flow, Level, ListRow,
    Request, SelFilter, SelItem, Sheet,
};
use crate::i18n::Lang;
use crate::units::Quantity;

impl Command for MaterialWindow {
    fn id(&self) -> &'static str {
        "materials"
    }

    fn prompt(&self) -> &'static str {
        "prompt_materials"
    }

    /// The files of the project libraries are read again.
    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let locations = self.files.places();
        if !locations.is_empty() {
            cx.file_request = Some(FileRequest::ReadTexts {
                field: FILES_NOW,
                locations,
            });
        }
        Ok(Flow::Continue)
    }

    /// Enter ends the text typed into a cell; only OK closes the window.
    fn enter_closes(&self) -> bool {
        false
    }

    fn request(&self) -> Request {
        Request {
            pick: (self.on == On::Part).then_some(SelFilter::Body),
            point: false,
            dialog: true,
        }
    }

    fn columns(&self) -> Option<DialogColumns> {
        Some(DialogColumns {
            middle: rows::MIDDLE,
            right: rows::RIGHT,
        })
    }

    fn fields(&self) -> Vec<Field> {
        self.all_fields()
    }

    fn folded_field(&self, key: &str) -> Option<Field> {
        let key = [LIBRARY_FILE, PROJECT_FILE, FILES_NOW]
            .into_iter()
            .find(|k| *k == key)?;
        Some(Field {
            key,
            value: FieldValue::Edit,
        })
    }

    fn field_enabled(&self, key: &str) -> bool {
        self.is_enabled(key)
    }

    fn live_text(&self, key: &str) -> bool {
        key == "f_matw_search"
    }

    fn field_quantity(&self, key: &str) -> Option<Quantity> {
        Find::quantity(key)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            "f_matw_tree" => self.tree.list_rows(),
            "f_matw_into" => files::library_rows(&self.library),
            _ => Vec::new(),
        }
    }

    fn levels(&self, key: &str) -> Vec<Level> {
        match key {
            "f_matw_tree" => self.tree.levels(),
            _ => Vec::new(),
        }
    }

    fn sheet(&self, key: &str) -> Sheet {
        match key {
            "f_matw_sheet" => values::sheet(&self.shown(), self.can_edit(), &self.folds),
            POINTS => self.points.sheet(&self.shown(), self.can_edit()),
            LAW_ROWS => special::sheet(&self.shown(), Of::Law, self.can_edit()),
            BREAKS_ROWS => special::sheet(&self.shown(), Of::Breaks, self.can_edit()),
            FRICTION | PROCESSES => pairs::sheet(&self.shown(), key, self.can_edit()),
            "f_matw_found" => self.find.sheet(&self.format),
            chart::ROWS => {
                let chosen = self.chosen.as_ref();
                self.map.sheet(&self.library, self.celsius, chosen)
            }
            "f_matw_comparison" => self.compare.sheet(&self.library, self.celsius),
            "f_matw_used" => self.used.sheet(&self.library),
            "f_matw_needs" => suitability::sheet(&self.shown(), self.celsius),
            _ => Sheet::default(),
        }
    }

    fn chart(&self, key: &str) -> Chart {
        match key {
            chart::MAP => {
                let chosen = self.chosen.as_ref();
                self.map.chart(&self.library, self.celsius, chosen)
            }
            _ => self.points.chart(&self.shown()),
        }
    }

    fn chart_dots(&self, key: &str) -> Vec<Dot> {
        match key {
            chart::MAP => {
                let chosen = self.chosen.as_ref();
                self.map.dots(&self.library, self.celsius, chosen)
            }
            _ => Vec::new(),
        }
    }

    fn pick_dot(&mut self, _key: &str, at: usize) -> Done {
        let place = self.chart_place(at).ok_or("err_matw_choose")?;
        self.choose(place)
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        self.row_text(key)
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Done {
        self.type_text(key, text)
    }

    fn takes_number(&self, key: &str, cell: Option<(usize, usize)>) -> bool {
        let Some((row, column)) = cell else {
            return key == "f_matw_curve_temperature" || NUMBERS.contains(&key);
        };
        match key {
            POINTS => true,
            FRICTION => matches!(column, 2 | 3),
            PROCESSES => column == 2,
            _ if Of::key(key).is_some() => column == values::VALUE,
            _ => {
                let subject = values::subject_of(&self.shown(), row);
                column == values::VALUE && matches!(subject, Some(Subject::Slot(_)))
            }
        }
    }

    fn set_cell(&mut self, _cx: &mut Cx, key: &str, at: (usize, usize), text: &str) -> Done {
        if key == POINTS {
            return self.edit(|m, p| p.set(m, at, text));
        }
        if let Some(of) = Of::key(key) {
            return self.edit(|m, _| special::set(m, of, at, text));
        }
        if matches!(key, FRICTION | PROCESSES) {
            return self.edit(|m, _| pairs::set(m, key, at, text));
        }
        match values::subject_of(&self.shown(), at.0) {
            Some(Subject::Slot(slot)) => self.edit(|m, _| values::set(m, slot, at.1, text)),
            Some(Subject::Curve(c)) => self.edit(|m, _| values::set_mark(m, c, at.1, text)),
            None => Err("err_field_disabled"),
        }
    }

    fn file_chosen(&mut self, key: &str, location: &str) {
        if matches!(key, PROJECT_FILE | FILES_NOW) {
            location.clone_into(&mut self.files.location);
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        // The list has no way to refuse: what was typed stays shown, with the
        // reason in the remarks.
        let _ = self.select(key, row);
    }

    fn set_field_in(&mut self, _cx: &mut Cx, key: &str, value: FieldValue) {
        // The rows that can refuse are greyed out then.
        let _ = self.change(key, value);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) = item {
            // A feature stands for the body whose solid holds it.
            self.body = Some(cx.build.shape(*id).map_or(*id, |s| s.feature));
        }
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        self.body.map(SelItem::Feature).into_iter().collect()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.press_button(cx, key)?;
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.used = Used::of(cx);
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.settled()?;
        self.files.others.are_settled()?;
        let files = self.files.changed_projects(&self.library);
        if !files.is_empty() {
            cx.file_request = Some(FileRequest::WriteLibraries { files });
        }
        cx.library = self.library.clone();
        Ok(Flow::Finish)
    }
}
