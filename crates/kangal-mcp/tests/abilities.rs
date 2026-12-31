// SPDX-License-Identifier: AGPL-3.0-or-later
//! The map of abilities (docs/design/ability-map.md): what an assistant that
//! knows nothing of the program sees from the first message on, and that the
//! map holds everything the program has.

use kangal_core::analysis::StudyKind;
use kangal_core::help;
use kangal_core::i18n::Lang;
use kangal_core::workbench::commands;
use kangal_mcp::map::{self, recipes, MOST};
use kangal_mcp::tools::{FIRST, SETS};
use kangal_mcp::Server;
use serde_json::{json, Value};

kangal_commands::install_for_tests!();

/// The first list of tools has no more characters than this.
const FIRST_LIST: usize = 40_000;
/// Nor the instructions more than this.
/// (3000 before the words on judging a result and on an early version came in.)
const INSTRUCTIONS: usize = 3_500;

struct Agent {
    server: Server,
    id: i64,
    /// What came beside the last answer.
    beside: Vec<Value>,
}

impl Agent {
    fn new() -> Agent {
        Agent::with(Server::new())
    }

    fn with(server: Server) -> Agent {
        let (id, beside) = (0, Vec::new());
        Agent { server, id, beside }
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let m = json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params});
        let reply = self.server.handle(&m.to_string());
        let reply = self.server.handler.with_news(reply).unwrap();
        let mut lines = reply.lines().map(|l| serde_json::from_str(l).unwrap());
        let answer: Value = lines.next().unwrap();
        self.beside = lines.collect();
        assert!(answer["error"].is_null(), "{answer}");
        answer["result"].clone()
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        self.ask("tools/call", json!({"name": tool, "arguments": arguments}))
    }

    /// The text of a page.
    fn page(&mut self, arguments: Value) -> String {
        let r = self.call("abilities", arguments);
        assert_eq!(r["isError"], false, "{r}");
        r["content"][0]["text"].as_str().unwrap().to_owned()
    }

    fn tools(&mut self) -> Vec<Value> {
        let r = self.ask("tools/list", json!({}));
        r["tools"].as_array().unwrap().clone()
    }

    fn tool_names(&mut self) -> Vec<String> {
        let name = |t: Value| t["name"].as_str().unwrap().to_owned();
        self.tools().into_iter().map(name).collect()
    }
}

