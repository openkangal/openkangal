// SPDX-License-Identifier: AGPL-3.0-or-later
//! The guide (`docs/guide`) as MCP resources: `openkangal://guide` is the page
//! for agents, `openkangal://guide/<chapter>` a chapter of the guide for people.
//! The texts are those of the build, so they fit the commands it has.

use serde_json::{json, Value};

const ADDRESS: &str = kangal_core::name::address!("guide");

macro_rules! chapters {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_str!(concat!("../../../docs/guide/", $name, ".md")))),*]
    };
}

/// The chapters by the name of their file. `tools/guide.py` keeps their tables.
static CHAPTERS: [(&str, &str); 22] = chapters![
    "agents",
    "start",
    "window",
    "sketcher",
    "solids",
    "surfaces",
    "sheet-metal",
    "composites",
    "generative-texture",
    "artisan",
    "parameters",
    "assembly",
    "standard-parts",
    "drawings",
    "analysis",
    "design-graph",
    "manufacturing",
    "files",
    "macros",
    "plugins",
    "generators",
    "trust",
];

/// The row of `resources/list`: one, so that the list stays short.
pub fn row() -> Value {
    json!({
        "uri": ADDRESS,
        "name": "Guide for agents",
        "description": "How to drive the program, with recipes that run as written",
        "mimeType": "text/markdown",
    })
}

/// The row of `resources/templates/list`.
pub fn template() -> Value {
    let names: Vec<&str> = names().collect();
    json!({
        "uriTemplate": format!("{ADDRESS}/{{chapter}}"),
        "name": "Guide chapter",
        "description": format!("A field of the program with an example; chapter: {}", names.join(", ")),
        "mimeType": "text/markdown",
    })
}

/// The chapters by name.
pub fn names() -> impl Iterator<Item = &'static str> {
    CHAPTERS.iter().map(|c| c.0)
}

pub fn chapter(name: &str) -> Option<&'static str> {
    CHAPTERS.iter().find(|c| c.0 == name).map(|c| c.1)
}

/// The text an address of the guide names.
pub fn text(uri: &str) -> Option<&'static str> {
    let rest = uri.strip_prefix(ADDRESS)?;
    match rest {
        "" => chapter("agents"),
        _ => chapter(rest.strip_prefix('/')?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_chapter_of_the_index_can_be_read() {
        let index = include_str!("../../../docs/guide/README.md");
        for (name, chapter) in CHAPTERS {
            assert!(index.contains(&format!("({name}.md)")), "{name}");
            assert_eq!(text(&format!("{ADDRESS}/{name}")), Some(chapter));
        }
        assert_eq!(text(ADDRESS), text("openkangal://guide/agents"));
        assert_eq!(text("openkangal://guide/x"), None);
        assert_eq!(text("openkangal://guides"), None);
    }
}
