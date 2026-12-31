// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a feature that changes nothing says (docs/design/features.md, "A
//! feature that changes nothing"; module `part_design`).

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    (
        "warn_adds_nothing",
        "Changes nothing: all it adds lies inside material that is there already",
        "",
    ),
    (
        "warn_removes_nothing",
        "Changes nothing: there is no material where it cuts",
        "",
    ),
    (
        "warn_removes_partly",
        "Some of its cuts change nothing: there is no material where they are",
        "",
    ),
    (
        "warn_intersects_nothing",
        "Changes nothing: the part lies wholly inside the other body",
        "",
    ),
    (
        "warn_adds_removed_body",
        "Changes nothing: the other body holds removed material, which Add leaves out; Assemble or Remove cuts it",
        "",
    ),
    (
        "warn_copies_nothing",
        "No copy changes anything: each falls beside the part or where the same is already",
        "",
    ),
    (
        "warn_copies_some_nothing",
        "Some copies change nothing: they fall beside the part or where the same is already",
        "",
    ),
    ("copies_of", "of", ""),
];