#[test]
fn every_command_and_every_study_has_one_aim() {
    let mut wrong = Vec::new();
    for section in help::sections() {
        let heading = section.heading(Lang::En);
        for id in &section.ids {
            let aims: Vec<&str> = map::claims(id, &heading).iter().map(|a| &*a.key).collect();
            if aims.len() != 1 {
                wrong.push(format!("{id} ({heading}): {aims:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "aims.json: {wrong:#?}");
    assert_eq!(map::missing(), Vec::<&str>::new());
    // A new study is put to its aim by hand, not left to the group it is in.
    for kind in StudyKind::all_new() {
        let id = kind.about().command;
        let own = |a: &&map::Aim| a.commands.iter().any(|c| c == id);
        assert_eq!(map::aims().iter().filter(own).count(), 1, "the study {id}");
    }
    // Nothing is named that is not there.
    for a in map::aims() {
        for c in &a.commands {
            let there = match (c.strip_prefix("group:"), c.strip_suffix('*')) {
                (Some(g), _) => help::sections()
                    .iter()
                    .any(|s| s.heading(Lang::En).starts_with(g)),
                (_, Some(begin)) => commands().iter().any(|c| c.id.starts_with(begin)),
                _ => commands().iter().any(|k| k.id == c),
            };
            assert!(there, "{}: nothing fits '{c}'", a.key);
        }
    }
}

#[test]
fn every_page_is_short_and_leads_to_others() {
    let mut a = Agent::new();
    let mut pages = vec![String::new(), "recipe".into(), "guide".into()];
    pages.extend(recipes().iter().map(|r| format!("recipe/{}", r.key)));
    for aim in map::aims() {
        assert!(!aim.line.is_empty() && !aim.begin.is_empty(), "{}", aim.key);
        assert!(!aim.limits.is_empty(), "{} tells no limit", aim.key);
        assert!(!aim.next.is_empty(), "{} leads nowhere", aim.key);
        for n in &aim.next {
            assert!(map::aim(n).is_some(), "{}: next {n}", aim.key);
        }
        for r in &aim.recipes {
            assert!(map::recipe(r).is_some(), "{}: recipe {r}", aim.key);
        }
        for s in &aim.sets {
            assert!(SETS.iter().any(|t| t.key == s), "{}: set {s}", aim.key);
        }
        pages.push(aim.key.clone());
        pages.push(format!("guide/{}", aim.chapter));
    }
    for b in map::abilities() {
        pages.push(format!("{}/{}", map::aims()[b.aim].key, b.key));
    }
    for at in &pages {
        let text = map::page(&a.server.workspace, at);
        let text = text.unwrap_or_else(|| panic!("no page {at}"));
        let long = text.chars().count();
        assert!(long <= MOST && long > 40, "{at}: {long} characters");
    }
    // What the page of an aim says can be opened.
    let strength = a.page(json!({"at": "strength"}));
    for part in [
        "strength/loads",
        "recipe/static-study",
        "tool_sets",
        "vibration (",
        "guide/analysis",
    ] {
        assert!(strength.contains(part), "{part} in\n{strength}");
    }
}

/// Also that no command needs more than an empty document to tell its rows.
#[test]
fn every_command_has_a_page_with_the_keys_of_its_dialog() {
    let mut a = Agent::new();
    for c in commands() {
        let text = map::page(&a.server.workspace, c.id).expect(c.id);
        assert!(
            text.contains(c.id) && text.chars().count() <= MOST,
            "{text}"
        );
        assert!(text.contains("Then: "), "{text}");
    }
    let pad = a.page(json!({"at": "pad"}));
    assert!(pad.contains("- f_length (") && pad.contains("mm"), "{pad}");
    assert_eq!(pad, a.page(json!({"at": "part/pad"})));
    let mesh = a.page(json!({"at": "ana_mesh"}));
    assert!(mesh.contains("f_ana_size"), "{mesh}");
}

#[test]
fn the_first_two_answers_show_every_aim() {
    let mut a = Agent::new();
    let hello = a.ask("initialize", json!({"protocolVersion": "2025-06-18"}));
    let instructions = hello["instructions"].as_str().unwrap();
    let long = instructions.chars().count();
    assert!(long <= INSTRUCTIONS, "{long} characters");
    let tools = a.tools();
    let long = json!({ "tools": tools }).to_string().chars().count();
    assert!(long <= FIRST_LIST, "{long} characters");
    assert_eq!(tools[0]["name"], "abilities");
    let map_tool = tools[0]["description"].as_str().unwrap();
    let top = a.page(json!({}));
    for aim in map::aims() {
        assert!(instructions.contains(&format!("- {}: {}", aim.key, aim.line)));
        assert!(map_tool.contains(&aim.title), "{} in {map_tool}", aim.title);
        assert!(top.contains(&format!("- {}: ", aim.key)), "{top}");
    }
    assert!(instructions.contains("abilities {\"at\": key}"));
    assert!(instructions.contains("guide/trust"));
    let early = env!("CARGO_PKG_VERSION").starts_with("0.");
    assert_eq!(instructions.contains("early version"), early);
    // The same by address, for a client that attaches resources.
    let list = a.ask("resources/list", json!({}));
    let address = list["resources"][0]["uri"].clone();
    assert_eq!(address, "openkangal://abilities");
    let read = a.ask("resources/read", json!({ "uri": address }));
    assert_eq!(read["contents"][0]["text"], top);
    let one = a.ask(
        "resources/read",
        json!({"uri": "openkangal://abilities/drawing"}),
    );
    assert!(one["contents"][0]["text"]
        .as_str()
        .unwrap()
        .contains("drw_front_view"));
}

#[test]
fn a_client_that_never_asked_is_told_of_the_map_once() {
    let mut a = Agent::new();
    let refused = a.call("click_feature", json!({"feature": "nothing"}));
    assert_eq!(refused["content"].as_array().unwrap().len(), 1);
    let first = a.call("get_state", json!({}));
    let told = first["content"][1]["text"].as_str().unwrap();
    assert!(told.contains("abilities"), "{told}");
    let second = a.call("get_state", json!({}));
    assert_eq!(second["content"].as_array().unwrap().len(), 1);
    // One that began with the map is not.
    let mut b = Agent::new();
    b.page(json!({}));
    let state = b.call("get_state", json!({}));
    assert_eq!(state["content"].as_array().unwrap().len(), 1);
}

#[test]
fn words_find_the_aim() {
    let mut a = Agent::new();
    for (words, aim) in [
        ("will this bracket break under 500 N", "strength"),
        ("draw a flange with six holes", "part"),
        ("make a drawing with dimensions", "drawing"),
        ("how hot does the housing get", "flow_heat"),
        (
            "bend a cover from a plate and cut it with a laser",
            "sheet_metal",
        ),
        ("find the lightest design that keeps the limit", "best_size"),
        ("add M8 screws and a bearing", "standard_part"),
        ("can it be milled, and what does it cost", "manufacture"),
        ("at which speed does the shaft resonate", "vibration"),
        (
            "Two screws with nuts, does anything collide",
            "assembly",
        ),
        (
            "Two screws with nuts, does anything collide",
            "standard_part",
        ),
        (
            "I have a housing and a lid and would like to know whether they overlap when bolted together",
            "assembly",
        ),
        (
            "The bracket is made of steel and I need a sheet with three views of it for the workshop",
            "drawing",
        ),
        ("composite layered shell skin failure pressure", "composite"),
        ("composite layered shell skin failure pressure", "strength"),
        (
            "Please tell me how loud the fan gets when it turns",
            "sound",
        ),
    ] {
        let text = a.page(json!({ "aim": words }));
        let aims: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("- ")?.split_once(": ").map(|l| l.0))
            .collect();
        assert!(aims[..aims.len().min(4)].contains(&aim), "{words}: {text}");
        assert!(text.chars().count() <= MOST);
    }
    let text = a.page(json!({"aim": "check the strength of a bracket"}));
    assert!(
        text.lines().any(|l| l.starts_with("- strength: ")),
        "{text}"
    );
    assert!(!text.contains("check_out"), "{text}");
    let text = a.page(json!({"aim": "composite layered shell skin failure pressure"}));
    assert!(text.contains("ana_case_thin_part"), "{text}");
    // A page that is not there is looked for by its words.
    let text = a.page(json!({"at": "sheet-metal"}));
    assert!(
        text.contains("no page") && text.contains("- sheet_metal: "),
        "{text}"
    );
}

#[test]
fn the_map_tells_what_is_possible_now() {
    let mut a = Agent::new();
    let now = |a: &mut Agent| {
        let top = a.page(json!({}));
        let line = top
            .lines()
            .find(|l| l.starts_with("Now: "))
            .unwrap()
            .to_owned();
        line
    };
    assert!(now(&mut a).contains("has no body yet"));
    a.call("run_command", json!({"command": "sketch"}));
    assert!(now(&mut a).contains("the command sketch runs"));
    a.call("click_feature", json!({"feature": "xy plane"}));
    assert!(now(&mut a).contains("exit_sketch"));
    a.call("run_command", json!({"command": "circle"}));
    for x in [0, 20] {
        a.call("sketch_point", json!({"x": x, "y": 0}));
    }
    a.call("run_command", json!({"command": "exit_sketch"}));
    a.call("run_command", json!({"command": "pad"}));
    a.call("ok", json!({}));
    let line = now(&mut a);
    assert!(line.contains("has a body") && line.contains("strength") && line.contains("drawing"));
    a.call("new_document", json!({"kind": "product"}));
    let line = now(&mut a);
    assert!(
        line.contains("the product") && line.contains("assembly"),
        "{line}"
    );
}

#[test]
fn tool_sets_are_turned_on_and_every_tool_is_reached_without() {
    let mut a = Agent::new();
    a.server.handler.announces = true;
    assert_eq!(a.tool_names(), FIRST);
    assert!(a.tools().iter().all(|t| t["outputSchema"].is_null()));
    // A tool that is not listed answers, by its name and through call_tool.
    let direct = a.call("list_parameters", json!({}));
    let through = a.call("call_tool", json!({"tool": "list_parameters"}));
    assert_eq!(direct["content"][0], through["content"][0]);
    assert!(a.beside.is_empty());
    let on = a.call("tool_sets", json!({"on": "parameters"}));
    let told = on["content"][0]["text"].as_str().unwrap();
    assert!(told.contains("\"inputSchema\""), "{told}");
    assert_eq!(a.beside[0]["method"], "notifications/tools/list_changed");
    let names = a.tool_names();
    assert!(names.len() > FIRST.len() && names.contains(&"set_formula".to_owned()));
    // On already: nothing has changed.
    a.call("tool_sets", json!({"on": "parameters"}));
    assert!(a.beside.is_empty());
    let wrong = a.call("tool_sets", json!({"on": "nothing"}));
    assert_eq!(wrong["isError"], true);
    assert!(wrong["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("analysis"));
}

/// What is left to the person stays so, whichever way a tool is called.
#[test]
fn a_tool_run_through_another_is_refused_like_the_direct_call() {
    let mut a = Agent::new();
    for (tool, args) in [
        ("plugins", json!({"turn_on": "x"})),
        ("run_macro", json!({"kept": "x"})),
        ("problem_report", json!({"action": "send"})),
        ("set_field", json!({"key": "f_length", "value": 1})),
        ("answer_recovery", json!({"answer": "discard"})),
        ("screenshot", json!({})),
    ] {
        let direct = a.call(tool, args.clone());
        let through = a.call("call_tool", json!({"tool": tool, "arguments": args}));
        assert_eq!(direct["isError"], true, "{tool}: {direct}");
        assert_eq!(direct["content"][0], through["content"][0], "{tool}");
    }
    // Not itself, and not nothing.
    let itself = a.call("call_tool", json!({"tool": "call_tool"}));
    assert_eq!(itself["isError"], true);
    // A host with a window takes its picture for both.
    a.server.handler.screenshots = true;
    let shot = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": "call_tool", "arguments": {"tool": "screenshot"}}});
    let s = &mut a.server;
    let outcome = s
        .handler
        .handle_message(&mut s.workspace, &shot.to_string());
    assert_eq!(outcome, kangal_mcp::Outcome::Screenshot(json!(1), 1.0));
}

#[test]
fn one_client_turns_on_nothing_for_another() {
    let mut a = Agent::new();
    a.server.handler.clients.switch("one");
    a.call("tool_sets", json!({"on": "vault"}));
    a.server.handler.clients.switch("two");
    assert_eq!(a.tool_names(), FIRST);
    a.server.handler.clients.switch("one");
    assert!(a.tool_names().contains(&"vault_status".to_owned()));
}

// ---- the recipes -------------------------------------------------------------

/// Those that compute for longer than a quick test may.
const LONG: [&str; 7] = [
    "static-study-with-a-mesh-check",
    "design-loop",
    "how-can-it-be-made",
    "natural-frequencies",
    "steady-heat",
    "a-block-filled-with-a-gyroid",
    "a-screw-from-the-library",
];

/// Runs the recipes that `take` takes, each as a program of its own over the
/// files of those before it.
fn run(folder: &str, take: fn(&str) -> bool) {
    let name = format!("openkangal-{folder}-{}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    for r in recipes().iter().filter(|r| take(&r.key)) {
        let files = kangal_mcp::storage::http_file_system(folder.to_str()).unwrap();
        let mut a = Agent::with(Server::with_storage(Box::new(files)));
        let mut refused = Vec::new();
        for line in &r.calls {
            let (tool, args) = line.split_once(' ').unwrap_or((line, "{}"));
            let args = serde_json::from_str(args).unwrap_or_else(|e| panic!("{line}: {e}"));
            let answer = a.call(tool, args);
            if answer["isError"] == true {
                refused.push(format!("{line}: {}", answer["content"][0]["text"]));
            }
        }
        let on_purpose = r.title.contains("refused on purpose");
        assert_eq!(refused.is_empty(), !on_purpose, "{}: {refused:#?}", r.title);
    }
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn the_short_recipes_run_as_they_stand() {
    assert!(recipes().len() >= 18, "{}", recipes().len());
    for key in LONG {
        assert!(map::recipe(key).is_some(), "{key}");
    }
    run("recipes", |key| !LONG.contains(&key));
}

#[test]
#[cfg_attr(
    not(feature = "slow-tests"),
    ignore = "slow: studies and a design loop"
)]
fn all_recipes_run_as_they_stand() {
    run("all-recipes", |_| true);
}
