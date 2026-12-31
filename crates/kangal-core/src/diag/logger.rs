// SPDX-License-Identifier: AGPL-3.0-or-later
//! The one backend of the `log` facade, shared by the window, the MCP
//! server and tests (docs/design/diagnostics.md).
//!
//! - **What is logged** is a [`Filter`]: a level, optionally per target
//!   (`warn`, `info`, `kangal_kernel=debug`, `info,kangal_core::update=debug`).
//!   The environment variable [`ENV`] (`OPENKANGAL_LOG`) sets it at start-up
//!   and then wins; otherwise the default is warnings and errors, and Tools >
//!   Options > Log detail can raise it ([`set_level`]).
//! - **Where it goes**: stderr (never stdout, which carries JSON-RPC in the
//!   stdio MCP server), a file on the desktop (the front end names it; the
//!   variable [`FILE_ENV`] overrides it, empty for none), a forward logger
//!   (the browser console on the web), and an in-memory ring of the last
//!   lines, which a bug report takes where there is no file.
//! - **Tests** see the records of their own thread with [`capture`], every
//!   level and every key-value pair, whatever the filter.
//!
//! Disabled records cost one comparison in the `log` macros (the global
//! maximum level is the filter's); arguments are formatted only for records
//! that pass.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Mutex, OnceLock};

/// The variable that says what is logged (a [`Filter`]).
pub const ENV: &str = crate::name::variable!("LOG");
/// The variable that names the log file instead of the front end's
/// choice; empty: no file.
pub const FILE_ENV: &str = crate::name::variable!("LOG_FILE");
/// Lines kept in memory for a bug report.
const RING_LINES: usize = 1000;
/// The log file starts again when it has grown larger than this.
#[cfg(not(target_arch = "wasm32"))]
const MAX_BYTES: u64 = 1 << 20;
/// Targets that log only errors below debug unless the filter names them:
/// the graphics stack's warnings about drivers and layers bury the
/// records that say what went wrong.
pub const QUIET: [&str; 4] = ["wgpu_hal", "wgpu_core", "naga", "wgpu"];

fn is_quiet(target: &str) -> bool {
    QUIET.iter().any(|q| {
        target == *q
            || target
                .strip_prefix(q)
                .is_some_and(|rest| rest.starts_with("::"))
    })
}

/// What is logged: a default level and levels for targets (module paths
/// such as `kangal_kernel` or `kangal_core::update`); the longest target that
/// matches a record's target decides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    default: LevelFilter,
    targets: Vec<(String, LevelFilter)>,
}

impl Default for Filter {
    /// Warnings and errors.
    fn default() -> Self {
        Filter::level(LevelFilter::Warn)
    }
}

impl Filter {
    /// Everything up to `level`, whatever the target.
    pub fn level(level: LevelFilter) -> Filter {
        Filter {
            default: level,
            targets: Vec::new(),
        }
    }

    /// Reads `warn`, `debug`, `kangal_kernel=debug`, `info,kangal_core=debug`
    /// (comma-separated; a part without `=` is the default level). Levels:
    /// off, error, warn, info, debug, trace, any case.
    pub fn parse(spec: &str) -> Result<Filter, String> {
        let mut filter = Filter::level(LevelFilter::Warn);
        let level = |text: &str| {
            text.trim().parse::<LevelFilter>().map_err(|_| {
                format!(
                    "'{}' is not a log level (off, error, warn, info, debug, trace)",
                    text.trim()
                )
            })
        };
        for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            match part.split_once('=') {
                Some((target, l)) if !target.trim().is_empty() => {
                    filter.targets.push((target.trim().to_owned(), level(l)?));
                }
                Some(_) => return Err(format!("'{part}' names no target")),
                None => filter.default = level(part)?,
            }
        }
        Ok(filter)
    }

    /// The level that applies to `target`.
    pub fn level_for(&self, target: &str) -> LevelFilter {
        self.targets
            .iter()
            .filter(|(t, _)| {
                target == t
                    || target
                        .strip_prefix(t.as_str())
                        .is_some_and(|rest| rest.starts_with("::"))
            })
            .max_by_key(|(t, _)| t.len())
            .map_or(self.default, |(_, l)| *l)
    }

    /// Whether a record of `level` from `target` is logged. The graphics
    /// stack ([`QUIET`]) warns about driver details on every start; below
    /// debug it logs only its errors unless the filter names it.
    pub fn allows(&self, target: &str, level: Level) -> bool {
        let mut max = self.level_for(target);
        if max < LevelFilter::Debug
            && is_quiet(target)
            && !self
                .targets
                .iter()
                .any(|(t, _)| target.starts_with(t.as_str()))
        {
            max = max.min(LevelFilter::Error);
        }
        level <= max
    }

    /// The most detailed level any target gets (the facade's maximum).
    pub fn max(&self) -> LevelFilter {
        self.targets
            .iter()
            .map(|(_, l)| *l)
            .fold(self.default, std::cmp::Ord::max)
    }
}

