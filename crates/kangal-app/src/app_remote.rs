// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window driven through MCP (remote.rs): messages posted to the same
//! mailbox the network threads post to are handled by the `App` on its next
//! frames against its live session, the window shows the result, and the user
//! can act between two calls.

use super::tests::{harness, on_xy, press};
use super::*;
use crate::remote::Remote;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;
use kangal_mcp::mailbox::Mailbox;
use kangal_mcp::storage::MemoryStorage;
use serde_json::{json, Value};
use std::sync::mpsc::Receiver;

fn attach(h: &mut Harness<'static, App>) -> Mailbox {
    let remote = Remote::new(Box::new(MemoryStorage::default()), None);
    let mailbox = remote.mailbox();
    h.state_mut().set_remote(remote);
    mailbox
}

/// Runs frames until `answer` arrives and the workspace is back (at most 20,
/// beside those a call on the worker takes).
fn wait(h: &mut Harness<'static, App>, answer: &Receiver<Option<String>>) -> Option<String> {
    let since = std::time::Instant::now();
    let (mut frames, mut told) = (0, None);
    while frames < 20 && since.elapsed().as_secs() < 60 {
        h.run_steps(1);
        told = told.or_else(|| answer.try_recv().ok());
        if h.state().jobs.away() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            continue;
        }
        if let Some(reply) = told {
            return reply;
        }
        frames += 1;
    }
    panic!("no answer after {frames} frames");
}

/// One tool call, answered by the app; returns the result object.
fn tool(h: &mut Harness<'static, App>, mailbox: &Mailbox, name: &str, args: Value) -> Value {
    let message = json!({"jsonrpc": "2.0", "id": name, "method": "tools/call", "params": {"name": name, "arguments": args}});
    let answer = mailbox.post(&message.to_string());
    let reply: Value =
        serde_json::from_str(&wait(h, &answer).expect("a call is answered")).unwrap();
    assert_eq!(reply["id"], name);
    reply["result"].clone()
}

fn ok(h: &mut Harness<'static, App>, mailbox: &Mailbox, name: &str, args: Value) -> Value {
    let result = tool(h, mailbox, name, args);
    assert_eq!(result["isError"], false, "{name}: {result}");
    let text = result["content"][0]["text"].as_str().unwrap();
    serde_json::from_str(text).unwrap_or(Value::String(text.to_owned()))
}

fn rectangle_by_mcp(h: &mut Harness<'static, App>, m: &Mailbox) {
    ok(h, m, "run_command", json!({"command": "sketch"}));
    ok(h, m, "click_feature", json!({"feature": "xy plane"}));
    ok(h, m, "run_command", json!({"command": "rectangle"}));
    ok(h, m, "sketch_point", json!({"x": 0, "y": 0}));
    ok(h, m, "sketch_point", json!({"x": 40, "y": 20}));
    ok(h, m, "run_command", json!({"command": "exit_sketch"}));
}

#[test]
fn mcp_calls_drive_the_live_window() {
    let mut h = harness();
    let m = attach(&mut h);
    let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}});
    let answer = m.post(&init.to_string());
    let reply: Value = serde_json::from_str(&wait(&mut h, &answer).unwrap()).unwrap();
    assert_eq!(reply["result"]["serverInfo"]["name"], "openkangal");
    // A notification is taken and not answered.
    let answer = m.post(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    assert_eq!(wait(&mut h, &answer), None);
    // The window's handler lists the screenshot tool.
    let answer = m.post(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    assert!(wait(&mut h, &answer).unwrap().contains("\"screenshot\""));

    assert!(h.query_by_label("Pad.1").is_none());
    rectangle_by_mcp(&mut h, &m);
    ok(&mut h, &m, "run_command", json!({"command": "pad"}));
    // The dialog the agent opened is in the window.
    h.run_steps(2);
    assert!(h.query_by_label("Pad Definition").is_some());
    ok(
        &mut h,
        &m,
        "set_field",
        json!({"key": "f_length", "value": 10}),
    );
    let summary = ok(&mut h, &m, "ok", json!({}));
    assert!(
        summary.to_string().contains("added solid PartBody"),
        "{summary}"
    );
    h.run_steps(2);
    // The tree of the window shows the new pad.
    assert!(h.query_by_label("Pad.1").is_some());

    // Camera requests are not dropped (headless = false): the real viewport
    // turns to the top view, where a point above the origin hides it.
    let above = kangal_core::DVec3::new(0.0, 0.0, 10.0);
    let apart = |h: &Harness<'static, App>| {
        let vp = &h.state().viewport;
        (vp.screen_of(above) - vp.screen_of(kangal_core::DVec3::ZERO)).length()
    };
    assert!(apart(&h) > 1.0);
    ok(&mut h, &m, "run_command", json!({"command": "view_top"}));
    h.run_steps(90);
    assert!(apart(&h) < 0.5, "the view turned: {}", apart(&h));
}

