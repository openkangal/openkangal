// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window the application lives in (docs/design/renderer.md "A lost
//! device"). When the graphics device is lost (a driver reset, a graphics
//! card taken away) nothing the window drew can be drawn again: it closes
//! and another one opens on a new device, with the same application in it.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use super::App;
use eframe::egui;
use eframe::egui_wgpu::RenderState;
use kangal_core::i18n::tr;
use kangal_core::platform::now_ms;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// The application between one window and the next.
pub type Kept = Rc<RefCell<Option<Box<App>>>>;

/// A window whose device goes this soon is not opened again: the next would
/// go the same way.
const TOO_SOON: Duration = Duration::from_secs(20);

/// What an application needs to go on in another window.
pub(crate) struct Reopen {
    /// When it opened, in milliseconds of the platform's timer; `None`
    /// where there is none (`std::time::Instant` panics in a browser).
    opened: Option<f64>,
    /// This window closes for another one to open.
    pub wanted: bool,
}

impl Reopen {
    /// For a window opened `ago`.
    fn new(ago: Duration) -> Reopen {
        let opened = now_ms().map(|now| now - ago.as_secs_f64() * 1000.0);
        Reopen {
            opened,
            wanted: false,
        }
    }

    /// Whether the window has been open long enough for the next one to
    /// last. Never known without a timer: then the painter goes on.
    fn has_lasted(&self) -> bool {
        let open = now_ms().zip(self.opened).map(|(now, since)| now - since);
        open.is_some_and(|ms| ms > TOO_SOON.as_secs_f64() * 1000.0)
    }
}

/// The application in a window; put into `kept` when the window goes and
/// another is to open.
pub struct Window {
    app: Option<Box<App>>,
    kept: Kept,
    /// Set once the window is there with the application in it.
    opened: Rc<Cell<bool>>,
    arriving: Option<Arriving>,
}

/// The first picture of a window that follows another one.
///
/// Decision: it says in words what goes on, and only the next one makes what
/// the 3D view is drawn with. That and the first upload of a large model can
/// take long on a card whose driver has just started anew, and a window that is
/// not painted yet is not even seen.
struct Arriving {
    device: Option<RenderState>,
    /// The number of the frame with the words, and the passes since.
    frame: Option<u64>,
    passes: u32,
}

impl Window {
    /// The application kept, in this new window, or a new one that listens
    /// to agents on `port`.
    /// `opened` is set once the window can be used.
    pub fn open(
        cc: &eframe::CreationContext<'_>,
        kept: Kept,
        port: Option<u16>,
        opened: Rc<Cell<bool>>,
    ) -> Window {
        #[cfg(target_arch = "wasm32")]
        let _ = port;
        let before = kept.borrow_mut().take();
        // In the window before anything is made for it: what fails on the
        // way leaves the application where it was (`Drop`).
        let mut window = Window {
            app: before,
            kept,
            opened,
            arriving: None,
        };
        match &mut window.app {
            Some(app) => {
                app.moved_to(cc);
                window.arriving = Some(Arriving {
                    device: cc.wgpu_render_state.clone(),
                    frame: None,
                    passes: 0,
                });
            }
            None => {
                #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
                let mut app = Box::new(App::new(cc));
                #[cfg(not(target_arch = "wasm32"))]
                app.open_given(&files_given(std::env::args().skip(1)));
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(port) = port {
                    app.set_remote(crate::remote::Remote::listen(port, &cc.egui_ctx));
                }
                window.app = Some(app);
                window.is_there();
            }
        }
        window
    }

    /// From here on the window is one like any other. Before, what fails in
    /// it leaves the application to a program started anew (next_window.rs).
    fn is_there(&mut self) {
        if let Some(app) = &mut self.app {
            app.reopen = Some(Reopen::new(Duration::ZERO));
        }
        self.opened.set(true);
    }

