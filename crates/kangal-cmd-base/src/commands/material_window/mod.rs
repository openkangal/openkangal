// SPDX-License-Identifier: AGPL-3.0-or-later
//! Materials (`materials`, docs/design/materials.md, "The window"): the
//! libraries at the left, the chosen material in the middle, what studies need
//! of it at the right. OK keeps what was changed in the libraries, Cancel
//! drops it; a material given to the part or the analysis stays given.

mod chart;
mod compare;
mod curves;
mod dialog;
mod files;
mod find;
mod others;
mod pairs;
mod points;
mod rows;
mod special;
mod suitability;
mod tree;
mod used;
mod values;

use crate::command::{Cx, FieldValue};
use crate::doc::FeatureId;
use crate::material::{Library, Shelf, Target};
use crate::units::NumberFormat;
use chart::Map;
use compare::Compare;
use curves::NUMBERS;
use files::Files;
use find::Find;
use kangal_matdata::{Family, Material, Property};
use pairs::{Pairs, FRICTION, PROCESSES};
use points::Points;
use rows::Page;
use special::{Of, BREAKS, BREAKS_ROWS, LAW, LAW_ROWS};
use tree::{Place, Show, Tree};
use used::Used;
use values::Folds;

type Done = Result<(), &'static str>;

/// The rows a chosen file is read into.
const LIBRARY_FILE: &str = "f_matw_library_file";
const PROJECT_FILE: &str = "f_matw_project_file";
/// The project libraries as their files are now.
const FILES_NOW: &str = "f_matw_files_now";
const POINTS: &str = "f_matw_points";

/// The kind of document the window was opened on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum On {
    Part,
    Analysis,
    /// Nothing here takes a material.
    Other,
}

/// The material window.
pub struct MaterialWindow {
    /// The libraries as they become with OK.
    library: Library,
    format: NumberFormat,
    on: On,
    tree: Tree,
    page: Page,
    chosen: Option<Place>,
    /// The chosen material with what was typed.
    draft: Option<Material>,
    /// The chosen row of the values.
    value_row: Option<usize>,
    points: Points,
    pairs: Pairs,
    /// The chosen row of the special law, and of how it breaks.
    law_row: [Option<usize>; 2],
    /// The groups of the values that are open.
    folds: Folds,
    find: Find,
    map: Map,
    compare: Compare,
    used: Used,
    files: Files,
    /// The temperature the needs and the comparison are for.
    celsius: f64,
    /// The chosen row of the needs.
    study: Option<usize>,
    /// The body the material goes on; `None`: the part.
    body: Option<FeatureId>,
}

impl MaterialWindow {
    pub fn new(cx: &Cx) -> Self {
        let on = match cx.doc.analysis() {
            _ if cx.without_document => On::Other,
            _ if cx.doc.is_part() => On::Part,
            Some(_) => On::Analysis,
            None => On::Other,
        };
        let library = cx.library.clone();
        let mut window = MaterialWindow {
            files: Files::new(&library),
            library,
            format: cx.options.reading_format(),
            on,
            tree: Tree::default(),
            page: Page::Values,
            chosen: None,
            draft: None,
            value_row: None,
            points: Points::default(),
            pairs: Pairs::default(),
            law_row: [None; 2],
            folds: Folds::default(),
            find: Find::default(),
            map: Map::default(),
            compare: Compare::default(),
            used: Used::of(cx),
            celsius: cx
                .doc
                .analysis()
                .and_then(|a| a.temperature)
                .unwrap_or(20.0),
            study: None,
            body: None,
        };
        window.find.search(&window.library);
        let first = window.used.material(0).map(|m| m.name.clone());
        let place = first.and_then(|name| window.library.place_of(&name));
        match place {
            Some(place) => window.show(place),
            None => window.tree.list(&window.library),
        }
        window
    }

    /// Can the chosen material be changed?
    fn can_edit(&self) -> bool {
        self.chosen.as_ref().is_some_and(|p| p.0 != Shelf::Builtin)
    }

    /// Shows the material at `place`.
    fn show(&mut self, place: Place) {
        let mut on = self.library.on(place.0).iter();
        self.draft = on.find(|m| m.name == place.1).cloned();
        self.tree.reveal(&self.library, &place);
        self.chosen = self.draft.is_some().then_some(place);
        self.points.show(self.points.subject.of_any());
        self.pairs = Pairs::default();
        self.law_row = [None; 2];
        self.tree.list(&self.library);
    }

