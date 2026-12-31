// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `shortcuts` that need the built-in modules (a command or a
//! text); the others are with the code.

use crate::shortcuts::*;
use crate::workbench::commands;
use serde_json::{json, Value};

fn sc(text: &str) -> Shortcut {
    Shortcut::parse(text).unwrap_or_else(|| panic!("{text} does not parse"))
}

fn taken(text: &str, by: &'static str) -> Assign {
    Assign::Conflict(vec![Clash {
        command: by,
        shortcut: sc(text),
    }])
}

#[test]
fn every_default_is_readable_and_unique() {
    let mut seen: Vec<(Shortcut, &str)> = Vec::new();
    for c in commands() {
        let Some(text) = c.shortcut else { continue };
        let list = parse_list(text);
        assert_eq!(
            list.len(),
            text.split(',').count(),
            "{}: unreadable '{text}'",
            c.id
        );
        for s in list {
            assert!(s.reserved().is_none(), "{}: {s} is reserved", c.id);
            assert!(
                !seen.iter().any(|(x, _)| x.clashes(&s)),
                "{}: {s} is used twice",
                c.id
            );
            seen.push((s, c.id));
        }
    }
}

#[test]
fn defaults_come_from_the_command_table() {
    let none = Shortcuts::default();
    assert_eq!(none.of("undo"), vec![sc("Ctrl+Z")]);
    assert_eq!(none.of("redo"), vec![sc("Ctrl+Y"), sc("Ctrl+Shift+Z")]);
    assert_eq!(none.command_for(&sc("Ctrl+Shift+Z")), Some("redo"));
    assert_eq!(none.command_for(&sc("Ctrl+Q")), None);
    assert!(!none.any_changed());
}

#[test]
fn override_clear_and_reset() {
    let mut s = Shortcuts::default();
    assert_eq!(s.assign("line", sc("L"), false, false), Assign::Done);
    assert_eq!(s.of("line"), vec![sc("L")]);
    assert_eq!(s.assign("line", sc("L"), true, false), Assign::Unchanged);
    assert_eq!(s.assign("line", sc("Ctrl+L"), true, false), Assign::Done);
    assert_eq!(s.of("line"), vec![sc("L"), sc("Ctrl+L")]);
    // Replace the whole list.
    assert_eq!(s.assign("redo", sc("F5"), false, false), Assign::Done);
    assert_eq!(s.of("redo"), vec![sc("F5")]);
    assert_eq!(s.command_for(&sc("Ctrl+Y")), None);
    s.clear("undo");
    assert!(s.of("undo").is_empty());
    assert!(s.is_changed("undo"));
    s.reset("undo");
    assert_eq!(s.of("undo"), vec![sc("Ctrl+Z")]);
    assert!(!s.is_changed("undo"));
    // Assigning the defaults back is no override.
    s.assign("redo", sc("Ctrl+Y"), false, false);
    s.assign("redo", sc("Ctrl+Shift+Z"), true, false);
    assert!(!s.is_changed("redo"));
    s.reset_all();
    assert!(!s.any_changed());
    assert_eq!(s.assign("nonsense", sc("L"), true, false), Assign::Unknown);
}

#[test]
fn conflicts_are_reported_and_reassign_moves_the_key() {
    let mut s = Shortcuts::default();
    assert_eq!(
        s.assign("line", sc("Ctrl+Z"), true, false),
        taken("Ctrl+Z", "undo")
    );
    assert!(s.of("line").is_empty());
    assert_eq!(s.of("undo"), vec![sc("Ctrl+Z")]);
    assert_eq!(s.assign("line", sc("Ctrl+Z"), true, true), Assign::Done);
    assert_eq!(s.of("line"), vec![sc("Ctrl+Z")]);
    assert!(s.of("undo").is_empty());
    // Reset of undo does not take the key back from Line.
    s.reset("undo");
    assert!(s.of("undo").is_empty());
    s.reset("line");
    s.reset("undo");
    assert_eq!(s.of("undo"), vec![sc("Ctrl+Z")]);
    // One of redo's two keys moves; redo keeps the other.
    assert_eq!(s.assign("line", sc("Ctrl+Y"), true, true), Assign::Done);
    assert_eq!(s.of("redo"), vec![sc("Ctrl+Shift+Z")]);
}

#[test]
fn reserved_keys_are_refused_with_a_reason() {
    let mut s = Shortcuts::default();
    assert_eq!(
        s.assign("line", sc("Esc"), true, true),
        Assign::Reserved("sc_reserved_esc")
    );
    assert_eq!(
        s.assign("line", sc("Ctrl+K"), true, true),
        Assign::Reserved("sc_reserved_search")
    );
    assert!(!s.any_changed());
}

