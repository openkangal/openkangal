// SPDX-License-Identifier: AGPL-3.0-or-later
//! Keys as the program names and writes them: a [`Stroke`] is one key with
//! its modifiers, a [`Shortcut`] one stroke or two, one after the other.

/// The keys a shortcut can use, spelled as egui names them (so the GUI maps a
/// key with `Key::name`). Display and parsing accept the short forms
/// (`Del`, `Esc`).
pub const KEYS: &[&str] = &[
    "A",
    "B",
    "C",
    "D",
    "E",
    "F",
    "G",
    "H",
    "I",
    "J",
    "K",
    "L",
    "M",
    "N",
    "O",
    "P",
    "Q",
    "R",
    "S",
    "T",
    "U",
    "V",
    "W",
    "X",
    "Y",
    "Z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "Delete",
    "Backspace",
    "Insert",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Up",
    "Down",
    "Left",
    "Right",
    "Space",
    "Enter",
    "Escape",
    "Tab",
    "Minus",
];

/// Another spelling of a key (lower case) and the key it means.
const KEY_ALIASES: &[(&str, &str)] = &[
    ("del", "Delete"),
    ("esc", "Escape"),
    ("return", "Enter"),
    ("arrowup", "Up"),
    ("arrowdown", "Down"),
    ("arrowleft", "Left"),
    ("arrowright", "Right"),
    ("pgup", "PageUp"),
    ("pgdn", "PageDown"),
    ("-", "Minus"),
];

/// One key with the modifiers held. `ctrl` is the command key: Ctrl, and Cmd
/// where the platform's own command key plays that role.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Stroke {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// One of [`KEYS`].
    pub key: &'static str,
}

impl Stroke {
    /// The combination for a key named as egui names it (or a short form),
    /// `None` when the program has no use for that key.
    pub fn from_key(ctrl: bool, shift: bool, alt: bool, name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        let wanted = KEY_ALIASES
            .iter()
            .find(|(a, _)| *a == lower)
            .map_or(name, |(_, k)| k);
        let key = KEYS.iter().find(|k| k.eq_ignore_ascii_case(wanted))?;
        Some(Stroke {
            ctrl,
            shift,
            alt,
            key,
        })
    }

    /// Reads "Ctrl+Shift+Z", "F3", "Del", "z" (case-insensitive, any order of
    /// modifiers, `Cmd` and `Command` mean Ctrl); `None` when it is not one.
    pub fn parse(text: &str) -> Option<Self> {
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        // "Ctrl++" is not a shortcut; a bare "+" is not a key either.
        let (key, mods) = parts.split_last()?;
        let (mut ctrl, mut shift, mut alt) = (false, false, false);
        for m in mods {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "cmd" | "command" => ctrl = true,
                "shift" => shift = true,
                "alt" | "option" => alt = true,
                _ => return None,
            }
        }
        Self::from_key(ctrl, shift, alt, key)
    }

    /// The key as people read it.
    fn key_label(&self) -> &'static str {
        match self.key {
            "Delete" => "Del",
            "Escape" => "Esc",
            "Minus" => "-",
            k => k,
        }
    }

    /// Why the program keeps this combination for itself, as an i18n key.
    pub fn reserved(&self) -> Option<&'static str> {
        let plain = !self.ctrl && !self.shift && !self.alt;
        match self.key {
            "Escape" => Some("sc_reserved_esc"),
            "Enter" if !self.ctrl && !self.alt => Some("sc_reserved_enter"),
            // Ctrl+Tab cycles the documents (a command of the table).
            "Tab" if !self.ctrl => Some("sc_reserved_tab"),
            "F2" if plain => Some("sc_reserved_library"),
            "K" if self.ctrl && !self.shift && !self.alt => Some("sc_reserved_search"),
            k if plain && k == crate::workbench::MODE_CYCLE_KEY => Some("sc_reserved_mode"),
            // Ctrl+PageUp / Ctrl+PageDown step through the ribbon's tabs.
            "PageUp" | "PageDown" if self.ctrl && !self.shift && !self.alt => {
                Some("sc_reserved_tabs")
            }
            _ => None,
        }
    }

    /// A digit or minus without Ctrl or Alt: a tool with value fields takes it
    /// as typing before any command does.
    pub fn is_number_key(&self) -> bool {
        !self.ctrl
            && !self.alt
            && (self.key == "Minus" || self.key.chars().all(|c| c.is_ascii_digit()))
    }
}

impl std::fmt::Display for Stroke {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.ctrl {
            f.write_str("Ctrl+")?;
        }
        if self.alt {
            f.write_str("Alt+")?;
        }
        if self.shift {
            f.write_str("Shift+")?;
        }
        f.write_str(self.key_label())
    }
}

/// The keys that run a command: one combination ("Ctrl+Z"), or two pressed
/// one after the other, written with a space between them ("S R",
/// "Ctrl+J Ctrl+L"). A comma stands between the shortcuts of one command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub first: Stroke,
    pub second: Option<Stroke>,
}

impl From<Stroke> for Shortcut {
    fn from(first: Stroke) -> Self {
        Shortcut {
            first,
            second: None,
        }
    }
}

impl Shortcut {
    /// `first`, then `second`.
    pub fn pair(first: Stroke, second: Stroke) -> Self {
        Shortcut {
            first,
            second: Some(second),
        }
    }