    /// The draft is a material: it can be left. A curve with one point, or a
    /// value that is not possible, is not in the library yet.
    fn settled(&self) -> Done {
        match self.draft.as_ref().and_then(Material::first_error) {
            Some(_) if self.can_edit() => Err("err_matw_incomplete"),
            _ => Ok(()),
        }
    }

    fn choose(&mut self, place: Place) -> Done {
        self.settled()?;
        self.show(place);
        Ok(())
    }

    /// Changes the chosen material; the library takes it as soon as it is
    /// one that is possible.
    fn edit(&mut self, change: impl FnOnce(&mut Material, &mut Points) -> Done) -> Done {
        if !self.can_edit() {
            return Err("err_material_read_only");
        }
        let (Some(draft), Some(place)) = (&mut self.draft, &self.chosen) else {
            return Err("err_matw_choose");
        };
        let mut changed = draft.clone();
        change(&mut changed, &mut self.points)?;
        *draft = changed;
        if draft.first_error().is_none() {
            self.library.put_on(place.0, draft.clone())?;
            self.find.search(&self.library);
            self.tree.list(&self.library);
        }
        Ok(())
    }

    fn rename(&mut self, name: &str) -> Done {
        let name = name.trim();
        if name.is_empty() {
            return Err("err_material_name_empty");
        }
        let (shelf, old) = self.chosen.clone().ok_or("err_matw_choose")?;
        let other = self
            .library
            .place_of(name)
            .filter(|p| *p != (shelf, old.clone()));
        if other.is_some() {
            return Err("err_material_name_taken");
        }
        self.settled()?;
        self.library.rename(shelf, &old, name)?;
        self.show((shelf, name.to_owned()));
        Ok(())
    }

    /// A name no library has.
    fn free_name(&self, name: &str) -> String {
        let numbered = (2..).map(|i| format!("{name} ({i})"));
        std::iter::once(name.to_owned())
            .chain(numbered)
            .find(|n| self.library.place_of(n).is_none())
            .unwrap_or_default()
    }

    /// Adds `m` to the library that takes new materials.
    fn add(&mut self, mut m: Material) -> Done {
        self.settled()?;
        m.name = self.free_name(&m.name);
        let place = (self.files.into, m.name.clone());
        self.library.put_on(place.0, m)?;
        self.page = Page::Values;
        self.show(place);
        Ok(())
    }

    fn delete(&mut self) -> Done {
        let (shelf, name) = self.chosen.clone().ok_or("err_matw_choose")?;
        if !self.library.remove_from(shelf, &name) {
            return Err("err_material_read_only");
        }
        self.chosen = None;
        self.draft = None;
        self.tree.list(&self.library);
        Ok(())
    }

