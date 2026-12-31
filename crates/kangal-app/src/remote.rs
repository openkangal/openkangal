// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remote control of the running window through MCP (docs/design/mcp.md §7).
//!
//! When the application is started with `--mcp-port PORT` (or
//! `OPENKANGAL_MCP_PORT`), it hosts the same `kangal_mcp::Handler` the headless
//! server uses, against its own live `Session`, with `headless = false`: every
//! tool call acts on the window the user sees, camera and tree requests go to
//! the real viewport and tree, and the user and the agent take turns.
//!
//! Threading: the network runs on background threads (`kangal_mcp::http`); each
//! message is posted to a mailbox, egui is asked for a repaint, and the UI
//! thread, which owns the session, handles waiting messages in
//! [`Remote::serve_one`] and sends the answers back. It is called from
//! `eframe::App::logic` (every pass, including the logic-only passes eframe
//! runs for a hidden or covered window, which gets no redraw from the OS) and
//! at the start of `App::root` (the entry point the GUI tests drive), so at
//! most two messages per frame, and the frame shows their result. A
//! minimized or covered window shows no frame, and its frames may be slow
//! to come (a present can wait on the hidden surface), so there `logic`
//! takes every waiting message at once ([`Remote::stay`]): an
//! agent's calls never wait for frames nobody sees. Behind another window the
//! system shows about four frames a second and does not say so; a call that
//! waited long for its frame tells ([`Remote::late`]). An agent posts a call
//! when it has the answer to the one before, so such a pass stays a moment
//! for the next one. The wake asks the root
//! viewport for a repaint, whichever viewport the UI thread is in. A
//! `screenshot` call is answered from egui's screenshot callback once the
//! frame has been painted (a pending screenshot makes eframe paint even a
//! covered window), so the UI thread never waits. A minimized window has no
//! picture to paint: the call is told so at once instead of never being
//! answered.
//!
//! On a desktop a call that may compute (`open_file`, `ok`, `get_state`, ...)
//! runs on the worker of the long operations with the workspace ([`Away`],
//! long_ops.rs): the window keeps painting however long it takes, and shows
//! its progress and Cancel. Only calls that fill a dialog and the picture of
//! the window stay on the UI thread.
//!
//! Files: requests a tool call raises (`open_file`, `save_file`, `answer`)
//! are answered by the handler inside that call, through the file system and
//! the path the agent gave; the file dialogs (`FileIo`) only ever see the
//! requests the user raises. An agent never opens a dialog in front of the
//! user.
//!
//! Anyone who can connect to the port can drive the application: it is off
//! by default and listens on 127.0.0.1 only.
//!
//! The web build has no sockets: only [`Remote::listen`] and the option
//! parsing are compiled out there; the rest (handler, mailbox, screenshot)
//! stays for a future web host, so it is unused but kept compiling.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use eframe::egui;
use kangal_core::held::Shared;
use kangal_core::i18n::{tr, Lang};
use kangal_core::workspace::Workspace;
use kangal_mcp::mailbox::{self, Call, Mailbox};
use kangal_mcp::storage::Storage;
use kangal_mcp::{Handler, Outcome};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

/// The environment variable that opens the port when no option does.
#[cfg(not(target_arch = "wasm32"))]
pub const PORT_VARIABLE: &str = kangal_core::name::variable!("MCP_PORT");
/// The environment variable that names the folder agents' files stay in when
/// `--root` is not given.
#[cfg(not(target_arch = "wasm32"))]
pub const ROOT_VARIABLE: &str = kangal_core::name::variable!("MCP_ROOT");

/// Whether the port is open.
enum Status {
    /// Not listening (the mailbox is fed directly: tests, embedding).
    Local,
    Listening(String),
    Failed(u16),
}

/// The MCP handler hosted against the application's session.
pub struct Remote {
    /// Shared with the worker while a call runs there ([`Away`]).
    handler: Shared<Handler>,
    mailbox: Mailbox,
    inbox: Receiver<Call>,
    status: Status,
    /// A call taken from the inbox and not handled yet.
    next: Option<Call>,
    /// A call was handled since the window last asked.
    served: bool,
    /// The window a call wakes.
    wake: Option<Arc<Mutex<egui::Context>>>,
    /// When the pass that takes several calls began.
    #[cfg(not(target_arch = "wasm32"))]
    pass: Instant,
}

