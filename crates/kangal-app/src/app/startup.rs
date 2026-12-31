// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creating the window: files, preferences, the remote port and the GPU
//! watch.

use super::*;

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // A debug build stops here when a module left a command without its
        // icon (the core checks its own tables when they are built).
        crate::icons::check();
        Self::with_context(cc, files::platform())
            .with_prefs(prefs::platform())
            .with_recovery(recovery_ui::platform_store())
            .with_kept_geometry()
    }

    /// Keeps the computed geometry of parts in the user's cache folder, so
    /// that they open at once (docs/design/kept-geometry.md). A browser has
    /// none: there every opening computes.
    fn with_kept_geometry(self) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let this = {
            let mut app = self;
            let store = kangal_mcp::geometry_store::user();
            app.session.set_kept_geometry(store);
            app
        };
        #[cfg(target_arch = "wasm32")]
        let this = self;
        this
    }

    /// Keeps user preferences in `prefs` and applies the ones stored there.
    pub fn with_prefs(mut self, prefs: Box<dyn prefs::Prefs>) -> Self {
        self.prefs = prefs;
        self.load_prefs();
        self
    }

    /// The application for an eframe context: dark theme, and the GPU renderer
    /// for the 3D view when wgpu is available.
    pub fn with_context(cc: &eframe::CreationContext<'_>, files: Box<dyn FileIo>) -> Self {
        crate::fonts::install(&cc.egui_ctx);
        #[cfg(not(test))]
        crate::fonts::draw_missing_as_boxes(&cc.egui_ctx);
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        let mut files = files;
        files.set_context(&cc.egui_ctx);
        let mut app = Self::with_files(files);
        // The desktop runs long operations on a worker thread, the web
        // build where it is (long_ops.rs). So do tests, whose next click does
        // not wait as a person does; those of the worker turn it on.
        #[cfg(not(any(target_arch = "wasm32", test)))]
        {
            app.jobs = long_ops::Jobs::worker();
            app.compute_beside(&cc.egui_ctx);
        }
        app.use_gpu(&cc.egui_ctx, cc.wgpu_render_state.as_ref());
        app
    }

    /// Draws the 3D view with the device of the window of `ctx`, when there
    /// is one.
    pub(super) fn use_gpu(
        &mut self,
        ctx: &egui::Context,
        device: Option<&eframe::egui_wgpu::RenderState>,
    ) {
        if let Some(render_state) = device {
            // For bug reports (docs/design/diagnostics.md).
            let info = render_state.adapter.get_info();
            kangal_core::diag::set_info(
                "gpu",
                format!(
                    "{} ({:?}, {:?}, driver {} {})",
                    info.name, info.device_type, info.backend, info.driver, info.driver_info
                ),
            );
            kangal_core::diag::logger::always(
                kangal_core::name::WORD,
                &format!("graphics adapter: {} ({:?})", info.name, info.backend),
            );
            let health = crate::gpu::Health::new(ctx);
            match crate::gpu::init(render_state, &health) {
                Ok(()) => {
                    self.viewport.enable_gpu();
                    self.render_state = Some(render_state.clone());
                }
                Err(e) => {
                    log::error!("GPU objects could not be created: {e}");
                    self.session.display_failed("note_gpu_error");
                }
            }
            self.watch_gpu(health);
        }
    }

    /// Takes GPU failures from `health`: when the card is full the view hands
    /// it less, on another one the 3D view draws with the
    /// painter from then on and the status bar says why. A lost device takes
    /// the window with it, where another can open (window.rs).
    pub(crate) fn watch_gpu(&mut self, health: crate::gpu::Health) {
        self.gpu_health = Some(health);
    }

    pub(super) fn check_gpu(&mut self) {
        let failure = self.gpu_health.as_ref().and_then(|h| h.take_failure());
        if let Some(key) = failure {
            if key == "note_gpu_lost" && self.leave_window() {
                return;
            }
            if key == "note_gpu_full" && self.viewport.draw_less() {
                self.session.display_failed(key);
                return;
            }
            self.viewport.disable_gpu();
            let painted = match key {
                "note_gpu_full" => "note_gpu_error",
                other => other,
            };
            self.session.display_failed(painted);
        }
    }

    pub fn with_files(files: Box<dyn FileIo>) -> Self {
        App {
            session: {
                let mut ws = Workspace::new();
                ws.set_vault_user(&kangal_mcp::storage::os_user(), None);
                ws
            },
            doc_views: Default::default(),
            viewport: Viewport::default(),
            sheet_canvas: sheet_canvas::SheetCanvas::default(),
            artisan_canvas: Default::default(),
            study_map: Default::default(),
            carried: None,
            tree_drag: None,
            files,
            title: String::new(),
            collapsed: HashSet::new(),
            tree_memory: Default::default(),
            expanded_sketches: HashSet::new(),
            tree_zoom: 1.0,
            remote: None,
            bar: value_bar::ValueBar::default(),
            settings: tool_settings::SettingsWindow::default(),
            dialog_rect: egui::Rect::NOTHING,
            dialog_keys: Default::default(),
            held_input: Default::default(),
            tool_keyboard: Default::default(),
            library: tool_library::ToolLibrary::default(),
            search: tool_search::ToolSearch::default(),
            recent_colours: colour_picker::Recent::default(),
            formula_edit: Default::default(),
            shortcut_ui: shortcut_editor::ShortcutUi::default(),
            command_menu: Default::default(),
            // Tests and snapshots must not read or write the user's files.
            prefs: Box::new(prefs::MemoryPrefs::default()),
            stored_ribbon: kangal_core::ribbon::RibbonPins::default(),
            full: false,
            gpu_health: None,
            reopen: None,
            print_url: None,
            picture: None,
            render_state: None,
            recovery: Default::default(),
            docking: toolbar_dock::Docking::default(),
            look: Default::default(),
            customize: Default::default(),
            macros: Default::default(),
            plugins: Default::default(),
            panes: Default::default(),
            pictures: Default::default(),
            site: Default::default(),
            messages: Default::default(),
            first_levels: None,
            tree_followed: None,
            tree_on_panel: false,
            tree_room: Default::default(),
            tree_finder: Default::default(),
            tree_seen: None,
            jobs: long_ops::Jobs::default(),
        }
    }

    /// Lets an agent drive this window through `remote` (remote.rs).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn set_remote(&mut self, remote: crate::remote::Remote) {
        let mut remote = remote;
        remote.set_keeper(self.recovery_keeper());
        self.remote = Some(remote);
    }
}

/// A press and its release on the same spot are a click however long apart
/// they are, as on the desktop. egui times a press by the frames that see it:
/// with a 0.8 s limit, a slow frame (a debug build, a preview being built, a
/// loaded machine) between press and release turned a single click into
/// nothing, so buttons, check boxes and combo boxes needed two.
pub(super) fn click_without_time_limit(ctx: &egui::Context) {
    if ctx.options(|o| o.input_options.max_click_duration.is_finite()) {
        ctx.options_mut(|o| o.input_options.max_click_duration = f64::INFINITY);
    }
}