impl std::fmt::Display for Filter {
    /// The form [`Filter::parse`] reads: `warn,kangal_kernel=debug`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.default.as_str().to_ascii_lowercase())?;
        for (t, l) in &self.targets {
            write!(f, ",{t}={}", l.as_str().to_ascii_lowercase())?;
        }
        Ok(())
    }
}

/// Where the log goes, as the front end sets it up.
#[derive(Default)]
pub struct Settings {
    /// Write each line to stderr.
    pub stderr: bool,
    /// The log file (desktop only; ignored on the web). [`FILE_ENV`]
    /// overrides it.
    pub file: Option<String>,
    /// Another logger that gets every record that passes the filter: the
    /// browser console on the web (eframe's `WebLogger`).
    pub forward: Option<Box<dyn Log>>,
}

struct State {
    filter: Filter,
    /// Set by [`ENV`]: the options do not change it.
    pinned: bool,
    stderr: bool,
    ring: VecDeque<String>,
    forward: Option<Box<dyn Log>>,
    #[cfg(not(target_arch = "wasm32"))]
    file: Option<(String, std::fs::File)>,
}

struct Logger {
    state: Mutex<State>,
}

static LOGGER: OnceLock<&'static Logger> = OnceLock::new();
/// Some test captures records: every level reaches the backend.
static CAPTURING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    static CAPTURE: RefCell<Option<Vec<Captured>>> = const { RefCell::new(None) };
}

/// The filter of the environment ([`ENV`]), if it is set: `Err` with the
/// reason when it cannot be read.
pub fn env_filter() -> Option<Result<Filter, String>> {
    let spec = std::env::var(ENV).ok()?;
    Some(Filter::parse(&spec))
}

/// Installs the backend (once per process; a later call changes where the
/// log goes and keeps the filter). Returns false if another backend of the
/// facade was installed first. A filter in [`ENV`] that cannot be read is
/// logged as a warning and the default is used.
pub fn install(settings: Settings) -> bool {
    // One at a time: two threads that both find none would each make one, and
    // the second would take the first for a foreign backend.
    static INSTALLING: Mutex<()> = Mutex::new(());
    let _one = INSTALLING.lock().unwrap_or_else(|e| e.into_inner());
    let logger = match LOGGER.get() {
        Some(l) => *l,
        None => {
            let (filter, pinned, problem) = match env_filter() {
                Some(Ok(f)) => (f, true, None),
                Some(Err(e)) => (Filter::default(), false, Some(e)),
                None => (Filter::default(), false, None),
            };
            let logger: &'static Logger = Box::leak(Box::new(Logger {
                state: Mutex::new(State {
                    filter,
                    pinned,
                    stderr: false,
                    ring: VecDeque::new(),
                    forward: None,
                    #[cfg(not(target_arch = "wasm32"))]
                    file: None,
                }),
            }));
            if log::set_logger(logger).is_err() {
                return false;
            }
            let _ = LOGGER.set(logger);
            apply_max(&logger.lock().filter);
            if let Some(e) = problem {
                log::warn!(target: "kangal_core::diag", "{ENV}: {e}; logging warnings and errors");
            }
            logger
        }
    };
    let mut state = logger.lock();
    state.stderr = settings.stderr;
    state.forward = settings.forward;
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = match std::env::var(FILE_ENV) {
            Ok(p) if p.is_empty() => None,
            Ok(p) => Some(p),
            Err(_) => settings.file,
        };
        state.file = path.and_then(|p| Some((p.clone(), open(&p)?)));
    }
    true
}

