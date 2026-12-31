// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program without a window: `openkangal --mcp`, an MCP server.
//!
//! By default newline-delimited JSON-RPC 2.0 on stdin / stdout; logs only on
//! stderr and in `openkangal-mcp.log` (`OPENKANGAL_LOG`, `OPENKANGAL_LOG_FILE`). With `--http PORT`: Streamable HTTP on `http://127.0.0.1:PORT/mcp`
//! (the URL is printed on stdout once listening).
//! Paths given to `open_file` / `save_file` are read and written with the
//! file system, relative to the working directory. With `--http` (or
//! `--root DIR`) they stay inside the root folder: the working directory
//! unless `--root` names another.
//!
//! One program with two ways of starting, so that the kernel and the solvers are
//! downloaded once. The binary `openkangal-mcp` of this crate starts the same without
//! the parts of the window: it builds faster and serves the tests.

use crate::answers::LIMIT;
use crate::guard::{RATE_VARIABLE, TOKEN_VARIABLE};
use crate::storage::FileSystem;
use crate::tools::sets_named;
use crate::{guard::Guard, http, mailbox, stdio, Server};
use kangal_core::name::{MCP_LOG_FILE, MCP_PROGRAM, SHOWN, WORD};
use std::io;
use std::process::ExitCode;
use std::time::Duration;

/// Given to the program, it starts without a window.
pub const OPTION: &str = "--mcp";

