// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenKangal MCP server (docs/design/mcp.md).
//!
//! An agent drives OpenKangal through the Model Context Protocol with exactly the
//! `Session` events the GUI reports. This crate is just another front end: it
//! translates JSON-RPC tool calls into `Session` events and reads state back;
//! it contains no modelling logic.
//!
//! - [`Handler`] speaks the protocol. It does not own a session:
//!   [`Handler::handle`] takes the session to act on, so a host that already
//!   has a live workspace (the GUI) can drive it with the same handler.
//!   Every tool acts on the active document, or on the one its optional
//!   `document` argument names (docs/design/workspace.md).
//! - [`Server`] is a handler with its own session, for headless use.
//! - [`transport::serve_lines`] is the stdio transport (newline-delimited
//!   JSON-RPC); [`headless`] wires it to stdin / stdout.
//! - [`http`] is the Streamable HTTP transport (one local endpoint, JSON
//!   responses), used without a window (`--mcp --http`) and by the GUI, which hosts a
//!   handler against its own live session.

pub mod activity;
pub mod answers;
pub mod asked;
pub mod clients;
#[cfg(not(target_arch = "wasm32"))]
pub mod disk;
pub mod find;
#[cfg(not(target_arch = "wasm32"))]
pub mod geometry_store;
mod greeting;
#[cfg(not(target_arch = "wasm32"))]
pub mod guard;
mod guide;
#[cfg(not(target_arch = "wasm32"))]
pub mod headless;
pub mod help_json;
#[cfg(not(target_arch = "wasm32"))]
pub mod http;
#[cfg(not(target_arch = "wasm32"))]
mod http_stream;
mod late;
pub mod look;
pub mod mailbox;
pub mod map;
pub mod names;
pub mod output;
pub mod prompts;
pub mod ray;
pub mod render;
mod replacing;
pub mod resources;
#[cfg(not(target_arch = "wasm32"))]
mod root_path;
pub mod shade;
pub mod sheet_picture;
pub mod state;
#[cfg(not(target_arch = "wasm32"))]
pub mod stdio;
pub mod storage;
pub mod tools;
pub mod transport;
pub mod vault_stage_tools;
#[cfg(not(target_arch = "wasm32"))]
pub mod vault_store;
pub mod vault_tools;

pub use kangal_core::base64;

#[cfg(test)]
kangal_commands::install_for_tests!();

use kangal_core::command::{FieldValue, FileRequest};
use kangal_core::workspace::{ResultsFile, Workspace};
use serde_json::{json, Value};
use storage::{NoStorage, Storage};
use tools::Reply;

/// Protocol versions this server speaks, newest first.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// Where the source of this program is (AGPL-3.0 section 13: a user who talks
/// to the server over a network can find it). The workspace's repository.
pub const SOURCE_URL: &str = kangal_core::name::REPOSITORY;
/// The licence of the program, in `serverInfo` and `get_state`.
pub const LICENSE: &str = "AGPL-3.0-or-later";

/// JSON-RPC error codes.
pub mod code {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL_ERROR: i64 = -32603;
}

/// The tool that returns a picture of the host's window.
pub const SCREENSHOT_TOOL: &str = "screenshot";

/// What a client that has not asked for the map is told once.
const MAP_HINT: &str = "What this program can do, by aim, with the commands, limits and a recipe \
for each: call abilities. abilities {\"aim\": \"your words\"} finds the page.";

/// The name of a client that gave none, as a vault records it.
pub const UNNAMED: &str = "mcp";

/// What `running_work` says of a picture nobody waited for.
const PICTURE_LATE: &str = "the picture was made, but came too late to be handed over: ask for it \
     again, smaller, or with a path to store it at";

/// What became of a message given to [`Handler::handle_message`].
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// The response, or `None` when there is nothing to answer.
    Reply(Option<String>),
    /// A `screenshot` tool call with this id, and the part of its size the
    /// picture is wanted in (0.1 to 1): the host takes a picture of its
    /// window (which may take a frame or more) and answers with
    /// [`screenshot_response`].
    Screenshot(Value, f64),
}

/// Where the next `FileRequest::Open` takes its document from.
pub enum OpenSource {
    Path(String),
    Text(String, Option<String>),
}