/// Opens the log file for appending. One larger than [`MAX_BYTES`] is
/// kept as `<file>.old` (replacing an older one) and a new file starts, so
/// the run before a crash is still there.
#[cfg(not(target_arch = "wasm32"))]
fn open(path: &str) -> Option<std::fs::File> {
    let file = std::path::Path::new(path);
    if let Some(dir) = file.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).ok()?;
    }
    let large = std::fs::metadata(file).is_ok_and(|m| m.len() > MAX_BYTES);
    if large {
        let old = format!("{path}.old");
        let _ = std::fs::remove_file(&old);
        if std::fs::rename(file, &old).is_err() {
            // Cannot keep it (locked, read-only folder): start it again.
            let _ = std::fs::remove_file(file);
        }
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .ok()
}

/// Writes `message` whatever the filter: the start-up line that says which
/// build and system a run was, so every run in the file can be told apart.
pub fn always(target: &str, message: &str) {
    let Some(logger) = LOGGER.get() else {
        return;
    };
    logger.lock().write(
        &Record::builder()
            .level(Level::Info)
            .target(target)
            .args(format_args!("{message}"))
            .build(),
    );
}

fn apply_max(filter: &Filter) {
    if CAPTURING.load(std::sync::atomic::Ordering::Relaxed) {
        log::set_max_level(LevelFilter::Trace);
    } else {
        log::set_max_level(filter.max());
    }
}

impl State {
    /// Writes one record to every place the log goes.
    fn write(&mut self, record: &Record) {
        let line = line(record);
        if self.stderr {
            eprintln!("{line}");
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((_, file)) = self.file.as_mut() {
            use std::io::Write as _;
            let _ = writeln!(file, "{line}");
        }
        if let Some(forward) = &self.forward {
            forward.log(record);
        }
        if self.ring.len() == RING_LINES {
            self.ring.pop_front();
        }
        self.ring.push_back(line);
    }
}

impl Logger {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The level the options ask for (Tools > Options > Log detail). A filter
/// set by [`ENV`] stays: the environment wins.
pub fn set_level(level: LevelFilter) {
    if let Some(logger) = LOGGER.get() {
        let mut state = logger.lock();
        if !state.pinned && state.filter != Filter::level(level) {
            state.filter = Filter::level(level);
            apply_max(&state.filter);
        }
    }
}

/// What is logged now, in the form [`Filter::parse`] reads (`off` when
/// no backend is installed: nothing is written then).
pub fn filter() -> String {
    LOGGER
        .get()
        .map_or_else(|| "off".to_owned(), |l| l.lock().filter.to_string())
}

/// The log file, if one is open.
pub fn file() -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    return LOGGER.get()?.lock().file.as_ref().map(|f| f.0.clone());
    #[cfg(target_arch = "wasm32")]
    return None;
}

/// The end of the log, at most `max_bytes` (from a line start): the log
/// file's end when there is one (so a crash of an earlier run shows), else
/// the lines of this run kept in memory.
pub fn tail(max_bytes: usize) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(path) = file() {
        if let Ok(bytes) = std::fs::read(&path) {
            let start = bytes.len().saturating_sub(max_bytes);
            let mut text = String::from_utf8_lossy(&bytes[start..]).into_owned();
            if start > 0 {
                if let Some(at) = text.find('\n') {
                    text.drain(..=at);
                }
            }
            return text;
        }
    }
    let Some(logger) = LOGGER.get() else {
        return String::new();
    };
    let state = logger.lock();
    let mut out = String::new();
    for line in state.ring.iter().rev() {
        if out.len() + line.len() + 1 > max_bytes {
            break;
        }
        out.insert_str(0, &format!("{line}\n"));
    }
    out
}

