// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the end of a worker without an answer means, from its exit code or
//! signal and the last lines it wrote. See `docs/design/simulation-jobs.md`.

use std::process::ExitStatus;

use crate::error::{ErrorKind, Fault};

/// How a process ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ending {
    pub code: Option<i32>,
    pub signal: Option<i32>,
}

impl From<ExitStatus> for Ending {
    fn from(status: ExitStatus) -> Ending {
        #[cfg(unix)]
        let signal = std::os::unix::process::ExitStatusExt::signal(&status);
        #[cfg(not(unix))]
        let signal = None;
        Ending {
            code: status.code(),
            signal,
        }
    }
}

/// The fault of a worker that ended without an answer. `log` are the last
/// lines it wrote.
pub fn fault(ending: Option<Ending>, log: &[String]) -> Fault {
    let wrote = |text: &str| log.iter().rev().find(|l| l.contains(text));
    // What the standard library writes before it aborts.
    if let Some(line) = wrote("memory allocation of") {
        return Fault::new(ErrorKind::OutOfMemory, line.clone());
    }
    if let Some(line) = wrote("has overflowed its stack") {
        return Fault::new(ErrorKind::Crashed, line.trim());
    }
    let Some(ending) = ending else {
        return Fault::new(
            ErrorKind::Crashed,
            "the process closed its output without a result",
        );
    };
    if let Some(signal) = ending.signal {
        return match signal {
            // Nobody here sent it: Linux ends the largest process so when
            // memory runs out.
            9 => Fault::new(
                ErrorKind::OutOfMemory,
                "the system ended the process, most often for lack of memory",
            ),
            _ => Fault::new(ErrorKind::Crashed, format!("signal {signal}")),
        };
    }
    let code = ending.code.unwrap_or_default();
    // The codes of Windows are status values; elsewhere they are 0 to 255.
    match code as u32 {
        0 => Fault::new(
            ErrorKind::Crashed,
            "the process ended without giving a result",
        ),
        0xC000_0017 | 0xC000_012D => {
            Fault::new(ErrorKind::OutOfMemory, format!("status {code:#010x}"))
        }
        0xC000_00FD => Fault::new(ErrorKind::Crashed, "stack overflow"),
        0xC000_0005 => Fault::new(ErrorKind::Crashed, "access violation"),
        c if c > 0xFFFF => Fault::new(ErrorKind::Crashed, format!("status {code:#010x}")),
        _ => Fault::new(ErrorKind::Crashed, format!("exit code {code}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(code: Option<i32>, signal: Option<i32>, log: &[&str]) -> ErrorKind {
        let log: Vec<String> = log.iter().map(|l| (*l).to_owned()).collect();
        fault(Some(Ending { code, signal }), &log).kind
    }

    #[test]
    fn a_lack_of_memory_is_told_from_a_crash() {
        let line = "memory allocation of 800000000 bytes failed";
        // Abort: a signal on Linux, a status on Windows.
        assert_eq!(kind(None, Some(6), &[line]), ErrorKind::OutOfMemory);
        assert_eq!(
            kind(Some(0xC000_0409_u32 as i32), None, &["a", line, "b"]),
            ErrorKind::OutOfMemory
        );
        assert_eq!(kind(None, Some(9), &[]), ErrorKind::OutOfMemory);
        assert_eq!(
            kind(Some(0xC000_012D_u32 as i32), None, &[]),
            ErrorKind::OutOfMemory
        );
        assert_eq!(kind(None, Some(11), &[]), ErrorKind::Crashed);
        assert_eq!(kind(None, Some(6), &["other"]), ErrorKind::Crashed);
    }

    #[test]
    fn the_reason_names_the_code() {
        let of = |code| {
            let ending = Ending {
                code: Some(code),
                signal: None,
            };
            fault(Some(ending), &[]).detail
        };
        assert_eq!(of(3), "exit code 3");
        assert_eq!(of(0xC000_0005_u32 as i32), "access violation");
        assert_eq!(of(0xC000_0409_u32 as i32), "status 0xc0000409");
        assert!(of(0).contains("without giving a result"));
        assert!(fault(None, &[]).detail.contains("closed its output"));
    }
}
