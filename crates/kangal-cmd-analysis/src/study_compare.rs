// SPDX-License-Identifier: AGPL-3.0-or-later
//! What differs between two studies of an analysis
//! (docs/design/study-projects.md, "Compare Studies"): kind and settings,
//! mesh, material, restraints, loads and what comes from other studies.
//! Names, places on the map and results do not count. Whatever the words of
//! the report do not tell apart is named by its place in the file: a
//! difference is never left out in silence.

use crate::analysis::{
    leaves, Analysis, Input, Item, Leaf, LeafValue, Load, MeshPart, Restraint, Study, Support,
};
use crate::analysis_item_words as item_words;
use crate::analysis_source::{Source, Sources};
use crate::analysis_state::current_solution;
use crate::analysis_words;
use crate::commands::analysis_load_table::said as table_said;
use crate::commands::analysis_typed_rows::said as rows_said;
use crate::commands::courses::in_line;
use crate::commands::study_rows;
use crate::forms::Entries;
use crate::i18n::tr;
use crate::leaf_words::{self, Words};
use crate::units::Quantity;
use serde::Serialize;

/// What stands where one of the two has nothing.
const NOTHING: &str = "-";

/// A setting that is not the same in both.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Difference {
    pub(crate) what: String,
    pub(crate) values: [String; 2],
}

struct Compared<'a> {
    a: &'a Analysis,
    source: Option<&'a Source>,
    w: Words<'a>,
    out: Vec<Difference>,
}

/// What differs between `two`, in the order of their dialogs.
pub(crate) fn differences(
    a: &Analysis,
    two: [&Study; 2],
    source: Option<&Source>,
    w: Words,
) -> Vec<Difference> {
    let mut c = Compared {
        a,
        source,
        w,
        out: Vec::new(),
    };
    c.kinds(two);
    c.tables(two);
    c.material(two);
    c.meshes(two.map(|s| a.mesh_of(s)));
    let held = c.items(
        two.map(|s| (&s.restraints[..], &s.off.restraints[..])),
        |r: &Restraint| r.base(),
        |w, i| item_words::restraint(w.lang, &i.what, w.f),
    );
    c.items(
        two.map(|s| (&s.loads[..], &s.off.loads[..])),
        |l: &Load| l.base(),
        |w, i| {
            let what = analysis_words::load(w.lang, &i.what, w.f);
            what + &table_said(i, w.lang) + &rows_said(i, w.lang)
        },
    );
    c.moved_alone(two, &held);
    c.inputs(two);
    c.out
}

/// The items of the first and the second that belong together.
type Pairs = Vec<(Option<u64>, Option<u64>)>;

