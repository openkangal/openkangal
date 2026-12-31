// SPDX-License-Identifier: AGPL-3.0-or-later
//! A small SVG writer: marks with their own attributes, so a chart needs no style sheet, and an
//! estimate of text widths.
//! Design note: docs/design/analysis-report.md.

use std::fmt::Write;

use crate::escape;

pub(crate) const INK: &str = "#191919";
pub(crate) const SOFT: &str = "#666666";
pub(crate) const GRID: &str = "#e7e7e7";
pub(crate) const LINE: &str = "#c2c2c2";
/// Font size of every text in a chart, px.
const FONT: f64 = 12.0;

pub(crate) enum Anchor {
    Start,
    Middle,
    End,
}

/// A coordinate with at most two decimals.
pub(crate) fn c(v: f64) -> String {
    let text = format!("{v:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

/// About how wide `text` is, px. On the wide side, so that nothing runs over.
pub(crate) fn text_width(text: &str) -> f64 {
    let em: f64 = text
        .chars()
        .map(|ch| match ch {
            'i' | 'j' | 'l' | '.' | ',' | ';' | ':' | '\'' | '|' | '!' => 0.3,
            'm' | 'w' | 'M' | 'W' | '%' | '@' => 0.95,
            'A'..='Z' => 0.7,
            ch if ch >= '\u{2e80}' => 1.0,
            _ => 0.58,
        })
        .sum();
    em * FONT
}

/// `text`, shortened with an ellipsis when it is wider than `width`.
pub(crate) fn fit(text: &str, width: f64) -> String {
    if text_width(text) <= width {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if text_width(&out) + FONT > width {
            out.pop();
            break;
        }
    }
    out.trim_end().to_string() + "…"
}

pub(crate) struct Svg {
    width: f64,
    body: String,
}

impl Svg {
    pub fn new(width: f64) -> Svg {
        Svg {
            width,
            body: String::new(),
        }
    }

    pub fn text(&mut self, x: f64, y: f64, anchor: Anchor, fill: &str, text: &str) {
        let anchor = match anchor {
            Anchor::Start => "start",
            Anchor::Middle => "middle",
            Anchor::End => "end",
        };
        let _ = writeln!(
            self.body,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"{anchor}\" fill=\"{fill}\">{}</text>",
            c(x),
            c(y),
            escape::html(text)
        );
    }

    pub fn line(&mut self, a: [f64; 2], b: [f64; 2], stroke: &str, width: f64, dash: &str) {
        let dash = match dash {
            "" => String::new(),
            d => format!(" stroke-dasharray=\"{d}\""),
        };
        let _ = writeln!(
            self.body,
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"{stroke}\" \
             stroke-width=\"{}\"{dash}/>",
            c(a[0]),
            c(a[1]),
            c(b[0]),
            c(b[1]),
            c(width)
        );
    }

    /// An open line of a series.
    pub fn trace(&mut self, path: &str, stroke: &str) {
        let _ = writeln!(
            self.body,
            "<path d=\"{path}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"2\" \
             stroke-linejoin=\"round\" stroke-linecap=\"round\"/>"
        );
    }

    /// A filled shape; `hint` shows when the pointer rests on it.
    pub fn shape(&mut self, path: &str, fill: &str, hint: &str) {
        let _ = writeln!(
            self.body,
            "<path d=\"{path}\" fill=\"{fill}\">{}</path>",
            title(hint)
        );
    }

    /// The mark of series `index` at a point: its shape differs as well as its colour.
    pub fn marker(&mut self, index: usize, x: f64, y: f64, fill: &str, hint: &str) {
        let at = |dx: f64, dy: f64| format!("{} {}", c(x + dx), c(y + dy));
        let path = match index % 4 {
            0 => format!(
                "M{}A4 4 0 1 0 {}A4 4 0 1 0 {}Z",
                at(-4.0, 0.0),
                at(4.0, 0.0),
                at(-4.0, 0.0)
            ),
            1 => format!(
                "M{}L{}L{}L{}Z",
                at(-4.0, -4.0),
                at(4.0, -4.0),
                at(4.0, 4.0),
                at(-4.0, 4.0)
            ),
            2 => format!("M{}L{}L{}Z", at(0.0, -5.0), at(5.0, 4.0), at(-5.0, 4.0)),
            _ => format!(
                "M{}L{}L{}L{}Z",
                at(0.0, -5.5),
                at(5.5, 0.0),
                at(0.0, 5.5),
                at(-5.5, 0.0)
            ),
        };
        let _ = writeln!(
            self.body,
            "<path d=\"{path}\" fill=\"{fill}\" stroke=\"#ffffff\" stroke-width=\"1.5\">{}</path>",
            title(hint)
        );
    }

    pub fn rect(&mut self, x: f64, y: f64, width: f64, height: f64, fill: &str) {
        let _ = writeln!(
            self.body,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{fill}\"/>",
            c(x),
            c(y),
            c(width),
            c(height)
        );
    }

    /// The whole drawing; `label` names it for readers who cannot see it.
    pub fn finish(self, height: f64, label: &str) -> String {
        let (w, h) = (c(self.width), c(height));
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" \
             height=\"{h}\" role=\"img\" aria-label=\"{}\" \
             font-family=\"system-ui, 'Segoe UI', Roboto, Arial, sans-serif\" \
             font-size=\"{}\">\n<rect width=\"{w}\" height=\"{h}\" fill=\"#ffffff\"/>\n{}</svg>",
            escape::html(label),
            c(FONT),
            self.body
        )
    }
}

fn title(hint: &str) -> String {
    if hint.is_empty() {
        String::new()
    } else {
        format!("<title>{}</title>", escape::html(hint))
    }
}
