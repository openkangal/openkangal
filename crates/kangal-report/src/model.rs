// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a report is made of: information on the title, settings, sections and their blocks.
//! Design note: docs/design/analysis-report.md.

use serde::{Deserialize, Serialize};

use crate::chart::{BarChart, ColourScale, LineChart};
use crate::picture::Picture;
use crate::text;
use crate::units::{Quantity, UnitSystem};
use crate::value::Value;

/// The head of the report. An empty field is left out; the writer never fills one by itself, not
/// even the date.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportInfo {
    pub title: String,
    pub subtitle: Option<String>,
    pub project: Option<String>,
    pub author: Option<String>,
    pub date: Option<String>,
    /// More rows for the head: name and text.
    pub more: Vec<(String, String)>,
}

/// How a report is written. Belongs to the user, while the sections belong to the analysis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub system: UnitSystem,
    /// Significant digits of computed numbers, 2 to 9.
    pub digits: usize,
    /// Sections that come first, by id or by the key of their kind. The others follow in the usual
    /// order of kinds. A name that fits no section is ignored.
    pub order: Vec<String>,
    /// Sections left out, by id or by the key of their kind. Their warnings stay.
    pub hidden: Vec<String>,
    pub contents: bool,
    /// Starts every section on a new page when printed.
    pub section_pages: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            system: UnitSystem::Metric,
            digits: 4,
            order: Vec::new(),
            hidden: Vec::new(),
            contents: true,
            section_pages: false,
        }
    }
}

/// What a section is about. The kinds are in their usual order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SectionKind {
    Summary,
    Geometry,
    Materials,
    Mesh,
    Connections,
    Conditions,
    Results,
    Reactions,
    /// Anything a kind of study adds of its own.
    Other,
    Warnings,
    Appendix,
}

impl SectionKind {
    pub const ALL: [SectionKind; 11] = [
        SectionKind::Summary,
        SectionKind::Geometry,
        SectionKind::Materials,
        SectionKind::Mesh,
        SectionKind::Connections,
        SectionKind::Conditions,
        SectionKind::Results,
        SectionKind::Reactions,
        SectionKind::Other,
        SectionKind::Warnings,
        SectionKind::Appendix,
    ];

    /// The name used in [`Settings::order`] and [`Settings::hidden`].
    pub fn key(self) -> &'static str {
        match self {
            SectionKind::Summary => "summary",
            SectionKind::Geometry => "geometry",
            SectionKind::Materials => "materials",
            SectionKind::Mesh => "mesh",
            SectionKind::Connections => "connections",
            SectionKind::Conditions => "conditions",
            SectionKind::Results => "results",
            SectionKind::Reactions => "reactions",
            SectionKind::Other => "other",
            SectionKind::Warnings => "warnings",
            SectionKind::Appendix => "appendix",
        }
    }
}

/// One numbered part of the report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    /// Permanent and unique in the report; also the link target.
    pub id: String,
    pub kind: SectionKind,
    pub title: String,
    pub blocks: Vec<Block>,
}

impl Section {
    /// The only section of its kind, with the usual title.
    pub fn new(kind: SectionKind) -> Section {
        Section::named(kind, kind.key(), text::section_title(kind))
    }

    /// One of several of its kind, for example the results of each study.
    pub fn named(kind: SectionKind, id: impl Into<String>, title: impl Into<String>) -> Section {
        Section {
            id: id.into(),
            kind,
            title: title.into(),
            blocks: Vec::new(),
        }
    }

    pub fn push(&mut self, block: impl Into<Block>) {
        self.blocks.push(block.into());
    }

    /// Adds a block and gives the section back.
    pub fn with(mut self, block: impl Into<Block>) -> Section {
        self.push(block);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Block {
    /// A numbered heading inside the section.
    Heading(String),
    /// Paragraphs, parted by empty lines.
    Text(String),
    List(Vec<String>),
    KeyValues(Vec<KeyValue>),
    Table(Table),
    LineChart(LineChart),
    BarChart(BarChart),
    Picture(Picture),
    ColourScale(ColourScale),
    Note(Note),
}

macro_rules! block_from {
    ($($name:ident),*) => {
        $(impl From<$name> for Block {
            fn from(block: $name) -> Block {
                Block::$name(block)
            }
        })*
    };
}
block_from!(Table, LineChart, BarChart, Picture, ColourScale, Note);

impl From<Vec<KeyValue>> for Block {
    fn from(rows: Vec<KeyValue>) -> Block {
        Block::KeyValues(rows)
    }
}

/// A name with its value, and where the value comes from or what it means.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyValue {
    pub name: String,
    pub value: Value,
    #[serde(default)]
    pub note: String,
}

impl KeyValue {
    pub fn new(name: impl Into<String>, value: impl Into<Value>) -> KeyValue {
        KeyValue {
            name: name.into(),
            value: value.into(),
            note: String::new(),
        }
    }

    pub fn note(mut self, note: impl Into<String>) -> KeyValue {
        self.note = note.into();
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    /// The quantity of every number in the column; its unit stands in the head. Without one each
    /// cell shows its own unit.
    #[serde(default)]
    pub quantity: Option<Quantity>,
}

impl Column {
    pub fn new(name: impl Into<String>, quantity: Quantity) -> Column {
        Column {
            name: name.into(),
            quantity: Some(quantity),
        }
    }

    pub fn text(name: impl Into<String>) -> Column {
        Column {
            name: name.into(),
            quantity: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub caption: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Value>>,
    /// Sums and differences under the rows, set apart from them.
    #[serde(default)]
    pub totals: Vec<Vec<Value>>,
}

impl Table {
    pub fn new(caption: impl Into<String>) -> Table {
        Table {
            caption: caption.into(),
            columns: Vec::new(),
            rows: Vec::new(),
            totals: Vec::new(),
        }
    }

    pub fn column(mut self, column: Column) -> Table {
        self.columns.push(column);
        self
    }

    pub fn row(mut self, cells: Vec<Value>) -> Table {
        self.rows.push(cells);
        self
    }

    pub fn total(mut self, cells: Vec<Value>) -> Table {
        self.totals.push(cells);
        self
    }

    /// Numbers stand on the right of their column.
    pub(crate) fn is_numeric(&self, column: usize) -> bool {
        let all = self.rows.iter().chain(&self.totals);
        let cells: Vec<&Value> = all.filter_map(|r| r.get(column)).collect();
        self.columns[column].quantity.is_some()
            || (cells.iter().any(|v| v.is_number())
                && cells.iter().all(|v| v.is_number() || **v == Value::Missing))
    }
}

/// How much a remark matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    /// Helps to read the report.
    Note,
    /// The results may mislead; listed again under Warnings.
    Warning,
    /// The results must not be used as they are; listed again under Warnings.
    Critical,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub level: Level,
    pub text: String,
}

impl Note {
    pub fn new(level: Level, text: impl Into<String>) -> Note {
        Note {
            level,
            text: text.into(),
        }
    }
}

/// The whole content, independent of how it is written.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub info: ReportInfo,
    pub sections: Vec<Section>,
}

impl Report {
    pub fn new(title: impl Into<String>) -> Report {
        Report {
            info: ReportInfo {
                title: title.into(),
                ..ReportInfo::default()
            },
            sections: Vec::new(),
        }
    }

    pub fn push(&mut self, section: Section) {
        self.sections.push(section);
    }

    pub fn with(mut self, section: Section) -> Report {
        self.push(section);
        self
    }
}