    /// Reads "Ctrl+Z", "L", "S R" or "S then R"; `None` when it is not one.
    /// Spaces around a plus belong to the combination.
    pub fn parse(text: &str) -> Option<Self> {
        let mut words: Vec<String> = Vec::new();
        for word in text.split_whitespace() {
            match words.last_mut() {
                Some(last) if last.ends_with('+') || word.starts_with('+') => last.push_str(word),
                _ => words.push(word.to_owned()),
            }
        }
        if words.len() == 3 && words[1].eq_ignore_ascii_case("then") {
            words.remove(1);
        }
        match words.as_slice() {
            [one] => Stroke::parse(one).map(Shortcut::from),
            [one, two] => Some(Shortcut::pair(Stroke::parse(one)?, Stroke::parse(two)?)),
            _ => None,
        }
    }

    /// Why the program keeps one of its keys for itself, as an i18n key.
    pub fn reserved(&self) -> Option<&'static str> {
        let second = || self.second.and_then(|s| s.reserved());
        self.first.reserved().or_else(second)
    }

    /// Can the two not stand beside each other? The same keys, or one of them
    /// alone is what the other starts with: that key would have to run its
    /// command and wait for the second key.
    pub fn clashes(&self, other: &Shortcut) -> bool {
        self.first == other.first
            && (self.second == other.second || self.second.is_none() || other.second.is_none())
    }
}

impl std::fmt::Display for Shortcut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.first)?;
        match self.second {
            Some(second) => write!(f, " {second}"),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sc(text: &str) -> Shortcut {
        Shortcut::parse(text).unwrap_or_else(|| panic!("{text} does not parse"))
    }

    #[test]
    fn parse_and_format_round_trip() {
        for text in [
            "Ctrl+Z",
            "Ctrl+Shift+Z",
            "Ctrl+Alt+Shift+F12",
            "F3",
            "Del",
            "Esc",
            "L",
            "5",
            "-",
            "Alt+Up",
            "Shift+PageDown",
            "Space",
        ] {
            assert_eq!(sc(text).to_string(), text, "{text}");
        }
        // Other spellings read to the same shortcut.
        assert_eq!(sc("ctrl+shift+z"), sc("Shift+Ctrl+Z"));
        assert_eq!(sc("cmd+s"), sc("Ctrl+S"));
        assert_eq!(sc("Delete"), sc("Del"));
        assert_eq!(sc("l").to_string(), "L");
        assert_eq!(sc("Ctrl+ArrowUp"), sc("Ctrl+Up"));
        // Not shortcuts.
        for bad in [
            "",
            "Ctrl+",
            "Ctrl",
            "Hyper+X",
            "Ctrl+Shift+Banana",
            "Ctrl++",
        ] {
            assert!(Shortcut::parse(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn every_key_name_round_trips_and_egui_names_are_used() {
        for k in KEYS {
            let s = Stroke::from_key(true, false, false, k).unwrap();
            assert_eq!(s.key, *k);
            assert_eq!(Stroke::parse(&s.to_string()), Some(s), "{k}");
        }
        assert!(Stroke::from_key(false, false, false, "NumpadBanana").is_none());
    }

    #[test]
    fn reserved_keys() {
        for (text, reserved) in [
            ("Esc", true),
            ("Ctrl+Esc", true),
            ("Enter", true),
            ("Shift+Tab", true),
            ("Ctrl+Tab", false),
            ("F2", true),
            ("Ctrl+K", true),
            ("M", true),
            ("Ctrl+M", false),
            ("Shift+F2", false),
            ("Ctrl+Shift+K", false),
            ("L", false),
            ("F3", false),
            ("Ctrl+PageDown", true),
            ("Ctrl+PageUp", true),
            ("PageDown", false),
            ("Shift+PageDown", false),
        ] {
            assert_eq!(sc(text).reserved().is_some(), reserved, "{text}");
        }
        let number = |text: &str| sc(text).first.is_number_key();
        assert!(number("7") && number("-"));
        assert!(!number("Ctrl+7") && !number("L"));
    }

    #[test]
    fn two_keys_are_written_with_a_space() {
        for text in ["S R", "Ctrl+J Ctrl+L", "Ctrl+J 5", "S S", "G Space"] {
            assert_eq!(sc(text).to_string(), text, "{text}");
            assert!(sc(text).second.is_some());
        }
        assert_eq!(sc("s then r"), sc("S R"));
        assert_eq!(sc(" Ctrl + J   L "), sc("Ctrl+J L"));
        assert!(sc("Ctrl + Shift + Z").second.is_none());
        for bad in ["S R T", "S then", "S, R", "S Banana", "then R"] {
            assert!(Shortcut::parse(bad).is_none(), "{bad:?}");
        }
        // A key the program keeps is kept in second place too.
        for bad in ["S Esc", "S Enter", "S M", "Ctrl+K S"] {
            assert!(sc(bad).reserved().is_some(), "{bad}");
        }
        assert!(sc("S R").reserved().is_none());
    }

    #[test]
    fn a_key_that_starts_others_clashes_with_itself_alone() {
        assert!(sc("S").clashes(&sc("S")) && sc("S R").clashes(&sc("S R")));
        assert!(sc("S").clashes(&sc("S R")) && sc("S R").clashes(&sc("S")));
        assert!(!sc("S R").clashes(&sc("S T")) && !sc("R").clashes(&sc("S R")));
        assert!(!sc("Ctrl+S").clashes(&sc("S R")));
    }
}
