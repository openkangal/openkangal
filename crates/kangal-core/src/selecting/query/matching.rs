// SPDX-License-Identifier: AGPL-3.0-or-later
//! Trying a search condition on the features of a part and the components
//! of a product.

use super::{Cond, Key, Op};
use crate::command::{Cx, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::kernel::brep::BodyKind;
use crate::params::expr::{self, BareUnits, FormulaError};
use crate::params::{fields, ParamKind};

/// The broad kinds a search takes beside the name of a command's feature
/// (`Pad`, `EdgeFillet`): i18n keys of the list, and the word in the text.
pub const KINDS: [(&str, &str); 9] = [
    ("search_any_kind", ""),
    ("search_kind_body", "body"),
    ("search_kind_set", "geometrical_set"),
    ("search_kind_sketch", "sketch"),
    ("search_kind_plane", "plane"),
    ("search_kind_point", "point"),
    ("search_kind_line", "curve"),
    ("search_kind_surface", "surface"),
    ("search_kind_solid", "solid"),
];

/// What a condition is tried on.
struct Subject<'a> {
    name: &'a str,
    /// Words its kind answers to, lower case, without spaces.
    kinds: Vec<String>,
    colour: Option<[u8; 3]>,
    hidden: bool,
    active: bool,
    failed: bool,
    feature: Option<FeatureId>,
}

/// The kind of a feature as a search names it: `EdgeFillet`.
pub fn kind_name(kind: &FeatureKind) -> &'static str {
    kind.tag()
}

/// Lower case, without spaces, underscores and hyphens.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, ' ' | '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect()
}

fn broad(cx: &Cx, id: FeatureId, kind: &FeatureKind) -> &'static str {
    match kind {
        FeatureKind::Body => "body",
        FeatureKind::GeometricalSet(_) => "geometricalset",
        FeatureKind::Sketch(_) => "sketch",
        FeatureKind::Plane(_) | FeatureKind::RefPlane(_) => "plane",
        FeatureKind::RefPoint(_) => "point",
        FeatureKind::RefLine(_) => "curve",
        k if k.is_solid_feature() => "solid",
        _ => match cx
            .build
            .shape(id)
            .filter(|s| s.feature == id)
            .and_then(|s| s.solid.kind())
        {
            Some(BodyKind::Solid) => "solid",
            Some(BodyKind::Sheet) => "surface",
            Some(BodyKind::Wire) => "curve",
            Some(BodyKind::Point) => "point",
            None => "",
        },
    }
}

/// Whether `text` fits `pattern`: `*` stands for any text, `?` for one
/// character; case does not count.
fn fits(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let (mut i, mut j) = (0, 0);
    // Where the last `*` was, and what it stood for so far.
    let mut star: Option<(usize, usize)> = None;
    while i < t.len() {
        if j < p.len() && p[j] == '*' {
            star = Some((j, i));
            j += 1;
        } else if j < p.len() && (p[j] == '?' || p[j] == t[i]) {
            i += 1;
            j += 1;
        } else if let Some((at, from)) = star {
            star = Some((at, from + 1));
            i = from + 1;
            j = at + 1;
        } else {
            return false;
        }
    }
    p[j..].iter().all(|c| *c == '*')
}

/// The colour a word or `#RRGGBB` names; `Some(None)` for `none`.
fn colour(text: &str) -> Option<Option<[u8; 3]>> {
    let word = text.trim().to_lowercase();
    if word == "none" || word == "default" {
        return Some(None);
    }
    if let Some(hex) = word.strip_prefix('#') {
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        return Some(Some([part(0)?, part(2)?, part(4)?]));
    }
    let word = if word == "gray" { "grey".into() } else { word };
    crate::graphics::STANDARD_COLOURS
        .iter()
        .find(|(key, _)| key.strip_prefix("gp_") == Some(word.as_str()))
        .map(|(_, rgb)| Some(*rgb))
}

fn yes(text: &str) -> bool {
    matches!(
        text.trim().to_lowercase().as_str(),
        "yes" | "true" | "1" | "on"
    )
}

/// The value written in a condition, as a parameter of kind `kind` has it
/// (mm, radians).
fn number(text: &str, kind: ParamKind) -> Option<f64> {
    let e = expr::parse(text, &|_| None).ok()?;
    let nothing = |_: &crate::params::ParamRef| Err(FormulaError::Domain("="));
    let q = expr::eval(&e, &nothing, BareUnits::FORMULA).ok()?;
    expr::assign(q, kind, BareUnits::FORMULA).ok()
}

fn compared(a: f64, op: Op, b: f64) -> bool {
    let same = (a - b).abs() <= 1e-6 * (1.0 + a.abs().max(b.abs()));
    match op {
        Op::Is => same,
        Op::IsNot => !same,
        Op::Less => a < b && !same,
        Op::AtMost => a < b || same,
        Op::More => a > b && !same,
        Op::AtLeast => a > b || same,
    }
}

