// SPDX-License-Identifier: AGPL-3.0-or-later
//! Apply Material and New Material (docs/design/materials.md). Apply
//! Material: the dialog opens at once with the library (family
//! tabs as a list, the materials of the family) and a target box. An empty
//! box applies to the part; a body picked in the view or the tree (or a
//! feature of it) takes the material itself, which overrides the part's.
//! OK copies the material into the document as one undo step; nothing is
//! rebuilt.

use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::FeatureId;
use crate::material::{self, Family, Library, Material, Target};
use crate::units::{NumberFormat, Quantity};

/// The material rows shown under the dialogs (values of the chosen one).
fn value_rows(out: &mut Vec<Field>) {
    for key in [
        "f_mat_density",
        "f_mat_young",
        "f_mat_poisson",
        "f_mat_expansion",
        "f_mat_yield",
        "f_mat_tensile",
    ] {
        out.push(Field {
            key,
            value: FieldValue::Text,
        });
    }
}

/// A strength; zero is one that nobody gave.
fn given(strength: f64, f: &NumberFormat) -> String {
    match strength > 0.0 {
        true => f.text(Quantity::Pressure, strength),
        false => "-".into(),
    }
}

/// The text of a value row of `m`.
fn value_text(m: &Material, key: &str, f: &NumberFormat) -> Option<String> {
    Some(match key {
        "f_mat_density" => f.text(Quantity::Density, m.density),
        "f_mat_young" => f.text(Quantity::Pressure, m.young_modulus),
        "f_mat_poisson" => f.number(Quantity::Real, m.poisson_ratio),
        "f_mat_expansion" => format!(
            "{} \u{b5}m/(m\u{b7}K)",
            f.number(Quantity::Real, m.thermal_expansion * 1e6)
        ),
        "f_mat_yield" => given(m.yield_strength, f),
        "f_mat_tensile" => given(m.tensile_strength().unwrap_or(0.0), f),
        _ => return None,
    })
}

/// The button that goes on to the material window.
const WINDOW: &str = "f_mat_window";

/// The list both Apply Material and the material of an analysis choose
/// from: a family of the libraries or what a search finds in all of them,
/// and a first row that stands for no material of one's own.
pub struct MaterialList {
    family: Family,
    search: String,
    /// The temperature (°C) the values are shown at; `None`: room
    /// temperature.
    celsius: Option<f64>,
    /// `None` is the first row.
    rows: Vec<Option<Material>>,
    selected: Option<usize>,
    /// The i18n key of the first row.
    none: &'static str,
    /// The units the values are shown in.
    format: NumberFormat,
}

impl MaterialList {
    /// The list with `current` chosen (its family with nothing chosen when
    /// there is none).
    pub fn new(cx: &Cx, current: Option<&Material>, none: &'static str) -> Self {
        let library = &cx.library;
        let mut list = MaterialList {
            family: Family::Metal,
            search: String::new(),
            celsius: None,
            rows: Vec::new(),
            selected: None,
            none,
            format: cx.options.reading_format(),
        };
        list.show(library, current);
        list
    }

    /// Lists `family` from `library`, or what the search finds.
    fn list(&mut self, library: &Library, family: Family) {
        self.family = family;
        let words = self.search.to_lowercase();
        let words: Vec<&str> = words.split_whitespace().collect();
        let materials = match words.is_empty() {
            true => library.of_family(family),
            false => (library.all())
                .filter(|(_, m)| {
                    let text = [&*m.name, &*m.group, &*m.description].join(" ");
                    let text = text.to_lowercase();
                    words.iter().all(|w| text.contains(w))
                })
                .map(|(_, m)| Material::from_data(m))
                .collect(),
        };
        self.rows = std::iter::once(None)
            .chain(materials.into_iter().map(Some))
            .collect();
        self.selected = None;
    }

    /// The Search row was typed into. The material chosen stays chosen while
    /// it is found.
    pub fn set_text(&mut self, library: &Library, key: &str, text: &str) {
        if key == "f_mat_search" {
            let chosen = self.chosen().cloned();
            text.clone_into(&mut self.search);
            self.list(library, self.family);
            let is = |r: &Option<Material>| r.is_some() && *r == chosen;
            self.selected = self.rows.iter().position(is);
        }
    }

    /// Shows the values at `celsius`.
    pub fn show_at(&mut self, celsius: Option<f64>) {
        self.celsius = celsius;
    }

