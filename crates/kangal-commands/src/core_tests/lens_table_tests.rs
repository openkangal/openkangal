// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is typed into the table of a lens
//! (`kangal_cmd_part::commands::lens::table`; it takes the texts).

use crate::commands::lens::table::{format, set, sheet};
use crate::i18n::{tr, Lang};
use crate::lens::optics::lens::rows::LensRow;
use crate::units::NumberFormat;

#[test]
fn cells_take_lengths_glasses_and_numbers() {
    let f = format(NumberFormat::metric(3));
    let mut row = LensRow::single();
    set(&mut row, (0, 1), "61.2", &f, Lang::En).unwrap();
    set(&mut row, (0, 3), "SF10", &f, Lang::En).unwrap();
    assert_eq!(
        (row.rows[0].radius, row.rows[0].glass.as_str()),
        (61.2, "SF10")
    );
    // The index of a glass of the list is not typed.
    assert_eq!(
        set(&mut row, (0, 4), "1.6", &f, Lang::En),
        Err("err_lens_cell")
    );
    let own = tr(Lang::En, "lens_by_numbers").to_owned();
    set(&mut row, (0, 3), &own, &f, Lang::En).unwrap();
    set(&mut row, (0, 4), "1.6", &f, Lang::En).unwrap();
    set(&mut row, (0, 5), "40", &f, Lang::En).unwrap();
    assert_eq!(row.rows[0].glass, "1.6/40");
    assert_eq!(
        set(&mut row, (0, 4), "0.4", &f, Lang::En),
        Err("err_lens_glass")
    );
    assert_eq!(
        set(&mut row, (0, 2), "-3", &f, Lang::En),
        Err("err_lens_value")
    );
    assert_eq!(
        set(&mut row, (0, 3), "cheese", &f, Lang::En),
        Err("err_lens_glass")
    );
    let shown = sheet(&row, &f, Lang::En);
    assert_eq!((shown.rows.len(), shown.rows[0].cells.len()), (2, 8));
}
