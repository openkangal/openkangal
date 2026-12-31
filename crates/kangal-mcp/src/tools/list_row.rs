// SPDX-License-Identifier: AGPL-3.0-or-later
//! A row of a dialog's list, chosen by its text: a number says nothing of
//! what stands there, and is another row when the list changed.

use super::*;

/// Rows an error names.
const NAMED: usize = 12;

/// The row of the list `key` with the text `asked`: the whole row or one of
/// its cells, else the only row that begins with it, else the only one that
/// has it in it. Upper and lower case are the same.
pub(super) fn list_row_named(s: &Session, key: &str, asked: &str) -> Result<usize, String> {
    let rows: Vec<String> = (s.list_rows(key).iter())
        .map(|r| s.list_row_text(r))
        .collect();
    find(&rows, asked).map_err(|among| {
        let said = match among.len() {
            0 => format!("'{key}' has no row '{asked}'; its rows"),
            n => format!("{n} rows of '{key}' fit '{asked}': say more, or the number of one"),
        };
        let shown = if among.is_empty() {
            (0..rows.len()).collect()
        } else {
            among
        };
        let more = if shown.len() > NAMED { ", ..." } else { "" };
        let named = shown.iter().take(NAMED);
        let named = named.map(|&i| format!("{i}: {}", rows[i].replace('\t', " | ")));
        format!("{said}: {}{more}", named.collect::<Vec<_>>().join(", "))
    })
}

/// The row, or all that fit equally well.
fn find(rows: &[String], asked: &str) -> Result<usize, Vec<usize>> {
    let asked = asked.trim().to_lowercase();
    if asked.is_empty() {
        return Err(Vec::new());
    }
    let is_whole = |row: &str| row == asked || row.split('\t').any(|cell| cell.trim() == asked);
    let begins = |row: &str| row.trim_start().starts_with(&asked);
    let holds = |row: &str| row.contains(&asked);
    let ways: [&dyn Fn(&str) -> bool; 3] = [&is_whole, &begins, &holds];
    for fits in ways {
        let found: Vec<usize> = (rows.iter().enumerate())
            .filter(|(_, row)| fits(row.trim().to_lowercase().as_str()))
            .map(|(i, _)| i)
            .collect();
        match found[..] {
            [] => {}
            [one] => return Ok(one),
            _ => return Err(found),
        }
    }
    Err(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_found_by_its_text_and_two_are_not_guessed_between() {
        let rows = ["Steel", "Steel S235\t7850", "Steel S235 JR\t7850", "Brass"];
        let rows = rows.map(str::to_owned);
        assert_eq!(find(&rows, "steel"), Ok(0), "the whole row before a part");
        assert_eq!(find(&rows, " steel s235 "), Ok(1), "a cell");
        assert_eq!(find(&rows, "JR"), Ok(2));
        assert_eq!(find(&rows, "bra"), Ok(3));
        assert_eq!(find(&rows, "7850"), Err(vec![1, 2]));
        assert_eq!(find(&rows, "S235"), Err(vec![1, 2]));
        assert_eq!(find(&rows, "copper"), Err(vec![]));
        assert_eq!(find(&rows, ""), Err(vec![]));
    }
}
