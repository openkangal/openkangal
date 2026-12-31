// SPDX-License-Identifier: AGPL-3.0-or-later
//! Structure, escaping, order and refusals of the written reports.

use super::example::{bracket_report, png};
use crate::{
    to_csv, to_html, to_markdown, Axis, BarChart, Block, ColourScale, Column, KeyValue, Level,
    LineChart, Note, Picture, Problem, Quantity, Report, ReportError, Section, SectionKind,
    Settings, Table, UnitSystem, Value,
};

fn html(report: &Report) -> String {
    to_html(report, &Settings::default()).unwrap()
}

/// Fails unless every tag is closed in order. Returns the number of tags opened.
fn check_tags(page: &str) -> usize {
    let mut open: Vec<&str> = Vec::new();
    let mut count = 0;
    for piece in page.split('<').skip(1) {
        let (tag, _) = piece.split_once('>').expect("a tag that does not end");
        if tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(open.pop(), Some(name), "closed out of order");
            continue;
        }
        count += 1;
        let name = tag.split([' ', '\n', '/']).next().unwrap();
        if !tag.ends_with('/') && !["meta", "img", "br"].contains(&name) {
            open.push(name);
        }
    }
    assert!(open.is_empty(), "left open: {open:?}");
    count
}

fn before(page: &str, first: &str, second: &str) {
    let at = |t: &str| page.find(t).unwrap_or_else(|| panic!("{t} is missing"));
    assert!(
        at(first) < at(second),
        "{first} does not come before {second}"
    );
}

#[test]
fn the_page_is_whole_and_needs_no_network() {
    let page = html(&bracket_report());
    assert!(page.starts_with("<!DOCTYPE html>"));
    assert!(check_tags(&page) > 300);
    // The only address is the name of the SVG format.
    let addresses = page.matches("://").count();
    assert_eq!(
        addresses,
        page.matches("http://www.w3.org/2000/svg").count()
    );
    assert_eq!(page.matches("src=").count(), 1);
    assert!(page.contains("src=\"data:image/png;base64,iVBORw0KGgo"));
    assert!(!page.contains("<script") && !page.contains("url("));
    assert!(page.contains("table-header-group") && page.contains("size: A4"));
}

#[test]
fn figures_and_tables_are_numbered_through_the_report() {
    let page = html(&bracket_report());
    for text in [
        "<b>Table 1.</b> Material values",
        "<b>Table 2.</b> Loads",
        "<b>Table 3.</b> Balance of forces",
        "<b>Table 4.</b> Stress at the nodes of the path",
        "<b>Figure 1.</b> Smallest angle",
        "<b>Figure 2.</b> Von Mises stress",
        "<b>Figure 3.</b> Stress along",
        "<b>Figure 4.</b> Bolt forces",
    ] {
        assert!(page.contains(text), "{text} is missing");
    }
    // Every entry of the contents leads somewhere.
    let links: Vec<&str> = page
        .split("href=\"#")
        .skip(1)
        .map(|t| t.split('"').next().unwrap())
        .collect();
    assert!(links.len() >= 11);
    for link in links {
        assert_eq!(page.matches(&format!("id=\"{link}\"")).count(), 1, "{link}");
    }
    assert!(page.contains("<th scope=\"col\" class=\"n\">Z [N]</th>"));
}

#[test]
fn the_same_input_gives_the_same_bytes() {
    let settings = Settings::default();
    let (a, b) = (bracket_report(), bracket_report());
    assert_eq!(html(&a), html(&b));
    assert_eq!(
        to_markdown(&a, &settings).unwrap(),
        to_markdown(&b, &settings).unwrap()
    );
    // A stored report comes back as it was, pictures too.
    let stored = serde_json::to_string(&a).unwrap();
    let back: Report = serde_json::from_str(&stored).unwrap();
    assert_eq!(back, a);
    let settings: Settings = serde_json::from_str("{\"digits\":3}").unwrap();
    assert_eq!((settings.digits, settings.contents), (3, true));
}