/// The calls that only fill a dialog or select: what they preview may come
/// after the answer, as with the mouse. Every other call reads what the
/// running command holds, or ends it.
const FILLS: [&str; 7] = [
    "set_field",
    "run_command",
    "click_feature",
    "click_sub",
    "click_empty",
    "select_row",
    "cancel",
];

/// Whether `message` asks for one of the tools of [`FILLS`], and not for a
/// command that computes the part or a button that does.
fn only_fills(message: &str) -> bool {
    let asked = serde_json::from_str::<serde_json::Value>(message).unwrap_or_default();
    let params = &asked["params"];
    let command = params["arguments"]["command"].as_str().unwrap_or_default();
    let key = params["arguments"]["key"].as_str().unwrap_or_default();
    let long = kangal_core::progress::is_long_command(command)
        || kangal_core::progress::is_long_button(key);
    !long && (params["name"].as_str()).is_some_and(|n| FILLS.contains(&n))
}

/// Whether `message` may take long, so that a window with a worker handles
/// it there: every tool but the picture of the window, which the window takes.
fn may_take_long(message: &str) -> bool {
    let asked = serde_json::from_str::<serde_json::Value>(message).unwrap_or_default();
    let tool =
        asked["method"] == "tools/call" && asked["params"]["name"] != kangal_mcp::SCREENSHOT_TOOL;
    tool || asked.is_array()
}

/// The tools that open a document.
const OPENS: [&str; 2] = ["open_file", "load_document_text"];
/// The tools that read no geometry.
const LISTS: [&str; 3] = ["list_documents", "activate_document", "list_recovery"];

/// Whether `message` asks for one of `tools`.
fn asks_for(message: &str, tools: &[&str]) -> bool {
    let asked = serde_json::from_str::<serde_json::Value>(message).unwrap_or_default();
    (asked["params"]["name"].as_str()).is_some_and(|n| tools.contains(&n))
}

/// A call an agent waits for, to be handled on the worker that has the
/// workspace (long_ops.rs). The answer is sent from there.
pub(crate) struct Away {
    handler: Shared<Handler>,
    call: Call,
}

impl Away {
    /// Where it stands; its client can stop it, as Cancel stops the user's
    /// own.
    pub(crate) fn progress(&self) -> Arc<kangal_core::progress::Progress> {
        self.call.progress.clone()
    }

    /// Whether it opens a file.
    pub(crate) fn opens(&self) -> bool {
        asks_for(&self.call.message, &OPENS)
    }

    /// Handles the call and answers it. One that opens documents or only
    /// lists them is answered at once; every other reads or changes them, and
    /// waits for what is still computed of them.
    pub(crate) fn run(self, workspace: &mut Workspace) {
        if let Some(reply) = self.call.stopped() {
            let _ = self.call.reply.send(reply);
            return;
        }
        // One that only fills a dialog waits for nothing, and leaves its
        // preview due for the window.
        let fills = only_fills(&self.call.message);
        if !fills && !self.opens() && !asks_for(&self.call.message, &LISTS) {
            workspace.wait_filling(true, None);
        }
        if !fills {
            // A preview put off is part of what the answer tells.
            workspace.finish_preview();
        }
        // Its client may have stopped it while it waited for the worker or for
        // what was still computed.
        if let Some(reply) = self.call.stopped() {
            let _ = self.call.reply.send(reply);
            return;
        }
        workspace.set_previews_later(fills);
        let outcome = (self.handler.borrow_mut()).handle_call(workspace, &self.call);
        workspace.set_previews_later(false);
        if let Outcome::Reply(reply) = outcome {
            let _ = self.call.reply.send(reply);
        }
    }
}

/// A call that waited longer than this for its frame waited for a window
/// whose frames come slowly.
#[cfg(not(target_arch = "wasm32"))]
const LATE: Duration = Duration::from_millis(100);
/// How long such a pass stays for the next call after an answer: an agent's
/// next call follows within a few milliseconds.
#[cfg(not(target_arch = "wasm32"))]
const NEXT_CALL: Duration = Duration::from_millis(40);
/// How long such a pass takes calls at most, so that whoever does see the
/// window still sees it move.
#[cfg(not(target_arch = "wasm32"))]
const BURST: Duration = Duration::from_millis(250);