/// The MCP protocol handler. Holds protocol and file state, not the session.
pub struct Handler {
    storage: Box<dyn Storage>,
    /// Take and drop camera and tree requests (they mean nothing without a
    /// window). A host with a window turns this off and applies them itself.
    pub headless: bool,
    /// The host can take a picture of its window: the `screenshot` tool is
    /// listed and [`Handler::handle_message`] hands its calls to the host.
    pub screenshots: bool,
    /// The protocol version agreed in `initialize`.
    pub protocol_version: Option<String>,
    /// The name of the client a call is from, as it gave it in `initialize`:
    /// what the vault records as the agent that did a thing.
    pub client_name: Option<String>,
    /// What each client has turned on (`--tools` says what it begins with).
    pub clients: clients::Clients,
    /// The transport can send a message beside an answer (stdio): a client
    /// is told when its list of tools has changed.
    pub announces: bool,
    /// `tools/list` gives the output schemas too (`--output-schemas`), and an
    /// answer comes as `structuredContent` beside its text.
    pub output_schemas: bool,
    /// How long an answer may be, and the long ones given last (`read_more`).
    pub answers: answers::Answers,
    /// The list of tools has changed since [`Handler::with_news`].
    news: bool,
    pending_open: Option<OpenSource>,
    pending_save: Option<String>,
    /// Where the `FileRequest::Export` of the running call goes
    /// ([`Handler::files_go_to`]).
    pending_export: Option<String>,
    /// The running call may write over files that are there ([`replacing`]).
    overwrite: bool,
    /// The file the next `FileRequest::Import` reads (`import_file`).
    pending_import: Option<String>,
    /// The files the next `FileRequest::OpenComponents` takes
    /// (`insert_components`).
    pending_components: Option<Vec<String>>,
    /// The next `FileRequest::OpenComponents` is Replace Component's
    /// (`replace_component`).
    replacing: bool,
    /// Why something `service` was asked for was refused, the first reason:
    /// the reply is an error and says it as `failed`.
    pub(crate) refused: Option<String>,
    /// The recovery records (docs/design/recovery.md): `list_recovery`,
    /// `recover_document` and `discard_recovery` work on them. Writing them
    /// is the host's job (the window, or [`Server`]).
    pub keeper: Option<kangal_core::recovery::SharedKeeper>,
    /// Where tool calls are marked while they run, for answers from other
    /// threads while this one is busy ([`activity`]); a host that serves
    /// through a [`mailbox::Mailbox`] sets it to the mailbox's.
    pub activity: Option<activity::Activity>,
    /// The last call that changed a body's solid, by document: its tool and
    /// `volumes` (`get_state` `last_volume_change`).
    last_volumes: std::collections::HashMap<kangal_core::workspace::DocumentId, serde_json::Value>,
}

impl Default for Handler {
    fn default() -> Self {
        Handler::new(Box::new(NoStorage))
    }
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

impl Handler {
    /// The bytes of a foreign file, with those of the file that belongs to it.
    fn foreign_bytes(&mut self, path: &str) -> Result<Vec<u8>, String> {
        let bytes = self.storage.read_bytes(path)?;
        let more = |name: &str| self.storage.read_bytes(name).ok();
        Ok(kangal_core::import::with_companion(path, bytes, more))
    }

    /// The text of the file at `path`.
    pub(crate) fn text_at(&mut self, path: &str) -> Result<String, String> {
        self.storage.read(path)
    }

    /// Whether the storage reaches `location`.
    pub(crate) fn reaches(&mut self, location: &str) -> bool {
        self.storage.takes_place(location).is_ok()
    }

    /// `location` in full, for lists that outlive this server.
    pub(crate) fn full_place(&mut self, location: &str) -> String {
        self.storage.full_place(location)
    }

    pub fn new(storage: Box<dyn Storage>) -> Self {
        Handler {
            storage,
            headless: true,
            screenshots: false,
            protocol_version: None,
            client_name: None,
            clients: Default::default(),
            announces: false,
            output_schemas: false,
            answers: Default::default(),
            news: false,
            pending_open: None,
            pending_save: None,
            pending_export: None,
            overwrite: false,
            pending_import: None,
            pending_components: None,
            replacing: false,
            refused: None,
            keeper: None,
            activity: None,
            last_volumes: Default::default(),
        }
    }

    /// Every client sees every tool with its output schema, as the list was
    /// before the sets, and gets every answer whole
    /// (`--tools all --output-schemas --answer-limit 0`).
    pub fn list_all(&mut self) {
        let all: Vec<&str> = tools::SETS.iter().map(|s| s.key).collect();
        self.clients.current().sets = all.clone();
        self.clients.begin_with(all);
        self.output_schemas = true;
        self.answers.limit_to(0);
    }

    /// `reply`, and on a line of its own that the list of tools has changed,
    /// when it has and the transport can say so.
    pub fn with_news(&mut self, reply: Option<String>) -> Option<String> {
        const CHANGED: &str = r#"{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}"#;
        let news = std::mem::take(&mut self.news) && self.announces;
        reply.map(|r| if news { format!("{r}\n{CHANGED}") } else { r })
    }

    /// Like [`Handler::handle`], but a `screenshot` call (a single request,
    /// when [`Handler::screenshots`] is on) is handed back to the host instead
    /// of answered: only the host can take the picture.
    pub fn handle_message(&mut self, session: &mut Workspace, message: &str) -> Outcome {
        let direct = tools::direct(message);
        let message = &*direct;
        if self.screenshots {
            if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(message) {
                let id = obj.get("id");
                let is_call = obj.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
                    && obj.get("method").and_then(Value::as_str) == Some("tools/call")
                    && obj
                        .get("params")
                        .and_then(|p| p.get("name"))
                        .and_then(Value::as_str)
                        == Some(SCREENSHOT_TOOL);
                if let (true, Some(id @ (Value::String(_) | Value::Number(_)))) = (is_call, id) {
                    let scale = obj["params"]["arguments"]["scale"].as_f64();
                    let scale = scale.unwrap_or(1.0).clamp(0.1, 1.0);
                    return Outcome::Screenshot(id.clone(), scale);
                }
            }
        }
        Outcome::Reply(self.handle(session, message))
    }

