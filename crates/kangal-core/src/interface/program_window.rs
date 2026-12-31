// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window of the program itself, for who works without a mouse
//! (docs/design/interface-customize.md, "The window itself"): how large it
//! is, told by the front end each frame, and what it is asked to become. A
//! front end without a window tells nothing, and every order is refused.

use super::Interface;

/// The smallest size, in the units the bars are drawn in.
pub const SMALLEST: [f64; 2] = [800.0, 500.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProgramWindow {
    /// Width and height inside the frame.
    pub size: [f64; 2],
    pub maximized: bool,
    /// The size of the screen it is on, where the system tells it.
    pub screen: Option<[f64; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowOrder {
    /// This size, no longer maximized.
    Size([f64; 2]),
    Maximized(bool),
}

/// How the canvas of a graph and the 3D view share the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanvasFill {
    /// Side by side.
    #[default]
    Split,
    /// The canvas fills the window.
    Whole,
    /// The 3D view fills the window; the canvas is a strip at its edge.
    Strip,
}

impl CanvasFill {
    pub const ALL: [CanvasFill; 3] = [CanvasFill::Split, CanvasFill::Whole, CanvasFill::Strip];

    /// The name an agent gives.
    pub fn key(self) -> &'static str {
        match self {
            CanvasFill::Split => "split",
            CanvasFill::Whole => "whole",
            CanvasFill::Strip => "strip",
        }
    }
}

/// The canvas as it was drawn last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GraphCanvas {
    pub fill: CanvasFill,
    /// It is that of a design graph, which has no 3D view to share with.
    pub alone: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct WindowDesk {
    canvas: Option<GraphCanvas>,
    canvas_order: Option<CanvasFill>,
    now: Option<ProgramWindow>,
    order: Option<WindowOrder>,
    close_tools: bool,
}

impl Interface {
    /// The window as it was drawn last; none without one.
    pub fn program_window(&self) -> Option<ProgramWindow> {
        self.desk.now
    }

    pub fn note_program_window(&mut self, now: Option<ProgramWindow>) {
        self.desk.now = now;
    }

    /// Asks the window to change, or says why it cannot.
    pub fn order_window(&mut self, order: WindowOrder) -> Result<(), String> {
        let now = self.desk.now.ok_or("the program runs without a window")?;
        if let WindowOrder::Size(size) = order {
            let most = now.screen.unwrap_or([f64::INFINITY; 2]);
            let fits = |i: usize| size[i] >= SMALLEST[i] && size[i] <= most[i];
            if !size.iter().all(|v| v.is_finite()) || !(fits(0) && fits(1)) {
                let [w, h] = SMALLEST;
                let to = now.screen.map(|[w, h]| format!(" and at most {w} x {h}"));
                let to = to.unwrap_or_default();
                return Err(format!("the window is at least {w} x {h}{to}"));
            }
        }
        self.desk.order = Some(order);
        Ok(())
    }

    pub fn take_window_order(&mut self) -> Option<WindowOrder> {
        self.desk.order.take()
    }

    /// The canvas of a graph as it was drawn last; none while none shows.
    pub fn graph_canvas(&self) -> Option<GraphCanvas> {
        self.desk.canvas
    }

    pub fn note_graph_canvas(&mut self, now: Option<GraphCanvas>) {
        self.desk.canvas = now;
    }

    /// Asks the canvas to share the window so, or says why it cannot.
    pub fn order_canvas(&mut self, fill: CanvasFill) -> Result<(), String> {
        let now = self.desk.canvas.ok_or("no graph canvas is shown")?;
        if now.alone && fill != CanvasFill::Whole {
            return Err("a design graph has no 3D view beside it: its canvas is whole".into());
        }
        self.desk.canvas_order = Some(fill);
        Ok(())
    }

    pub fn take_canvas_order(&mut self) -> Option<CanvasFill> {
        self.desk.canvas_order.take()
    }

    /// Asks for the windows of tools that lie over the model to be closed:
    /// macros, plugins, the tool library and Customize. Dialogs of commands
    /// are not among them.
    pub fn close_tool_windows(&mut self) {
        self.window = None;
        self.macro_window = None;
        self.plugin_window = false;
        self.desk.close_tools = true;
    }

    /// Whether that was asked, once.
    pub fn take_close_tools(&mut self) -> bool {
        std::mem::take(&mut self.desk.close_tools)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_takes_only_a_size_it_can_have() {
        let mut i = Interface::default();
        let size = |w: f64, h: f64| WindowOrder::Size([w, h]);
        assert!(i.order_window(size(1000.0, 700.0)).is_err(), "no window");
        i.note_program_window(Some(ProgramWindow {
            size: [1280.0, 800.0],
            maximized: false,
            screen: Some([1920.0, 1080.0]),
        }));
        for (w, h) in [(300.0, 700.0), (4000.0, 700.0), (1000.0, f64::NAN)] {
            assert!(i.order_window(size(w, h)).is_err(), "{w} x {h}");
        }
        assert_eq!(i.take_window_order(), None);
        i.order_window(size(1000.0, 700.0)).unwrap();
        assert_eq!(i.take_window_order(), Some(size(1000.0, 700.0)));
        assert_eq!(i.take_window_order(), None, "once");
    }
}
