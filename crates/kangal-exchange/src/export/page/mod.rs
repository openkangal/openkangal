// SPDX-License-Identifier: AGPL-3.0-or-later
//! A page that turns in a browser (docs/design/hand-over.md, "A page to look
//! at"): one HTML file with the light copy ([`super::gltf`]) and a viewer of
//! our own in it. It needs no program, no network and no other file.
//!
//! The page closes itself: its policy lets no script run but ours, known by
//! its SHA-256, and nothing be loaded or sent. The names of the parts stand
//! in the data, which no browser reads as HTML; the words of the head are
//! escaped.

use super::gltf::{self, GltfError, Written};
use super::step::Model;
use super::threemf::escape;
use super::Tolerance;
use kangal_base::{base64, sha256::sha256};

const SCRIPT: &str = include_str!("viewer.js");
const STYLE: &str = include_str!("page.css");

/// From this size on a page opens slowly, bytes.
pub const LARGE: usize = 50_000_000;

/// What the head of the page says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub title: String,
    pub revision: String,
    pub state: String,
    pub date: String,
    /// How many hidden components and bodies are not in the page.
    pub hidden: usize,
}

impl About {
    /// `Revision B, Released, 2026-12-30`; what is not known is left out.
    fn line(&self) -> String {
        let revision = match self.revision.trim() {
            "" => String::new(),
            r => format!("Revision {r}"),
        };
        let all = [revision, self.state.clone(), self.date.clone()];
        let said: Vec<String> = all.into_iter().filter(|t| !t.trim().is_empty()).collect();
        said.join(", ")
    }
}

/// The script as a browser reads it: its line ends are single.
fn script() -> String {
    SCRIPT.replace('\r', "")
}

/// The page of `model`, its solids meshed within `tol`.
pub fn write(model: &Model, tol: Tolerance, about: &About) -> Result<Written, GltfError> {
    let mut written = gltf::write(model, tol)?;
    written.bytes = page(&written.bytes, about).into_bytes();
    Ok(written)
}

/// The page round the binary glTF `file`.
fn page(file: &[u8], about: &About) -> String {
    let script = script();
    let known = base64::encode(&sha256(script.as_bytes()));
    let title = escape(&about.title);
    let mut line = escape(&about.line());
    if !line.is_empty() {
        line.push_str(". ");
    }
    line.push_str("A shape for looking, not for making.");
    if about.hidden > 0 {
        line.push_str(&format!(" {} hidden left out.", about.hidden));
    }
    let views = [
        ("aslant", "Aslant"),
        ("front", "Front"),
        ("back", "Back"),
        ("left", "Left"),
        ("right", "Right"),
        ("top", "Top"),
        ("bottom", "Bottom"),
        ("fit", "Fit"),
    ];
    let button =
        |(id, text): (&str, &str)| format!("<button type=\"button\" id=\"{id}\">{text}</button>\n");
    let views: String = views.into_iter().map(button).collect();
    let mut out = String::with_capacity(file.len() / 3 * 4 + 40_000);
    out.push_str(&format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
         script-src 'sha256-{known}'; style-src 'unsafe-inline'; base-uri 'none'; \
         form-action 'none'\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n<style>\n{STYLE}</style>\n</head>\n<body>\n\
         <header><h1>{title}</h1><p>{line}</p></header>\n\
         <nav aria-label=\"Views\">\n{views}\
         <label>Cut <select id=\"cut\"><option value=\"\">none</option>\
         <option value=\"x\">across X</option><option value=\"y\">across Y</option>\
         <option value=\"z\">across Z</option></select></label>\n\
         <input type=\"range\" id=\"depth\" min=\"0\" max=\"1000\" value=\"500\" \
         aria-label=\"Place of the cut\">\n</nav>\n\
         <aside><ul id=\"tree\"></ul>\n<dl><dt>Name</dt><dd id=\"name\"></dd>\
         <dt>Part number</dt><dd id=\"number\"></dd><dt>Description</dt>\
         <dd id=\"words\"></dd></dl></aside>\n\
         <main><canvas id=\"view\" tabindex=\"0\" aria-label=\"The shape: drag to turn, \
         with Shift to move, wheel to zoom\"></canvas><p id=\"note\" role=\"status\"></p></main>\n\
         <script type=\"application/octet-stream\" id=\"m\">"
    ));
    out.push_str(&base64::encode(file));
    out.push_str("</script>\n<script>");
    out.push_str(&script);
    out.push_str("</script>\n</body>\n</html>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::gltf::tests::Read;
    use crate::export::step::Body;

    fn between<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
        let at = text.find(from).unwrap() + from.len();
        &text[at..at + text[at..].find(to).unwrap()]
    }

    #[test]
    fn the_page_holds_the_light_copy_and_runs_nothing_but_the_viewer() {
        let body = Body::of(
            "</script><b>",
            crate::export::tests::block(10.0, 20.0, 30.0),
        );
        let model = Model::part("P-1", "", vec![body]);
        let about = About {
            title: "Plate <1>".into(),
            revision: "B".into(),
            state: "Released".into(),
            date: "2026-12-30".into(),
            hidden: 2,
        };
        let tol = Tolerance::default();
        let page = String::from_utf8(write(&model, tol, &about).unwrap().bytes).unwrap();
        // The size is that of the viewer and four letters for three bytes.
        let glb = gltf::write(&model, tol).unwrap().bytes;
        let text = between(&page, "id=\"m\">", "</script>");
        assert_eq!(text.len(), 4 * glb.len().div_ceil(3));
        assert_eq!(base64::decode(text).unwrap(), glb);
        let head = Read::of(&glb).head;
        assert_eq!(head["meshes"][0]["name"], "</script><b>");
        // The policy names the script that stands there.
        let run = between(&page, "<script>", "</script>");
        let known = base64::encode(&sha256(run.as_bytes()));
        assert!(page.contains(&format!("script-src 'sha256-{known}';")));
        assert!(page.contains("default-src 'none'"));
        // Two scripts in all: the data and the viewer; no address in either.
        assert_eq!(page.matches("<script").count(), 2);
        assert!(!page.contains("http://") && !page.contains("https://"));
        assert!(page.contains("<h1>Plate &lt;1&gt;</h1>"));
        assert!(page.contains(
            "Revision B, Released, 2026-12-30. A shape for looking, not for making. 2 hidden left out."
        ));
    }
}
