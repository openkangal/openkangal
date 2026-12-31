// SPDX-License-Identifier: AGPL-3.0-or-later
//! The conflicts of a clash check as a file: a table (comma separated) or
//! XML. The words are the same in every language of the window, so that a
//! program can read them.

use crate::absent::Missed;
use crate::clash::news::was;
use crate::clash::{Change, Conflict, Kind, Status};
use crate::units::{NumberFormat, Quantity};

/// A conflict and the names of its parts.
pub(super) struct Line<'a> {
    pub conflict: &'a Conflict,
    pub a: &'a str,
    pub b: &'a str,
}

fn kind(c: &Conflict) -> &'static str {
    match c.kind {
        Kind::Clash => "Clash",
        Kind::Contact => "Contact",
        Kind::Clearance => "Clearance",
        Kind::Unknown if c.late => "Not decided in time",
        Kind::Unknown => "Not decided",
    }
}

fn status(s: Status) -> &'static str {
    match s {
        Status::NotInspected => "Not inspected",
        Status::Relevant => "Relevant",
        Status::Irrelevant => "Irrelevant",
    }
}

/// How it stands to the check before.
fn change(c: Change) -> &'static str {
    match c {
        Change::New => "New",
        Change::Kind => "Other type",
        Change::Worse => "Worse",
        Change::Less => "Less",
        Change::Place => "Moved",
        Change::Unknown => "Not looked at",
        Change::Gone => "Gone",
        Change::Same => "Same",
    }
}

/// The conflicts (the accuracy is empty where the values are exact), then a
/// row for each component that was not checked.
/// Lengths and volumes are in the units of `f`, which the heads name.
pub(super) fn csv(lines: &[Line], away: &[Missed], f: &NumberFormat) -> String {
    let cell = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
    let (unit, length) = f.column(Quantity::Length);
    let (cube, volume) = f.column(Quantity::Volume);
    // As plain letters: "mm3".
    let cube = cube.replace('³', "3");
    let mut out = format!(
        "Component 1,Component 2,Type,Value ({unit}),Volume ({cube}),Accuracy ({unit}),Status,Comment,Change,Was\n"
    );
    // The decimals of millimetres, more where the unit is larger.
    let finer = |one: f64| one.log10().ceil().max(0.0) as usize;
    let plain =
        |v: f64, one: f64, decimals: usize| format!("{:.*}", decimals + finer(one), v / one);
    for l in lines {
        let c = l.conflict;
        out += &format!(
            "{},{},{},{},{},{},{},{},{},{}\n",
            cell(l.a),
            cell(l.b),
            kind(c),
            plain(c.value, length, 4),
            plain(c.volume, volume, 3),
            c.accuracy
                .map_or_else(String::new, |off| plain(off, length, 4)),
            status(c.status),
            cell(&c.comment),
            c.change.map_or("", change),
            was(c).map_or("", status)
        );
    }
    for m in away {
        out += &format!(
            "{},\"\",Not checked,,,,,{},,\n",
            cell(&m.component),
            cell(&m.reason)
        );
    }
    out
}

/// `text` with what has a meaning in XML written out; a character XML has
/// no place for is left out.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\n' | '\r' | '\t' => out += &format!("&#{};", c as u32),
            c if c < ' ' => {}
            c => out.push(c),
        }
    }
    out
}

pub(super) fn xml(product: &str, lines: &[Line], away: &[Missed]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out += &format!("<clash product=\"{}\" unit=\"mm\">\n", escaped(product));
    for l in lines {
        let c = l.conflict;
        out += &format!(
            "  <conflict type=\"{}\" value=\"{:.4}\" volume=\"{:.3}\"{} status=\"{}\"{}{}>\n",
            kind(c),
            c.value,
            c.volume,
            c.accuracy
                .map_or_else(String::new, |off| format!(" accuracy=\"{off:.4}\"")),
            status(c.status),
            (c.change).map_or_else(String::new, |how| format!(" change=\"{}\"", change(how))),
            was(c).map_or_else(String::new, |s| format!(" was=\"{}\"", status(s)))
        );
        for name in [l.a, l.b] {
            out += &format!("    <component name=\"{}\"/>\n", escaped(name));
        }
        if !c.comment.is_empty() {
            out += &format!("    <comment>{}</comment>\n", escaped(&c.comment));
        }
        out += "  </conflict>\n";
    }
    for m in away {
        let (name, why) = (escaped(&m.component), escaped(&m.reason));
        out += &format!("  <not_checked name=\"{name}\" reason=\"{why}\"/>\n");
    }
    out + "</clash>\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clash::KeptConflict;

    #[test]
    fn names_and_comments_are_written_so_that_they_read_back() {
        let c = KeptConflict {
            a: 1,
            b: 2,
            kind: Kind::Clash,
            value: -1.5,
            volume: 8.0,
            accuracy: Some(0.04),
            status: Status::Relevant,
            late: false,
            comment: "too long, \"check\" & cut".into(),
            paths: None,
            place: None,
            change: Some(Change::Worse),
            was: Status::NotInspected,
        }
        .conflict();
        let lines = [Line {
            conflict: &c,
            a: "Pin <1>",
            b: "Plate",
        }];
        let away = [Missed {
            component: "Nut.1".into(),
            reason: "its file was not found".into(),
        }];
        let table = csv(&lines, &away, &NumberFormat::default());
        assert_eq!(
            table.lines().nth(1),
            Some("\"Pin <1>\",\"Plate\",Clash,-1.5000,8.000,0.0400,Relevant,\"too long, \"\"check\"\" & cut\",Worse,")
        );
        assert_eq!(
            table.lines().nth(2),
            Some("\"Nut.1\",\"\",Not checked,,,,,\"its file was not found\",,")
        );
        let xml = xml("A & B", &lines, &away);
        assert!(xml.contains("<not_checked name=\"Nut.1\""));
        assert!(xml.contains("<clash product=\"A &amp; B\" unit=\"mm\">"));
        assert!(xml.contains(
            "volume=\"8.000\" accuracy=\"0.0400\" status=\"Relevant\" change=\"Worse\">"
        ));
        assert!(xml.contains("<component name=\"Pin &lt;1&gt;\"/>"));
        assert!(xml.contains("<comment>too long, &quot;check&quot; &amp; cut</comment>"));
    }
}