    /// True while the window shows only the words of [`Arriving`].
    fn arrives(&mut self, ctx: &egui::Context) -> bool {
        let Some(arriving) = &mut self.arriving else {
            return false;
        };
        let now = ctx.cumulative_frame_nr();
        let first = *arriving.frame.get_or_insert(now);
        arriving.passes += 1;
        // A hidden window has passes and no frames.
        if now == first && arriving.passes < 4 {
            ctx.request_repaint();
            return true;
        }
        let device = arriving.device.take();
        self.arriving = None;
        if let Some(app) = &mut self.app {
            app.use_gpu(ctx, device.as_ref());
        }
        self.is_there();
        say("the 3D view is ready to draw in the new window");
        false
    }

    /// The device is gone and another window follows: nothing more is drawn
    /// here.
    ///
    /// Decision: an empty frame, not a last whole one. egui's renderer
    /// panics when it takes triangles to a device that is gone, and with none
    /// to take it has nothing to refuse.
    fn gives_way(&mut self, ctx: &egui::Context) -> bool {
        let gives_way = self.app.as_mut().is_some_and(|app| app.gives_way());
        if gives_way {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
        gives_way
    }
}

/// A line of the log with its time, whatever the filter: where the time goes
/// between two windows is seen nowhere else.
fn say(what: &str) {
    kangal_core::diag::logger::always(kangal_core::name::WORD, what);
}

/// The words of a window that has just opened after another one.
fn words(ui: &mut egui::Ui, text: &str) {
    egui::CentralPanel::default().show(ui, |ui| {
        ui.centered_and_justified(|ui| ui.label(egui::RichText::new(text).size(18.0)));
    });
}

/// The documents named on the command line, as a double click on a file
/// names one: what is neither an option nor the value of one.
#[cfg(not(target_arch = "wasm32"))]
fn files_given(args: impl Iterator<Item = String>) -> Vec<String> {
    options_and_files(args).1
}

/// The rest of the command line: the options with their values.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn options_given(args: impl Iterator<Item = String>) -> Vec<String> {
    options_and_files(args).0
}

#[cfg(not(target_arch = "wasm32"))]
fn options_and_files(args: impl Iterator<Item = String>) -> (Vec<String>, Vec<String>) {
    let mut options = Vec::new();
    let mut files = Vec::new();
    let mut value = false;
    for a in args {
        if std::mem::take(&mut value) {
            options.push(a);
        } else if a.starts_with("--") {
            value = matches!(a.as_str(), "--mcp-port" | "--root");
            options.push(a);
        } else {
            files.push(a);
        }
    }
    (options, files)
}