    /// [`Handler::handle_message`] of a call from a mailbox: what it does is
    /// the work of the client it is from, not of the one that initialized last.
    pub fn handle_call(&mut self, session: &mut Workspace, call: &mailbox::Call) -> Outcome {
        self.works_for(call);
        self.handle_message(session, &call.message)
    }

    fn works_for(&mut self, call: &mailbox::Call) {
        self.clients.switch(&call.client);
        if let Some(a) = &self.activity {
            a.works_for(&call.client, &call.wait);
        }
        if let Some(name) = &call.from {
            self.client_name = Some(name.clone());
        }
    }

    /// Handles one JSON-RPC message (a request, a notification or a batch)
    /// against `session`. Returns the response, or `None` when there is
    /// nothing to answer (notifications, responses). A `screenshot` call is
    /// answered with a tool error here; hosts with a window use
    /// [`Handler::handle_message`].
    ///
    /// Decision: every number in an answer has a point, whatever sign the
    /// person chose for the window (`units::reader`). All ways of an agent to
    /// the program come through here (stdio, HTTP, the window, the browser),
    /// so this is the one place that says who reads.
    pub fn handle(&mut self, session: &mut Workspace, message: &str) -> Option<String> {
        session.for_program(|session| self.answer_message(session, message))
    }

    fn answer_message(&mut self, session: &mut Workspace, message: &str) -> Option<String> {
        let value: Value = match serde_json::from_str(message) {
            Ok(v) => v,
            Err(_) => {
                return Some(error(Value::Null, code::PARSE_ERROR, "Parse error").to_string())
            }
        };
        match value {
            Value::Array(items) if items.is_empty() => Some(
                error(
                    Value::Null,
                    code::INVALID_REQUEST,
                    "Invalid Request: empty batch",
                )
                .to_string(),
            ),
            Value::Array(items) => {
                let replies: Vec<Value> = items
                    .into_iter()
                    .filter_map(|m| self.handle_value(session, m))
                    .collect();
                (!replies.is_empty()).then(|| Value::Array(replies).to_string())
            }
            m => self.handle_value(session, m).map(|r| r.to_string()),
        }
    }