impl Compared<'_> {
    fn t(&self, key: &'static str) -> &'static str {
        tr(self.w.lang, key)
    }

    fn add(&mut self, what: impl Into<String>, values: [String; 2]) {
        if values[0] != values[1] {
            self.tell(what, values);
        }
    }

    fn tell(&mut self, what: impl Into<String>, values: [String; 2]) {
        let what = what.into();
        let shown = values.map(|v| match v.is_empty() {
            true => NOTHING.to_owned(),
            false => v,
        });
        self.out.push(Difference {
            what,
            values: shown,
        });
    }

    /// Rows of names and values, matched by their names.
    fn rows(&mut self, two: [Vec<(String, String)>; 2]) {
        let [first, second] = two;
        let of = |rows: &[(String, String)], name: &str| {
            let own = rows.iter().find(|r| r.0 == name);
            own.map(|r| r.1.clone()).unwrap_or_default()
        };
        for (name, value) in &first {
            self.add(name.clone(), [value.clone(), of(&second, name)]);
        }
        for (name, value) in second {
            if !first.iter().any(|r| r.0 == name) {
                self.add(name, [String::new(), value]);
            }
        }
    }

    /// The single values that differ, by their places; `skip`: those that are
    /// told in another way.
    fn by_place<T: Serialize>(&mut self, about: &str, two: [&T; 2], skip: impl Fn(&str) -> bool) {
        let all: [Vec<Leaf>; 2] = two.map(leaves);
        let at = |leaves: &[Leaf], path: &str| -> Option<LeafValue> {
            let own = leaves.iter().find(|l| l.path == path);
            own.map(|l| l.value.clone())
        };
        let mut paths: Vec<&str> = Vec::new();
        for leaf in all.iter().flatten() {
            if !paths.contains(&leaf.path.as_str()) && !skip(&leaf.path) {
                paths.push(&leaf.path);
            }
        }
        for path in paths {
            let values = [at(&all[0], path), at(&all[1], path)];
            if is_equal(&values) {
                continue;
            }
            let lang = self.w.lang;
            let name = match &values[0] {
                Some(_) => leaf_words::name(two[0], path, lang),
                None => leaf_words::name(two[1], path, lang),
            };
            let mut shown = [String::new(), String::new()];
            for (i, v) in values.iter().enumerate() {
                if let Some(v) = v {
                    shown[i] = leaf_words::value(two[i], path, v, &self.w);
                }
            }
            if shown[0] == shown[1] {
                // Less apart than the decimals shown.
                shown = values.map(|v| v.map_or_else(String::new, |v| plain(&v)));
            }
            let what = match about.is_empty() {
                true => name,
                false => format!("{about}: {name}"),
            };
            self.tell(what, shown);
        }
    }

    fn kinds(&mut self, two: [&Study; 2]) {
        let kind = two.map(|s| self.t(s.kind.command()).to_owned());
        self.add(self.t("ana_rep_kind"), kind);
        let before = self.out.len();
        // Settings of two sorts cannot be held against each other.
        if before == 0 && two[0].kind.form().is_none() {
            self.by_place("", two.map(|s| &s.kind), is_only);
        } else if before == 0 {
            let own = two.map(|s| {
                let rows = study_rows::said(s.kind, self.w.f, self.w.lang).into_iter();
                let mut rows: Vec<(String, String)> =
                    rows.map(|(key, v)| (self.t(key).to_owned(), v)).collect();
                let entries = Entries::of(s.kind, self.source, &s.entries);
                rows.extend(entries.said(self.w.f, self.w.lang));
                rows
            });
            self.rows(own);
            if self.out.len() == before {
                // What its rows do not say: a value kept for later.
                self.by_place("", two.map(|s| &s.kind), |_| false);
                self.by_place("", two.map(|s| &s.entries), |_| false);
            }
        }
        let refine = two.map(|s| match s.refine {
            Some(r) => format!(
                "{} %, {}",
                self.w.f.text(Quantity::Real, r.target),
                r.passes
            ),
            None => String::new(),
        });
        self.add(self.t("f_ana_refine_target"), refine);
        let open = two.map(|s| {
            let all = leaves(&s.open).into_iter().map(|l| plain(&l.value));
            all.collect::<Vec<_>>().join(", ")
        });
        self.add(self.t("ana_cmp_open"), open);
    }

    fn tables(&mut self, two: [&Study; 2]) {
        self.add(self.t("ana_cmp_curve"), two.map(|s| in_line(&s.curve)));
        let mut settings: Vec<&String> = two.iter().flat_map(|s| s.courses.keys()).collect();
        settings.sort();
        settings.dedup();
        for setting in settings {
            let forms = two.iter().flat_map(|s| s.kind.courses());
            let form = forms.into_iter().find(|c| c.setting == setting);
            let name = form.map_or(setting.as_str(), |c| self.t(c.key));
            self.add(name, two.map(|s| in_line(s.course(setting))));
        }
    }

    fn material(&mut self, two: [&Study; 2]) {
        let a = self.a;
        let own = two.map(|s| a.material_of(s));
        let name = own.map(|m| match m {
            Some(m) => m.name.clone(),
            None => self.t("ana_cmp_of_part").to_owned(),
        });
        let what = self.t("ana_cmp_material");
        self.add(what, name);
        if let [Some(first), Some(second)] = own {
            self.by_place(what, [first, second], |path| path == "name");
        }
    }

    fn meshes(&mut self, two: [&MeshPart; 2]) {
        if two[0].id == two[1].id {
            return;
        }
        let what = self.t("ana_cmp_mesh");
        let length =
            |v: Option<f64>| v.map_or_else(String::new, |v| self.w.f.text(Quantity::Length, v));
        let size = two.map(|m| length(m.size));
        let sag = two.map(|m| length(m.sag));
        let detail = two.map(|m| analysis_words::detail(self.w.lang, &m.detail, self.w.f));
        let detail = detail.map(|rows| {
            let rows = rows.into_iter();
            rows.map(|(key, v)| (self.t(key).to_owned(), v)).collect()
        });
        self.add(format!("{what}: {}", self.t("ana_cmp_size")), size);
        self.add(format!("{what}: {}", self.t("ana_cmp_sag")), sag);
        let order = two.map(|m| self.t(order_key(m)).to_owned());
        self.add(self.t("ana_rep_order"), order);
        self.rows(detail);
        // The words leave this one out.
        let others = |path: &str| !path.starts_with("fineness");
        self.by_place(what, two.map(|m| &m.detail), others);
        let body = two.map(|m| m.body.map_or_else(String::new, |b| b.0.to_string()));
        self.add(format!("{what}: {}", self.t("ana_cmp_body")), body);
        self.items(
            two.map(|m| (&m.local_sizes[..], &[][..])),
            |s| s.base(),
            |w, i| analysis_words::local_size(w.lang, &i.what, w.f),
        );
    }

    /// Restraints, loads or local sizes, those that act and those switched
    /// off; what belongs together.
    fn items<T: Serialize>(
        &mut self,
        two: [(&[Item<T>], &[Item<T>]); 2],
        base: impl Fn(&T) -> &'static str,
        say: impl Fn(&Words, &Item<T>) -> String,
    ) -> Pairs {
        let all = two.map(|(on, off)| {
            let on = on.iter().map(|i| (i, true));
            on.chain(off.iter().map(|i| (i, false))).collect::<Vec<_>>()
        });
        let [first, second] = &all;
        let mut taken = vec![false; second.len()];
        let mut mate: Vec<Option<usize>> = vec![None; first.len()];
        // The same by name, then on the same faces, then the next alike.
        for step in 0..3 {
            for (n, (i, _)) in first.iter().enumerate() {
                if mate[n].is_some() {
                    continue;
                }
                let fits = |j: &Item<T>| {
                    base(&i.what) == base(&j.what)
                        && match step {
                            0 => i.name == j.name && self.same_faces(i, j),
                            1 => self.same_faces(i, j),
                            _ => true,
                        }
                };
                let found = (0..second.len()).find(|&k| !taken[k] && fits(second[k].0));
                if let Some(k) = found {
                    taken[k] = true;
                    mate[n] = Some(k);
                }
            }
        }
        let mut pairs = Pairs::new();
        for (n, &(i, on)) in first.iter().enumerate() {
            let Some(k) = mate[n] else {
                self.tell(i.name.clone(), [say(&self.w, i), String::new()]);
                pairs.push((Some(i.id), None));
                continue;
            };
            let (j, j_on) = second[k];
            pairs.push((Some(i.id), Some(j.id)));
            self.pair([i, j], [on, j_on], &say);
        }
        for (k, (j, _)) in second.iter().enumerate() {
            if !taken[k] {
                self.tell(j.name.clone(), [String::new(), say(&self.w, j)]);
                pairs.push((None, Some(j.id)));
            }
        }
        pairs
    }

    fn pair<T: Serialize>(
        &mut self,
        two: [&Item<T>; 2],
        on: [bool; 2],
        say: &impl Fn(&Words, &Item<T>) -> String,
    ) {
        let name = two[0].name.clone();
        let before = self.out.len();
        self.add(name.clone(), two.map(|i| say(&self.w, i)));
        if self.out.len() == before {
            self.by_place(&name, two.map(|i| &i.what), |_| false);
            let tables = |i: &Item<T>| (i.over_time.clone(), i.rows.clone());
            let own = two.map(tables);
            if own[0] != own[1] && self.out.len() == before {
                self.by_place(&name, [&own[0], &own[1]], |_| false);
            }
        }
        if !self.same_faces(two[0], two[1]) {
            let faces = two.map(|i| {
                let all = self.a.with_groups(&i.supports, &i.groups);
                let names: Vec<&str> = all.iter().map(|s| s.label.as_str()).collect();
                names.join(", ")
            });
            self.tell(format!("{name}: {}", self.t("ana_rep_faces")), faces);
        }
        let on = on.map(|on| self.w.yes_or_no(on).to_owned());
        self.add(format!("{name}: {}", self.t("ana_cmp_on")), on);
    }

    fn same_faces<T>(&self, i: &Item<T>, j: &Item<T>) -> bool {
        let [i, j] = [i, j].map(|i| self.a.with_groups(&i.supports, &i.groups));
        let within =
            |a: &[Support], b: &[Support]| a.iter().all(|s| b.iter().any(|o| o.is_same(s)));
        within(&i, &j) && within(&j, &i)
    }

    /// The one support of a shaken study that moves: another item in each, so
    /// it is held against what belongs together.
    fn moved_alone(&mut self, two: [&Study; 2], held: &Pairs) {
        let only = two.map(|s| s.kind.shaking().and_then(|s| s.only));
        if only[0].is_none() && only[1].is_none() {
            return;
        }
        if only[0].is_some() && held.contains(&(only[0], only[1])) {
            return;
        }
        let name = |s: &Study, id: Option<u64>| {
            let own = s.with_off().find(|i| Some(i.id) == id);
            own.map(|i| i.name.to_owned()).unwrap_or_default()
        };
        let names = [name(two[0], only[0]), name(two[1], only[1])];
        self.tell(self.t("ana_cmp_only"), names);
    }

    fn inputs(&mut self, two: [&Study; 2]) {
        let said = two.map(|s| {
            let line = |i: &Input| (self.takes(s, i), self.given(i));
            s.inputs.iter().map(line).collect::<Vec<_>>()
        });
        let [first, mut second] = said;
        for (what, value) in first {
            // One that takes several results of a sort has them by the study
            // they come from.
            let same = second
                .iter()
                .position(|o| *o == (what.clone(), value.clone()));
            let mate = same.or_else(|| second.iter().position(|o| o.0 == what));
            let other = mate.map(|k| second.remove(k).1);
            self.add(what, [value, other.unwrap_or_default()]);
        }
        for (what, value) in second {
            self.tell(what, [String::new(), value]);
        }
    }

    /// Which result it takes, and what of it takes it.
    fn takes(&self, s: &Study, i: &Input) -> String {
        let what = s.feed_of(i).map_or(i.what.as_str(), |f| self.t(f.name));
        let to = i.to.and_then(|id| s.supported().find(|o| o.id == id));
        match to {
            Some(to) => format!("{}: {what}", to.name),
            None => what.to_owned(),
        }
    }

    /// The study it comes from and how it counts.
    fn given(&self, i: &Input) -> String {
        let from = self.a.study(i.from).map_or("", |s| s.name.as_str());
        let mut out = from.to_owned();
        for leaf in leaves(i) {
            if !matches!(leaf.path.as_str(), "from" | "what" | "to") {
                let name = leaf_words::name(i, &leaf.path, self.w.lang);
                out += &format!(", {name} {}", plain(&leaf.value));
            }
        }
        out
    }
}

