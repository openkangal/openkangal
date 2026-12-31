// SPDX-License-Identifier: AGPL-3.0-or-later
//! `openkangal-run FILE [options]`: opens an analysis, changes named inputs,
//! computes, writes what came out, and ends with a code that says how it went
//! (docs/design/run-from-a-command-line.md). A front end over the workspace
//! and its commands: nothing is decided here.

#[cfg(not(target_arch = "wasm32"))]
mod arguments;
#[cfg(not(target_arch = "wasm32"))]
mod code;
#[cfg(not(target_arch = "wasm32"))]
mod packed;
#[cfg(not(target_arch = "wasm32"))]
mod told;
#[cfg(not(target_arch = "wasm32"))]
mod work;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use arguments::{read, usage, Asked};
    use kangal_core::name::RUN_PROGRAM;

    kangal_commands::install();
    if let Some(code) = kangal_commands::serve_if_asked(kangal_mcp::disk::start_plugins) {
        return code;
    }
    let order = match read(std::env::args().skip(1)) {
        Ok(Asked::Help) => {
            println!("{}", usage());
            return code::DONE.into();
        }
        Ok(Asked::Version) => {
            println!("{RUN_PROGRAM} {}", env!("CARGO_PKG_VERSION"));
            return code::DONE.into();
        }
        Ok(Asked::Run(order)) => order,
        Err(why) => {
            eprintln!("{RUN_PROGRAM}: {why}\n{RUN_PROGRAM} --help tells the options");
            return code::ARGUMENTS.into();
        }
    };
    if order.is_packed() {
        return packed::run(&order).into();
    }
    kangal_core::platform::use_system_clock();
    kangal_mcp::disk::start_plugins();
    kangal_blocks::worker::opened(std::path::Path::new(&order.file));
    kangal_blocks::worker::allow(order.allow.clone());
    let answer = work::run(&order);
    let code = answer.code;
    let text = match order.json {
        true => answer.json(&order),
        false => answer.text(),
    };
    println!("{text}");
    if let Some(why) = answer.error.filter(|_| !order.json) {
        eprintln!("{RUN_PROGRAM}: {why}");
    }
    code.into()
}

/// A browser starts no programs.
#[cfg(target_arch = "wasm32")]
fn main() {}
