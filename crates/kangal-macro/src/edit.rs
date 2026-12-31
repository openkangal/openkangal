// SPDX-License-Identifier: AGPL-3.0-or-later
//! Changes of a macro text the program makes for the user.

use kangal_core::i18n::{tr, Lang};
use kangal_script::quoted;

/// `text` with the number line `line` (from 1) sets asked for at every run:
/// `set("f_length", 10);` becomes `set("f_length", ask("Length", 10));`.
/// `None` when the line sets no plain number.
pub fn ask_instead(text: &str, line: u32) -> Option<String> {
    let at = usize::try_from(line).ok()?.checked_sub(1)?;
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let old = lines.get(at)?;
    let start = old.len() - old.trim_start().len();
    let call = ["set(\"", "live(\""]
        .into_iter()
        .find(|c| old[start..].starts_with(c))?;
    let key_from = start + call.len();
    let key_to = key_from + old[key_from..].find('"')?;
    let key = &old[key_from..key_to];
    let rest = old[key_to + 1..].strip_prefix(", ")?;
    let value_to = rest.find([',', ')'])?;
    let value = &rest[..value_to];
    value.trim().parse::<f64>().ok()?;
    let label = tr(Lang::En, key);
    let label = label.trim_end_matches(':');
    let new = format!(
        "{}\", ask({}, {value}){}",
        &old[..key_to],
        quoted(label),
        &rest[value_to..]
    );
    lines[at] = new;
    let mut out = lines.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}
