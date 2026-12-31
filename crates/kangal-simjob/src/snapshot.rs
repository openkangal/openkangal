// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a job stands, as the front end shows it.
//! See `docs/design/simulation-jobs.md`.

use std::collections::VecDeque;

/// How many log lines are kept; older ones are dropped.
pub(crate) const LOG_LINES: usize = 200;
/// The longest log line kept, in bytes.
pub(crate) const LINE_BYTES: usize = 2000;

/// A named part of a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    /// A text key or a plain name, as the job gives it.
    pub name: String,
    /// Its place, from 0.
    pub index: u32,
    /// How many stages the job has.
    pub count: u32,
}

/// Whether a job waits, runs or is over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Queued,
    Running,
    Finished,
}

/// Where a job stands now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub phase: Phase,
    /// The stage it works on; none before the first.
    pub stage: Option<Stage>,
    /// The part of the stage that is done, 0 to 1; none while the job cannot
    /// say.
    pub fraction: Option<f64>,
    /// The number of the process it is or was computed in, to find it among
    /// those of the computer; none in place.
    pub process: Option<u32>,
    /// The last lines of the log, oldest first.
    pub log: Vec<String>,
}

/// One thing a job reports.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Note {
    Stage(Stage),
    Fraction(f64),
    Log(String),
}

/// The last lines of a log.
#[derive(Debug, Default)]
pub(crate) struct LogTail(VecDeque<String>);

impl LogTail {
    pub fn push(&mut self, line: String) {
        if self.0.len() == LOG_LINES {
            self.0.pop_front();
        }
        self.0.push_back(line);
    }

    pub fn lines(&self) -> Vec<String> {
        self.0.iter().cloned().collect()
    }
}

/// `text` cut to at most `bytes`, at a character boundary.
pub(crate) fn shorten(text: &str, bytes: usize) -> &str {
    if text.len() <= bytes {
        return text;
    }
    let mut end = bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_keeps_the_last_lines() {
        let mut log = LogTail::default();
        for i in 0..LOG_LINES + 5 {
            log.push(i.to_string());
        }
        let lines = log.lines();
        assert_eq!(lines.len(), LOG_LINES);
        assert_eq!(lines[0], "5");
        assert_eq!(lines[LOG_LINES - 1], (LOG_LINES + 4).to_string());
    }

    #[test]
    fn a_long_line_is_cut_between_characters() {
        assert_eq!(shorten("aşk", 2), "a");
        assert_eq!(shorten("aşk", 3), "aş");
        assert_eq!(shorten("aşk", 9), "aşk");
    }
}