#[test]
fn the_user_and_the_agent_take_turns() {
    let mut h = harness();
    let m = attach(&mut h);
    // The user starts the sketch with the mouse; the agent draws in it.
    press(&mut h, "Sketch");
    press(&mut h, "xy plane");
    h.run_steps(60);
    let state = ok(&mut h, &m, "get_state", json!({}));
    assert_eq!(state["workbench"], "sketcher");
    ok(&mut h, &m, "run_command", json!({"command": "rectangle"}));
    ok(&mut h, &m, "sketch_point", json!({"x": 0, "y": 0}));
    // The user clicks the second corner in the view.
    let corner = on_xy(&h, 40.0, 20.0);
    super::tests::click_at(&mut h, corner);
    let state = ok(&mut h, &m, "get_state", json!({}));
    let lines = state["sketch"]["elements"].as_array().unwrap().len();
    assert_eq!(lines, 4, "the user's click closed the agent's rectangle");
    // The agent leaves the sketch and starts Pad; the user presses OK.
    ok(&mut h, &m, "run_command", json!({"command": "exit_sketch"}));
    ok(&mut h, &m, "run_command", json!({"command": "pad"}));
    h.run_steps(2);
    press(&mut h, "OK");
    let state = ok(&mut h, &m, "get_state", json!({}));
    assert!(
        state["active_command"].is_null(),
        "{}",
        state["active_command"]
    );
    assert!(state["tree"].to_string().contains("Pad.1"));
}

#[test]
fn mcp_files_use_the_given_path_and_never_the_dialogs() {
    let files = crate::files::MemoryFiles::default();
    let mut h = super::tests::harness_with(files.clone());
    let m = attach(&mut h);
    rectangle_by_mcp(&mut h, &m);
    // The memory storage of the remote takes the file; the app's own FileIo
    // (standing in for the dialogs) is not asked.
    let summary = ok(&mut h, &m, "save_file", json!({"path": "agent.kpart"}));
    assert!(
        summary.to_string().contains("saved agent.kpart"),
        "{summary}"
    );
    assert!(files.stored.borrow().is_none());
    // What cannot be read is the agent's matter: no box before the person.
    let result = tool(&mut h, &m, "open_file", json!({"path": "nope.kpart"}));
    assert_eq!(result["isError"], json!(true), "{result}");
    assert!(result.to_string().contains("no such file"), "{result}");
    assert_eq!(h.state().session.notice, None);
    // Without a path the agent gets a hint instead of a dialog.
    let result = tool(&mut h, &m, "run_command", json!({"command": "save_as"}));
    assert!(
        result.to_string().contains("save_file with a path"),
        "{result}"
    );
    assert!(files.stored.borrow().is_none());
    // The user's Save still goes through FileIo.
    super::tests::menu(&mut h, "File", "Save As...");
    h.run_steps(2);
    assert!(files.stored.borrow().is_some());
}

#[cfg(not(feature = "snapshots"))]
#[test]
fn a_screenshot_is_answered_when_the_frame_arrives() {
    let mut h = harness();
    let m = attach(&mut h);
    let answer = m.post(
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"screenshot","arguments":{}}}"#,
    );
    h.run_steps(1);
    // The call asked egui for a picture of the frame; no answer until then.
    let callback = h.output().viewport_output[&egui::ViewportId::ROOT]
        .commands
        .iter()
        .find_map(|c| match c {
            egui::ViewportCommand::Screenshot(callback) => Some(callback.clone()),
            _ => None,
        })
        .expect("a screenshot was requested");
    assert!(answer.try_recv().is_err());
    // The integration delivers the frame (here a synthetic one).
    let image = egui::ColorImage::filled([12, 8], egui::Color32::from_rgb(1, 2, 3));
    callback.complete(std::sync::Arc::new(image));
    let reply: Value = serde_json::from_str(&answer.try_recv().unwrap().unwrap()).unwrap();
    assert_eq!(reply["id"], 3);
    let content = &reply["result"]["content"][0];
    assert_eq!(content["type"], "image");
    let png = kangal_mcp::base64::decode(content["data"].as_str().unwrap()).unwrap();
    let info = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .unwrap()
        .info()
        .clone();
    assert_eq!((info.width, info.height), (12, 8));
    // The app goes on handling calls meanwhile.
    ok(&mut h, &m, "get_state", json!({}));
}