    fn handle_value(&mut self, session: &mut Workspace, message: Value) -> Option<Value> {
        let Value::Object(obj) = message else {
            return Some(error(Value::Null, code::INVALID_REQUEST, "Invalid Request"));
        };
        let id = obj.get("id").cloned();
        // A response to a request of ours: we send none, so there is nothing to do.
        if !obj.contains_key("method") && (obj.contains_key("result") || obj.contains_key("error"))
        {
            return None;
        }
        let reply_id = match &id {
            Some(v @ (Value::String(_) | Value::Number(_))) => v.clone(),
            _ => Value::Null,
        };
        if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Some(error(
                reply_id,
                code::INVALID_REQUEST,
                "Invalid Request: jsonrpc must be \"2.0\"",
            ));
        }
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            return Some(error(
                reply_id,
                code::INVALID_REQUEST,
                "Invalid Request: no method",
            ));
        };
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        match id {
            // A notification: never answered. `notifications/cancelled` is
            // for the thread that waits (asked.rs); the others need no action.
            None => None,
            Some(Value::String(_) | Value::Number(_)) => {
                Some(match self.request(session, method, params) {
                    Ok(result) => json!({"jsonrpc": "2.0", "id": reply_id, "result": result}),
                    Err((code, message)) => error(reply_id, code, &message),
                })
            }
            Some(_) => Some(error(
                Value::Null,
                code::INVALID_REQUEST,
                "Invalid Request: id must be a string or a number",
            )),
        }
    }

    fn request(
        &mut self,
        session: &mut Workspace,
        method: &str,
        params: Value,
    ) -> Result<Value, (i64, String)> {
        match method {
            "initialize" => {
                let version = greeting::version_for(&params);
                self.protocol_version = Some(version.to_owned());
                self.client_name = params
                    .get("clientInfo")
                    .and_then(|c| c.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                Ok(greeting::greeting(version, self.announces))
            }
            "ping" => Ok(json!({})),
            "resources/list" => Ok(resources::list(session)),
            "resources/templates/list" => Ok(resources::templates()),
            "resources/read" => resources::read(self, session, &params),
            "prompts/list" => Ok(prompts::list()),
            "prompts/get" => prompts::get(&params),
            "tools/list" => {
                let on = self.clients.current().sets.clone();
                Ok(tools::list_for(&on, self.output_schemas, self.screenshots))
            }
            "tools/call" => {
                let Value::Object(params) = params else {
                    return Err((code::INVALID_PARAMS, "tools/call needs params".into()));
                };
                let Some(name) = params.get("name").and_then(Value::as_str) else {
                    return Err((code::INVALID_PARAMS, "tools/call needs a tool name".into()));
                };
                let args = match params.get("arguments") {
                    None | Some(Value::Null) => serde_json::Map::new(),
                    Some(Value::Object(a)) => a.clone(),
                    Some(_) => {
                        return Err((
                            code::INVALID_PARAMS,
                            "tool arguments must be an object".into(),
                        ))
                    }
                };
                let run = tools::meant(name, &args);
                let (name, args) = run.as_ref().map_or((name, &args), |r| (&*r.0, &r.1));
                if let Some(a) = &self.activity {
                    a.begin(name);
                    a.know_tools(activity::Tools {
                        start: self.clients.start().to_vec(),
                        of_clients: self.clients.sets(),
                        schemas: self.output_schemas,
                        screenshots: self.screenshots,
                    });
                }
                // Whatever this call does in a vault, an agent did it.
                session.set_vault_agent(Some(self.client_name.as_deref().unwrap_or(UNNAMED)));
                let mut outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let _agent = kangal_core::acting::agent(!self.headless);
                    let reply = tools::call(self, session, name, args);
                    // A call is an event that has ended.
                    session.follow_messages();
                    reply
                }));
                session.set_vault_agent(None);
                let mut read_on = None;
                if let (Ok(Some(reply)), true) = (&mut outcome, name != answers::READ_MORE) {
                    let text = output::text_media_type(name, &reply.text).is_some();
                    read_on = self.answers.fit(self.clients.name(), text, reply);
                }
                if let Some(a) = &self.activity {
                    let is_error = !matches!(&outcome, Ok(Some(r)) if !r.is_error);
                    let text = outcome.as_ref().ok().and_then(Option::as_ref);
                    let picture = text.is_some_and(|r| r.png.is_some());
                    let note = match picture {
                        true => Some(PICTURE_LATE),
                        false => read_on.as_deref(),
                    };
                    a.end(is_error, text.map(|r| &*r.text), note);
                    // A plain get_state is kept for the answers while busy.
                    if let (Ok(Some(r)), "get_state", None) = (&outcome, name, args.get("document"))
                    {
                        if !r.is_error {
                            a.keep_state(&r.text);
                        }
                    }
                }
                match outcome {
                    Ok(Some(Reply { png: Some(png), .. })) => Ok(output::picture_result(&png)),
                    Ok(Some(reply)) => {
                        let structured = self.output_schemas;
                        let mut result =
                            output::tool_result(name, &reply.text, reply.is_error, structured);
                        if let Some(note) = read_on {
                            output::add_note(&mut result, &note);
                        }
                        if !reply.is_error {
                            self.point_to_map(&mut result);
                        }
                        Ok(result)
                    }
                    Ok(None) => Err((code::INVALID_PARAMS, format!("Unknown tool: {name}"))),
                    Err(_) => Err((
                        code::INTERNAL_ERROR,
                        format!("internal error in tool {name}"),
                    )),
                }
            }
            _ => Err((
                code::METHOD_NOT_FOUND,
                format!("Method not found: {method}"),
            )),
        }
    }

    /// The first good answer to a client that never asked for the map says
    /// where it is, in a text of its own beside the answer: not every client
    /// shows its model the instructions.
    fn point_to_map(&mut self, result: &mut Value) {
        let client = self.clients.current();
        if std::mem::replace(&mut client.knows_map, true) {
            return;
        }
        output::add_text(result, MAP_HINT);
    }

    /// Starts Existing Component on the active product with the documents
    /// at `paths`; Insert at a Position when `at` names a place, or OK of
    /// that dialog when it is open.
    fn insert_components(
        &mut self,
        s: &mut Workspace,
        paths: Vec<String>,
        at: Option<[f64; 3]>,
    ) -> Result<Vec<String>, String> {
        const PLACED: &str = "asm_insert_at";
        let open = s.active_id() == Some(PLACED);
        if open || at.is_some() {
            if !open && !s.run(PLACED) {
                return Err(state::refusal(s, PLACED));
            }
            let rows = ["f_asm_ins_x", "f_asm_ins_y", "f_asm_ins_z"];
            for (key, v) in rows.into_iter().zip(at.into_iter().flatten()) {
                s.set_field(key, FieldValue::Length(v));
            }
            s.ok();
            if let Some(key) = s.error {
                return Err(kangal_core::i18n::tr(s.lang, key).to_owned());
            }
            self.pending_components = Some(paths);
            return Ok(vec![]);
        }
        // Into the product itself unless a sub-product is selected.
        if s.cx.selection.is_empty() {
            s.click(kangal_core::product::root_item(), false);
        }
        if !s.run("asm_existing_component") {
            return Err(state::refusal(s, "asm_existing_component"));
        }
        self.pending_components = Some(paths);
        Ok(vec![])
    }

    /// A file the running call writes goes to `path`; without one it is
    /// handed over as text.
    fn files_go_to(&mut self, path: Option<&str>) {
        self.pending_export = path.map(str::to_owned);
    }

    /// Replace Component has run: its file request takes `path`.
    fn replace_with(&mut self, path: String) {
        self.pending_components = Some(vec![path]);
        self.replacing = true;
    }

    /// Starts File > Open with the document taken from `source`.
    fn open(&mut self, s: &mut Workspace, source: OpenSource) -> Result<Vec<String>, String> {
        self.pending_open = Some(source);
        if s.run("open") {
            Ok(vec![])
        } else {
            self.pending_open = None;
            Err(state::refusal(s, "open"))
        }
    }

    /// A file the agent named cannot be read or written: the agent is told
    /// why, and nothing waits for the file any more. The person at a window
    /// did not ask for it and gets no message box.
    fn refuse(&mut self, s: &mut Workspace, why: String, notes: &mut Vec<String>) {
        s.file_cancelled();
        self.fail(&why);
        notes.push(why);
    }

    /// The running call did not do what it was for.
    fn fail(&mut self, why: &str) {
        self.refused.get_or_insert_with(|| why.to_owned());
    }

    /// The document from `source` was read and not opened; its notice says
    /// why, also when the same one stood there before.
    fn not_opened(&mut self, s: &Workspace, source: &str) {
        let why = s.notice_text().unwrap_or_default();
        let sentence = format!("{source} was not opened: {why}");
        self.fail(sentence.trim_end_matches([':', ' ']));
    }

    /// Answers the requests the session makes to its front end: file work
    /// through the storage; camera and tree requests are dropped when
    /// headless. Returns notes for the agent.
    pub fn service(&mut self, s: &mut Workspace) -> Vec<String> {
        let mut notes = Vec::new();
        if self.headless {
            s.cx.view_requests.clear();
            s.cx.tree_focus = None;
        }
        // A plugin's command: its dialog has closed, now its script runs.
        if let Some(call) = s.cx.script.take() {
            notes.push(kangal_macro::run_plugin(s, &call));
        }
        if let Some(id) = s.interface_mut().take_macro_call() {
            notes.push(format!(
                "this macro asks for values and has not run: use run_macro with \"macro\": \"{id}\" and 'answers'"
            ));
        }
        // The files tables and curves follow, new or asked for by Update.
        // In a window these are the files an agent asked for; what the storage
        // does not reach is refused, never left to the window, which reads
        // every file of the person.
        for file in s.linked_files_to_read(false) {
            match self.storage.read_bytes(&file) {
                Ok(bytes) => s.linked_file(&file, Some(&bytes)),
                Err(_) if self.headless => s.linked_file(&file, None),
                Err(why) => {
                    s.linked_file_refused(&file);
                    notes.push(format!("{file} was not read: {why}"));
                }
            }
        }
        // A save may be followed by the Open or New it was asked for; a
        // product's save by those of its documents, its open by finding them.
        for _ in 0..256 {
            match s.take_file_request() {
                None => break,
                // An STL or STEP file opens as new documents.
                Some(FileRequest::Open) if matches!(&self.pending_open, Some(OpenSource::Path(p)) if kangal_core::import::is_foreign(p)) =>
                {
                    let Some(OpenSource::Path(path)) = self.pending_open.take() else {
                        continue;
                    };
                    match self.foreign_bytes(&path) {
                        Ok(bytes) => {
                            if s.open_foreign(&path, &bytes) {
                                notes.push(format!("opened {path}"));
                            } else {
                                self.not_opened(s, &path);
                            }
                        }
                        Err(e) => {
                            self.refuse(s, e, &mut notes);
                        }
                    }
                }
                Some(FileRequest::Import) => match self.pending_import.take() {
                    Some(path) => match self.foreign_bytes(&path) {
                        Ok(bytes) => {
                            if s.import_file(&path, &bytes) {
                                notes.push(format!("imported {path}"));
                            }
                        }
                        Err(e) => {
                            self.refuse(s, e, &mut notes);
                        }
                    },
                    // The solid waits: import_file hands the file to it.
                    None if s.awaits_new_version() => notes.push(
                        "the solid waits for its new version: send the file with import_file"
                            .into(),
                    ),
                    None => {
                        s.file_cancelled();
                        notes.push("Import needs a file: use import_file with a path".into());
                    }
                },
                Some(FileRequest::Open | FileRequest::NewFrom) => match self.pending_open.take() {
                    Some(OpenSource::Path(path)) => match self.storage.read(&path) {
                        Ok(text) => {
                            let open = s.opened(&text, Some(path.clone()));
                            let place = s.location.is_some().then(|| s.find_location(&path));
                            if open && place.is_some_and(|p| p != s.active_document()) {
                                // Its document is open from another place.
                                let ask = s.question().map(|q| q.1);
                                let note = s.status_text.clone();
                                notes.extend(ask.or(note));
                            } else if open {
                                let place = self.full_place(&path);
                                s.note_recent_at(&place);
                                if self.storage.is_read_only(&path) {
                                    s.open_read_only();
                                }
                                notes.push(format!("opened {path}"));
                            } else {
                                self.not_opened(s, &path);
                            }
                        }
                        Err(e) => {
                            self.refuse(s, e, &mut notes);
                        }
                    },
                    Some(OpenSource::Text(text, location)) => {
                        if s.opened(&text, location) {
                            notes.push("document loaded from text".into());
                        } else {
                            self.not_opened(s, "the document");
                        }
                    }
                    None => {
                        s.file_cancelled();
                        notes.push(
                            "Open needs a document: use open_file with a path or load_document_text"
                                .into(),
                        );
                    }
                },
                Some(FileRequest::PrepareFolders { folders }) => {
                    let mut ready = Ok(());
                    for folder in &folders {
                        ready = ready.and_then(|()| self.storage.prepare_folder(folder));
                    }
                    if let Err(e) = &ready {
                        self.fail(e);
                        notes.push(e.clone());
                    }
                    s.folders_ready(ready);
                }
                Some(FileRequest::OpenVault { directory, create }) => {
                    match self.storage.vault_store(&directory, create) {
                        Ok(store) => {
                            if let Err(e) = s.attach_vault(store, &directory, create) {
                                notes.push(e);
                            }
                        }
                        Err(e) => {
                            s.vault_failed(&e);
                            self.fail(&e);
                            notes.push(e);
                        }
                    }
                }
                Some(FileRequest::TextAgain { field, location }) => {
                    match self.storage.read(&location) {
                        Ok(text) => {
                            s.text_file(field, &location, &text);
                            notes.push(format!("read {location} again"));
                        }
                        Err(e) => {
                            s.file_failed();
                            self.fail(&e);
                            notes.push(e);
                        }
                    }
                }
                Some(FileRequest::ReadTexts { field, locations }) => {
                    for location in locations {
                        // One that is not there is none of the asker's worry.
                        if let Ok(text) = self.storage.read(&location) {
                            s.text_file(field, &location, &text);
                        }
                    }
                }
                Some(FileRequest::WriteLibraries { files }) => {
                    let storage = &mut self.storage;
                    let asked = files.len();
                    let left = s.libraries_to_write(files, |l| storage.read(l).ok());
                    if left.len() < asked && s.notice == Some("note_library_version") {
                        notes.extend(s.notice_text());
                    } else if left.len() < asked {
                        notes.push(
                            "a project library was changed by somebody else and was not \
                             written: run materials to decide whose changes stay"
                                .into(),
                        );
                    }
                    for (location, text) in left {
                        match self.storage.write(&location, &text) {
                            Ok(()) => notes.push(format!("wrote {location}")),
                            Err(e) => {
                                s.file_failed();
                                notes.push(e);
                                break;
                            }
                        }
                    }
                }
                Some(FileRequest::WriteFiles { files }) => {
                    for (location, text) in files {
                        // A folder named that is not there yet is made.
                        let folder = kangal_core::product::folder_of(&location);
                        let made = folder
                            .filter(|f| !f.is_empty())
                            .map_or(Ok(()), |f| self.storage.prepare_folder(f));
                        let free = made.and_then(|()| self.may_take_place(&location, &text));
                        match free.and_then(|()| self.storage.write(&location, &text)) {
                            Ok(()) => notes.push(format!("wrote {location}")),
                            Err(e) => {
                                self.refuse(s, e, &mut notes);
                            }
                        }
                    }
                }
                Some(FileRequest::Export {
                    name: _,
                    extension,
                    bytes,
                }) => match self.pending_export.take() {
                    Some(path) => match self.store(&path, &bytes) {
                        Ok(()) => notes.push(format!("exported {path} ({} bytes)", bytes.len())),
                        Err(e) => {
                            self.refuse(s, e, &mut notes);
                        }
                    },
                    // No place named: hand the file over as text.
                    None => notes.push(format!(
                        "exported a .{extension} file of {} bytes; base64: {}",
                        bytes.len(),
                        base64::encode(&bytes)
                    )),
                },
                // The first file at the place named, the others beside it by
                // their own names.
                Some(FileRequest::ExportFiles { files }) => {
                    let place = self.pending_export.take();
                    let mut first = true;
                    for (name, bytes) in files {
                        let Some(path) = &place else {
                            notes.push(format!(
                                "exported {name}, {} bytes; base64: {}",
                                bytes.len(),
                                base64::encode(&bytes)
                            ));
                            continue;
                        };
                        let to = if std::mem::take(&mut first) {
                            path.clone()
                        } else {
                            let own = kangal_core::product::file_name(path).len();
                            let folder = &path[..path.len() - own];
                            let beside = format!("{folder}{name}");
                            kangal_core::product::free_location(&beside, |l| self.storage.holds(l))
                        };
                        match self.store(&to, &bytes) {
                            Ok(()) => notes.push(format!("exported {to} ({} bytes)", bytes.len())),
                            Err(e) => {
                                self.refuse(s, e, &mut notes);
                                break;
                            }
                        }
                    }
                }
                Some(FileRequest::Picture { .. } | FileRequest::PictureOf { .. }) => notes.push(
                    "the window takes pictures of the view for its user: call screenshot".into(),
                ),
                Some(FileRequest::Print { .. }) => notes.push(
                    "printing needs a person at the window; store the pages with export_file \
                     (pdf)"
                        .into(),
                ),
                // A document a product points to: looked for by id where its
                // path hint says, then among the files next to the product.
                Some(FileRequest::Find {
                    name,
                    candidates,
                    folder,
                    ..
                }) => {
                    let storage = std::cell::RefCell::new(&mut self.storage);
                    let found = s.find_with(
                        &candidates,
                        folder.as_deref(),
                        |l| storage.borrow_mut().read(l).ok(),
                        |f| {
                            let top = folder.as_deref().unwrap_or(f);
                            storage.borrow_mut().list_below(top, f)
                        },
                    );
                    if !found {
                        notes.push(format!(
                            "the document {name} of the product was not found; open its file to load it"
                        ));
                    }
                }
                Some(FileRequest::BlockLibrary { folder }) => {
                    let storage = std::cell::RefCell::new(&mut self.storage);
                    s.read_block_library(
                        &folder,
                        |l| storage.borrow_mut().read(l).ok(),
                        |f| storage.borrow_mut().list(f),
                    );
                }
                Some(FileRequest::OwnParts { folder }) => {
                    let storage = std::cell::RefCell::new(&mut self.storage);
                    let found = s.read_own_parts(
                        &folder,
                        |l| storage.borrow_mut().read(l).ok(),
                        |f| storage.borrow_mut().list(f),
                    );
                    notes.push(format!("{found} own part(s) found in {folder}"));
                }
                Some(FileRequest::LookAt { location }) => {
                    let there = self.storage.read(&location).ok();
                    s.looked_at(&location, there.as_deref());
                }
                Some(FileRequest::DrawingsBeside { folder }) => {
                    let storage = std::cell::RefCell::new(&mut self.storage);
                    let found = s.read_drawings(
                        &folder,
                        |l| storage.borrow_mut().read(l).ok(),
                        |f| storage.borrow_mut().list(f),
                    );
                    notes.push(format!("{found} more drawing(s) found in {folder}"));
                }
                Some(FileRequest::OpenComponents) => match self.pending_components.take() {
                    Some(paths) => {
                        let mut files = Vec::new();
                        for path in paths {
                            match self.storage.read(&path) {
                                Ok(text) => files.push((text, Some(path))),
                                Err(e) => notes.push(e),
                            }
                        }
                        if files.is_empty() {
                            self.fail("no component file could be read");
                        }
                        let n = s.component_files(files);
                        if std::mem::take(&mut self.replacing) {
                            notes.push(format!("replaced {n} component(s)"));
                        } else {
                            notes.push(format!("inserted {n} component(s)"));
                        }
                    }
                    None => {
                        s.file_cancelled();
                        notes.push(
                            "no files were named: use insert_components with paths; with the \
                             Insert at a Position dialog open it takes the place of ok"
                                .into(),
                        );
                    }
                },
                Some(FileRequest::ReadComponents { locations }) => {
                    let mut files = Vec::new();
                    for l in locations {
                        match self.storage.read(&l) {
                            Ok(text) => files.push((text, Some(l))),
                            Err(e) => notes.push(e),
                        }
                    }
                    let n = s.component_files(files);
                    if n == 0 {
                        self.fail("no component was replaced");
                    }
                    notes.push(format!("replaced {n} component(s)"));
                }
                // A macro file is chosen in a window; an agent sends the text.
                Some(FileRequest::Macro) => {
                    notes.push(
                        "a file is chosen in the window; use run_journal with the text of a \
                         journal, run_macro with the text of a macro"
                            .into(),
                    );
                }
                Some(FileRequest::Text { field, .. }) => notes.push(format!(
                    "a file is chosen in the window; send what it holds as the value of set_field \
                     '{field}', and its name as file_name (settings: import_settings)"
                )),
                Some(request @ (FileRequest::Save { .. } | FileRequest::SaveNew { .. })) => {
                    let location = match request {
                        // A new document of a product: never over a file
                        // already there.
                        FileRequest::SaveNew { location } => {
                            let storage = &mut self.storage;
                            Some(kangal_core::product::free_location(&location, |l| {
                                storage.holds(l)
                            }))
                        }
                        FileRequest::Save { location } => location,
                        _ => None,
                    };
                    match location.or_else(|| self.pending_save.take()) {
                        // Save As to a .stp, .igs or .stl path: a copy in
                        // that format; the document keeps its own file.
                        Some(path) if s.is_save_type(&path) => match s.save_as_type(&path) {
                            Some(bytes) => match self.store(&path, &bytes) {
                                Ok(()) => notes.push(format!(
                                    "saved a copy as {path} ({} bytes); the document keeps its own file",
                                    bytes.len()
                                )),
                                Err(e) => {
                                    self.refuse(s, e, &mut notes);
                                }
                            },
                            None => notes.push(format!("could not write {path}")),
                        },
                        Some(path) => {
                            // Its own file, however it is named: it may have
                            // been changed by somebody else.
                            let own = s.file_session().location.clone();
                            let own = own.map(|l| self.full_place(&l));
                            let own = own == Some(self.full_place(&path));
                            let there = self.storage.read_bytes(&path).ok();
                            let replaces = there.is_some() && !own;
                            if let Err(why) = self.may_replace(&path, own) {
                                self.refuse(s, why, &mut notes);
                                continue;
                            }
                            if !s.may_save(there.filter(|_| own)) {
                                self.pending_save = None;
                                let why = s.question().map_or(String::new(), |q| q.1);
                                let why = format!("{path} was not saved. {why}");
                                self.fail(&why);
                                notes.push(why);
                                continue;
                            }
                            self.storage.set_backup(s.cx.options.backup_copies());
                            match self.storage.write(&path, &s.file_session().document_text()) {
                                Ok(()) => {
                                    let place = self.full_place(&path);
                                    // Before saved, which may close it.
                                    s.note_stored(&place);
                                    s.saved(path.clone());
                                    notes.push(match replaces {
                                        true => format!("saved {path} over the file that was there"),
                                        false => format!("saved {path}"),
                                    });
                                }
                                Err(e) => {
                                    self.refuse(s, e, &mut notes);
                                }
                            }
                        }
                        None => {
                            s.file_cancelled();
                            notes.push(
                                "nothing was saved, for no file is named: use save_file with a path (or answer with a path)"
                                    .into(),
                            );
                        }
                    }
                }
            }
        }
        // The results of an analysis beside its document (docs/format/
        // kresults.md): without them only its pictures are missing.
        while let Some(work) = s.take_results_file() {
            match work {
                ResultsFile::Write { location, bytes } => {
                    if let Err(e) = self.storage.write_bytes(&location, &bytes) {
                        notes.push(e);
                    }
                }
                ResultsFile::Read { document, location } => {
                    let bytes = self.storage.read_bytes(&location).ok();
                    s.results_read(document, bytes.as_deref());
                }
            }
        }
        if self.headless {
            s.cx.view_requests.clear();
        }
        if s.confirm.is_none() {
            self.pending_open = None;
            self.pending_save = None;
        }
        if let Some(path) = self.pending_export.take() {
            notes.push(format!(
                "nothing was written to {path}: this call made no file"
            ));
        }
        self.pending_import = None;
        self.pending_components = None;
        notes
    }
}