#[test]
fn storage_round_trip_and_forgiving_reading() {
    let mut s = Shortcuts::default();
    s.assign("line", sc("L"), false, false);
    s.clear("delete");
    let again = Shortcuts::from_json(&s.to_json());
    assert_eq!(again, s);
    assert_eq!(again.of("line"), vec![sc("L")]);
    assert!(again.of("delete").is_empty());
    // Nothing stored: the defaults.
    assert!(!Shortcuts::default().any_changed());
    for bad in ["", "nonsense", "[]", "{\"bindings\": 3}"] {
        assert_eq!(Shortcuts::from_json(bad), Shortcuts::default(), "{bad}");
    }
}

#[test]
fn a_file_of_a_newer_version_survives() {
    let text = r#"{"version": 9, "future": {"a": 1},
        "bindings": {"line": ["L"], "future_tool": ["Ctrl+Q"],
                     "pad": ["Hyper+P"], "undo": ["Ctrl+Banana"]}}"#;
    let s = Shortcuts::from_json(text);
    assert_eq!(s.of("line"), vec![sc("L")]);
    // An unreadable entry is not used...
    assert_eq!(s.of("pad"), defaults("pad"));
    assert_eq!(s.of("undo"), vec![sc("Ctrl+Z")]);
    // ...but written back, with the unknown command and fields.
    let back: Value = serde_json::from_str(&s.to_json()).unwrap();
    assert_eq!(back["version"], 1);
    assert_eq!(back["future"]["a"], 1);
    assert_eq!(back["bindings"]["future_tool"], json!(["Ctrl+Q"]));
    assert_eq!(back["bindings"]["pad"], json!(["Hyper+P"]));
    assert_eq!(back["bindings"]["undo"], json!(["Ctrl+Banana"]));
    assert_eq!(back["bindings"]["line"], json!(["L"]));
    // Resetting everything keeps what this version does not know.
    let mut s = s;
    s.reset_all();
    let back: Value = serde_json::from_str(&s.to_json()).unwrap();
    assert!(back["bindings"].get("line").is_none());
    assert_eq!(back["bindings"]["future_tool"], json!(["Ctrl+Q"]));
}

#[test]
fn a_file_cannot_bind_reserved_keys_or_one_key_twice() {
    let s = Shortcuts::from_json(
        r#"{"bindings": {"line": ["Esc", "L"], "circle": ["L"], "undo": ["Ctrl+Y"]}}"#,
    );
    assert_eq!(s.of("line"), vec![sc("L")]);
    assert!(s.of("circle").is_empty());
    // Table order decides: undo comes before redo, so undo keeps Ctrl+Y.
    assert_eq!(s.of("redo"), vec![sc("Ctrl+Shift+Z")]);
}

#[test]
fn the_editor_works_on_a_draft() {
    let applied = Shortcuts::default();
    let mut e = ShortcutEditor::new(&applied);
    e.select("line");
    e.start_capture();
    assert!(e.capturing);
    assert_eq!(e.press(sc("L")), Assign::Done);
    assert!(!e.capturing);
    assert_eq!(e.draft.of("line"), vec![sc("L")]);
    assert!(!applied.any_changed());
    // A conflict waits for the answer.
    e.start_capture();
    assert_eq!(e.press(sc("Ctrl+S")), taken("Ctrl+S", "save"));
    assert_eq!(e.conflict.as_ref().map(|c| c.with[0].command), Some("save"));
    e.resolve(false);
    assert_eq!(e.draft.of("save"), vec![sc("Ctrl+S")]);
    e.start_capture();
    e.press(sc("Ctrl+S"));
    e.resolve(true);
    assert!(e.draft.of("save").is_empty());
    assert_eq!(e.draft.of("line"), vec![sc("L"), sc("Ctrl+S")]);
    // A reserved key says why.
    e.start_capture();
    e.press(sc("Enter"));
    assert_eq!(e.refused, Some((sc("Enter"), "sc_reserved_enter")));
    e.reset_selected();
    assert_eq!(e.draft.of("line"), defaults("line"));
    e.reset_all();
    assert_eq!(e.draft, applied);
}

/// S R and S T start with one key; S alone could not tell when to run.
#[test]
fn a_key_that_starts_others_is_no_shortcut_alone() {
    let mut s = Shortcuts::default();
    assert_eq!(s.assign("rectangle", sc("S R"), false, false), Assign::Done);
    assert_eq!(s.assign("trim", sc("S T"), false, false), Assign::Done);
    let clashes = |s: &mut Shortcuts, id: &str, text: &str, add: bool| match s.assign(
        id,
        sc(text),
        add,
        false,
    ) {
        Assign::Conflict(with) => with.iter().map(|c| c.shortcut.to_string()).collect(),
        other => panic!("{other:?}"),
    };
    let mut all: Vec<String> = clashes(&mut s, "line", "S", true);
    all.sort();
    assert_eq!(all, ["S R", "S T"]);
    assert!(s.of("line").is_empty());
    // The other way round, and with a default.
    assert_eq!(clashes(&mut s, "line", "Ctrl+Z L", true), ["Ctrl+Z"]);
    // Also beside what the command itself has, unless that is replaced.
    assert_eq!(clashes(&mut s, "trim", "S", true), ["S R", "S T"]);
    assert_eq!(s.assign("line", sc("S"), true, true), Assign::Done);
    assert!(s.of("rectangle").is_empty() && s.of("trim").is_empty());
    assert_eq!(s.assign("line", sc("S L"), false, false), Assign::Done);
    assert_eq!(s.of("line"), vec![sc("S L")]);
    assert_eq!(s.command_for(&sc("S")), None);
}

