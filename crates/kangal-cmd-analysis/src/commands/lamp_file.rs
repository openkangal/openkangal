// SPDX-License-Identifier: AGPL-3.0-or-later
//! The file of a measured lamp opened in the dialog of a Light Source: its
//! strengths become the typed table, its light the lumens
//! (docs/design/optics.md, "Measured lamps").

use crate::analysis::Load;
use crate::command::{Cx, Field, FieldValue, FileRequest};
use kangal_optics::lamp::file::{is_one, read, NoLamp};
use kangal_optics::lamp::Measured;

pub(super) const FILE: &str = "f_ana_lamp_file";
const ROWS: &str = "f_ana_lamp_rows";

/// Does `l` take the table of a lamp?
fn asks(l: Load) -> bool {
    l.rows_form().is_some_and(|f| f.key == ROWS)
}

pub(super) fn push_rows(l: Load, out: &mut Vec<Field>) {
    if asks(l) {
        out.push(Field {
            key: FILE,
            value: FieldValue::Button { enabled: true },
        });
    }
}

pub(super) fn press(cx: &mut Cx, key: &str) {
    if key == FILE {
        cx.file_request = Some(FileRequest::Text {
            field: ROWS,
            extensions: &["ies", "ldt", "txt", "csv"],
        });
    }
}

/// `text` for row `key` when it is the file of a lamp: the load with its
/// lumens, and its table as it is typed. `None`: it is something else.
pub(super) fn opened(
    l: Load,
    key: &str,
    text: &str,
) -> Result<Option<(Load, String)>, &'static str> {
    if key != ROWS || !asks(l) || !is_one(text) {
        return Ok(None);
    }
    let file = read(text).map_err(|why| match why {
        NoLamp::Angles => "err_ana_lamp_angles",
        NoLamp::Tilt => "err_ana_lamp_tilt",
        NoLamp::Other | NoLamp::Broken => "err_ana_lamp_broken",
    })?;
    let table = Measured::of(&file.rows).map_err(|_| "err_ana_lamp_broken")?;
    let lumens = file.lumens.unwrap_or_else(|| table.lumens());
    let filled = match l {
        Load::Form(f) => f.with("lumens", lumens).map(Load::Form),
        _ => None,
    };
    let row = |[c, a, v]: &[f64; 3]| format!("{c} {a} {v}");
    let rows: Vec<String> = file.rows.iter().map(row).collect();
    Ok(Some((filled.unwrap_or(l), rows.join("; "))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, LIGHT_SOURCE};

    #[test]
    fn a_file_gives_its_table_and_its_light() {
        let usual = Filled::usual(&LIGHT_SOURCE);
        let lamp = Load::Form(usual.with("pattern", 4.0).unwrap());
        let text =
            "IESNA:LM-63-2002\nTILT=NONE\n1 -1 1 3 1 1 2 0 0 0\n1 1 9\n0 45 90\n0\n100 100 100\n";
        let (load, rows) = opened(lamp, ROWS, text).unwrap().unwrap();
        assert_eq!(rows, "0 0 100; 0 45 100; 0 90 100");
        let Load::Form(f) = load else {
            panic!("it stays a form")
        };
        // The same to half of all sides.
        let known = 200.0 * std::f64::consts::PI;
        assert!((f.settings.get("lumens") - known).abs() < 1e-6);
        assert_eq!(opened(lamp, ROWS, "0 0 100; 0 90 5").unwrap(), None);
        assert_eq!(opened(Load::Form(usual), ROWS, text).unwrap(), None);
        let tilted = text.replace("NONE", "a.tlt");
        assert_eq!(opened(lamp, ROWS, &tilted), Err("err_ana_lamp_tilt"));
    }
}
