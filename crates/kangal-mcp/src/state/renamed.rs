// SPDX-License-Identifier: AGPL-3.0-or-later
//! Features that got another name between two snapshots. A feature is told
//! by its id, so one with a new name is still the same: it gives one line,
//! and what is told of it under both names (its solid or wire, the features
//! that stand on it) gives none unless something else changed.

use super::kind_name;
use kangal_core::doc::FeatureId;
use kangal_core::session::Session;
use std::collections::BTreeMap;

/// The features of the document, by what stays: their ids.
pub(super) struct Named {
    /// The permanent id of the document: another one has ids of its own.
    document: String,
    features: BTreeMap<FeatureId, (String, &'static str)>,
}

/// Facts with a name of their own, which may be that of a feature too.
const OTHERS: [&str; 5] = [
    "constraint ",
    "element ",
    "formula ",
    "open inputs of ",
    "parameter ",
];

/// Old names, each with its new one.
#[derive(Default)]
pub(super) struct Renamed(Vec<(String, String, &'static str)>);

impl Named {
    pub fn of(s: &Session) -> Named {
        let doc = &s.cx.doc;
        let row = |f: &kangal_core::doc::Feature| (f.id, (f.name.clone(), kind_name(&f.kind)));
        Named {
            document: doc.meta.id.clone(),
            features: doc.state.features.iter().map(row).collect(),
        }
    }

    pub fn renamed(&self, after: &Named) -> Renamed {
        if self.document != after.document {
            return Renamed::default();
        }
        let both = self.features.iter().filter_map(|(id, (old, kind))| {
            let (new, now) = after.features.get(id)?;
            (new != old && now == kind).then(|| (old.clone(), new.clone(), *kind))
        });
        Renamed(both.collect())
    }
}

impl Renamed {
    pub fn lines(&self) -> impl Iterator<Item = String> + '_ {
        let line =
            |(old, new, kind): &(String, String, &str)| format!("feature {old} -> {new} ({kind})");
        self.0.iter().map(line)
    }

    /// The facts of before as they read with the names of now.
    pub fn facts(&self, before: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        if self.0.is_empty() {
            return before.clone();
        }
        let own = |k: &str| OTHERS.iter().any(|o| k.starts_with(o));
        before
            .iter()
            .map(|(k, v)| match k.as_str() {
                "document" => (k.clone(), v.clone()),
                _ if own(k) => (k.clone(), self.text(v)),
                _ => (self.text(k), self.text(v)),
            })
            .collect()
    }

    /// `t` with the new names. All are changed at once, so that two features
    /// may swap theirs; of two that begin alike the longer one counts.
    fn text(&self, t: &str) -> String {
        let mut out = String::with_capacity(t.len());
        let mut rest = t;
        while let Some(c) = rest.chars().next() {
            let begins = !out.ends_with(char::is_alphanumeric);
            let found = self
                .0
                .iter()
                .filter(|(old, ..)| begins && !old.is_empty())
                .filter(|(old, ..)| {
                    rest.strip_prefix(old.as_str())
                        .is_some_and(|r| !r.starts_with(char::is_alphanumeric))
                })
                .max_by_key(|(old, ..)| old.len());
            match found {
                Some((old, new, _)) => {
                    out.push_str(new);
                    rest = &rest[old.len()..];
                }
                None => {
                    out.push(c);
                    rest = &rest[c.len_utf8()..];
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(document: &str, features: &[(u64, &str, &'static str)]) -> Named {
        let row = |(id, name, kind): &(u64, &str, &'static str)| {
            (FeatureId(*id), ((*name).to_owned(), *kind))
        };
        Named {
            document: document.into(),
            features: features.iter().map(row).collect(),
        }
    }

    fn facts(of: &[(&str, &str)]) -> BTreeMap<String, String> {
        let row = |(k, v): &(&str, &str)| ((*k).to_owned(), (*v).to_owned());
        of.iter().map(row).collect()
    }

    #[test]
    fn a_wire_and_the_pad_on_it_read_as_before_but_for_the_name() {
        let old = named(
            "d",
            &[(1, "Section 2412", "table_curve"), (2, "Pad.1", "pad")],
        );
        let new = named(
            "d",
            &[(1, "Section 2415", "table_curve"), (2, "Pad.1", "pad")],
        );
        let renamed = old.renamed(&new);
        let lines: Vec<String> = renamed.lines().collect();
        assert_eq!(
            lines,
            ["feature Section 2412 -> Section 2415 (table_curve)"]
        );
        let before = facts(&[
            ("feature Section 2412", "table_curve"),
            ("feature Pad.1", "pad of Section 2412, 10 mm"),
            ("wire Section 2412", "0 faces, 2 edges, 2 vertices"),
            ("order", "Section 2412\nPad.1"),
            ("parameter Section 2412", "3 mm"),
            ("formula Formula.1", "Pad.1\\Length = Section 2412\\Radius"),
        ]);
        let now = facts(&[
            ("feature Section 2415", "table_curve"),
            ("feature Pad.1", "pad of Section 2415, 10 mm"),
            ("wire Section 2415", "0 faces, 2 edges, 2 vertices"),
            ("order", "Section 2415\nPad.1"),
            ("parameter Section 2412", "3 mm"),
            ("formula Formula.1", "Pad.1\\Length = Section 2415\\Radius"),
        ]);
        assert_eq!(renamed.facts(&before), now);
    }

    #[test]
    fn names_that_begin_alike_or_change_places_are_told_apart() {
        let old = named("d", &[(1, "Pad.1", "pad"), (2, "Pad.2", "pad")]);
        let new = named("d", &[(1, "Pad.2", "pad"), (2, "Pad.1", "pad")]);
        let swapped = old.renamed(&new);
        assert_eq!(
            swapped.text("Pad.1, Pad.2, Pad.10, NoPad.1"),
            "Pad.2, Pad.1, Pad.10, NoPad.1"
        );
    }

    #[test]
    fn another_document_or_another_kind_is_no_new_name() {
        let old = named("d", &[(1, "Pad.1", "pad")]);
        for new in [
            named("e", &[(1, "Pad.2", "pad")]),
            named("d", &[(1, "Hole.1", "hole")]),
            named("d", &[(2, "Pad.2", "pad")]),
        ] {
            assert_eq!(old.renamed(&new).lines().count(), 0);
        }
    }
}
