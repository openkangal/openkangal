// SPDX-License-Identifier: AGPL-3.0-or-later
//! Taking over a newer template where an older one was inserted: what the
//! template changed comes, what the person changed stays, and what both
//! changed is asked (docs/design/feature-templates.md, section 7).

use super::insert::told;
use super::mark::write_value;
use super::{Origin, OriginFeature, TemplateSource};
use crate::body::Failure;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::params::{fields, ParamKind, ParamRef};

/// A setting both sides changed, or a feature the template dropped that is
/// still in use.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub feature: FeatureId,
    pub about: About,
}

#[derive(Clone, Debug, PartialEq)]
pub enum About {
    /// A number, by its path.
    Number {
        path: String,
        kind: ParamKind,
        mine: f64,
        new: f64,
    },
    /// The settings that are no numbers.
    Settings,
    /// The template has it no longer, but something outside reads it.
    Gone,
}

impl Question {
    /// Are both about the same thing, whatever the values?
    pub fn same(&self, other: &Question) -> bool {
        let about = match (&self.about, &other.about) {
            (About::Number { path: a, .. }, About::Number { path: b, .. }) => a == b,
            (a, b) => a == b,
        };
        self.feature == other.feature && about
    }
}

/// The number after a take-over: `was` as inserted, `mine` now, `new` as the
/// template has it. `None`: both changed it.
fn settled(was: f64, mine: f64, new: f64) -> Option<f64> {
    if new == was || mine == new {
        Some(mine)
    } else if mine == was {
        Some(new)
    } else {
        None
    }
}

/// Merges one feature: `was` as inserted, `mine` now, `new` as the template
/// has it. `takes` answers a question: `true` takes the new one.
struct Merge<'a> {
    feature: FeatureId,
    /// The numbers the template asks for: the person's in any case.
    own: &'a [String],
    takes: &'a dyn Fn(&Question) -> bool,
    asked: Vec<Question>,
}

/// The settings that are no numbers, with the numbers all alike. The points
/// of a sketch move with its dimensions and are left out.
fn rest(kind: &FeatureKind) -> String {
    let mut kind = kind.clone();
    for p in fields::params(&kind) {
        fields::set(&mut kind, &p.path, 1.0);
    }
    let sketch = matches!(kind, FeatureKind::Sketch(_));
    let value = serde_json::to_value(&kind).unwrap_or_default();
    let mut text = String::new();
    write_value(&mut text, &value, sketch);
    text
}

impl Merge<'_> {
    fn ask(&mut self, about: About) -> bool {
        let question = Question {
            feature: self.feature,
            about,
        };
        let new = (self.takes)(&question);
        self.asked.push(question);
        new
    }

    fn merged(&mut self, was: &FeatureKind, mine: &FeatureKind, new: &FeatureKind) -> FeatureKind {
        if new == was {
            return mine.clone();
        }
        if mine == was && self.own.is_empty() {
            return new.clone();
        }
        let before = rest(was);
        let (mine_moved, new_moved) = (rest(mine) != before, rest(new) != before);
        let keeps_mine = mine_moved && !(new_moved && self.ask(About::Settings));
        let mut out = if keeps_mine { mine } else { new }.clone();
        for p in fields::params(&out) {
            let of = |kind| fields::get(kind, &p.path).map(|(_, v)| v);
            let (Some(b), Some(m), Some(n)) = (of(was), of(mine), of(new)) else {
                continue;
            };
            let settled = match self.own.contains(&p.path) {
                true => Some(m),
                false => settled(b, m, n),
            };
            let value = settled.unwrap_or_else(|| {
                let about = About::Number {
                    path: p.path.clone(),
                    kind: p.kind,
                    mine: m,
                    new: n,
                };
                if self.ask(about) {
                    n
                } else {
                    m
                }
            });
            fields::set(&mut out, &p.path, value);
        }
        out
    }
}