impl Remote {
    /// A remote that is fed only through [`Remote::mailbox`]; `wake` (the UI
    /// context) is asked for a repaint for every call posted.
    pub fn new(storage: Box<dyn Storage>, wake: Option<egui::Context>) -> Remote {
        let mut handler = Handler::new(storage);
        handler.headless = false;
        handler.screenshots = true;
        let (mailbox, inbox) = mailbox::mailbox();
        let wake = wake.map(|ctx| Arc::new(Mutex::new(ctx)));
        let mailbox = match wake.clone() {
            // The root viewport: `request_repaint` would ask the viewport
            // the UI thread is in at that moment.
            Some(at) => mailbox.with_wake(move || {
                if let Ok(ctx) = at.lock() {
                    ctx.request_repaint_of(egui::ViewportId::ROOT);
                }
            }),
            None => mailbox,
        };
        // Answers while the window runs a long call come from here.
        handler.activity = Some(mailbox.activity());
        Remote {
            handler: Shared::new(handler),
            mailbox,
            inbox,
            status: Status::Local,
            next: None,
            served: false,
            wake,
            #[cfg(not(target_arch = "wasm32"))]
            pass: Instant::now(),
        }
    }

    /// Calls wake the window of `ctx` from now on.
    pub(crate) fn set_context(&mut self, ctx: &egui::Context) {
        if let Some(mut at) = self.wake.as_ref().and_then(|w| w.lock().ok()) {
            *at = ctx.clone();
        }
    }

    /// The window works on `name` for the person or for a call: agents who ask
    /// are told the same words as the person.
    pub(crate) fn work_begins(
        &self,
        lang: Lang,
        name: &str,
        progress: &Arc<kangal_core::progress::Progress>,
    ) {
        let activity = self.mailbox.activity();
        activity.window_works(lang, name, progress);
    }

    pub(crate) fn work_ends(&self) {
        self.mailbox.activity().window_rests();
    }

    /// Whether a call was handled since this was last asked.
    pub(crate) fn take_served(&mut self) -> bool {
        std::mem::take(&mut self.served)
    }

    fn take_next(&mut self) {
        if self.next.is_none() {
            self.next = self.inbox.try_recv().ok();
        }
    }

    /// Whether a call waits that needs no preview: the one being computed
    /// is out of date with it.
    pub(crate) fn outdates_preview(&mut self) -> bool {
        self.take_next();
        self.next
            .as_ref()
            .is_some_and(|call| only_fills(&call.message))
    }

    /// Whether the next waiting call waited long for this pass.
    pub fn late(&mut self) -> bool {
        self.take_next();
        #[cfg(not(target_arch = "wasm32"))]
        return (self.next.as_ref()).is_some_and(|call| call.posted.elapsed() > LATE);
        #[cfg(target_arch = "wasm32")]
        false
    }

    /// Opens the MCP port on 127.0.0.1 (`port` 0: any free port). If it
    /// cannot be opened, the status bar says so and nothing listens.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn listen(port: u16, ctx: &egui::Context) -> Remote {
        use kangal_core::name::WORD;
        use kangal_mcp::http;
        /// How long a request waits for the window.
        const TIMEOUT: Duration = Duration::from_secs(60);