/// With a renderer (feature `snapshots`) the harness paints the real frame.
#[cfg(feature = "snapshots")]
#[test]
fn a_screenshot_is_the_rendered_window() {
    let mut h = harness();
    let m = attach(&mut h);
    rectangle_by_mcp(&mut h, &m);
    let result = tool(&mut h, &m, "screenshot", json!({}));
    let content = &result["content"][0];
    assert_eq!(content["mimeType"], "image/png");
    let png = kangal_mcp::base64::decode(content["data"].as_str().unwrap()).unwrap();
    let info = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .unwrap()
        .info()
        .clone();
    let ppp = h.ctx.pixels_per_point();
    assert_eq!(
        (info.width, info.height),
        ((1280.0 * ppp) as u32, (800.0 * ppp) as u32)
    );
}

/// The MCP address sits left of the tool search box and never runs under it,
/// even in a narrow window where it has to be cut short.
#[test]
fn the_mcp_address_in_the_status_bar_keeps_clear_of_the_tool_search() {
    for width in [1280.0, 760.0] {
        let mut h = super::tests::harness_sized(
            crate::files::MemoryFiles::default(),
            egui::vec2(width, 800.0),
        );
        let mut remote = Remote::new(Box::new(MemoryStorage::default()), None);
        remote.set_listening("http://127.0.0.1:18765/mcp");
        h.state_mut().set_remote(remote);
        h.run_steps(3);
        let label = h
            .get_by(|n| {
                n.role() == egui::accesskit::Role::Label
                    && n.value().is_some_and(|v| v.starts_with("MCP: http://"))
            })
            .rect();
        let search = h.get_by_label("Search tools").rect();
        assert!(
            label.max.x <= search.min.x + 0.5,
            "width {width}: the MCP label {label:?} runs under the search box {search:?}"
        );
        assert!(label.min.x >= 0.0 && label.max.x <= width, "{label:?}");
    }
}

/// A screenshot right after a view command shows the view asked for, not the
/// camera halfway through its turn.
#[test]
fn a_screenshot_after_a_view_command_waits_for_no_animation() {
    let mut h = harness();
    let m = attach(&mut h);
    rectangle_by_mcp(&mut h, &m);
    ok(&mut h, &m, "run_command", json!({"command": "view_bottom"}));
    assert!(
        h.state().viewport.animating(),
        "the camera turns over frames"
    );
    let _answer = m.post(
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"screenshot","arguments":{}}}"#,
    );
    h.run_steps(1);
    assert!(
        !h.state().viewport.animating(),
        "the frame of the screenshot shows the camera at rest"
    );
}

/// In the real app the messages are taken in `logic`, before the frame is laid
/// out; a screenshot taken there ends the animation as well.
#[test]
fn a_screenshot_served_before_the_frame_also_waits_for_no_animation() {
    let mut h = harness();
    let m = attach(&mut h);
    rectangle_by_mcp(&mut h, &m);
    ok(&mut h, &m, "run_command", json!({"command": "view_bottom"}));
    assert!(h.state().viewport.animating());
    let _answer = m.post(
        r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"screenshot","arguments":{}}}"#,
    );
    // What eframe's `logic` does before the frame.
    let ctx = h.ctx.clone();
    h.state_mut().serve_remote(&ctx);
    h.run_steps(1);
    assert!(
        !h.state().viewport.animating(),
        "the frame of the screenshot shows the camera at rest"
    );
}

/// One pass of eframe's `logic` for a minimized window, which paints
/// nothing.
fn minimized_pass(h: &mut Harness<'static, App>) {
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .minimized = Some(true);
    ctx.begin_pass(input);
    h.state_mut().serve_remote_logic(&ctx);
    // Its textures are given up on purpose.
    ctx.end_pass().textures_delta.clear();
}

/// MCP latency: a minimized or covered window shows no frame, so its
/// `logic` takes every waiting call in one pass (bounded) instead of one
/// per frame; a screenshot still waits for its painted frame.
#[test]
fn a_hidden_window_answers_every_waiting_call_in_one_pass() {
    let mut h = harness();
    let m = attach(&mut h);
    let list = |id: i64| json!({"jsonrpc": "2.0", "id": id, "method": "tools/list"}).to_string();
    let answers: Vec<_> = (0..3).map(|i| m.post(&list(i))).collect();
    minimized_pass(&mut h);
    for answer in answers {
        let reply = answer.try_recv().expect("answered").expect("a reply");
        assert!(reply.contains("\"get_state\""), "{reply}");
    }
}

