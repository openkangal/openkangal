// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a dimension says beside its measure (docs/design/shop-notes.md): how
//! many rounds are like its own, whether a typed value hides the true one,
//! and what it said before the model changed.

use super::{same_shape, v2, Dimension, GeomRef};
use crate::drafting_symbols::Style;
use crate::drawing::{CachedPrim, ViewCache};
use glam::DVec2;

/// Two radii closer than this are the same.
const SAME: f64 = 1e-4;

fn round(p: &CachedPrim) -> Option<(DVec2, f64)> {
    match p {
        CachedPrim::Circle { center, radius } | CachedPrim::Arc { center, radius, .. } => {
            Some((v2(*center), *radius))
        }
        _ => None,
    }
}

/// How many rounds like the one of `r` the view shows, itself among them: of
/// the same solid, whole or arcs as it is, with its radius.
pub(super) fn alike(cache: &ViewCache, r: &GeomRef) -> usize {
    let Some((_, radius)) = round(&r.last) else {
        return 1;
    };
    let mut found: Vec<DVec2> = Vec::new();
    for e in &cache.edges {
        let same = e.source.is_some_and(|[solid, _]| solid == r.edge[0]);
        if !same || !same_shape(&e.prim, &r.last) {
            continue;
        }
        let Some((c, r)) = round(&e.prim) else {
            continue;
        };
        // The rims at both ends of a hole are one.
        let new = !found.iter().any(|f| f.distance(c) <= SAME);
        if (r - radius).abs() <= SAME && new {
            found.push(c);
        }
    }
    found.len().max(1)
}

/// The first number written in `text`, and the value of its last place.
fn number_in(text: &str) -> Option<(f64, f64)> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let long = text[start..].find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','));
    let digits = &text[start..start + long.unwrap_or(text.len() - start)];
    let digits = digits.trim_end_matches(['.', ',']).replace(',', ".");
    let places = digits.split_once('.').map_or(0, |(_, d)| d.len());
    Some((digits.parse().ok()?, 10f64.powi(-(places as i32))))
}

impl Dimension {
    /// Its prefix after the count of rounds like its own.
    pub fn counted_prefix(&self) -> String {
        match self.count {
            Some(n) if n > 1 => format!("{n}x {}", self.prefix),
            _ => self.prefix.clone(),
        }
    }

    /// Counts the rounds like its own in `cache` when it is to say them.
    pub fn recount(&mut self, cache: &ViewCache) {
        if self.count.is_some() && !self.lost {
            self.count = self.refs.first().map(|r| alike(cache, r));
        }
    }

    /// The number typed in place of the value, mm or degrees, when its unit
    /// is `unit` mm; the half of its last place beside it.
    fn typed_number(&self, unit: f64) -> Option<(f64, f64)> {
        let (n, place) = number_in(self.value.as_deref()?)?;
        Some((n * unit, place * unit / 2.0))
    }

    /// Does a typed text stand in place of the value and say something else
    /// than what is measured? One without a number always does.
    pub fn hides_measure(&self, words: &Style) -> bool {
        if self.value.is_none() {
            return false;
        }
        let unit = match self.is_length() {
            true => words.units.length(),
            false => 1.0,
        };
        match (self.typed_number(unit), self.measured()) {
            (Some((n, half)), Some(measured)) => (n - measured).abs() > half * (1.0 + 1e-9) + 1e-9,
            _ => true,
        }
    }

    /// The value it gives a reader, mm or degrees: the typed one, else what is
    /// measured.
    pub fn given(&self, words: &Style) -> Option<f64> {
        let unit = match self.is_length() {
            true => words.units.length(),
            false => 1.0,
        };
        let measured = self.measured();
        match self.hides_measure(words) {
            true => self.typed_number(unit).map(|(n, _)| n),
            false => measured,
        }
    }

    fn is_length(&self) -> bool {
        use super::DimKind::{Angle, Slope, Taper};
        !matches!(self.kind, Angle | Slope | Taper)
    }

    /// Notes that it said `before` when the model changed: until it is
    /// confirmed, or says so again.
    pub(super) fn note_change(&mut self, before: String, words: Style) {
        if self.lost {
            return;
        }
        let now = self.label_with(words);
        match &self.was {
            Some(was) if *was == now => self.was = None,
            None if before != now => self.was = Some(before),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing_dim::{reference_to, refresh, DimKind, DimOrientation};
    use crate::test_view::{edge, line, view};

    fn plate(width: f64) -> ViewCache {
        let hole = |x: f64| CachedPrim::Circle {
            center: [x, 10.0],
            radius: 4.0,
        };
        ViewCache {
            edges: vec![
                edge(0, line((0.0, 0.0), (width, 0.0))),
                edge(1, hole(10.0)),
                // Its other rim.
                edge(2, hole(10.0)),
                edge(3, hole(20.0)),
                edge(4, hole(30.0)),
            ],
            ..Default::default()
        }
    }

    fn of(v: &crate::drawing::View, n: usize, kind: DimKind) -> Dimension {
        let r = reference_to(v, &v.cache.edges[n]).unwrap();
        Dimension::new(7, kind, vec![r], DVec2::new(20.0, -10.0))
    }

    #[test]
    fn equal_holes_are_counted_before_the_value() {
        let mut v = view(plate(40.0));
        let mut d = of(&v, 1, DimKind::Diameter);
        assert_eq!(d.label(), "Ø8");
        d.count = Some(1);
        v.dimensions = vec![d];
        refresh(&mut v);
        assert_eq!(v.dimensions[0].label(), "3x Ø8");
    }

    #[test]
    fn a_changed_length_keeps_what_it_said_until_it_says_so_again() {
        let mut v = view(plate(40.0));
        let linear = DimKind::Linear {
            orientation: DimOrientation::Horizontal,
        };
        v.dimensions = vec![of(&v, 0, linear)];
        refresh(&mut v);
        assert_eq!(v.dimensions[0].was, None);
        for (width, was) in [(42.0, Some("40")), (43.0, Some("40")), (40.0, None)] {
            v.cache = plate(width);
            refresh(&mut v);
            assert_eq!(v.dimensions[0].was.as_deref(), was, "{width}");
        }
    }

    #[test]
    fn a_typed_value_off_by_more_than_half_its_last_place_hides_the_true_one() {
        let v = view(plate(47.6));
        let linear = DimKind::Linear {
            orientation: DimOrientation::Horizontal,
        };
        let mut d = of(&v, 0, linear);
        let words = Style::default();
        assert!(!d.hides_measure(&words));
        for (typed, hides) in [
            ("50", true),
            ("48", false),
            ("47.5", true),
            ("47,6 max", false),
            ("see note", true),
        ] {
            d.value = Some(typed.into());
            assert_eq!(d.hides_measure(&words), hides, "{typed}");
        }
        d.value = Some("50".into());
        assert_eq!(d.given(&words), Some(50.0));
        d.value = Some("see note".into());
        assert_eq!(d.given(&words), None);
    }
}