fn holds(cx: &Cx, s: &Subject, cond: &Cond) -> bool {
    match cond {
        Cond::All(parts) => parts.iter().all(|c| holds(cx, s, c)),
        Cond::Any(parts) => parts.iter().any(|c| holds(cx, s, c)),
        Cond::Not(c) => !holds(cx, s, c),
        Cond::Holds(word) => s.name.to_lowercase().contains(&word.to_lowercase()),
        Cond::Is {
            key: Key::Param(path),
            op,
            value,
        } => param(cx, s, path, *op, value),
        Cond::Is { key, op, value } => {
            let is = match key {
                Key::Name => fits(s.name, value),
                Key::Kind => {
                    let wanted = plain(value);
                    s.kinds.iter().any(|k| fits(k, &wanted))
                }
                Key::Colour => colour(value).is_some_and(|c| c == s.colour),
                Key::Visible => yes(value) != s.hidden,
                Key::Active => yes(value) == s.active,
                Key::Failed => yes(value) == s.failed,
                Key::In => s.feature.is_some_and(|f| inside(cx, f, value)),
                Key::Set => s.feature.is_some_and(|f| {
                    let sets = &cx.doc.state.organisation.sets;
                    sets.iter().any(|set| {
                        fits(&set.name, value) && set.items.iter().any(|i| i.feature == f)
                    })
                }),
                Key::Group => s.feature.is_some_and(|f| {
                    let group = cx.doc.state.organisation.group_of(f);
                    group.is_some_and(|g| fits(&g.name, value))
                }),
                Key::Param(_) => false,
            };
            is == (*op == Op::Is)
        }
    }
}

/// Whether feature `f` lies in a body or set whose name fits `value`, at any
/// depth.
fn inside(cx: &Cx, f: FeatureId, value: &str) -> bool {
    let doc = &cx.doc;
    let fits_name = |c: FeatureId| doc.feature(c).is_some_and(|c| fits(&c.name, value));
    doc.container_of(f)
        .into_iter()
        .chain(doc.enclosing_sets(f))
        .any(|c| c != f && fits_name(c))
}

fn param(cx: &Cx, s: &Subject, path: &str, op: Op, value: &str) -> bool {
    let Some(f) = s.feature.and_then(|f| cx.doc.feature(f)) else {
        return false;
    };
    let wanted = path.to_lowercase();
    let list = match &f.kind {
        FeatureKind::Sketch(sketch) => fields::dimension_params(sketch),
        kind => fields::params(kind),
    };
    list.iter()
        .filter(|p| {
            let named = |path: &str| {
                let path = path.to_lowercase();
                path == wanted || path.rsplit('\\').next() == Some(wanted.as_str())
            };
            named(&p.path) || named(&p.shown)
        })
        .any(|p| number(value, p.kind).is_some_and(|v| compared(p.value, op, v)))
}

/// The features of the part, or the components of the product, that satisfy
/// `cond`, in tree order. The filter of the view does not count: a search
/// also finds what is hidden.
pub fn find(cx: &Cx, cond: &Cond) -> Vec<SelItem> {
    let doc = &cx.doc;
    if let Some(p) = doc.product() {
        return p
            .components
            .iter()
            .filter(|c| {
                let s = Subject {
                    name: &c.instance,
                    kinds: vec!["component".into()],
                    colour: c.color,
                    hidden: c.hidden,
                    active: true,
                    failed: false,
                    feature: None,
                };
                holds(cx, &s, cond)
            })
            .map(|c| SelItem::Feature(crate::product::view_id(c.id, 0)))
            .collect();
    }
    doc.state
        .features
        .iter()
        .filter(|f| {
            let g = doc.state.graphics.of(f.id);
            let s = Subject {
                name: &f.name,
                kinds: vec![
                    plain(f.kind.tag()),
                    plain(f.kind.base_name()),
                    broad(cx, f.id, &f.kind).into(),
                ],
                colour: match f.kind {
                    FeatureKind::Sketch(_) | FeatureKind::RefLine(_) | FeatureKind::RefPoint(_) => {
                        g.line_color
                    }
                    _ => g.fill,
                },
                hidden: doc.hidden_in_set(f.id),
                active: !f.deactivated,
                failed: cx.build.failed(f.id),
                feature: Some(f.id),
            };
            holds(cx, &s, cond)
        })
        .map(|f| SelItem::Feature(f.id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fit_patterns_without_regard_to_case() {
        assert!(fits("EdgeFillet.12", "edge*.1?"));
        assert!(fits("Pad.1", "*"));
        assert!(fits("rib rib end", "*rib*end"));
        assert!(!fits("Pad.12", "Pad.1"));
        assert!(!fits("Pad", "Pad?"));
    }

    #[test]
    fn colours_are_words_or_hexadecimal() {
        assert_eq!(colour("Red"), Some(Some([220, 40, 40])));
        assert_eq!(colour("#0a10FF"), Some(Some([10, 16, 255])));
        assert_eq!(colour("none"), Some(None));
        assert_eq!(colour("#ééé"), None);
        assert_eq!(colour("reddish"), None);
    }

    #[test]
    fn values_take_the_unit_of_the_parameter() {
        assert_eq!(number("5", ParamKind::Length), Some(5.0));
        assert_eq!(number("2 cm", ParamKind::Length), Some(20.0));
        assert!(number("90", ParamKind::Angle)
            .is_some_and(|v| (v - std::f64::consts::FRAC_PI_2).abs() < 1e-12));
        assert_eq!(number("wide", ParamKind::Length), None);
    }
}
