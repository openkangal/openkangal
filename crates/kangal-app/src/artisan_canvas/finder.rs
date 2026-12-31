// SPDX-License-Identifier: AGPL-3.0-or-later
//! The node finder: a search box opened by a double-click on empty canvas
//! or Tab. It lists the node types of the registry by title, group, id
//! and summary; Enter (or a click) adds the highlighted one where the
//! finder was opened.

use super::home::Home;
use super::view::group_name;
use eframe::egui::{self, Key, Pos2};
use kangal_core::artisan::engine::node::NodeDef;
use kangal_core::artisan::engine::Value;
use kangal_core::block_library::{Library, LibraryBlock};
use kangal_core::i18n::{tr, Lang};
use std::sync::Arc;

/// How many matches the list shows.
const SHOWN: usize = 12;

#[derive(Clone, Debug)]
pub(super) struct Finder {
    /// Where the new node goes, in graph units.
    pub at_graph: Pos2,
    /// Where the box is drawn, on screen.
    pub at_screen: Pos2,
    pub query: String,
    /// What was found last, in which kind of graph and for which query: the
    /// registry is searched again only when something else is typed.
    found: Option<(Home, String, Vec<&'static NodeDef>)>,
    pub highlighted: usize,
    /// Focus is given to the search line on the first frame only.
    pub focused: bool,
}

impl Finder {
    pub fn new(at_graph: Pos2, at_screen: Pos2) -> Finder {
        Finder {
            at_graph,
            at_screen,
            query: String::new(),
            found: None,
            highlighted: 0,
            focused: false,
        }
    }

    fn found(&mut self, home: Home) -> Vec<&'static NodeDef> {
        match &self.found {
            Some((of, query, found)) if *of == home && *query == self.query => found.clone(),
            _ => {
                let found = matches(&self.query, home);
                self.found = Some((home, self.query.clone(), found.clone()));
                found
            }
        }
    }
}

