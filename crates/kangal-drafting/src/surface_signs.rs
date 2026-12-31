// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface sign that holds for a whole sheet (docs/design/
//! drawing-sheets.md, "Signs on surfaces"): the value most signs have, or the
//! one given, and in brackets the others in use. It is read from the signs
//! each time the sheet is drawn, so it never lags behind.

use crate::drafting_symbols::roughness::{surface_texture, Requirements};
use crate::drafting_symbols::{text, Style};
use crate::drawing::DrawingSheet;
use crate::drawing_annot::{AnnotKind, StoredProcess};
use glam::DVec2;
use kangal_exchange::export::sheet2d::text_width;
use kangal_kernel::draw2d::{Anchor, Stroke};

/// The number in `Ra 3.2`, to put the values in order.
fn size_of(value: &str) -> f64 {
    let digits = value.rsplit(' ').next().unwrap_or(value);
    digits.replace(',', ".").parse().unwrap_or(f64::INFINITY)
}

/// The general one of the values `used`, `given` when it is not empty, and the
/// others, each once, the smallest first. Of two used as often the coarser is
/// the general one: it asks for less.
pub fn general(used: &[String], given: &str) -> (Option<String>, Vec<String>) {
    let mut each: Vec<(String, usize)> = Vec::new();
    for value in used.iter().map(|u| u.trim()).filter(|u| !u.is_empty()) {
        match each.iter_mut().find(|(v, _)| v == value) {
            Some((_, n)) => *n += 1,
            None => each.push((value.to_owned(), 1)),
        }
    }
    each.sort_by(|a, b| size_of(&a.0).total_cmp(&size_of(&b.0)).then(a.0.cmp(&b.0)));
    let given = Some(given.trim().to_owned()).filter(|g| !g.is_empty());
    let most = || each.iter().max_by_key(|(_, n)| *n).map(|(v, _)| v.clone());
    let general = given.or_else(most);
    let others = each.into_iter().map(|(v, _)| v);
    let others = others.filter(|v| Some(v) != general.as_ref()).collect();
    (general, others)
}

/// The values of the signs on the views of `sheet` and on it itself.
fn used_on(sheet: &DrawingSheet) -> Vec<String> {
    let views = sheet.views.iter().flat_map(|v| &v.annotations);
    let value = |k: &AnnotKind| match k {
        AnnotKind::Roughness { a, .. } => Some(a.clone()),
        _ => None,
    };
    let all = views.chain(&sheet.annotations);
    all.filter_map(|a| value(&a.kind)).collect()
}

/// The general sign of `sheet` with its foot at `at`.
pub fn strokes(
    sheet: &DrawingSheet,
    at: DVec2,
    process: StoredProcess,
    given: &str,
    style: &Style,
) -> Vec<Stroke> {
    let (value, others) = general(&used_on(sheet), given);
    let h = style.text_height;
    let sign = |x: f64, a: String| {
        let wide = 3.0 * h / 60f64.to_radians().tan() + text_width(&a, h) + 2.5 * h;
        let said = Requirements {
            a,
            ..Requirements::default()
        };
        let at = at + DVec2::X * x;
        let drawn = surface_texture(at, DVec2::Y, process.process(), &said, false, style);
        (drawn, x + wide)
    };
    let (mut out, mut x) = sign(0.0, value.unwrap_or_default());
    if others.is_empty() {
        return out;
    }
    let bracket = |x: f64, c: &str| {
        let foot = at + DVec2::X * x;
        text(foot, 3.0 * h, 0.0, Anchor::BottomLeft, c, style.thin)
    };
    out.push(bracket(x, "("));
    x += 3.0 * h;
    for a in others {
        let (drawn, next) = sign(x, a);
        out.extend(drawn);
        x = next;
    }
    out.push(bracket(x - h, ")"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_used_is_general_and_the_rest_stand_in_brackets() {
        let used = ["3.2", "3.2", "3.2", "0.8", "3.2", "0.8"].map(str::to_owned);
        let (one, rest) = general(&used, "");
        assert_eq!(
            (one.as_deref(), rest),
            (Some("3.2"), vec!["0.8".to_owned()])
        );
        let mixed = ["Ra 12.5", "Ra 0.8", "Ra 1.6"].map(str::to_owned);
        let (one, rest) = general(&mixed, "Ra 3.2");
        assert_eq!(one.as_deref(), Some("Ra 3.2"));
        assert_eq!(rest, ["Ra 0.8", "Ra 1.6", "Ra 12.5"]);
        assert_eq!(general(&[], ""), (None, Vec::new()));
    }
}