/// The response to a `screenshot` call with `id`: the PNG as MCP image
/// content, or a tool error saying why there is no picture.
pub fn screenshot_response(id: &Value, png: Result<&[u8], String>) -> String {
    let result = match png {
        Ok(bytes) => output::picture_result(bytes),
        Err(message) => json!({
            "content": [{"type": "text", "text": message}],
            "isError": true,
        }),
    };
    json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()
}

/// A JSON-RPC error response to `message` (with its id), for a host that
/// could not get it handled at all (for example the window did not answer in
/// time). `None` when `message` is a notification, which gets no response.
pub fn failure_response(message: &str, code: i64, text: &str) -> Option<String> {
    let id = match serde_json::from_str::<Value>(message) {
        Ok(Value::Object(obj)) => match obj.get("id") {
            None if obj.contains_key("method") => return None,
            Some(v @ (Value::String(_) | Value::Number(_))) => v.clone(),
            _ => Value::Null,
        },
        _ => Value::Null,
    };
    Some(error(id, code, text).to_string())
}

/// A handler with its own workspace: the headless server.
pub struct Server {
    /// The open documents (one new part at the start).
    pub workspace: Workspace,
    pub handler: Handler,
}

impl Default for Server {
    fn default() -> Self {
        Server::new()
    }
}