/// Node types matching `query`, best first: title starts with it, then
/// title contains it, then the id, the group, the summary. Every word of
/// the query must match somewhere.
pub(super) fn matches(query: &str, home: Home) -> Vec<&'static NodeDef> {
    let reg = home.registry();
    let q = query.trim().to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut scored: Vec<(u32, &'static NodeDef)> = reg
        .defs()
        // A cluster is made of blocks, never empty.
        .filter(|d| d.id != kangal_core::artisan_cluster::CLUSTER)
        .filter_map(|d| {
            let title = d.title.to_lowercase();
            let id = d.id.to_lowercase();
            let group = group_name(d.group).to_lowercase();
            let summary = d.summary.to_lowercase();
            let all = format!("{title} {id} {group} {summary}");
            if !words.iter().all(|w| all.contains(w)) {
                return None;
            }
            let score = if q.is_empty() {
                5
            } else if title.starts_with(&q) {
                0
            } else if title.contains(&q) {
                1
            } else if id.contains(&q) {
                2
            } else if group.contains(&q) {
                3
            } else {
                4
            };
            Some((score, d))
        })
        .collect();
    scored.sort_by(|a, b| {
        (a.0, a.1.group, a.1.title)
            .partial_cmp(&(b.0, b.1.group, b.1.title))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    scored.into_iter().map(|(_, d)| d).collect()
}

/// A node made ready from what was typed: its type, the values of its
/// inputs and its options.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Recipe {
    pub ty: &'static str,
    pub label: String,
    pub constants: Vec<(&'static str, Vec<Value>)>,
    pub options: Vec<(&'static str, Value)>,
}

fn number(t: &str) -> Option<f64> {
    t.trim().parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Typed shortcuts: a number is a slider at it (`5`), `a..b` or `a<b` a
/// slider over that range, `a..v..b` or `a<v<b` one at `v`; numbers
/// written without decimals make a whole-number slider. `x,y,z` is a
/// point; `=formula` or `f(a,b)=formula` an expression node.
pub(super) fn shortcut(query: &str) -> Option<Recipe> {
    let q = query.trim();
    if q.is_empty() {
        return None;
    }
    if let Some((head, formula)) = q.split_once('=') {
        let head = head.trim();
        let callable = head.is_empty()
            || (head.ends_with(')') && head.contains('(') && !head.starts_with('('));
        if callable && !formula.trim().is_empty() {
            let formula = formula.trim().to_owned();
            return Some(Recipe {
                ty: kangal_core::artisan::EXPRESSION,
                label: format!("Expression: {formula}"),
                constants: Vec::new(),
                options: vec![("expression", Value::Text(formula))],
            });
        }
        return None;
    }
    let parts: Vec<&str> = q.split(',').collect();
    if parts.len() == 3 {
        let xyz: Option<Vec<f64>> = parts.iter().map(|p| number(p)).collect();
        let xyz = xyz?;
        return Some(Recipe {
            ty: "vector.point@1",
            label: format!("Construct point {{{}, {}, {}}}", xyz[0], xyz[1], xyz[2]),
            constants: ["x", "y", "z"]
                .into_iter()
                .zip(&xyz)
                .map(|(n, v)| (n, vec![Value::Number(*v)]))
                .collect(),
            options: Vec::new(),
        });
    }
    let parts: Vec<&str> = if q.contains("..") {
        q.split("..").collect()
    } else {
        q.split('<').collect()
    };
    let values: Option<Vec<f64>> = parts.iter().map(|p| number(p)).collect();
    let values = values?;
    let integer = !q.contains('.') || parts.iter().all(|p| !p.contains('.'));
    let (lo, v, hi) = match values[..] {
        [v] => {
            let span = if v == 0.0 { 10.0 } else { v.abs() * 2.0 };
            let lo = if v < 0.0 { -span } else { 0.0 };
            (lo, v, lo + span.max(v.abs()))
        }
        [a, b] => (a.min(b), a, a.max(b)),
        [a, v, b] => (a.min(b), v, a.max(b)),
        _ => return None,
    };
    let range = vec![
        ("min", Value::Number(lo)),
        ("max", Value::Number(hi)),
        ("soft_min", Value::Number(lo)),
        ("soft_max", Value::Number(hi)),
        ("integer", Value::Bool(integer)),
    ];
    Some(Recipe {
        ty: "input.slider@1",
        label: format!("Slider {v} ({lo} to {hi})"),
        constants: vec![("value", vec![Value::Number(v)])],
        options: range,
    })
}

/// What the finder did this frame.
pub(super) enum FinderOutcome {
    Open,
    Closed,
    /// A block of the user's library, by its id.
    Own(String),
    Add(&'static str),
    Make(Recipe),
}

/// The most blocks of the user's own among the matches.
const OWN_SHOWN: usize = 4;

/// The user's own blocks that `query` names.
fn own<'a>(library: &'a Library, home: Home, query: &str) -> Vec<&'a Arc<LibraryBlock>> {
    match query.trim() {
        "" => Vec::new(),
        words => super::library_ui::found(library, home, words)
            .take(OWN_SHOWN)
            .collect(),
    }
}

/// Draws the finder over the canvas.
pub(super) fn show(
    ctx: &egui::Context,
    f: &mut Finder,
    home: Home,
    library: &Library,
    lang: Lang,
) -> FinderOutcome {
    let found = f.found(home);
    let own = own(library, home, &f.query);
    let recipe = shortcut(&f.query).filter(|r| home.registry().get(r.ty).is_some());
    let mut outcome = FinderOutcome::Open;
    let (down, up, enter, esc) = ctx.input(|i| {
        (
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::Enter),
            i.key_pressed(Key::Escape),
        )
    });
    let shown = own.len() + found.len().min(SHOWN);
    if down && shown > 0 {
        f.highlighted = (f.highlighted + 1).min(shown - 1);
    }
    if up {
        f.highlighted = f.highlighted.saturating_sub(1);
    }
    f.highlighted = f.highlighted.min(shown.saturating_sub(1));
    let area = egui::Area::new(egui::Id::unique("artisan_finder"))
        .order(egui::Order::Foreground)
        .fixed_pos(f.at_screen)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(300.0);
                let before = f.query.clone();
                let line = ui.add(
                    egui::TextEdit::singleline(&mut f.query)
                        .id(egui::Id::unique("artisan_finder_query"))
                        .hint_text(tr(lang, "ac_find_hint"))
                        .desired_width(f32::INFINITY),
                );
                if !f.focused {
                    line.request_focus();
                    f.focused = true;
                }
                if f.query != before {
                    f.highlighted = 0;
                }
                ui.separator();
                if let Some(r) = &recipe {
                    if ui.selectable_label(true, &r.label).clicked() {
                        outcome = FinderOutcome::Make(r.clone());
                    }
                }
                if shown == 0 && recipe.is_none() {
                    ui.weak(tr(lang, "ac_no_match"));
                }
                for (i, b) in own.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let is_on = recipe.is_none() && i == f.highlighted;
                        let row = ui.selectable_label(is_on, &b.about.name);
                        if row.on_hover_text(&b.about.note).clicked() {
                            outcome = FinderOutcome::Own(b.about.id.clone());
                        }
                        ui.weak(tr(lang, "al_title"));
                    });
                }
                for (i, d) in found.iter().take(SHOWN).enumerate() {
                    let i = own.len() + i;
                    ui.horizontal(|ui| {
                        let row = ui
                            .selectable_label(recipe.is_none() && i == f.highlighted, d.title)
                            .on_hover_text(format!("{}\n{}", d.summary, d.id));
                        if row.clicked() {
                            outcome = FinderOutcome::Add(d.id);
                        }
                        ui.weak(group_name(d.group));
                    });
                }
            });
        });
    if matches!(outcome, FinderOutcome::Open) {
        if enter {
            let at = f.highlighted;
            let block = || found.get(at.checked_sub(own.len())?);
            outcome = match (&recipe, own.get(at)) {
                (Some(r), _) => FinderOutcome::Make(r.clone()),
                (None, Some(b)) => FinderOutcome::Own(b.about.id.clone()),
                (None, None) => block().map_or(FinderOutcome::Closed, |d| FinderOutcome::Add(d.id)),
            };
        } else if esc {
            outcome = FinderOutcome::Closed;
        } else if ctx.input(|i| i.pointer.any_pressed())
            && !area.response.contains_pointer()
            && f.focused
        {
            // A press elsewhere closes it, as a menu does.
            outcome = FinderOutcome::Closed;
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::doc::FeatureId;

    const PART: Home = Home::Part(FeatureId(1));

    #[test]
    fn the_finder_ranks_title_matches_first_and_needs_every_word() {
        let m = matches("slider", PART);
        assert_eq!(m.first().map(|d| d.id), Some("input.slider@1"));
        let m = matches("series", PART);
        assert_eq!(m.first().map(|d| d.id), Some("seq.series@1"));
        let m = matches("construct point", PART);
        assert_eq!(m.first().map(|d| d.id), Some("vector.point@1"));
        assert!(matches("nothing like this", PART).is_empty());
        assert!(matches("", PART).len() > 30);
    }

    #[test]
    fn typed_shortcuts_make_sliders_points_and_expressions() {
        let s = shortcut("0..6..12").unwrap();
        assert_eq!(s.ty, "input.slider@1");
        assert_eq!(s.constants, [("value", vec![Value::Number(6.0)])]);
        assert!(s.options.contains(&("max", Value::Number(12.0))));
        assert!(s.options.contains(&("integer", Value::Bool(true))));
        let s = shortcut("0.5<2.25").unwrap();
        assert!(s.options.contains(&("integer", Value::Bool(false))));
        assert!(s.options.contains(&("min", Value::Number(0.5))));
        assert_eq!(shortcut("1, 2, 3").unwrap().ty, "vector.point@1");
        assert_eq!(
            shortcut("f(a,b) = a*b").unwrap().options,
            [("expression", Value::Text("a*b".into()))]
        );
        assert!(shortcut("slider").is_none());
        assert!(shortcut("a = b").is_none());
    }
}