        // Files an agent opens and saves stay inside one folder: --root DIR,
        // OPENKANGAL_MCP_ROOT, else the current directory (any local program
        // can connect to the port).
        let args: Vec<String> = std::env::args().skip(1).collect();
        let files = requested_root(&args, std::env::var(ROOT_VARIABLE).ok())
            .and_then(|root| kangal_mcp::storage::http_file_system(root.as_deref()));
        let files = match files {
            Ok(files) => files,
            Err(e) => {
                eprintln!("{WORD}: the MCP port stays closed: {e}");
                let mut remote = Remote::new(Box::new(kangal_mcp::storage::NoStorage), None);
                remote.status = Status::Failed(port);
                return remote;
            }
        };
        let guard = match kangal_mcp::guard::Guard::from_environment() {
            Ok(guard) => guard,
            Err(e) => {
                eprintln!("{WORD}: the MCP port stays closed: {e}");
                let mut remote = Remote::new(Box::new(kangal_mcp::storage::NoStorage), None);
                remote.status = Status::Failed(port);
                return remote;
            }
        };
        let who = match guard.asks_token() {
            true => "clients need the token",
            false => "anyone who can connect to it can drive this window",
        };
        let mut remote = Remote::new(Box::new(files), Some(ctx.clone()));
        let opened = http::bind(port).and_then(|listener| {
            let address = listener.local_addr()?;
            let mailbox = remote.mailbox();
            let dispatch: http::Dispatch = std::sync::Arc::new(move |a| mailbox.ask(a, TIMEOUT));
            http::spawn(listener, dispatch, guard)?;
            Ok(address)
        });
        remote.status = match opened {
            Ok(address) => {
                let url = http::url(address);
                eprintln!("{WORD}: MCP on {url} ({who})");
                Status::Listening(url)
            }
            Err(e) => {
                eprintln!("{WORD}: cannot open the MCP port 127.0.0.1:{port}: {e}");
                Status::Failed(port)
            }
        };
        remote
    }

    /// The recovery records the agent's tools list, recover and discard
    /// (`list_recovery`, ...); the window writes them.
    pub fn set_keeper(&mut self, keeper: Option<kangal_core::recovery::SharedKeeper>) {
        self.handler.borrow_mut().keeper = keeper;
    }

    /// Where messages for this remote are posted (the network threads post
    /// here too).
    pub fn mailbox(&self) -> Mailbox {
        self.mailbox.clone()
    }

    /// The next waiting call, when it is one for the worker.
    pub(crate) fn take_away(&mut self) -> Option<Away> {
        self.take_next();
        let away = |call: &Call| call.stopped().is_none() && may_take_long(&call.message);
        if !self.next.as_ref().is_some_and(away) {
            return None;
        }
        self.served = true;
        let handler = self.handler.clone();
        self.next.take().map(|call| Away { handler, call })
    }

    /// A pass that takes several calls in a row begins: that of a window
    /// that shows no frame (minimized or covered), whose answers need none.
    pub(crate) fn begin_pass(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.pass = Instant::now();
        }
    }

    /// After an answer such a pass stays a moment for the call that follows
    /// it.
    pub(crate) fn stay(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.next.is_none() {
            let left = BURST.saturating_sub(self.pass.elapsed());
            self.next = self.inbox.recv_timeout(NEXT_CALL.min(left)).ok();
        }
    }

    /// Handles the next waiting message against `session`, before the frame is
    /// laid out, so the frame shows its result: None when there is none, else
    /// whether it asked for a screenshot of this frame. The caller then ends a
    /// camera animation at once, so the picture shows where a view command
    /// (Bottom View, Fit All) lands, not the camera halfway, and takes no
    /// other message: it waits for its painted frame.
    pub(crate) fn serve_one(
        &mut self,
        ctx: &egui::Context,
        session: &mut Workspace,
    ) -> Option<bool> {
        let call = match self.next.take() {
            Some(call) => call,
            None => self.inbox.try_recv().ok()?,
        };
        if let Some(reply) = call.stopped() {
            let _ = call.reply.send(reply);
            return Some(false);
        }
        // Its client can stop it, as Cancel stops the user's own.
        let _shown = kangal_core::progress::install(call.progress.clone());
        self.served = true;
        // A preview put off (long_ops.rs) is part of what the answer tells.
        session.finish_preview();
        let mut screenshot = false;
        let outcome = (self.handler.borrow_mut()).handle_call(session, &call);
        match outcome {
            Outcome::Reply(reply) => {
                let _ = call.reply.send(reply);
            }
            Outcome::Screenshot(id, _) if ctx.input(|i| i.viewport().minimized) == Some(true) => {
                let told = kangal_mcp::screenshot_response(&id, Err(NO_PICTURE.to_owned()));
                let _ = call.reply.send(Some(told));
            }
            Outcome::Screenshot(id, scale) => {
                screenshot = true;
                let reply = call.reply;
                ctx.request_screenshot(move |image| {
                    let _ = reply.send(Some(screenshot_reply(&id, &image, scale)));
                });
            }
        }
        // Draw the result, and take the next message on the next frame.
        ctx.request_repaint();
        Some(screenshot)
    }

    /// The port in the status bar, left of the tool search box: the caller
    /// lays both out right to left, so the label takes only the room left and
    /// is cut short with "..." when it does not fit; its tooltip gives the
    /// whole address.
    pub fn status_bar(&self, ui: &mut egui::Ui, lang: Lang) {
        let (text, color) = match &self.status {
            Status::Local => return,
            Status::Listening(url) => (format!("{} {url}", tr(lang, "mcp_status")), None),
            Status::Failed(port) => (
                format!("{} ({port})", tr(lang, "mcp_failed")),
                Some(ui.visuals().warn_fg_color),
            ),
        };
        let hover = format!(
            "{text}

{}",
            tr(lang, "mcp_status_hover")
        );
        let text = match color {
            Some(color) => egui::RichText::new(text).color(color),
            None => egui::RichText::new(text),
        };
        ui.separator();
        ui.add(
            egui::Label::new(text)
                .truncate()
                .show_tooltip_when_elided(false),
        )
        .on_hover_text(hover);
    }

    /// Shows `url` as the port listened on, as [`Remote::listen`] does
    /// (layout tests).
    #[cfg(test)]
    pub fn set_listening(&mut self, url: &str) {
        self.status = Status::Listening(url.to_owned());
    }
}

