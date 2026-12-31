// SPDX-License-Identifier: AGPL-3.0-or-later
//! The generator as a running program: started, listened to, stopped.

use super::answer::LONGEST;
use super::{send, Answer};
use kangal_core::plugin_script::ScriptCall;
use kangal_core::workspace::Workspace;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long one look at the program may wait: a window stays alive.
const LOOK: Duration = Duration::from_millis(15);
/// What a program that was told to stop has left to end by itself.
const GRACE: Duration = Duration::from_millis(1500);
/// The longest line, and how much of its complaints is kept.
const LINE: u64 = 64 << 20;
const COMPLAINT: usize = 2000;

pub(crate) enum Poll {
    Waiting,
    Done(Answer),
    Failed(String),
}

pub(crate) struct Outside {
    /// There until it is dropped.
    child: Option<Child>,
    input: Option<ChildStdin>,
    lines: Receiver<Result<String, String>>,
    complaint: Arc<Mutex<String>>,
    folder: Option<Folder>,
    /// The share done (0 to 1), and what it is at.
    share: Option<f64>,
    at: String,
}

/// A folder of its own for one run, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Result<Folder, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("openkangal-generator-{}-{n}", std::process::id());
        let path = std::env::temp_dir().join(name);
        // Not one that is there already: it would be another's.
        std::fs::create_dir(&path).map_err(|e| format!("no folder for its files: {e}"))?;
        Ok(Folder(path))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The programs a name stands for: Python has two.
fn candidates(program: &str, folder: &Path) -> Vec<PathBuf> {
    let own = folder.join(program);
    if own.is_file() {
        return vec![own];
    }
    match program {
        "python" => vec!["python".into(), "python3".into()],
        name => vec![name.into()],
    }
}

fn spawn(program: &Path, arguments: &[String], folder: &Path) -> std::io::Result<Child> {
    let mut command = Command::new(program);
    command
        .args(arguments)
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No black window beside the program's own.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn()
}

/// The words that start this program without a window.
fn agent() -> Option<[String; 2]> {
    let path = std::env::current_exe().ok()?;
    Some([path.display().to_string(), "--mcp".into()])
}

impl Outside {
    /// Starts the program of `call` and gives it the values and geometry.
    pub fn start(ws: &Workspace, call: &ScriptCall) -> Result<Outside, String> {
        let program = call.program.as_ref().ok_or("there is no program")?;
        let (first, arguments) = program.line.split_first().ok_or("there is no program")?;
        let folder = Folder::new()?;
        let shown = folder.0.display().to_string();
        let (message, files) = send::message(ws, call, &shown, agent());
        for (name, bytes) in files {
            let path = folder.0.join(&name);
            std::fs::write(path, bytes).map_err(|e| format!("{name}: {e}"))?;
        }
        let place = Path::new(&program.folder);
        let mut child = Err(format!("{first} is not on this computer"));
        for candidate in candidates(first, place) {
            match spawn(&candidate, arguments, place) {
                Ok(c) => {
                    child = Ok(c);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => child = Err(format!("{first} does not start: {e}")),
            }
        }
        let mut child = child?;
        let lines = listen(child.stdout.take());
        let complaint = Arc::new(Mutex::new(String::new()));
        keep_complaint(child.stderr.take(), complaint.clone());
        let mut input = child.stdin.take();
        if let Some(to) = &mut input {
            // A program that has ended already says why in its output.
            let _ = writeln!(to, "{message}").and_then(|()| to.flush());
        }
        Ok(Outside {
            child: Some(child),
            input,
            lines,
            complaint,
            folder: Some(folder),
            share: None,
            at: String::new(),
        })
    }

    /// Tells whoever waits for a long operation how far it is.
    pub fn tell(&self, name: &str) {
        let progress = kangal_core::progress::current();
        if let Some((share, p)) = self.share.zip(progress) {
            // `step` counts the one in work, from 0.
            let done = ((100.0 * share) as usize).saturating_sub(1);
            p.step("progress_generate", name, done, 100);
        }
    }

    /// How far it is, in words.
    pub fn says(&self) -> String {
        let share = self.share.map(|s| format!("{:.0} %", 100.0 * s));
        let at = Some(self.at.clone()).filter(|a| !a.is_empty());
        let parts: Vec<String> = [share, at].into_iter().flatten().collect();
        parts.join(" ")
    }

    pub fn poll(&mut self) -> Poll {
        let until = Instant::now() + LOOK;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(Ok(line)) => {
                    if let Some(end) = self.take(&line) {
                        return end;
                    }
                }
                Ok(Err(why)) => return Poll::Failed(why),
                Err(RecvTimeoutError::Timeout) => return Poll::Waiting,
                Err(RecvTimeoutError::Disconnected) => return Poll::Failed(self.gone()),
            }
        }
    }

    /// It ended without a result: what it complained of.
    fn gone(&mut self) -> String {
        // The last of its complaints may still be on the way.
        std::thread::sleep(LOOK);
        let text = self.complaint.lock().map(|t| t.trim().to_owned());
        match text.ok().and_then(|t| t.lines().last().map(str::to_owned)) {
            Some(last) => format!("the generator ended without a result: {last}"),
            None => "the generator ended without a result".into(),
        }
    }

    /// A message of the program; one that ends the run gives its outcome.
    fn take(&mut self, line: &str) -> Option<Poll> {
        // Something else a library printed is no message.
        let message: Value = serde_json::from_str(line).ok()?;
        if let Some(why) = message.get("failed").and_then(Value::as_str) {
            return Some(Poll::Failed(why.to_owned()));
        }
        if let Some(done) = message.get("done") {
            let folder = self.folder.as_ref().map_or(Path::new(""), |f| &f.0);
            let file = |name: &str| read_file(folder, name);
            return Some(match Answer::read(done, &file) {
                Ok(answer) => Poll::Done(answer),
                Err(why) => Poll::Failed(why),
            });
        }
        if let Some(share) = message.get("progress").and_then(Value::as_f64) {
            self.share = Some(share.clamp(0.0, 1.0)).filter(|s| s.is_finite());
        }
        if let Some(at) = message.get("says").and_then(Value::as_str) {
            self.at = at.chars().take(200).collect();
        }
        None
    }
}