#[test]
fn empty_fields_are_left_out_and_not_filled() {
    let mut report = bracket_report();
    let page = html(&report);
    assert!(page.contains("<dt>Project</dt>"));
    assert!(!page.contains("<dt>Author</dt>") && !page.contains("<dt>Date</dt>"));
    report.info.author = Some("A. Engineer".into());
    report.info.date = Some(" ".into());
    let page = html(&report);
    assert!(page.contains("<dt>Author</dt><dd>A. Engineer</dd>"));
    assert!(!page.contains("<dt>Date</dt>"));
}

#[test]
fn sections_follow_the_usual_order_and_then_the_wishes_of_the_user() {
    let mut report = bracket_report();
    report.sections.reverse();
    let page = html(&report);
    before(&page, "id=\"section-summary\"", "id=\"section-geometry\"");
    before(&page, "id=\"section-reactions\"", "id=\"section-warnings\"");
    before(&page, "id=\"section-warnings\"", "id=\"section-appendix\"");

    let settings = Settings {
        order: vec!["results-static-1".into(), "unknown".into(), "mesh".into()],
        hidden: vec!["geometry".into()],
        contents: false,
        ..Settings::default()
    };
    let page = to_html(&report, &settings).unwrap();
    before(
        &page,
        "id=\"section-results-static-1\"",
        "id=\"section-mesh\"",
    );
    before(&page, "id=\"section-mesh\"", "id=\"section-summary\"");
    assert!(!page.contains("id=\"section-geometry\"") && !page.contains("<nav>"));
    assert!(page.contains("<dt>Sections left out</dt><dd>Geometry</dd>"));
}

#[test]
fn a_warning_outlives_its_section() {
    let report = bracket_report();
    let listed = "2 elements have an angle below 14°";
    let page = html(&report);
    assert_eq!(page.matches(listed).count(), 2);
    assert!(page.contains("<a href=\"#section-mesh\">Section 4, Mesh</a>"));
    assert!(page.contains("<dt>Warnings</dt><dd>1</dd>"));

    let mut settings = Settings {
        hidden: vec!["mesh".into()],
        ..Settings::default()
    };
    let page = to_html(&report, &settings).unwrap();
    assert_eq!(page.matches(listed).count(), 1);
    assert!(page.contains("Mesh (section left out)"));
    settings.hidden.push("warnings".into());
    let page = to_html(&report, &settings).unwrap();
    assert_eq!(page.matches(listed).count(), 0);
    assert!(page.contains("<dt>Warnings</dt><dd>1</dd>"));
}

#[test]
fn the_worst_warning_comes_first_and_none_is_listed_twice() {
    let warn = |level, text: &str| Note::new(level, text);
    let report = Report::new("Warnings")
        .with(
            Section::new(SectionKind::Mesh)
                .with(warn(Level::Note, "remark"))
                .with(warn(Level::Warning, "doubtful")),
        )
        .with(Section::new(SectionKind::Results).with(warn(Level::Critical, "wrong")))
        .with(Section::new(SectionKind::Warnings).with(warn(Level::Warning, "general")));
    let page = html(&report);
    let list = &page[page.find("id=\"section-warnings\"").unwrap()..];
    before(list, "wrong", "doubtful");
    before(list, "doubtful", "general");
    assert!(!list.contains("remark"));
    assert_eq!(page.matches("general").count(), 1);
    assert!(page.contains("<dt>Warnings</dt><dd>3</dd>"));
}