/// What a screenshot call is told while the window is minimized.
const NO_PICTURE: &str = "the window is minimized, so there is no picture of it; every other \
     tool works meanwhile. render_shaded draws the document without the window; program_window \
     with action restore brings it back, over what the person is doing";

/// The answer to screenshot call `id` with the painted frame.
pub fn screenshot_reply(id: &serde_json::Value, image: &egui::ColorImage, scale: f64) -> String {
    let png = match smaller(image, scale) {
        Some(image) => encode_png(&image),
        None => encode_png(image),
    };
    kangal_mcp::screenshot_response(id, png.as_deref().map_err(Clone::clone))
}

/// `image` at `scale` of its size, each pixel the mean of those it covers;
/// `None` when it stays as it is.
fn smaller(image: &egui::ColorImage, scale: f64) -> Option<egui::ColorImage> {
    let [w, h] = image.size;
    let to = |n: usize| ((n as f64 * scale).round() as usize).clamp(1, n.max(1));
    let (nw, nh) = (to(w), to(h));
    if (nw, nh) == (w, h) || w == 0 || h == 0 {
        return None;
    }
    let mut pixels = Vec::with_capacity(nw * nh);
    for y in 0..nh {
        let rows = y * h / nh..((y + 1) * h).div_ceil(nh);
        for x in 0..nw {
            let columns = x * w / nw..((x + 1) * w).div_ceil(nw);
            let (mut sum, mut n) = ([0u32; 4], 0);
            for row in rows.clone() {
                for pixel in &image.pixels[row * w + columns.start..row * w + columns.end] {
                    for (s, c) in sum.iter_mut().zip(pixel.to_array()) {
                        *s += u32::from(c);
                    }
                    n += 1;
                }
            }
            let [r, g, b, a] = sum.map(|s| (s / n) as u8);
            pixels.push(egui::Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    Some(egui::ColorImage::new([nw, nh], pixels))
}

/// `image` as an RGB PNG (the window is opaque; alpha is dropped).
pub fn encode_png(image: &egui::ColorImage) -> Result<Vec<u8>, String> {
    let [width, height] = image.size;
    let mut rgb = Vec::with_capacity(width * height * 3);
    for pixel in &image.pixels {
        let [r, g, b, _] = pixel.to_srgba_unmultiplied();
        rgb.extend_from_slice(&[r, g, b]);
    }
    let mut out = Vec::new();
    let failed = |e: png::EncodingError| format!("could not encode the screenshot: {e}");
    let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(&rgb).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

/// A PNG of `size` pixels with red, green, blue and alpha, 300 to the inch.
#[cfg(not(target_arch = "wasm32"))]
pub fn encode_clear_png(rgba: &[u8], size: [u32; 2]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let failed = |e: png::EncodingError| format!("could not encode the picture: {e}");
    let mut encoder = png::Encoder::new(&mut out, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: 11811,
        yppu: 11811,
        unit: png::Unit::Meter,
    }));
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(rgba).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

/// The MCP port asked for on the command line (`--mcp-port PORT`,
/// `--mcp-port=PORT`) or, without it, in [`PORT_VARIABLE`]. `Err` when the
/// value is not a port.
#[cfg(not(target_arch = "wasm32"))]
pub fn requested_port(args: &[String], variable: Option<String>) -> Result<Option<u16>, String> {
    let parse = |v: &str| {
        v.trim()
            .parse::<u16>()
            .map_err(|_| format!("'{v}' is not a port number (0 to 65535; 0 = any free port)"))
    };
    for (i, a) in args.iter().enumerate() {
        if a == "--mcp-port" {
            return match args.get(i + 1) {
                Some(v) => parse(v).map(Some),
                None => Err("--mcp-port needs a port number".into()),
            };
        }
        if let Some(v) = a.strip_prefix("--mcp-port=") {
            return parse(v).map(Some);
        }
    }
    match variable {
        Some(v) if !v.trim().is_empty() => parse(&v).map(Some),
        _ => Ok(None),
    }
}

/// The folder for agents' files: `--root DIR` / `--root=DIR`, else
/// `OPENKANGAL_MCP_ROOT`; `None` means the current directory. `Err` when the
/// option has no value.
#[cfg(not(target_arch = "wasm32"))]
pub fn requested_root(args: &[String], variable: Option<String>) -> Result<Option<String>, String> {
    match kangal_mcp::storage::root_option(args)? {
        Some(root) => Ok(Some(root)),
        None => Ok(variable.filter(|v| !v.trim().is_empty())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_root_comes_from_the_option_or_the_environment() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(requested_root(&args(&[]), None), Ok(None));
        assert_eq!(requested_root(&args(&[]), Some(" ".into())), Ok(None));
        assert_eq!(
            requested_root(&args(&["--root", "a"]), Some("b".into())),
            Ok(Some("a".into()))
        );
        assert_eq!(
            requested_root(&args(&[]), Some("b".into())),
            Ok(Some("b".into()))
        );
        assert!(requested_root(&args(&["--root"]), None).is_err());
    }

    #[test]
    fn the_port_comes_from_the_option_or_the_environment() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(requested_port(&args(&[]), None), Ok(None));
        assert_eq!(requested_port(&args(&[]), Some(" ".into())), Ok(None));
        assert_eq!(
            requested_port(&args(&["--mcp-port", "8765"]), None),
            Ok(Some(8765))
        );
        assert_eq!(requested_port(&args(&["--mcp-port=0"]), None), Ok(Some(0)));
        assert_eq!(
            requested_port(&args(&[]), Some("9000".into())),
            Ok(Some(9000))
        );
        // The option wins over the environment.
        assert_eq!(
            requested_port(&args(&["--mcp-port", "1"]), Some("2".into())),
            Ok(Some(1))
        );
        assert!(requested_port(&args(&["--mcp-port"]), None).is_err());
        assert!(requested_port(&args(&["--mcp-port", "x"]), None).is_err());
        assert!(requested_port(&args(&[]), Some("70000".into())).is_err());
    }

    /// A button that computes goes to the worker like a command that does.
    #[test]
    fn a_button_that_computes_does_not_hold_the_window() {
        let press = |key: &str| {
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": "set_field", "arguments": {"key": key, "value": "press"}}})
            .to_string()
        };
        assert!(may_take_long(&press("f_ana_make_mesh")));
        assert!(may_take_long(&press("f_clash_apply")));
        assert!(only_fills(&press("f_length")));
    }

    /// Stopped while it stood in the queue of the worker: it is not begun.
    #[test]
    fn a_call_stopped_before_the_worker_took_it_is_not_begun() {
        let mut remote = Remote::new(Box::new(kangal_mcp::storage::NoStorage), None);
        let ask = |id: u32, method: &str, params: serde_json::Value| {
            serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
                .to_string()
        };
        let new = serde_json::json!({"name": "new_document", "arguments": {}});
        let waiting = remote.mailbox().start("a", &ask(1, "tools/call", new));
        let away = remote.take_away().expect("one for the worker");
        let stop = serde_json::json!({"name": "stop_calls", "arguments": {}});
        remote.mailbox().start("a", &ask(2, "tools/call", stop));
        let mut ws = Workspace::new();
        let before = ws.documents().len();
        away.run(&mut ws);
        assert_eq!(ws.documents().len(), before);
        let told = waiting.answer(&mut |_| true).expect("an answer");
        assert!(told.contains("cancelled"), "{told}");
    }

    #[test]
    fn a_screenshot_is_a_png_of_the_frame_size() {
        let mut image = egui::ColorImage::filled([7, 3], egui::Color32::from_rgb(10, 20, 30));
        image.pixels[0] = egui::Color32::RED;
        let reply: serde_json::Value =
            serde_json::from_str(&screenshot_reply(&serde_json::json!(5), &image, 1.0)).unwrap();
        assert_eq!(reply["id"], 5);
        let content = &reply["result"]["content"][0];
        assert_eq!(content["type"], "image");
        assert_eq!(content["mimeType"], "image/png");
        let bytes = kangal_mcp::base64::decode(content["data"].as_str().unwrap()).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut buf).unwrap();
        assert_eq!((frame.width, frame.height), (7, 3));
        assert_eq!(frame.color_type, png::ColorType::Rgb);
        assert_eq!(&buf[..6], &[255, 0, 0, 10, 20, 30]);
    }
}