impl Server {
    /// A server with no file storage (documents move as text only).
    pub fn new() -> Self {
        Server::with_storage(Box::new(NoStorage))
    }

    pub fn with_storage(storage: Box<dyn Storage>) -> Self {
        Server {
            workspace: Workspace::new(),
            handler: Handler::new(storage),
        }
    }

    /// Keeps recovery records of the unsaved work (docs/design/recovery.md),
    /// written after every message while the option is on.
    pub fn with_recovery(mut self, store: Box<dyn kangal_core::recovery::RecoveryStore>) -> Self {
        self.handler.keeper = Some(kangal_core::recovery::Keeper::shared(store));
        self
    }

    /// Keeps the computed geometry of parts in `store`, for the next time
    /// they are opened (docs/design/kept-geometry.md).
    pub fn with_kept_geometry(mut self, store: kangal_core::kept_geometry::KeptGeometry) -> Self {
        self.workspace.set_kept_geometry(Some(store));
        self
    }

    /// Handles one JSON-RPC message; see [`Handler::handle`].
    pub fn handle(&mut self, message: &str) -> Option<String> {
        let reply = self.handler.handle(&mut self.workspace, message);
        if let Some(keeper) = &self.handler.keeper {
            keeper.borrow_mut().sync(&self.workspace);
        }
        reply
    }

    /// Answers the calls of a mailbox until nobody can post one any more. While
    /// something of the run list goes on it is looked after between the calls
    /// (docs/design/run-list.md).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn attend(&mut self, inbox: std::sync::mpsc::Receiver<mailbox::Call>) {
        use std::sync::mpsc::RecvTimeoutError;
        /// How often the list is looked at while nobody calls.
        const LOOK: std::time::Duration = std::time::Duration::from_millis(100);
        loop {
            self.workspace.follow_runs();
            let next = match self.workspace.runs_go() {
                true => inbox.recv_timeout(LOOK),
                false => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match next {
                Ok(call) => self.answer(call),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Handles a call from a mailbox and answers it.
    pub fn answer(&mut self, call: mailbox::Call) {
        self.handler.works_for(&call);
        call.run(|m| {
            let reply = self.handle(m);
            self.handler.with_news(reply)
        });
    }

    /// The server ends normally: the records of its documents are removed.
    pub fn finish(&mut self) {
        if let Some(keeper) = &self.handler.keeper {
            keeper.borrow_mut().exit();
        }
        // Waits for what is still being written.
        self.workspace.set_kept_geometry(None);
    }
}
