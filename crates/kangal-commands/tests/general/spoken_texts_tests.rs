// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the program says is written for people (docs/patterns/core.md): no
//! value printed as the code sees it (`Some(NotFinite(Vertex(4)))`), and no
//! `{}` left open in a text. Both are looked for in the sources, so that a
//! new refusal is checked before anybody meets it.

use kangal_core::i18n::{tr, Lang};
use std::path::{Path, PathBuf};

/// What a line that makes a text for people has in it or before it.
const TOLD: &[&str] = &[
    "Detail::raw",
    "map_err",
    "ImportError::new",
    "write!(f",
    "give_notice",
    "status_text",
    "Failure",
    "Err(",
];
/// Not for people: the log, a test's own message.
const OWN: &[&str] = &["panic!", "assert", "log::", "expect("];

/// Lines that may print a value so, with the reason.
const ALLOWED: &[(&str, &str)] = &[
    ("faces:?}", "a list of numbers: [1, 2]"),
    ("curves:?}", "a list of numbers"),
    ("in a circle: {ids:?}", "a list of numbers"),
    ("hash:?}", "a text in quotation marks"),
    (
        "{s:?} cannot be used as a name",
        "a text in quotation marks",
    ),
    ("types {types:?}", "names in quotation marks"),
    ("one of {options:?}", "names in quotation marks"),
    ("the file is that of {:?}", "a text in quotation marks"),
    ("of type {ty:?}", "the name of a kind of element: Tet10"),
    ("{ty:?} elements", "the name of a kind of element"),
    (
        "UnknownName(format!",
        "never shown: these texts have no names",
    ),
    ("Law(from", "for the log"),
    ("open skin edge at", "the numbers of a place"),
    ("size {:?} differs", "a check of pictures by hand"),
    ("show_start_error", "for a fault report, no window is there"),
];
/// Sources with their own rules.
const ELSEWHERE: &[&str] = &[
    "kangal-geom/src/boolean",
    "kangal-mesh/src/boolean",
    "kangal-verify",
];

/// The sources of the program without those of tests.
fn sources() -> Vec<(String, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut folders: Vec<PathBuf> = std::fs::read_dir(crates)
        .unwrap()
        .flatten()
        .map(|c| c.path().join("src"))
        .collect();
    let mut out = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = path.to_string_lossy().replace('\\', "/");
            let own = name.rsplit('/').next().unwrap_or("").contains("test");
            if own || ELSEWHERE.iter().any(|e| name.contains(e)) {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else if name.ends_with(".rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                let end = text.find("#[cfg(test)]\nmod ").unwrap_or(text.len());
                out.push((name, text[..end].to_owned()));
            }
        }
    }
    assert!(out.len() > 500, "the sources are there");
    out
}

#[test]
fn refusals_print_no_value_as_the_code_sees_it() {
    let mut found = Vec::new();
    for (name, text) in sources() {
        let lines: Vec<&str> = text.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            let prints = line.contains(":?}") || line.contains(":#?}");
            if !prints || line.trim_start().starts_with("//") {
                continue;
            }
            let near = lines[n.saturating_sub(3)..=n].join(" ");
            let has = |all: &[&str]| all.iter().any(|w| near.contains(w));
            let allowed = ALLOWED.iter().any(|(what, _)| near.contains(what));
            if has(TOLD) && !has(OWN) && !allowed {
                found.push(format!("{name}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    let how = "write these in words (`Display`), or say in ALLOWED why not";
    assert!(found.is_empty(), "{how}:\n{}", found.join("\n"));
}

/// The key that is quoted right behind `start`.
fn key_behind(text: &str, start: usize) -> Option<(&str, &str)> {
    let rest = text[start..].trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    let key = &rest[..end];
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    (!key.is_empty() && key.chars().all(plain)).then(|| (key, rest[end + 1..].trim_start()))
}

#[test]
fn no_text_is_shown_with_an_open_place() {
    // How a text is shown with nothing to put in it: what stands before its
    // key and what follows it.
    const SHOWN: &[(&str, &[&str])] = &[
        ("give_notice(", &[", None", ",\n            None"]),
        ("Err(", &[")", ".into())"]),
        ("ImportError::new(", &[", String::new()"]),
        ("status_note = Some(", &[")"]),
        ("error = Some(", &[")"]),
        ("display_note = Some(", &[")"]),
    ];
    // Refused as a key; who shows it has the name: the row of the drill in the
    // tree puts in the part, `drawn::read` the file.
    const FILLED: &[&str] = &["err_pcut_nothing_left", "err_di_not_svg", "err_di_many"];
    // Installs the texts.
    let _ = crate::session::Session::new();
    let mut found = Vec::new();
    for (name, text) in sources() {
        for (before, after) in SHOWN {
            for (at, _) in text.match_indices(before) {
                let Some((key, rest)) = key_behind(&text, at + before.len()) else {
                    continue;
                };
                let said = tr(Lang::En, key);
                if FILLED.contains(&key) {
                    continue;
                }
                if said != key && said.contains("{}") && after.iter().any(|a| rest.starts_with(a)) {
                    found.push(format!("{name}: {key}: {said}"));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "nothing fills these:\n{}",
        found.join("\n")
    );
}

#[test]
fn a_refused_import_reads_as_a_sentence() {
    let mut s = crate::session::Session::new();
    let huge = b"solid a\nfacet\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1e999 0\nendloop\nendfacet\n";
    let cut = b"ISO-10303-21;\nDATA;\n#1=A('x');\n#2=B(";
    for (name, bytes) in [
        ("a.xyz", &b"?"[..]),
        ("a.stl", &huge[..]),
        ("a.stl", &b"?"[..]),
        ("a.stp", &cut[..]),
        ("a.stp", &b"?"[..]),
        ("a.igs", &b"?"[..]),
        ("a.emn", &b"?"[..]),
    ] {
        assert!(!s.import_file(name, bytes), "{name}");
        let said = s.notice_text().unwrap();
        assert!(!said.contains(['{', '}']), "{said}");
        assert!(!said.contains("Some(") && !said.contains("()"), "{said}");
    }
}