    /// What there is to give away: the chosen library, or the chosen material
    /// alone.
    fn exported(&self, one: bool) -> Result<(String, Vec<Material>), &'static str> {
        if one {
            let m = self.draft.clone().ok_or("err_matw_choose")?;
            return Ok((m.name.clone(), vec![m]));
        }
        let shelf = self.files.into;
        let name = tree::shelf_name(&self.library, shelf);
        Ok((name, self.library.on(shelf).to_vec()))
    }

    fn assign(&mut self, cx: &mut Cx) -> Done {
        self.settled()?;
        let m = self.draft.as_ref().ok_or("err_matw_choose")?;
        used::assign(cx, m, self.body.map_or(Target::Part, Target::Body))?;
        self.library.note_used(&m.name);
        cx.library.note_used(&m.name);
        self.used = Used::of(cx);
        self.tree.list(&self.library);
        Ok(())
    }

    /// The material as typed, or an empty one while none is chosen.
    fn shown(&self) -> Material {
        self.draft.clone().unwrap_or_default()
    }

    fn press_button(&mut self, cx: &mut Cx, key: &str) -> Done {
        match key {
            "f_matw_new" => self.add(Material::new("New material", Family::Metal)),
            "f_matw_duplicate" => {
                let m = self.draft.clone().ok_or("err_matw_choose")?;
                self.add(m)
            }
            "f_matw_delete" => self.delete(),
            "f_matw_favourite" => {
                let (_, name) = self.chosen.as_ref().ok_or("err_matw_choose")?;
                self.library.toggle_favourite(name);
                self.tree.list(&self.library);
                Ok(())
            }
            "f_matw_compare" => {
                self.compare
                    .toggle(self.chosen.as_ref().ok_or("err_matw_choose")?);
                Ok(())
            }
            "f_matw_compare_clear" => {
                self.compare.clear();
                Ok(())
            }
            "f_matw_apply" | "f_matw_apply_study" => self.assign(cx),
            "f_matw_renew" => {
                if !self.used.renew(cx, &self.library) {
                    return Err("err_matw_nothing_to_renew");
                }
                self.used = Used::of(cx);
                Ok(())
            }
            "f_matw_point_add" => self.edit(|m, p| p.add(m)),
            "f_matw_point_remove" => self.edit(|m, p| p.remove(m)),
            "f_matw_constant" => self.edit(|m, p| p.make_constant(m)),
            "f_matw_curve_add" => self.edit(|m, p| p.add_curve(m)),
            "f_matw_ratio_add" => self.edit(|m, p| p.add_ratio(m)),
            "f_matw_pair_add"
            | "f_matw_pair_remove"
            | "f_matw_process_add"
            | "f_matw_process_remove" => {
                let mut pairs = std::mem::take(&mut self.pairs);
                let done = self.edit(|m, _| pairs.press(m, key));
                self.pairs = pairs;
                done
            }
            _ => self.press_file(cx, key),
        }
    }

    fn press_file(&mut self, cx: &mut Cx, key: &str) -> Done {
        match key {
            "f_matw_points_read" => files::ask_points(cx, POINTS),
            "f_matw_points_write" => {
                let m = self.shown();
                files::export_points(cx, &m.name, self.points.text(&m));
            }
            "f_matw_import" => files::ask_library(cx, LIBRARY_FILE),
            "f_matw_project_open" => files::ask_library(cx, PROJECT_FILE),
            "f_matw_other_take" => {
                self.settled()?;
                self.files.others.take(&mut self.library)?;
                self.files.read_again(&self.library);
                self.chosen = None;
                self.draft = None;
                self.compare.clear();
                self.libraries_changed();
            }
            "f_matw_other_keep" => {
                if let Some(file) = self.files.others.keep() {
                    self.files.file_is(file);
                }
            }
            "f_matw_project_close" => {
                self.settled()?;
                self.files.close_project(&mut self.library)?;
                self.chosen = None;
                self.draft = None;
                // The numbers of the libraries behind it changed.
                self.compare.clear();
                self.libraries_changed();
            }
            "f_matw_export" | "f_matw_export_one" => {
                let (name, materials) = self.exported(key == "f_matw_export_one")?;
                files::export_library(cx, &name, &materials);
            }
            "f_matw_export_rows" => {
                let (name, materials) = self.exported(false)?;
                files::export_rows(cx, &name, &materials);
            }
            _ => {}
        }
        Ok(())
    }

    fn libraries_changed(&mut self) {
        self.find.search(&self.library);
        self.tree.list(&self.library);
    }

    fn set_choice(&mut self, key: &str, selected: usize) -> Done {
        match key {
            "f_matw_show" => {
                self.tree.show = Show::at(selected);
                self.tree.list(&self.library);
            }
            "f_matw_page" => self.page = Page::at(selected),
            "f_matw_subject" => self.points.choose(selected),
            "f_matw_duplicates" => self.files.on_duplicate = selected,
            LAW => return self.edit(|m, _| special::choose(m, Of::Law, selected)),
            BREAKS => return self.edit(|m, _| special::choose(m, Of::Breaks, selected)),
            "f_mat_family" => {
                let family = Family::ALL.get(selected).copied().unwrap_or_default();
                return self.edit(|m, _| {
                    m.family = family;
                    Ok(())
                });
            }
            _ => {
                let value = FieldValue::Choice {
                    options: &[],
                    selected,
                };
                if !self.find.set(&self.library, key, &value) {
                    return self.edit(|m, p| {
                        p.set_setting(m, key, selected);
                        Ok(())
                    });
                }
            }
        }
        Ok(())
    }

    /// The material of a dot of the chart, or of a row of its table.
    fn chart_place(&self, at: usize) -> Option<Place> {
        self.map.place(&self.library, self.celsius, at)
    }

    fn change(&mut self, key: &str, value: FieldValue) -> Done {
        if self.map.set(key, &value) {
            return Ok(());
        }
        match (key, value) {
            (_, FieldValue::Choice { selected, .. }) => return self.set_choice(key, selected),
            ("f_matw_target", FieldValue::Slot { filled: None, .. }) => self.body = None,
            ("f_matw_temperature", FieldValue::Number(v)) if v > -273.15 => self.celsius = v,
            ("f_matw_curve", FieldValue::Integer { value, .. }) => {
                let last = self.points.count(&self.shown());
                self.points.curve = (value.max(1) as usize).min(last) - 1;
                self.points.row = None;
            }
            ("f_matw_ratio_set", FieldValue::Integer { value, .. }) => {
                let m = self.shown();
                self.points.show_ratio(&m, value.max(1) as usize - 1);
            }
            ("f_mat_colour", FieldValue::Colour { rgb, .. }) => {
                return self.edit(|m, _| {
                    m.color = rgb;
                    Ok(())
                })
            }
            (_, FieldValue::Bool(axes)) => {
                let property = match key {
                    "f_matw_axes_elastic" => Property::Elasticity,
                    "f_matw_axes_expansion" => Property::Expansion,
                    _ => Property::Conductivity,
                };
                return self.edit(|m, _| {
                    m.set_directional(property, axes);
                    Ok(())
                });
            }
            _ => {
                self.find.set(&self.library, key, &value);
            }
        }
        Ok(())
    }

    fn type_text(&mut self, key: &str, text: &str) -> Done {
        match key {
            "f_matw_search" => {
                text.clone_into(&mut self.tree.search);
                self.tree.list(&self.library);
                Ok(())
            }
            "f_mat_name" => self.rename(text),
            "f_matw_description" => self.edit(|m, _| {
                text.trim().clone_into(&mut m.description);
                Ok(())
            }),
            "f_matw_group" => self.edit(|m, _| {
                text.trim().clone_into(&mut m.group);
                Ok(())
            }),
            "f_matw_unit" => self.edit(|m, p| p.set_unit(m, text)),
            "f_matw_curve_temperature" => self.edit(|m, p| p.set_temperature(m, text)),
            _ if NUMBERS.contains(&key) => self.edit(|m, p| p.set_number(m, key, text)),
            POINTS => self.edit(|m, p| p.paste(m, text)),
            LIBRARY_FILE => {
                self.files.import(&mut self.library, text)?;
                self.libraries_changed();
                Ok(())
            }
            PROJECT_FILE => {
                self.files.open_project(&mut self.library, text)?;
                self.libraries_changed();
                Ok(())
            }
            FILES_NOW => {
                self.files.is_now(&mut self.library, text);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn select(&mut self, key: &str, row: Option<usize>) -> Done {
        match key {
            "f_matw_tree" => {
                let place = row.and_then(|i| self.tree.click(&self.library, i));
                place.map_or(Ok(()), |p| self.choose(p))
            }
            "f_matw_found" => {
                let place = row.and_then(|i| self.find.place(i));
                place.map_or(Ok(()), |p| self.choose(p))
            }
            chart::ROWS => {
                let place = row.and_then(|i| self.chart_place(i));
                place.map_or(Ok(()), |p| self.choose(p))
            }
            "f_matw_used" => {
                let used = row.and_then(|i| self.used.material(i));
                let place = used.and_then(|m| self.library.place_of(&m.name));
                place.map_or(Ok(()), |p| self.choose(p))
            }
            "f_matw_sheet" => {
                let m = self.shown();
                if row.is_some_and(|at| self.folds.click(&m, at)) {
                    return Ok(());
                }
                self.value_row = row;
                let subject = row.and_then(|i| values::subject_of(&self.shown(), i));
                if let Some(s) = subject {
                    self.points.show(s);
                }
                Ok(())
            }
            POINTS => {
                self.points.row = row;
                Ok(())
            }
            FRICTION | PROCESSES => {
                self.pairs.select(key, row);
                Ok(())
            }
            LAW_ROWS => {
                self.law_row[0] = row;
                Ok(())
            }
            BREAKS_ROWS => {
                self.law_row[1] = row;
                Ok(())
            }
            "f_matw_needs" => {
                self.study = row;
                Ok(())
            }
            "f_matw_into" => {
                let shelves = files::writable(&self.library);
                let shelf = row.and_then(|i| shelves.get(i).copied());
                self.files.into = shelf.unwrap_or(Shelf::Own);
                Ok(())
            }
            _ => Ok(()),
        }
    }
}