#[cfg(not(target_arch = "wasm32"))]
impl App {
    /// Opens the documents at `files`, as File > Open does.
    fn open_given(&mut self, files: &[String]) {
        for file in files {
            let whole = std::path::absolute(file).map(|p| p.to_string_lossy().into_owned());
            let location = whole.unwrap_or_else(|_| file.clone());
            match self.files.read(&location) {
                Some(text) => self.open_text(text, Some(location)),
                None => self.session.file_failed(),
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #[test]
    fn the_files_given_are_what_is_no_option() {
        let args = ["--mcp-port", "8765", "a b.kpart", "--root=x", "c.kproduct"];
        let files = super::files_given(args.map(String::from).into_iter());
        assert_eq!(files, ["a b.kpart", "c.kproduct"]);
        let options = super::options_given(args.map(String::from).into_iter());
        assert_eq!(options, ["--mcp-port", "8765", "--root=x"]);
    }
}

#[cfg(test)]
impl Window {
    /// A window opened `ago` with `app` in it.
    pub(crate) fn with_app(mut app: App, kept: Kept, ago: Duration) -> Window {
        app.reopen = Some(Reopen::new(ago));
        Window {
            app: Some(Box::new(app)),
            kept,
            opened: Rc::default(),
            arriving: None,
        }
    }
}

impl Drop for Window {
    /// Also on the way out of a panic: drawing on a device that is gone can
    /// end so.
    fn drop(&mut self) {
        if let Some(mut app) = self.app.take().filter(|app| app.opens_again()) {
            // Still so when the next window fails while it takes over, which
            // forgets the device.
            if let Some(reopen) = &mut app.reopen {
                reopen.wanted = true;
            }
            *self.kept.borrow_mut() = Some(app);
        }
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.arrives(ctx) || self.gives_way(ctx) {
            return;
        }
        if let Some(app) = &mut self.app {
            app.logic(ctx, frame);
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(app) = &mut self.app {
            app.raw_input_hook(ctx, raw_input);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let Some(app) = &mut self.app else {
            return;
        };
        if self.arriving.is_some() {
            words(ui, tr(app.session.lang, "note_gpu_reopening"));
        } else if !app.gives_way() {
            app.ui(ui, frame);
            #[cfg(not(target_arch = "wasm32"))]
            app.has_drawn(ui.ctx());
        }
    }
}

impl App {
    /// Whether another window can take over from this one.
    fn can_reopen(&self) -> bool {
        self.reopen
            .as_ref()
            .is_some_and(|r| r.wanted || r.has_lasted())
    }

    /// Whether another window is to open with this application in it: it
    /// asked for one, or its device went and it had no frame to ask in.
    fn opens_again(&self) -> bool {
        let lost = self.gpu_health.as_ref().is_some_and(|h| h.is_lost());
        self.reopen.as_ref().is_some_and(|r| r.wanted) || (lost && self.can_reopen())
    }

    /// Whether this window closes for another one because its device is gone.
    fn gives_way(&mut self) -> bool {
        let lost = self.gpu_health.as_ref().is_some_and(|h| h.is_lost());
        if lost {
            self.leave_window();
        }
        self.reopen.as_ref().is_some_and(|r| r.wanted)
    }

    /// Gives back all that is on the device of the window that is gone.
    ///
    /// Decision: before the next window opens, not in it. The system gives a
    /// program one device for each card; while something holds on to a lost one
    /// it makes no other, and the next window had to take a slower way to the
    /// card.
    pub(super) fn let_go_of_device(&mut self) {
        self.viewport.leave_window();
        self.pictures = Default::default();
        let Some(device) = self.render_state.take() else {
            return;
        };
        // Decision: on a thread of its own, and waited for two seconds only. A
        // driver may be asked here to end work it will never end, and that wait
        // has no limit.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (gone, wait) = std::sync::mpsc::channel();
            let name = std::thread::Builder::new().name("lost device".into());
            let started = name.spawn(move || {
                drop(device);
                let _ = gone.send(());
            });
            let given = started.is_ok() && wait.recv_timeout(Duration::from_secs(2)).is_ok();
            say(match given {
                true => "the lost graphics device is given back",
                false => "the lost graphics device is still held by its driver",
            });
        }
        #[cfg(target_arch = "wasm32")]
        drop(device);
    }

    /// The graphics device is gone: closes the window for another one to
    /// open. False where that cannot be; the painter goes on drawing then.
    pub(super) fn leave_window(&mut self) -> bool {
        let can = self.can_reopen();
        if let Some(r) = self.reopen.as_mut().filter(|_| can) {
            r.wanted = true;
        }
        can
    }

    /// Goes on in the window of `cc`: what belonged to the one before is
    /// made again, but for what the 3D view is drawn with ([`Window::arrives`]).
    pub(crate) fn moved_to(&mut self, cc: &eframe::CreationContext<'_>) {
        let ctx = &cc.egui_ctx;
        crate::fonts::install(ctx);
        ctx.set_theme(egui::Theme::Dark);
        self.look = Default::default();
        // The textures; those of lists went with the window's own state.
        self.pictures = Default::default();
        self.study_map.leave_window();
        self.jobs.leave_window();
        if self.jobs.on_worker() {
            self.compute_beside(ctx);
        }
        self.search.flash = None;
        self.title.clear();
        self.full = false;
        self.files.set_context(ctx);
        if let Some(remote) = &mut self.remote {
            remote.set_context(ctx);
        }
        self.viewport.leave_window();
        self.gpu_health = None;
        self.session.display_failed("note_gpu_reopened");
    }
}
