// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal desktop entry point.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod dashes;
mod files;
mod fonts;
mod gpu;
mod icons;
mod ink;
mod logger;
mod logo;
#[cfg(not(target_arch = "wasm32"))]
mod print_pages;
mod remote;
mod tree_icons;
#[cfg(target_arch = "wasm32")]
mod vault_web;
mod viewport;

#[cfg(test)]
kangal_commands::install_for_tests!();

/// Desktop: `openkangal [--mcp-port PORT]`. With a port (or `OPENKANGAL_MCP_PORT`)
/// an MCP client can drive this window over http://127.0.0.1:PORT/mcp
/// (remote.rs); off by default. `openkangal --mcp [...]` opens no window at all: a
/// client talks to it over stdin and stdout.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<std::process::ExitCode, eframe::Error> {
    // Only as the first word: a document may have any name.
    if std::env::args().nth(1).as_deref() == Some(kangal_mcp::headless::OPTION) {
        return Ok(kangal_mcp::headless::start());
    }
    kangal_commands::install();
    kangal_card::install();
    if let Some(code) = kangal_commands::serve_if_asked(kangal_mcp::disk::start_plugins) {
        return Ok(code);
    }
    kangal_core::platform::use_system_clock();
    logger::init();
    kangal_mcp::disk::start_plugins();
    if let Some(folder) = kangal_mcp::disk::user_dir() {
        kangal_commands::keep_computers_in(&folder, env!("KANGAL_SOURCE_HASH"));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let port = match remote::requested_port(&args, std::env::var(remote::PORT_VARIABLE).ok()) {
        Ok(port) => port,
        Err(e) => {
            eprintln!("{}: {e}", kangal_core::name::WORD);
            std::process::exit(2);
        }
    };
    // A window whose graphics device is lost gives way to another one with
    // the same documents in it (app/window.rs).
    let kept = app::window::Kept::default();
    let ended = app::next_window::run(&kept, |next, opened| {
        let follows = next.borrow().is_some();
        let open = move |cc: &eframe::CreationContext<'_>| {
            let window = app::window::Window::open(cc, next, port, opened);
            Ok(Box::new(window) as Box<dyn eframe::App>)
        };
        eframe::run_native(
            kangal_core::name::SHOWN,
            window_options(follows),
            Box::new(open),
        )
    });
    match ended {
        Ok(None) => Ok(app::next_window::update_at_end()),
        Ok(Some(app)) => Ok(app::next_window::start_anew(app)),
        Err(e) => {
            app::next_window::not_opened(&e);
            Err(e)
        }
    }
}

/// `follows`: another window lost its graphics device.
#[cfg(not(target_arch = "wasm32"))]
fn window_options(follows: bool) -> eframe::NativeOptions {
    use kangal_core::interface::program_window::SMALLEST;
    let mut options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(kangal_core::version::display_name())
            .with_icon(logo::window_icon())
            .with_inner_size([1280.0, 800.0])
            // Opens maximized; 1280 x 800 is the size after "restore".
            .with_maximized(true)
            .with_min_inner_size(SMALLEST.map(|v| v as f32)),
        // The 3D view brings its own depth buffer and multisampling (gpu.rs); its
        // composite pipeline assumes egui's pass has neither.
        multisampling: 0,
        depth_buffer: 0,
        ..Default::default()
    };
    let setup = &mut options.wgpu_options.wgpu_setup;
    gpu::adapter::prefer_platform_interface(setup);
    if follows {
        gpu::adapter::after_a_loss(setup);
    }
    options
}

/// Id of the `<canvas>` in `index.html` the application draws into.
#[cfg(target_arch = "wasm32")]
const CANVAS_ID: &str = "canvas";

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;
    use eframe::web_sys;

    kangal_commands::install();
    // A browser saves by download: there is no file to keep a copy of.
    kangal_core::platform::set_file_backup(false);
    // The core has no clock or entropy of its own (document ids, timestamps).
    kangal_core::platform::set_clock(|| Some((web_sys::js_sys::Date::now() / 1000.0) as u64));
    // The update timings (std's Instant does not work in a browser).
    kangal_core::platform::set_timer(web_sys::js_sys::Date::now);
    logger::init();
    kangal_core::platform::set_entropy(browser_entropy);
    wasm_bindgen_futures::spawn_local(async {
        let Some(canvas) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id(CANVAS_ID))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            show_start_error(
                "the page has no drawing canvas (index.html must contain the canvas \"canvas\")",
            );
            return;
        };
        let started = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
            )
            .await;
        if let Err(e) = started {
            show_start_error(&format!("{e:?}"));
        }
    });
}

/// 64 bits of the browser's cryptographic random source
/// (`crypto.getRandomValues`), the platform entropy of the core's ids
/// (`platform::new_uuid`); `Math.random` only where a browser lacks it.
#[cfg(target_arch = "wasm32")]
fn browser_entropy() -> u64 {
    use eframe::wasm_bindgen::{JsCast as _, JsValue};
    use eframe::web_sys::js_sys;
    let crypto = || -> Option<u64> {
        let crypto = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("crypto")).ok()?;
        let fill = js_sys::Reflect::get(&crypto, &JsValue::from_str("getRandomValues"))
            .ok()?
            .dyn_into::<js_sys::Function>()
            .ok()?;
        let words = js_sys::Uint32Array::new_with_length(2);
        fill.call1(&crypto, &words).ok()?;
        Some(u64::from(words.get_index(0)) << 32 | u64::from(words.get_index(1)))
    };
    crypto().unwrap_or_else(|| {
        let bits = |x: f64| (x * 4_294_967_296.0) as u64;
        bits(js_sys::Math::random()) << 32 | bits(js_sys::Math::random())
    })
}

/// The application could not start: say so in the page (instead of a panic
/// that leaves a blank canvas) and in the console.
#[cfg(target_arch = "wasm32")]
fn show_start_error(reason: &str) {
    use eframe::web_sys;
    let message = format!("{} could not start: {reason}", kangal_core::name::SHOWN);
    log::error!("{message}");
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(body) = document.body() else {
        return;
    };
    if let Ok(note) = document.create_element("p") {
        note.set_text_content(Some(&message));
        let _ = note.set_attribute("style", "margin:2em;font:16px sans-serif;color:#b00020");
        let _ = body.append_child(&note);
    }
}
