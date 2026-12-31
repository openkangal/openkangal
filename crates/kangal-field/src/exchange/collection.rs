// SPDX-License-Identifier: AGPL-3.0-or-later
//! One grid file per step and the collection file (`.pvd`) that lists them
//! with their times. See docs/design/field-exchange.md.

use std::fmt::Write;

use super::xml::{escape, Event, Scanner};
use super::{check_name, malformed, ExchangeError};
use super::{write_vtu, NamedField, VtuOptions};
use crate::{FieldSeries, Mesh, StepKind};

/// One line of a collection.
#[derive(Clone, Debug, PartialEq)]
pub struct CollectionEntry {
    /// What the viewer shows as time.
    pub time: f64,
    /// File name, relative to the collection.
    pub file: String,
}

pub fn write_collection(entries: &[CollectionEntry]) -> String {
    let mut out = String::from(concat!(
        "<?xml version=\"1.0\"?>\n",
        "<VTKFile type=\"Collection\" version=\"0.1\" byte_order=\"LittleEndian\">\n",
        "<Collection>\n"
    ));
    for e in entries {
        let _ = writeln!(
            out,
            "<DataSet timestep=\"{}\" group=\"\" part=\"0\" file=\"{}\"/>",
            e.time,
            escape(&e.file)
        );
    }
    out.push_str("</Collection>\n</VTKFile>\n");
    out
}

pub fn read_collection(data: &[u8]) -> Result<Vec<CollectionEntry>, ExchangeError> {
    let mut scanner = Scanner::new(data);
    let mut entries = Vec::new();
    let mut first = true;
    let mut ended = false;
    while let Some(event) = scanner.next()? {
        match event {
            Event::Start(tag) => {
                if first && (tag.name != "VTKFile" || tag.get("type") != Some("Collection")) {
                    return Err(malformed("it is not a VTK collection"));
                }
                first = false;
                if tag.name == "DataSet" {
                    entries.push(CollectionEntry {
                        time: tag.number("timestep")?,
                        file: tag.need("file")?.to_string(),
                    });
                }
            }
            Event::End(name) => ended = name == "VTKFile",
            Event::Text(_) => {}
        }
    }
    if !ended {
        return Err(malformed("it ends too early"));
    }
    Ok(entries)
}

/// Write the mesh with one or more series of the same steps: the files
/// `<stem>_0001.vtu`, `<stem>_0002.vtu`, ... and `<stem>.pvd`, each handed to
/// `sink` as name and content, one at a time.
///
/// The collection gives the step value as time for time and load steps, and
/// the number of the step for modes and cases, because two modes may have the
/// same frequency. The value itself is in each grid file.
pub fn write_series(
    mesh: &Mesh,
    series: &[&FieldSeries],
    stem: &str,
    options: &VtuOptions,
    mut sink: impl FnMut(&str, &[u8]) -> Result<(), String>,
) -> Result<(), ExchangeError> {
    check_name(stem)?;
    if stem.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        return Err(ExchangeError::BadName(stem.to_string()));
    }
    let Some(first) = series.first() else {
        return Err(ExchangeError::DifferentSteps);
    };
    if series
        .iter()
        .any(|s| s.step_kind() != first.step_kind() || s.steps() != first.steps())
    {
        return Err(ExchangeError::DifferentSteps);
    }
    let mut entries = Vec::with_capacity(first.len());
    for (i, step) in first.steps().iter().enumerate() {
        let values: Vec<_> = series.iter().map(|s| s.values(i)).collect();
        let fields: Vec<NamedField> = series
            .iter()
            .zip(&values)
            .map(|(s, v)| NamedField {
                name: &s.info().name,
                unit: &s.info().unit,
                location: s.info().location,
                kind: s.info().kind,
                values: v,
            })
            .collect();
        let file = format!("{stem}_{:04}.vtu", i + 1);
        let bytes = write_vtu(mesh, &fields, Some(step.value), options)?;
        sink(&file, &bytes).map_err(ExchangeError::Sink)?;
        entries.push(CollectionEntry {
            time: match first.step_kind() {
                StepKind::Time | StepKind::LoadStep => step.value,
                StepKind::Mode | StepKind::Case => (i + 1) as f64,
            },
            file,
        });
    }
    sink(
        &format!("{stem}.pvd"),
        write_collection(&entries).as_bytes(),
    )
    .map_err(ExchangeError::Sink)
}