/// A value to its last decimal.
fn plain(v: &LeafValue) -> String {
    match v {
        LeafValue::Number(v) => v.to_string(),
        LeafValue::Count(n) => n.to_string(),
        LeafValue::Switch(on) => on.to_string(),
        LeafValue::Name(name) => name.clone(),
    }
}

/// Numbers that differ by no more than their last digits are one: a file read
/// again is no other model.
fn is_equal(two: &[Option<LeafValue>; 2]) -> bool {
    match two {
        [Some(LeafValue::Number(a)), Some(LeafValue::Number(b))] => {
            (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
        }
        [a, b] => a == b,
    }
}

/// A number both studies give, side by side.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Outcome {
    pub(crate) name: String,
    /// The first, the second and the second less the first.
    pub(crate) values: [String; 3],
    /// That over the larger of the two; empty where both are 0.
    pub(crate) part: String,
}

/// The numbers `two` studies have in common, both computed and up to date.
pub(crate) fn outcomes(
    a: &Analysis,
    two: [&Study; 2],
    sources: &Sources,
    w: &Words,
) -> Vec<Outcome> {
    let solved = two.map(|s| current_solution(a, s, sources));
    let [Some(first), Some(second)] = solved else {
        return Vec::new();
    };
    let single = |s: &Study| s.kind.about().gives.numbers.iter().filter(|g| !g.several);
    let mut out = Vec::new();
    for given in single(two[0]) {
        let Some(other) = single(two[1]).find(|g| g.id == given.id) else {
            continue;
        };
        let read = [given.read(&first.values), other.read(&second.values)];
        let [[x], [y]] = [&read[0][..], &read[1][..]] else {
            continue;
        };
        let (x, y, q) = (*x, *y, given.quantity);
        // A step of a temperature is not a temperature.
        let step = match q {
            Quantity::Temperature => Quantity::TemperatureDifference,
            q => q,
        };
        let most = x.abs().max(y.abs());
        out.push(Outcome {
            name: tr(w.lang, given.name).to_owned(),
            values: [w.f.result(q, x), w.f.result(q, y), w.f.result(step, y - x)],
            part: match most > 0.0 {
                true => format!("{:+.2} %", (y - x) / most * 100.0),
                false => String::new(),
            },
        });
    }
    out
}

/// The place of [`crate::analysis::Shaking::only`].
fn is_only(path: &str) -> bool {
    path.ends_with(".only")
}

fn order_key(m: &MeshPart) -> &'static str {
    match m.order {
        crate::analysis::ElementOrder::Parabolic => "ana_order_parabolic",
        crate::analysis::ElementOrder::Linear => "ana_order_linear",
    }
}

#[cfg(test)]
#[path = "study_compare_tests.rs"]
mod tests;
