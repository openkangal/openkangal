// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the parity test finds in a source text. It knows only as much of the
//! language as these sources, which rustfmt lays out, need.

/// `text` without its comments and without what stands in quotes.
pub fn code(text: &str) -> String {
    let all: Vec<char> = text.chars().collect();
    let at = |i: usize| all.get(i).copied().unwrap_or('\0');
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < all.len() {
        let c = all[i];
        if c == '/' && at(i + 1) == '/' {
            while i < all.len() && all[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && at(i + 1) == '*' {
            i += 2;
            while i < all.len() && !(all[i] == '*' && at(i + 1) == '/') {
                i += 1;
            }
            i += 2;
        } else if c == 'r' && !(i > 0 && word(all[i - 1])) && matches!(at(i + 1), '"' | '#') {
            // r"..", r#".."#; r#name is none.
            let mut marks = 0;
            while at(i + 1 + marks) == '#' {
                marks += 1;
            }
            if at(i + 1 + marks) != '"' {
                out.push(c);
                i += 1;
                continue;
            }
            i += marks + 2;
            let ends = |i: usize| all[i] == '"' && (1..=marks).all(|k| at(i + k) == '#');
            while i < all.len() && !ends(i) {
                i += 1;
            }
            i += marks + 1;
            out.push_str("\"\"");
        } else if c == '"' {
            i += 1;
            while i < all.len() && all[i] != '"' {
                i += if all[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
            out.push_str("\"\"");
        } else if c == '\'' && at(i + 1) == '\\' {
            // An escaped character: '\n', '\'', '\u{..}'.
            i += 3;
            while i < all.len() && all[i] != '\'' {
                i += 1;
            }
            i += 1;
        } else if c == '\'' && at(i + 2) == '\'' {
            i += 3;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn name_at(text: &str) -> &str {
    let end = text.find(|c: char| !(c.is_alphanumeric() || c == '_'));
    &text[..end.unwrap_or(text.len())]
}

/// What a front end holds of the core.
const HELD: [&str; 4] = ["Session", "Workspace", "Interface", "Keeper"];

/// The public methods in `code` that change a session, a workspace, the
/// interface or the recovery keeper.
pub fn changing(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut own = false;
    let mut from = 0;
    for line in code.split_inclusive('\n') {
        let start = from;
        from += line.len();
        if line.starts_with("impl") {
            let of = line.trim_end().trim_end_matches('{').trim_end();
            own = !of.contains(" for ") && HELD.contains(&of.rsplit(' ').next().unwrap_or(""));
        } else if line.starts_with('}') {
            own = false;
        }
        let Some(rest) = line.strip_prefix("    pub fn ").filter(|_| own) else {
            continue;
        };
        let name = name_at(rest);
        let after = &code[start + "    pub fn ".len() + name.len()..];
        let first = after.split_once('(').map_or("", |(_, args)| args);
        if first.trim_start().starts_with("&mut self") {
            out.push(name.to_owned());
        }
    }
    out
}

/// The names of the methods called in `code`.
pub fn called(code: &str) -> Vec<String> {
    let parts = code.split('.').skip(1).map(str::trim_start);
    let calls = parts.filter_map(|part| {
        let name = name_at(part);
        let after = part[name.len()..].trim_start();
        (!name.is_empty() && after.starts_with('(')).then(|| name.to_owned())
    });
    calls.collect()
}

fn quoted(text: &str) -> Option<&str> {
    text.split('"').nth(1)
}

/// The windows and questions opened in `text`: the key of the title or the
/// name of the window, else the name of the file.
pub fn windows(file: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
        for opens in ["Window::new(", "Modal::new("] {
            if let Some((_, rest)) = line.split_once(opens) {
                let stem = file.rsplit('/').next().unwrap_or(file);
                let stem = stem.trim_end_matches(".rs");
                out.push(quoted(rest).unwrap_or(stem).to_owned());
            }
        }
    }
    out
}

/// The ids of the commands that `text` runs or offers in a menu by name.
pub fn commands_run(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for start in ["session.run(\"", "self.command(ui, \""] {
        let found = text.split(start).skip(1);
        out.extend(found.filter_map(|rest| Some(rest.split_once('"')?.0.to_owned())));
    }
    out
}

#[test]
fn the_search_reads_what_it_should() {
    let text = r##"
impl Session {
    // pub fn commented(&mut self) {}
    pub fn first(&mut self) { let c = '"'; self.second("x.third()"); }
    pub fn read(&self) {}
    pub fn long<T>(
        &mut self,
    ) {}
}
impl Other {
    pub fn elsewhere(&mut self) {}
}
"##;
    let code = code(text);
    assert_eq!(changing(&code), ["first", "long"]);
    assert_eq!(called(&code), ["second"]);
    let window = "egui::Window::new(tr(lang, \"title\"))\n// Modal::new(\"no\")\nModal::new(id)";
    assert_eq!(windows("a/b.rs", window), ["title", "b"]);
    assert_eq!(commands_run("self.command(ui, \"copy\");"), ["copy"]);
}