/// Runs the server until its input ends.
///
/// The session works on a thread of its own: the main thread of a program on
/// Windows has a stack of 1 MB, too little for the deepest geometry.
pub fn start() -> ExitCode {
    let session = std::thread::Builder::new()
        .name("session".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(work);
    match session.map(|s| s.join()) {
        Ok(Ok(code)) => code,
        // A panic has been logged where it happened.
        Ok(Err(_)) => ExitCode::from(101),
        Err(e) => {
            eprintln!("{MCP_PROGRAM}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn work() -> ExitCode {
    kangal_commands::install();
    kangal_card::install();
    if let Some(code) = kangal_commands::serve_if_asked(crate::disk::start_plugins) {
        return code;
    }
    serve();
    ExitCode::SUCCESS
}

/// How long an HTTP request waits for the session thread.
const TIMEOUT: Duration = Duration::from_secs(60);

fn usage() -> String {
    let program = std::env::current_exe().map_or_else(|_| WORD.into(), |p| p.display().to_string());
    let path = http::PATH;
    format!(
        "{WORD} --mcp {}: {SHOWN} as an MCP server, without a window.\n\
         \n\
         Usage:\n  \
         {WORD} --mcp              stdio transport (newline-delimited JSON-RPC)\n  \
         {WORD} --mcp --http PORT  Streamable HTTP on http://127.0.0.1:PORT{path}\n                            \
         (local only; with {TOKEN_VARIABLE} set, clients must\n                            \
         send it as Authorization: Bearer; {RATE_VARIABLE} limits\n                            \
         the requests a second, 100 by default, 0 for no limit)\n  \
         --root DIR                files the agent opens and saves stay inside DIR\n                            \
         (default: the current directory for --http, no limit for stdio)\n  \
         --tools SETS              list these tools from the start, for clients that do not\n                            \
         take new ones later: all, or sketch,analysis (tool_sets names them)\n  \
         --output-schemas          list the schemas of the answers too, and give each answer\n                            \
         as structuredContent beside its text\n  \
         --answer-limit N          an answer has at most N characters ({LIMIT} by default, 0 for\n                            \
         no limit); read_more gives the rest of a longer one\n\
         \n\
         Most MCP clients take it as an entry of their settings:\n  \
         \"{WORD}\": {{\"command\": {program:?}, \"args\": [\"{OPTION}\"]}}\n  \
         \"{WORD}\": {{\"type\": \"http\", \"url\": \"http://127.0.0.1:PORT{path}\"}}",
        env!("CARGO_PKG_VERSION"),
    )
}

/// The port given with `--http PORT` or `--http=PORT`; `Err` when the
/// value is missing or not a port.
fn http_port(args: &[String]) -> Result<Option<u16>, String> {
    for (i, a) in args.iter().enumerate() {
        let value = if a == "--http" {
            args.get(i + 1).map(String::as_str)
        } else if let Some(v) = a.strip_prefix("--http=") {
            Some(v)
        } else {
            continue;
        };
        return match value.and_then(|v| v.parse().ok()) {
            Some(port) => Ok(Some(port)),
            None => Err("--http needs a port number (0 for any free port)".into()),
        };
    }
    Ok(None)
}

/// The value given with `--name VALUE` or `--name=VALUE`.
fn option(args: &[String], name: &str) -> Option<String> {
    let at = args.iter().position(|a| a == name);
    let next = at.map(|i| args.get(i + 1).cloned().unwrap_or_default());
    let joined = || {
        args.iter()
            .find_map(|a| a.strip_prefix(name)?.strip_prefix('='))
    };
    next.or_else(|| joined().map(str::to_owned))
}

fn serve() {
    kangal_core::platform::use_system_clock();
    // The log goes to stderr and `openkangal-mcp.log` in the user's
    // folder, never to stdout, which carries JSON-RPC
    // (docs/design/diagnostics.md; OPENKANGAL_LOG says what is logged).
    kangal_core::diag::logger::install(kangal_core::diag::logger::Settings {
        stderr: true,
        file: crate::disk::user_dir().map(|d| d.join(MCP_LOG_FILE).display().to_string()),
        forward: None,
    });
    crate::disk::start_plugins();
    kangal_core::diag::logger::log_panics();
    kangal_core::diag::logger::always(
        WORD,
        &format!(
            "{MCP_PROGRAM} {} started on {}; log filter {}",
            env!("CARGO_PKG_VERSION"),
            kangal_core::version::system(),
            kangal_core::diag::logger::filter(),
        ),
    );
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("{MCP_PROGRAM} {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", usage());
        return;
    }
    let root = match crate::storage::root_option(&args) {
        Ok(root) => root,
        Err(e) => {
            eprintln!("{MCP_PROGRAM}: {e}");
            std::process::exit(2);
        }
    };
    let sets = match option(&args, "--tools").as_deref().map(sets_named) {
        None => Vec::new(),
        Some(Ok(sets)) => sets,
        Some(Err(e)) => {
            eprintln!("{MCP_PROGRAM}: --tools: {e}");
            std::process::exit(2);
        }
    };
    let limit = match option(&args, "--answer-limit").map(|n| n.parse::<usize>()) {
        None => LIMIT,
        Some(Ok(n)) => n,
        Some(Err(_)) => {
            eprintln!("{MCP_PROGRAM}: --answer-limit needs a number of characters (0: no limit)");
            std::process::exit(2);
        }
    };
    let port = match http_port(&args) {
        Ok(port) => port,
        Err(e) => {
            eprintln!("{MCP_PROGRAM}: {e}");
            std::process::exit(2);
        }
    };
    // Over HTTP any local program can connect: files stay in a folder
    // (--root, else the current directory). stdio is the host's own pipe:
    // no limit unless --root asks for one.
    let files = match (port, &root) {
        (None, None) => Ok(FileSystem::default()),
        _ => crate::storage::http_file_system(root.as_deref()),
    };
    let files = match files {
        Ok(f) => f,
        Err(e) => {
            eprintln!("{MCP_PROGRAM}: {e}");
            std::process::exit(2);
        }
    };
    let kept = crate::geometry_store::user_within(files.root());
    let mut server = Server::with_storage(Box::new(files));
    // Unsaved work is kept as recovery records in the user's folder
    // (docs/design/recovery.md; the option in Options turns it off).
    if let Some(store) = crate::disk::FileRecoveryStore::user() {
        server = server.with_recovery(Box::new(store));
    }
    if let Some(store) = kept {
        server = server.with_kept_geometry(store);
    }
    server.handler.clients.begin_with(sets);
    server.handler.answers.limit_to(limit);
    server.handler.output_schemas = args.iter().any(|a| a == "--output-schemas");
    match port {
        Some(port) => serve_http(server, port),
        None => {
            server.handler.announces = true;
            eprintln!("{MCP_PROGRAM} {} on stdio", env!("CARGO_PKG_VERSION"));
            let (mailbox, inbox) = mailbox::mailbox();
            let stdin = io::BufReader::new(io::stdin());
            let result = stdio::serve(stdin, io::stdout(), mailbox, inbox, |inbox| {
                server.attend(inbox);
            });
            server.finish();
            match result {
                Ok(()) => eprintln!("{MCP_PROGRAM}: input closed, exiting"),
                Err(e) => {
                    eprintln!("{MCP_PROGRAM}: {e}");
                    std::process::exit(1);
                }
            }
        }
    }
}

/// Streamable HTTP: connection threads post messages to this thread, which
/// owns the session, as the GUI's UI thread does.
fn serve_http(mut server: Server, port: u16) {
    let guard = match Guard::from_environment() {
        Ok(guard) => guard,
        Err(e) => {
            eprintln!("{MCP_PROGRAM}: {e}");
            std::process::exit(2);
        }
    };
    let who = match guard.asks_token() {
        true => "clients need the token",
        false => "anyone who can connect can drive it",
    };
    let listener = match http::bind(port) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("{MCP_PROGRAM}: cannot listen on 127.0.0.1:{port}: {e}");
            std::process::exit(1);
        }
    };
    let address = listener
        .local_addr()
        .expect("a bound listener has an address");
    let (mailbox, inbox) = mailbox::mailbox();
    // Answers while a long call runs come from here (T14-n).
    server.handler.activity = Some(mailbox.activity());
    let dispatch: http::Dispatch = std::sync::Arc::new(move |a| mailbox.ask(a, TIMEOUT));
    if let Err(e) = http::spawn(listener, dispatch, guard) {
        eprintln!("{MCP_PROGRAM}: {e}");
        std::process::exit(1);
    }
    // The URL on stdout, so that a script can wait for it.
    println!("{}", http::url(address));
    eprintln!(
        "{MCP_PROGRAM} {} on {} (local only; {who})",
        env!("CARGO_PKG_VERSION"),
        http::url(address)
    );
    server.attend(inbox);
    server.finish();
}