/// A report with `text` at every place that takes one.
fn report_of(text: &str) -> Report {
    let t = || text.to_string();
    let axis = || Axis::new(t(), Quantity::Other(t()));
    let scale = || ColourScale {
        label: t(),
        quantity: Quantity::Other(t()),
        min: 0.0,
        max: 1.0,
        colours: vec![[0; 3], [255; 3]],
        bands: None,
        labels: Vec::new(),
    };
    let mut picture = Picture::new(t(), png(2, 2, |_, _| [9; 3])).with_scale(scale());
    picture.description = t();
    let mut report = Report::new(t());
    report.info.subtitle = Some(t());
    report.info.project = Some(t());
    report.info.author = Some(t());
    report.info.date = Some(t());
    report.info.more = vec![(t(), t())];
    let number = || Value::Computed(1.0, Quantity::Other(t()));
    report.push(
        Section::named(SectionKind::Other, "a", t())
            .with(Block::Heading(t()))
            .with(Block::Text(t()))
            .with(Block::List(vec![t()]))
            .with(vec![KeyValue::new(t(), t()).note(t())])
            .with(
                Table::new(t())
                    .column(Column::text(t()))
                    .column(Column::new(t(), Quantity::Other(t())))
                    .row(vec![t().into(), number()]),
            )
            .with(
                LineChart::new(t(), axis(), axis())
                    .series(t(), vec![[0.0, 1.0]])
                    .series(t(), vec![[0.0, 2.0]])
                    .reference(t(), 1.0),
            )
            .with(
                BarChart::new(t(), t(), vec![t()], axis())
                    .series(t(), vec![Some(1.0)])
                    .reference(t(), 1.0),
            )
            .with(picture)
            .with(scale())
            .with(Note::new(Level::Warning, t())),
    );
    report
}

#[test]
fn no_text_from_outside_becomes_markup() {
    let hostile = "</p><b onclick=\"x\">'&\u{1}|";
    let page = html(&report_of(hostile));
    // The same tags as with a harmless text of the same length.
    let harmless = html(&report_of(&"a".repeat(hostile.chars().count())));
    assert_eq!(check_tags(&page), check_tags(&harmless));
    assert!(!page.contains("onclick=\"") && !page.contains('\u{1}'));
    assert!(page.contains("&lt;/p&gt;&lt;b onclick=&quot;x&quot;&gt;&#39;&amp;|"));
}

#[test]
fn markdown_has_the_same_content_and_escapes_it() {
    let settings = Settings::default();
    let example = to_markdown(&bracket_report(), &settings).unwrap();
    for text in [
        "# Mounting bracket, static strength",
        "## 4 Mesh",
        "### 6.1 Stress",
        "**Table 3.** Balance of forces",
        "| Clamp.1 | 0 | 1.200×10⁻⁹ | 1500 |",
        "| **Loads and reactions** | **0** | **1.200×10⁻⁹** | **−3.100×10⁻⁹** |",
        "![Bolt forces](figures/figure-4.svg)",
        "> **Warning:** 2 elements have",
    ] {
        assert!(
            example.text.contains(text),
            "{text} is missing in\n{}",
            example.text
        );
    }
    let names: Vec<&str> = example.files.iter().map(|f| f.name.as_str()).collect();
    assert!(names.contains(&"figures/figure-2.png"));
    assert!(names.contains(&"figures/figure-2-scale.svg"));

    let text = to_markdown(&report_of("[a](b) | <i>\n# c"), &settings)
        .unwrap()
        .text;
    assert!(text.contains("\\[a\\](b) \\| \\<i\\> \\# c"));
    assert!(!text.contains("\n# c") && !text.contains("<i>"));
}

#[test]
fn tables_and_charts_are_written_as_csv() {
    let files = to_csv(&bracket_report(), &Settings::default()).unwrap();
    let text = |name: &str| {
        let file = files.iter().find(|f| f.name == name);
        String::from_utf8(file.unwrap_or_else(|| panic!("no {name}")).bytes.clone()).unwrap()
    };
    assert_eq!(files.len(), 7);
    assert_eq!(
        text("table-2.csv"),
        "Name,On,X [N],Y [N],Z [N]\r\nForce.1,\"Arm, upper face\",0,0,-1500\r\n"
    );
    assert!(text("table-1.csv").contains("Tensile strength,,Not given\r\n"));
    assert!(text("figure-1.csv").contains("7–14°,2\r\n"));
    assert!(text("figure-4.csv").contains("Lower,-640,\r\n"));

    let formula = to_csv(&report_of("=1+\"1\""), &Settings::default()).unwrap();
    let table = String::from_utf8(formula[0].bytes.clone()).unwrap();
    assert!(table
        .lines()
        .nth(1)
        .unwrap()
        .starts_with("\"'=1+\"\"1\"\"\","));
}