/// Logs panics (with their place) before the previous hook runs, so a
/// crash leaves a trace in the file. Call once, after [`install`].
pub fn log_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let trail = crate::diag::trail();
        let backtrace = std::backtrace::Backtrace::force_capture();
        log::error!(
            target: "panic",
            "panic in thread {}: {info}\nlast actions: {}\nbacktrace:\n{backtrace}",
            thread.name().unwrap_or("unnamed"),
            if trail.is_empty() { "none".to_owned() } else { trail.join(" > ") },
        );
        log::logger().flush();
        previous(info);
    }));
}

/// One line of the log: time, level, target, message, then the record's
/// key-value pairs as `key=value` (values with spaces quoted).
pub fn line(record: &Record) -> String {
    let mut line = String::new();
    if let Some(time) = crate::platform::now_utc() {
        let _ = write!(line, "{time} ");
    }
    let _ = write!(
        line,
        "{} {}: {}",
        record.level(),
        record.target(),
        record.args()
    );
    for (key, value) in pairs(record) {
        if value.is_empty() || value.contains([' ', '"', '=']) {
            let _ = write!(line, " {key}={value:?}");
        } else {
            let _ = write!(line, " {key}={value}");
        }
    }
    line
}

/// A record's key-value pairs as text.
fn pairs(record: &Record) -> Vec<(String, String)> {
    struct Collect(Vec<(String, String)>);
    impl<'kvs> log::kv::VisitSource<'kvs> for Collect {
        fn visit_pair(
            &mut self,
            key: log::kv::Key<'kvs>,
            value: log::kv::Value<'kvs>,
        ) -> Result<(), log::kv::Error> {
            self.0.push((key.to_string(), value.to_string()));
            Ok(())
        }
    }
    let mut c = Collect(Vec::new());
    let _ = record.key_values().visit(&mut c);
    c.0
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        self.lock()
            .filter
            .allows(metadata.target(), metadata.level())
    }

    fn log(&self, record: &Record) {
        if CAPTURING.load(std::sync::atomic::Ordering::Relaxed) {
            CAPTURE.with(|c| {
                if let Some(list) = c.borrow_mut().as_mut() {
                    list.push(Captured {
                        level: record.level(),
                        target: record.target().to_owned(),
                        message: record.args().to_string(),
                        fields: pairs(record),
                    });
                }
            });
        }
        let mut state = self.lock();
        if !state.filter.allows(record.target(), record.level()) {
            return;
        }
        state.write(record);
    }

    fn flush(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((_, file)) = self.lock().file.as_mut() {
            use std::io::Write as _;
            let _ = file.flush();
        }
    }
}

/// A record as a test sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Captured {
    pub level: Level,
    pub target: String,
    pub message: String,
    /// The key-value pairs, as text, in the order given.
    pub fields: Vec<(String, String)>,
}

impl Captured {
    /// The value of the pair `key`.
    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// Runs `f` and returns what it logged on this thread, every level, with
/// the key-value pairs (tests). Installs the backend without output if
/// none is installed. Panics if another backend was installed first.
pub fn capture<R>(f: impl FnOnce() -> R) -> (R, Vec<Captured>) {
    if LOGGER.get().is_none() {
        assert!(
            install(Settings::default()),
            "another log backend is installed"
        );
    }
    CAPTURING.store(true, std::sync::atomic::Ordering::Relaxed);
    log::set_max_level(LevelFilter::Trace);
    CAPTURE.with(|c| *c.borrow_mut() = Some(Vec::new()));
    let result = f();
    let records = CAPTURE.with(|c| c.borrow_mut().take()).unwrap_or_default();
    (result, records)
}
