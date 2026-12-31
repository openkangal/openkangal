// SPDX-License-Identifier: AGPL-3.0-or-later
//! A worker that was started, in a closed room or not: its process and the
//! ends of its pipes that are ours.

use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};

use super::ending::Ending;

pub struct Started {
    pub process: Process,
    pub input: Box<dyn Write + Send>,
    pub output: Box<dyn Read + Send>,
    pub errors: Box<dyn Read + Send>,
}

pub enum Process {
    Usual(Child),
    /// The standard library cannot start one in a room.
    #[cfg(windows)]
    Walled(super::room::Walled),
}

impl Started {
    /// Starts `command` with pipes, behind the window and the user's other
    /// programs.
    pub fn by(mut command: Command) -> io::Result<Started> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
            command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        }
        let mut child = command.spawn()?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let mut process = Process::Usual(child);
        let (Some(input), Some(output), Some(errors)) = pipes else {
            process.end();
            return Err(io::Error::other("the process has no pipes"));
        };
        Ok(Started {
            process,
            input: Box::new(input),
            output: Box::new(output),
            errors: Box::new(errors),
        })
    }
}

impl Process {
    pub fn id(&self) -> u32 {
        match self {
            Process::Usual(child) => child.id(),
            #[cfg(windows)]
            Process::Walled(own) => own.id(),
        }
    }

    /// How it ended; `None`: it runs, or the system does not say.
    pub fn ended(&mut self) -> Option<Ending> {
        match self {
            Process::Usual(child) => child.try_wait().ok().flatten().map(Ending::from),
            #[cfg(windows)]
            Process::Walled(own) => own.ended(),
        }
    }

    /// Ends this very process, through its own handle, and waits for that.
    pub fn end(&mut self) {
        if self.ended().is_some() {
            return;
        }
        match self {
            Process::Usual(child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            #[cfg(windows)]
            Process::Walled(own) => own.end(),
        }
    }
}