    /// The button Materials... was pressed: the window opens in place of the
    /// dialog. False: another button.
    pub fn press(&self, cx: &mut Cx, key: &str) -> bool {
        if key == WINDOW {
            cx.follow_up = Some("materials");
        }
        key == WINDOW
    }

    /// Shows `current` chosen in its family.
    fn show(&mut self, library: &Library, current: Option<&Material>) {
        let family = current.map_or(self.family, |m| m.family);
        self.search.clear();
        self.list(library, family);
        if let Some(m) = current {
            match self
                .rows
                .iter()
                .position(|r| r.as_ref().is_some_and(|r| r.is_same_as(m)))
            {
                Some(i) => self.selected = Some(i),
                // A material the library does not hold (another
                // installation's, or since changed): shown as it is.
                None => {
                    self.rows.push(Some(m.clone()));
                    self.selected = Some(self.rows.len() - 1);
                }
            }
        }
    }

    /// Chooses the first row.
    pub fn choose_none(&mut self) {
        self.selected = Some(0);
    }

    /// The row chosen: `Some(None)` is the first one.
    pub fn row(&self) -> Option<Option<&Material>> {
        self.rows.get(self.selected?).map(Option::as_ref)
    }

    pub(crate) fn chosen(&self) -> Option<&Material> {
        self.row().flatten()
    }

    pub fn push_fields(&self, out: &mut Vec<Field>) {
        out.push(Field {
            key: "f_mat_search",
            value: FieldValue::Edit,
        });
        out.push(Field {
            key: "f_mat_family",
            value: FieldValue::Choice {
                options: material::FAMILY_KEYS,
                selected: self.family.index(),
            },
        });
        out.push(Field {
            key: "f_mat_list",
            value: FieldValue::List {
                rows: self.rows.len(),
                selected: self.selected,
            },
        });
        if self.chosen().is_some() {
            value_rows(out);
        }
        out.push(Field {
            key: WINDOW,
            value: FieldValue::Button { enabled: true },
        });
    }

    pub fn list_rows(&self, key: &str) -> Vec<ListRow> {
        if key != "f_mat_list" {
            return Vec::new();
        }
        self.rows
            .iter()
            .map(|r| match r {
                None => ListRow {
                    key: self.none,
                    items: Vec::new(),
                    text: None,
                },
                Some(m) => ListRow {
                    key: "",
                    items: Vec::new(),
                    text: Some(m.name.clone()),
                },
            })
            .collect()
    }

    pub fn select_row(&mut self, key: &str, row: Option<usize>) {
        if key == "f_mat_list" {
            self.selected = row.filter(|&i| i < self.rows.len());
        }
    }

    /// The Family row was changed.
    pub fn set_family(&mut self, library: &Library, key: &str, value: &FieldValue) {
        if let ("f_mat_family", FieldValue::Choice { selected, .. }) = (key, value) {
            if let Some(&f) = Family::ALL.get(*selected) {
                self.search.clear();
                self.list(library, f);
            }
        }
    }

    pub fn text(&self, key: &str) -> String {
        if key == "f_mat_search" {
            return self.search.clone();
        }
        let shown = self.chosen().map(|m| match self.celsius {
            Some(t) => m.at(t),
            None => m.clone(),
        });
        shown
            .and_then(|m| value_text(&m, key, &self.format))
            .unwrap_or_default()
    }
}

/// Apply Material.
pub struct ApplyMaterial {
    /// The body the material goes on; `None`: the part.
    body: Option<FeatureId>,
    list: MaterialList,
}

impl ApplyMaterial {
    pub fn new(cx: &Cx) -> Self {
        let own = cx.doc.state.materials.own(Target::Part);
        ApplyMaterial {
            body: None,
            list: MaterialList::new(cx, own, "mat_none"),
        }
    }

    fn target(&self) -> Target {
        self.body.map_or(Target::Part, Target::Body)
    }

    /// Shows the target's own material chosen in its family.
    fn show_current(&mut self, cx: &Cx) {
        let own = cx.doc.state.materials.own(self.target());
        self.list.show(&cx.library, own);
    }
}