/// A large engine: an agent opened it and the window stood still until
/// it was computed. The call runs beside the window, which goes on painting.
#[test]
fn the_window_paints_on_while_an_agents_file_opens() {
    use super::long_ops::Mode;
    let mut h = harness();
    let m = attach(&mut h);
    rectangle_by_mcp(&mut h, &m);
    ok(&mut h, &m, "run_command", json!({"command": "pad"}));
    ok(&mut h, &m, "ok", json!({}));
    ok(
        &mut h,
        &m,
        "save_file",
        json!({"path": "/work/Block.kpart"}),
    );
    let state = ok(&mut h, &m, "get_state", json!({}));
    let volume = state["solids"][0]["volume"].clone();
    let jobs = &mut h.state_mut().jobs;
    jobs.mode = Mode::Worker {
        wait: std::time::Duration::ZERO,
    };
    jobs.pace = Some(std::time::Duration::from_millis(60));
    let before = jobs.busy_frames;
    ok(
        &mut h,
        &m,
        "open_file",
        json!({"path": "/work/Block.kpart"}),
    );
    assert!(h.state().jobs.busy_frames > before, "no frame meanwhile");
    assert!(!h.state().jobs.busy());
    let state = ok(&mut h, &m, "get_state", json!({}));
    assert_eq!(state["solids"][0]["volume"], volume, "{state}");
    // A window that paints nothing takes the workspace back all the same.
    let call = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "get_state", "arguments": {}}});
    let answer = m.post(&call.to_string());
    let since = std::time::Instant::now();
    minimized_pass(&mut h);
    assert!(h.state().jobs.away(), "it runs on the worker");
    while h.state().jobs.away() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        minimized_pass(&mut h);
        assert!(since.elapsed().as_secs() < 20, "it never came back");
    }
    assert!(answer.try_recv().unwrap().is_some());
    assert!(h.state().session.has_document());
}

/// A minimized window paints nothing, so a screenshot call cannot be answered.
/// It is told so at once, and the next call is served.
#[test]
fn a_screenshot_of_a_minimized_window_is_refused_at_once() {
    let mut h = harness();
    let m = attach(&mut h);
    let picture = m.post(
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"screenshot","arguments":{}}}"#,
    );
    let list = m.post(r#"{"jsonrpc":"2.0","id":8,"method":"tools/list"}"#);
    minimized_pass(&mut h);
    let reply: Value = serde_json::from_str(&picture.try_recv().unwrap().unwrap()).unwrap();
    assert_eq!(reply["id"], 7);
    assert_eq!(reply["result"]["isError"], true);
    let text = reply["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("minimized"), "{text}");
    assert!(list.try_recv().is_ok());
}

/// Behind another window every call took the quarter of a second its frame
/// took. A call that waited so long is answered together with those an agent
/// makes after it, each on the answer to the one before.
#[test]
fn calls_that_follow_a_late_one_are_answered_in_the_same_pass() {
    let mut h = harness();
    let m = attach(&mut h);
    let agent = std::thread::spawn(move || {
        let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        let wait = std::time::Duration::from_secs(20);
        (0..4).filter(|_| m.call(list, wait).is_some()).count()
    });
    std::thread::sleep(std::time::Duration::from_millis(200));
    let ctx = egui::Context::default();
    h.state_mut().serve_remote_logic(&ctx);
    // The pass takes calls for a quarter of a second at most: a slow
    // computer may need another one.
    for _ in 0..20 {
        if agent.is_finished() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        h.state_mut().serve_remote_logic(&ctx);
    }
    assert_eq!(agent.join().unwrap(), 4);
}

/// A field an agent fills is answered at once; its preview comes beside the
/// window, and OK does not need to wait for one. So too when the call itself
/// outlasts the frame it is taken in.
#[test]
fn the_preview_of_an_agents_field_comes_after_the_answer() {
    previews_after_the_answer(None);
    previews_after_the_answer(Some(2 * super::long_ops::WAIT));
}

fn previews_after_the_answer(pace: Option<std::time::Duration>) {
    let mut h = harness();
    let m = attach(&mut h);
    rectangle_by_mcp(&mut h, &m);
    h.state_mut().jobs = super::long_ops::Jobs::worker();
    h.state_mut().jobs.pace = pace;
    ok(&mut h, &m, "run_command", json!({"command": "pad"}));
    ok(
        &mut h,
        &m,
        "set_field",
        json!({"key": "f_length", "value": 10}),
    );
    assert!(h.state().session.preview_due() || h.state().jobs.busy());
    // Left alone it comes by itself.
    let since = std::time::Instant::now();
    while h.state().jobs.busy() || h.state().session.preview_due() {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(since.elapsed().as_secs() < 20, "the preview never came");
    }
    assert!(h.state().session.preview.is_some());
    ok(&mut h, &m, "ok", json!({}));
    let state = ok(&mut h, &m, "get_state", json!({}));
    assert_eq!(state["solids"][0]["volume"], 8000.0, "{state}");
}
