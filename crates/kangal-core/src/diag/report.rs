// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bug report bundle (Help > Save Bug Report..., MCP
//! `save_bug_report`; docs/design/diagnostics.md): one zip that lets a
//! developer see and replay what happened.
//!
//! | Member | What |
//! |---|---|
//! | `README.txt` | what the bundle holds and that nothing else is in it |
//! | `<name>.kpart` | the part as it is now (unsaved changes included) |
//! | `session.kjournal` | the journal of this document: replays the session |
//! | `openkangal.log` | the end of the log (file, or this run's lines) |
//! | `report.json` | program, version, commit, system, graphics adapter, log filter, the last update's timings, the failed features with their messages, the last open's timing |
//!
//! Nothing personal: no user or machine name, no paths, no other files.
//! The part and the journal hold what the user drew and the names they gave.

use crate::session::Session;
use serde_json::json;

/// The extension of a bug report.
pub const EXTENSION: &str = "zip";

/// How much of the log's end a report carries.
const LOG_BYTES: usize = 256 * 1024;

/// The version of `report.json`.
pub const REPORT_VERSION: u32 = 1;

/// What stands in the archive's `README.txt`.
fn readme() -> String {
    let program = crate::name::SHOWN;
    let part = format!("*.{}", crate::name::ending::PART);
    let journal = format!("session.{}", crate::journal::EXTENSION);
    let log = crate::name::LOG_FILE;
    // A raw string: a line continuation would eat the indentation.
    format!(
        r"{program} bug report

This archive was written by Help > Save Bug Report... (or the MCP tool
save_bug_report). It holds:

  {part:<18}  the part as it was when the report was saved
  {journal:<18}  the steps of the session on this part (Tools > Run Macro)
  {log:<18}  the end of the program's log
  report.json         program version, commit, operating system, graphics
                      adapter, the last update's timings and the failed
                      features with their messages

Nothing else: no user name, no machine name, no paths of your files and
no other documents. The part and the journal contain what you modelled and
the names you gave. Look at them before you share the archive.
"
    )
}

impl Session {
    /// `report.json`: what the program is and how the last update went.
    pub(crate) fn report_json(&self) -> serde_json::Value {
        let doc = &self.cx.doc;
        let build = &self.cx.build;
        let mut environment = serde_json::Map::new();
        for (k, v) in super::info() {
            environment.insert(k, json!(v));
        }
        json!({
            crate::name::key::BUG_REPORT: REPORT_VERSION,
            "created": crate::platform::now_utc(),
            "program": {
                "name": crate::version::display_name(),
                "version": crate::version::NUMBER,
                "file_format": crate::version::file_format(),
                "front_end": crate::version::front_end(),
                "system": crate::version::system(),
            },
            "environment": environment,
            "log_filter": super::logger::filter(),
            "recent_actions": super::trail(),
            "document": {
                "name": doc.state.name,
                "features": doc.state.features.len(),
                "modified": doc.is_modified(),
                "active_command": self.active_id(),
                "workbench": format!("{:?}", self.cx.workbench),
            },
            "update": {
                "last": super::timings_json(doc, &build.timings, usize::MAX),
                "feature_runs": self.update_runs(),
                "updates": self.update_count(),
            },
            "file_open": self.open_timing().map(|t| super::open_json(&t)),
            "failed_features": super::failures(doc, build).iter().map(|r| r.json()).collect::<Vec<_>>(),
        })
    }

    /// The bug report of this session as `(member name, bytes)`, in the
    /// order of the table above.
    pub fn bug_report_files(&self) -> Vec<(String, Vec<u8>)> {
        let doc = &self.cx.doc;
        let report = self.report_json();
        let name = match doc.state.name.trim() {
            "" => "part".to_owned(),
            n => n
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || "-_. ".contains(c) {
                        c
                    } else {
                        '_'
                    }
                })
                .collect(),
        };
        vec![
            ("README.txt".to_owned(), readme().into_bytes()),
            (
                format!("{name}.{}", crate::format::EXTENSION),
                self.document_text().into_bytes(),
            ),
            (
                format!("session.{}", crate::journal::EXTENSION),
                self.journal().text().into_bytes(),
            ),
            (
                crate::name::LOG_FILE.to_owned(),
                super::logger::tail(LOG_BYTES).into_bytes(),
            ),
            (
                "report.json".to_owned(),
                serde_json::to_string_pretty(&report)
                    .unwrap_or_default()
                    .into_bytes(),
            ),
        ]
    }

    /// The bug report as one zip archive.
    pub fn bug_report(&self) -> Vec<u8> {
        super::zip::write(&self.bug_report_files(), crate::platform::now_secs())
    }

    /// The Save Bug Report command: the archive for the front end to store
    /// (a file dialog, a download, or the path an agent named). It leaves
    /// the running command and its dialog as they are.
    pub(crate) fn bug_report_request(&mut self) {
        let name = format!("{}-bug-report", self.cx.doc.state.name);
        log::info!(target: "kangal_core::diag", "made a bug report of {}", self.cx.doc.state.name);
        let bytes = self.bug_report();
        self.cx.file_request = Some(crate::command::FileRequest::Export {
            name,
            extension: EXTENSION,
            bytes,
        });
    }
}