/// The pairs of features that stay the same through a change: the longest
/// common row, features of one id before others of the same kind.
fn matched(
    old: &[(FeatureId, &FeatureKind)],
    new: &[(FeatureId, &FeatureKind)],
) -> Vec<(usize, usize)> {
    let worth = |i: usize, j: usize| {
        let same = std::mem::discriminant(old[i].1) == std::mem::discriminant(new[j].1);
        match (same, old[i].0 == new[j].0) {
            (true, true) => 1000,
            (true, false) => 1,
            _ => 0,
        }
    };
    let mut best = vec![vec![0u32; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            let pair = match worth(i, j) {
                0 => 0,
                w => w + best[i + 1][j + 1],
            };
            best[i][j] = pair.max(best[i + 1][j]).max(best[i][j + 1]);
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < old.len() && j < new.len() {
        let w = worth(i, j);
        if w > 0 && best[i][j] == w + best[i + 1][j + 1] {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if best[i][j] == best[i + 1][j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

impl Document {
    /// Takes over `source` at place `at` of group `group`, and tells what
    /// both sides changed. `extra` gives the inputs the older version did not
    /// have; `takes` answers the questions, `true` for the template's side.
    /// Nothing changes when it is refused.
    pub fn renew_template(
        &mut self,
        (group, at): (u32, usize),
        source: &TemplateSource,
        extra: &[(String, Reference)],
        takes: &dyn Fn(&Question) -> bool,
    ) -> Result<Vec<Question>, Failure> {
        let kept = self.state.organisation.group(group);
        let origin = kept.and_then(|g| g.origins.get(at)).cloned();
        let origin = origin.ok_or("err_template_empty")?;
        let mut trial = self.without_history();
        let questions = trial.renew_at(group, at, &origin, source, extra, takes)?;
        self.state = trial.state;
        Ok(questions)
    }

    /// The inputs of `source` for which nothing was picked at `origin`.
    pub fn new_inputs(origin: &Origin, source: &TemplateSource) -> Vec<super::Input> {
        let known = |i: &super::Input| origin.inputs.iter().any(|o| o.name == i.name);
        source.inputs().into_iter().filter(|i| !known(i)).collect()
    }

    fn renew_at(
        &mut self,
        group: u32,
        at: usize,
        origin: &Origin,
        source: &TemplateSource,
        extra: &[(String, Reference)],
        takes: &dyn Fn(&Question) -> bool,
    ) -> Result<Vec<Question>, Failure> {
        let here = |doc: &Document, f: &OriginFeature| doc.feature(f.id).is_some();
        let first = origin.features.iter().find(|f| here(self, f));
        let into = first.and_then(|f| self.container_of(f.id));
        let into = into.ok_or("err_template_empty")?;

        let mut picked = Vec::new();
        for input in source.inputs() {
            let known = origin.inputs.iter().find(|i| i.name == input.name);
            let given = extra.iter().find(|(name, _)| *name == input.name);
            let element = (known.map(|i| &i.element)).or(given.map(|(_, e)| e));
            let element = element.ok_or_else(|| told("err_template_new_input", &input.name))?;
            picked.push(element.clone());
        }
        // The values are the person's; a new one starts as usual.
        let mine = |name: &str| {
            let value = origin.values.iter().find(|v| v.name == name)?;
            self.param_value(&value.param).map(|(v, _)| v)
        };
        let values: Vec<f64> = source
            .values()
            .iter()
            .map(|v| mine(&v.name).unwrap_or(v.now))
            .collect();

        // The new version is made beside the old one, then what matches
        // takes the place of the old features, which keep their ids.
        let in_work = self.state.in_work;
        let ids = self.state.features.iter().map(|f| f.id);
        let within: Vec<FeatureId> = ids
            .filter(|&id| self.container_of(id) == Some(into))
            .collect();
        if let Some(&last) = within.last() {
            self.set_in_work(last);
        }
        let mut fresh = self.insert_copy(source, &picked, &values, into)?;
        self.state.in_work = in_work;
        let kinds: Vec<FeatureKind> = (fresh.features.iter())
            .map(|f| f.as_inserted.clone())
            .collect();
        let old: Vec<_> = (origin.features.iter())
            .map(|f| (f.was, &f.as_inserted))
            .collect();
        let new: Vec<_> = (fresh.features.iter().zip(&kinds))
            .map(|(f, kind)| (f.was, kind))
            .collect();
        let pairs = matched(&old, &new);

        let id_of = |made: FeatureId| {
            let j = fresh.features.iter().position(|f| f.id == made)?;
            let (i, _) = pairs.iter().find(|&&(_, new)| new == j)?;
            let old = &origin.features[*i];
            here(self, old).then_some(old.id)
        };
        let ids: Vec<(FeatureId, Option<FeatureId>)> =
            fresh.features.iter().map(|f| (f.id, id_of(f.id))).collect();
        let stays = |made: FeatureId| {
            let known = ids.iter().find(|(id, _)| *id == made);
            known.and_then(|(_, old)| *old).unwrap_or(made)
        };
        let made: Vec<FeatureId> = ids.iter().map(|(id, _)| *id).collect();
        for (feature, kind) in fresh.features.iter_mut().zip(kinds.iter()) {
            let mut kind = kind.clone();
            kind.remap_ids(&mut |id| stays(id));
            feature.as_inserted = kind;
        }

        let mut questions = Vec::new();
        for (feature, &id) in fresh.features.iter_mut().zip(&made) {
            let target = stays(id);
            feature.id = target;
            let kind = if target == id {
                feature.as_inserted.clone()
            } else {
                let was = origin.features.iter().find(|f| f.id == target);
                let was = was.map_or(&feature.as_inserted, |f| &f.as_inserted);
                let own: Vec<String> = (fresh.values.iter())
                    .filter_map(|v| match &v.param {
                        ParamRef::Feature { feature, path } if *feature == id => Some(path.clone()),
                        _ => None,
                    })
                    .collect();
                let mut merge = Merge {
                    feature: target,
                    own: &own,
                    takes,
                    asked: Vec::new(),
                };
                let mine = self.feature(target).map(|f| f.kind.clone());
                let mine = mine.unwrap_or_else(|| feature.as_inserted.clone());
                let kind = merge.merged(was, &mine, &feature.as_inserted);
                questions.append(&mut merge.asked);
                kind
            };
            if let Some(f) = self.feature_mut(target) {
                f.kind = kind;
            }
            if let Some(sketch) = self.sketch_mut(target) {
                crate::constrain::solve(sketch, &[]);
            }
        }
        // The formulas among the features, on the ones that stay.
        let formulas = source.document.formulas_within(&source.template.features);
        let copy_of = |old: FeatureId| fresh.features.iter().find(|f| f.was == old).map(|f| f.id);
        // Each in the order of the template: a new one follows the one
        // before it.
        let mut before: Option<FeatureId> = None;
        for f in &fresh.features {
            if let (Some(before), true) = (before, made.contains(&f.id)) {
                self.move_after(f.id, before);
            }
            before = Some(f.id);
        }
        let doubles = ids.iter().filter(|(_, old)| old.is_some());
        let doubles: Vec<FeatureId> = doubles.map(|(id, _)| *id).collect();
        self.delete_targets(&doubles, false);
        self.paste_relations(&formulas, &copy_of);

        // What the person had deleted stays so, unless something new reads it.
        for (i, j) in pairs.iter().rev() {
            let id = made[*j];
            let old = origin.features[*i].id;
            if stays(id) == id && self.feature(old).is_none() && self.users_of(id).is_empty() {
                self.delete_targets(&[id], false);
                fresh.features[*j].id = old;
            }
        }
        for value in &mut fresh.values {
            if let ParamRef::Feature { feature, .. } = &mut value.param {
                *feature = stays(*feature);
            }
        }
        let used: Vec<FeatureId> = fresh.features.iter().map(|f| f.id).collect();
        let members: Vec<FeatureId> = (fresh.features.iter().map(|f| f.id))
            .filter(|&id| self.feature(id).is_some())
            .collect();
        let members = self.groupable(&members);
        self.state
            .organisation
            .renew_origin(group, at, fresh, &members);
        for old in &origin.features {
            let used = used.contains(&old.id);
            if used || !here(self, old) {
                continue;
            }
            let of_old = |id: &FeatureId| origin.features.iter().any(|f| f.id == *id);
            let outside = self.users_of(old.id).iter().any(|u| !of_old(u));
            let gone = Question {
                feature: old.id,
                about: About::Gone,
            };
            let goes = !outside || takes(&gone);
            if outside {
                questions.push(gone);
            }
            if goes {
                self.delete_targets(&[old.id], false);
            }
        }
        self.apply_relations();
        Ok(questions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_states_of_a_number() {
        // Height, width, angle and bore as inserted and in the new version.
        let was = [20.0, 4.0, 1.0, 3.0];
        let new = [20.0, 5.0, 2.0, 3.2];
        let of = |mine: [f64; 4]| -> Vec<Option<f64>> {
            (0..4).map(|i| settled(was[i], mine[i], new[i])).collect()
        };
        let a = of([35.0, 4.0, 1.0, 3.0]);
        assert_eq!(a, [Some(35.0), Some(5.0), Some(2.0), Some(3.2)]);
        let b = of([20.0, 4.0, 1.5, 3.0]);
        assert_eq!(b, [Some(20.0), Some(5.0), None, Some(3.2)]);
    }

    #[test]
    fn features_are_matched_by_id_and_then_by_kind() {
        let body = FeatureKind::Body;
        let axes = FeatureKind::AxisSystems;
        let id = FeatureId;
        let old = [(id(7), &body), (id(9), &axes)];
        // One put in between, with the ids of the same document.
        let new = [(id(7), &body), (id(12), &body), (id(9), &axes)];
        assert_eq!(matched(&old, &new), [(0, 0), (1, 2)]);
        // Saved elsewhere: other ids, the same kinds.
        let other = [(id(31), &body), (id(40), &axes)];
        assert_eq!(matched(&old, &other), [(0, 0), (1, 1)]);
    }
}
