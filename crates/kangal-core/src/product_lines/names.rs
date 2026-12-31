// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a row says of a component: its part number and its instance name,
//! each only as far as it tells something new
//! (docs/design/product-tree.md section 3).

/// The names of a component.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    pub part_number: String,
    pub instance: String,
    /// It is a standard part.
    pub standard: bool,
    /// The short name of a standard part (`M3x10 ISO 4762`), while its part
    /// number is the designation and none of the user's own.
    pub short: Option<String>,
    /// What it is switched to (` [off]`), written after the names.
    pub note: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NameStyle {
    #[default]
    Both,
    PartNumber,
    Instance,
}

impl NameStyle {
    pub fn of(word: &str) -> NameStyle {
        match word {
            "part_number" => NameStyle::PartNumber,
            "instance" => NameStyle::Instance,
            _ => NameStyle::Both,
        }
    }
}

impl Names {
    /// What a row for all instances of the part says.
    pub fn part(&self) -> &str {
        self.short.as_deref().unwrap_or(&self.part_number)
    }

    /// What is left of the instance name when it only repeats the part:
    /// `.2` of `Bolt.2`.
    fn differs_by(&self) -> Option<&str> {
        let names = [Some(self.part_number.as_str()), self.short.as_deref()];
        let rest = names
            .into_iter()
            .flatten()
            .filter(|name| !name.is_empty())
            .find_map(|name| self.instance.strip_prefix(name))?;
        // `Bolt2` is another name than `Bolt`.
        let apart = !rest.starts_with(char::is_alphanumeric);
        apart.then_some(rest)
    }

    pub fn shown(&self, style: NameStyle) -> String {
        let part = self.part();
        // Apart from the name: `M3 x 10 .1` is no length of 10.1.
        let short = |rest: &str| match rest {
            "" => part.to_owned(),
            rest => format!("{part} {}", rest.trim_start()),
        };
        let names = match (style, self.differs_by()) {
            (NameStyle::PartNumber, _) => part.to_owned(),
            (_, Some(rest)) => short(rest),
            (NameStyle::Instance, None) => self.instance.clone(),
            (NameStyle::Both, None) => format!("{part} ({})", self.instance),
        };
        names + &self.note
    }
}