impl Command for ApplyMaterial {
    fn id(&self) -> &'static str {
        "apply_material"
    }

    fn prompt(&self) -> &'static str {
        "prompt_apply_material"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Body),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_material_part_only");
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_mat_target",
            value: FieldValue::Slot {
                filled: self.body.map(Pick::Feature),
                active: true,
            },
        }];
        if self.body.is_none() {
            out.push(Field {
                key: "f_mat_note",
                value: FieldValue::Info("mat_target_part"),
            });
        }
        self.list.push_fields(&mut out);
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.list.list_rows(key)
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        self.list.select_row(key, row);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if let ("f_mat_target", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.body = None;
            self.show_current(cx);
        }
        self.list.set_family(&cx.library, key, &value);
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        self.list.text(key)
    }

    fn live_text(&self, key: &str) -> bool {
        key == "f_mat_search"
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.list.set_text(&cx.library, key, text);
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        Ok(match self.list.press(cx, key) {
            true => Flow::Finish,
            false => Flow::Continue,
        })
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) = item {
            // A feature stands for the body whose solid holds it.
            self.body = Some(cx.build.shape(*id).map_or(*id, |s| s.feature));
            self.show_current(cx);
        }
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        self.body.map(SelItem::Feature).into_iter().collect()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(row) = self.list.row() else {
            return Err("err_material_choose");
        };
        let target = self.target();
        if cx.doc.state.materials.own(target) != row {
            material::apply(&mut cx.doc, &[target], row);
            if let Some(m) = row {
                cx.library.note_used(&m.name);
            }
        }
        Ok(Flow::Finish)
    }
}

/// New Material: adds a material to the user's library (or replaces the
/// user material of the same name, or removes it).
pub struct NewMaterial {
    draft: Material,
}

impl NewMaterial {
    pub fn new(cx: &Cx) -> Self {
        // Starts from the material of the part, else the first of the
        // catalogue, with a name of its own to type over.
        let base = cx
            .doc
            .state
            .materials
            .part
            .clone()
            .unwrap_or_else(|| material::catalogue().remove(0));
        NewMaterial {
            draft: Material {
                name: String::new(),
                ..base
            },
        }
    }
}

impl Command for NewMaterial {
    fn id(&self) -> &'static str {
        "material_new"
    }

    fn prompt(&self) -> &'static str {
        "prompt_material_new"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let d = &self.draft;
        let number = |key, v| Field {
            key,
            value: FieldValue::Number(v),
        };
        vec![
            Field {
                key: "f_mat_name",
                value: FieldValue::Edit,
            },
            Field {
                key: "f_mat_family",
                value: FieldValue::Choice {
                    options: material::FAMILY_KEYS,
                    selected: d.family.index(),
                },
            },
            number("f_mat_density_kg", d.density),
            number("f_mat_young_mpa", d.young_modulus),
            number("f_mat_poisson", d.poisson_ratio),
            number("f_mat_expansion_micro", d.thermal_expansion * 1e6),
            number("f_mat_yield_mpa", d.yield_strength),
            Field {
                key: "f_mat_colour",
                value: FieldValue::Colour {
                    rgb: d.color,
                    default: false,
                    mixed: false,
                    can_default: false,
                },
            },
            Field {
                key: "f_mat_remove",
                value: FieldValue::Button { enabled: true },
            },
        ]
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_mat_name" => self.draft.name.clone(),
            _ => String::new(),
        }
    }

    fn field_quantity(&self, key: &str) -> Option<Quantity> {
        match key {
            "f_mat_density_kg" => Some(Quantity::Density),
            "f_mat_young_mpa" | "f_mat_yield_mpa" => Some(Quantity::Pressure),
            _ => None,
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_mat_name" {
            self.draft.name = text.to_owned();
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let d = &mut self.draft;
        match (key, value) {
            ("f_mat_family", FieldValue::Choice { selected, .. }) => {
                d.family = Family::ALL.get(selected).copied().unwrap_or(d.family);
            }
            ("f_mat_density_kg", FieldValue::Number(v)) => d.density = v,
            ("f_mat_young_mpa", FieldValue::Number(v)) => d.young_modulus = v,
            ("f_mat_poisson", FieldValue::Number(v)) => d.poisson_ratio = v,
            ("f_mat_expansion_micro", FieldValue::Number(v)) => d.thermal_expansion = v * 1e-6,
            ("f_mat_yield_mpa", FieldValue::Number(v)) => d.yield_strength = v,
            ("f_mat_colour", FieldValue::Colour { rgb, .. }) => d.color = rgb,
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_mat_remove" {
            if cx.library.remove(self.draft.name.trim()) {
                return Ok(Flow::Finish);
            }
            return Err("err_material_not_user");
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.draft.name.trim().is_empty() {
            return Err("err_material_name_empty");
        }
        cx.library.put(self.draft.clone())?;
        Ok(Flow::Finish)
    }
}