#[test]
fn the_whole_report_is_in_one_unit_system() {
    let settings = Settings {
        system: UnitSystem::UsInch,
        digits: 3,
        ..Settings::default()
    };
    let page = to_html(&bracket_report(), &settings).unwrap();
    for unit in [" [N]", "MPa", "\u{a0}mm", "[mm]"] {
        assert!(!page.contains(unit), "{unit} is still there");
    }
    // 121.7 MPa is 17651 psi, 1500 N is 337.213 lbf.
    assert!(page.contains("17\u{202f}700\u{a0}psi"));
    assert!(page.contains("<td class=\"n\">−337.213</td>"));
}

fn refusal(block: impl Into<Block>) -> Problem {
    let report = Report::new("r").with(Section::new(SectionKind::Results).with(block));
    match to_html(&report, &Settings::default()) {
        Err(error @ ReportError::Block { .. }) => {
            assert!(error.to_string().starts_with("section \"Results\": "));
            let ReportError::Block { problem, .. } = error else {
                unreachable!()
            };
            problem
        }
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
fn doubtful_blocks_are_refused_by_name() {
    let axis = || Axis::new("y", Quantity::Stress);
    let item = || "c".to_string();
    let table = || Table::new("c").column(Column::new("S", Quantity::Stress));

    let nan = Value::Computed(f64::NAN, Quantity::Stress);
    assert_eq!(
        refusal(table().row(vec![nan])),
        Problem::BadNumber { item: item() }
    );
    let force = Value::Computed(1.0, Quantity::Force);
    let wrong = Problem::WrongQuantity {
        item: item(),
        row: 1,
        column: "S".into(),
    };
    assert_eq!(refusal(table().row(vec![force])), wrong);
    let short = Problem::RowLength {
        item: item(),
        row: 1,
        cells: 0,
        columns: 1,
    };
    assert_eq!(refusal(table().row(vec![])), short);

    let mut chart = LineChart::new("c", axis(), axis());
    assert_eq!(refusal(chart.clone()), Problem::NoData { item: item() });
    for _ in 0..9 {
        chart = chart.series("s", vec![[1.0, 1.0]]);
    }
    let many = Problem::TooManySeries {
        item: item(),
        count: 9,
        most: 8,
    };
    assert_eq!(refusal(chart), many);
    let log = LineChart::new("c", axis(), axis().log()).series("s", vec![[0.0, 0.0]]);
    assert_eq!(refusal(log), Problem::LogNotPositive { item: item() });
    // 200 K are -73 °C, which a logarithmic axis cannot show.
    let cold = LineChart::new("c", axis(), Axis::new("T", Quantity::Temperature).log());
    let cold = cold.series("s", vec![[1.0, 200.0]]);
    assert_eq!(refusal(cold), Problem::LogNotPositive { item: item() });
    let bars = BarChart::new("c", "k", vec!["a".into()], axis()).series("s", vec![]);
    let count = Problem::BarCount {
        item: item(),
        series: "s".into(),
        values: 0,
        categories: 1,
    };
    assert_eq!(refusal(bars), count);
    let svg = Picture::new("c", b"<svg/>".to_vec());
    assert_eq!(refusal(svg), Problem::NotAPicture { item: item() });
}

#[test]
fn settings_and_ids_are_checked() {
    let digits = Settings {
        digits: 1,
        ..Settings::default()
    };
    assert_eq!(
        to_html(&bracket_report(), &digits),
        Err(ReportError::Digits { given: 1 })
    );
    let twice = Report::new("r")
        .with(Section::named(SectionKind::Results, "Static 1", "a"))
        .with(Section::named(SectionKind::Results, "static-1", "b"));
    assert_eq!(
        to_html(&twice, &Settings::default()),
        Err(ReportError::SectionId {
            id: "static-1".into()
        })
    );
    let empty = Report::new("").with(Section::new(SectionKind::Connections));
    let page = html(&empty);
    assert!(page.contains("<h1>Analysis report</h1>"));
    assert!(page.contains("<p>Nothing to report.</p>"));
}