impl Drop for Outside {
    /// It is told to stop, and ended when it does not. Nobody waits for it.
    fn drop(&mut self) {
        let (child, input, folder) = (self.child.take(), self.input.take(), self.folder.take());
        std::thread::spawn(move || {
            if let Some(mut to) = input {
                let _ = writeln!(to, r#"{{"do":"stop"}}"#).and_then(|()| to.flush());
            }
            let Some(mut child) = child else { return };
            let until = Instant::now() + GRACE;
            while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
                std::thread::sleep(LOOK);
            }
            let _ = child.kill();
            let _ = child.wait();
            // Its files go when it no longer has them open.
            drop(folder);
        });
    }
}

/// A file of the folder of the run, and of no other place.
fn read_file(folder: &Path, name: &str) -> Result<Vec<u8>, String> {
    let wrong = |e: std::io::Error| format!("{name}: {e}");
    let plain = Path::new(name).file_name().is_some_and(|f| f == name);
    if !plain {
        return Err(format!("'{name}' is no name of a file in the run's folder"));
    }
    let own = folder.canonicalize().map_err(wrong)?;
    let path = own.join(name).canonicalize().map_err(wrong)?;
    if path.parent() != Some(own.as_path()) || !path.is_file() {
        return Err(format!("'{name}' is no file in the run's folder"));
    }
    let file = std::fs::File::open(path).map_err(wrong)?;
    let mut bytes = Vec::new();
    let mut file = file.take(LONGEST + 1);
    file.read_to_end(&mut bytes).map_err(wrong)?;
    if bytes.len() as u64 > LONGEST {
        return Err(format!("{name} is longer than {LONGEST} bytes"));
    }
    Ok(bytes)
}

/// The lines the program writes, read beside the run.
fn listen(from: Option<impl Read + Send + 'static>) -> Receiver<Result<String, String>> {
    let (to, lines) = channel();
    if let Some(from) = from {
        std::thread::spawn(move || {
            let mut from = BufReader::new(from);
            loop {
                let mut line = Vec::new();
                match from.by_ref().take(LINE).read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {}
                }
                let line = if line.len() as u64 == LINE {
                    Err("a message of the generator is too long: use a file".to_owned())
                } else {
                    Ok(String::from_utf8_lossy(&line).into_owned())
                };
                if to.send(line).is_err() {
                    return;
                }
            }
        });
    }
    lines
}

/// Keeps the end of what the program writes to its error output.
fn keep_complaint(from: Option<impl Read + Send + 'static>, to: Arc<Mutex<String>>) {
    let Some(mut from) = from else { return };
    std::thread::spawn(move || {
        let mut piece = [0u8; 1024];
        while let Ok(n @ 1..) = from.read(&mut piece) {
            let Ok(mut text) = to.lock() else { return };
            text.push_str(&String::from_utf8_lossy(&piece[..n]));
            while text.len() > COMPLAINT {
                text.remove(0);
            }
        }
    });
}