#[test]
fn the_question_names_what_is_in_the_way() {
    let ask = |s: &str, with: &[(&'static str, &str)]| {
        let with: Vec<Clash> = with
            .iter()
            .map(|(command, keys)| Clash {
                command,
                shortcut: sc(keys),
            })
            .collect();
        question(crate::i18n::Lang::En, &sc(s), "line", &with, str::to_owned)
    };
    assert!(ask("S", &[("trim", "S")]).starts_with("S is already the shortcut of trim"));
    assert!(ask("S", &[("trim", "S T"), ("pad", "S P")]).contains("S T (trim), S P (pad)"));
    assert!(ask("S L", &[("trim", "S")]).contains("S (trim)"));
}

/// One key, two keys and no key come back; a file of before reads as it did.
#[test]
fn a_file_goes_to_another_computer() {
    let mut s = Shortcuts::default();
    s.assign("line", sc("S L"), false, false);
    s.assign("line", sc("Ctrl+L"), true, false);
    s.clear("undo");
    let now = Shortcuts::default();
    let read = Loading::read("a.json", &s.to_json(), &now).unwrap();
    assert_eq!((&read.bindings, read.left.len()), (&s, 0));
    let mut changed: Vec<_> = read.changes.iter().map(|c| c.command).collect();
    changed.sort();
    assert_eq!(changed, ["line", "undo"]);
    assert!(Loading::read("a.json", &s.to_json(), &s)
        .unwrap()
        .changes
        .is_empty());
    let old = r#"{"version": 1, "bindings": {"line": ["L", "Ctrl+L"]}}"#;
    assert_eq!(
        Shortcuts::from_json(old).of("line"),
        vec![sc("L"), sc("Ctrl+L")]
    );
    // No file of shortcuts.
    for bad in ["", "[]", "{}", r#"{"version": 1}"#, r#"{"bindings": 3}"#] {
        assert!(Loading::read("a.json", bad, &now).is_none(), "{bad}");
    }
}

#[test]
fn a_file_tells_what_of_it_is_not_used() {
    let text = r#"{"bindings": {"line": ["S", "S M"], "circle": ["S C"],
        "undo": [], "future_tool": ["F"], "pad": ["Hyper+P"]}}"#;
    let read = Loading::read("a.json", text, &Shortcuts::default()).unwrap();
    let why = |id: &str| read.left.iter().find(|l| l.command == id).map(|l| l.why);
    assert_eq!(why("line"), Some(Why::Reserved("sc_reserved_mode")));
    assert_eq!(why("future_tool"), Some(Why::Unknown));
    assert_eq!(why("pad"), Some(Why::Unknown));
    // One of the two that start with S stays, the first of the table.
    let of = |id: &str| read.bindings.of(id).len();
    assert_eq!(of("line") + of("circle"), 1);
    let taken = |l: &&Left| matches!(l.why, Why::Taken("line" | "circle"));
    assert_eq!(read.left.iter().filter(taken).count(), 1);
}

#[test]
fn the_editor_records_one_key_at_once_and_two_when_asked() {
    let mut e = ShortcutEditor::new(&Shortcuts::default());
    let stroke = |text: &str| sc(text).first;
    e.select("line");
    e.start_capture();
    e.record(stroke("Q"));
    assert!(!e.capturing);
    e.start_capture_two();
    e.record(stroke("S"));
    assert!(e.capturing && e.first == Some(stroke("S")));
    e.record(stroke("L"));
    assert!(!e.capturing && !e.two);
    assert_eq!(e.draft.of("line"), vec![sc("Q"), sc("S L")]);
    // Esc records nothing; a reserved key is refused in both places.
    e.start_capture_two();
    e.record(stroke("X"));
    e.stop_capture();
    assert_eq!(e.draft.of("line").len(), 2);
    e.start_capture_two();
    e.record(stroke("Enter"));
    assert_eq!(e.refused, Some((sc("Enter"), "sc_reserved_enter")));
    e.start_capture_two();
    e.record(stroke("X"));
    e.record(stroke("M"));
    assert_eq!(e.refused, Some((sc("X M"), "sc_reserved_mode")));
}
