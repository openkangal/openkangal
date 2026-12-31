// SPDX-License-Identifier: AGPL-3.0-or-later
//! A check of the syntax of STEP files.

/// Checks the syntax of a Part 21 file: the header entities, `#n=` once
/// per number, every `#n` used defined, every entity closed by `;`.
pub(crate) fn check_part21(text: &str) -> Result<usize, String> {
    let head = text
        .strip_prefix("ISO-10303-21;\n")
        .ok_or("no ISO-10303-21 start")?;
    let (header, rest) = head.split_once("ENDSEC;\nDATA;\n").ok_or("no DATA")?;
    for h in ["FILE_DESCRIPTION(", "FILE_NAME(", "FILE_SCHEMA(("] {
        if !header.contains(h) {
            return Err(format!("header lacks {h}"));
        }
    }
    let data = rest
        .strip_suffix("ENDSEC;\nEND-ISO-10303-21;\n")
        .ok_or("no end")?;
    let mut defined = std::collections::HashSet::new();
    let mut used = Vec::new();
    for line in data.lines() {
        let (id, body) = line.split_once('=').ok_or(format!("bad line {line}"))?;
        let n: u64 = id
            .strip_prefix('#')
            .and_then(|s| s.parse().ok())
            .ok_or(format!("bad id {id}"))?;
        if !defined.insert(n) {
            return Err(format!("#{n} defined twice"));
        }
        if !body.ends_with(';') {
            return Err(format!("#{n} not closed"));
        }
        // References outside strings.
        let mut in_str = false;
        let b = body.as_bytes();
        let mut i = 0;
        let mut depth = 0i32;
        while i < b.len() {
            match b[i] {
                b'\'' => in_str = !in_str,
                b'(' if !in_str => depth += 1,
                b')' if !in_str => depth -= 1,
                b'#' if !in_str => {
                    let j = (i + 1..b.len())
                        .find(|&j| !b[j].is_ascii_digit())
                        .unwrap_or(b.len());
                    used.push((n, body[i + 1..j].parse::<u64>().map_err(|e| e.to_string())?));
                    i = j;
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
        if depth != 0 || in_str {
            return Err(format!("#{n} unbalanced"));
        }
    }
    for (from, to) in used {
        if !defined.contains(&to) {
            return Err(format!("#{from} refers to undefined #{to}"));
        }
    }
    Ok(defined.len())
}
