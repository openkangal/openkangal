// SPDX-License-Identifier: AGPL-3.0-or-later
//! Prompts: starting points a client offers its user as commands ("draw a
//! part", "review the open part"). Each is a text with what the user filled
//! in and the order of work that has proved itself with these tools.

use crate::{code, map};
use serde_json::{json, Value};

struct Argument {
    name: &'static str,
    what: &'static str,
    required: bool,
}

struct Prompt {
    name: &'static str,
    title: &'static str,
    what: &'static str,
    /// The page of the map to read first.
    aim: &'static str,
    arguments: &'static [Argument],
    /// The text; `{name}` stands for an argument.
    text: &'static str,
}

const PROMPTS: [Prompt; 9] = [
    Prompt {
        name: "draw_part",
        title: "Draw a part",
        what: "Model a part from a description",
        aim: "part",
        arguments: &[Argument {
            name: "description",
            what: "What the part is, with its dimensions in mm",
            required: true,
        }],
        text: "Model this part in OpenKangal:\n\n{description}\n\n\
               Work as a designer would: a new part (new_document), one sketch and feature at a time, \
               main shape first, holes and dress-up (fillets, chamfers) last. Constrain every sketch \
               fully; get_state gives its degrees of freedom. Find faces and edges with find_subs, not by \
               guessing indices. After each feature read the volume and the errors in the reply, and look at \
               render_shaded after each larger step. Say which dimensions you had to assume. Do not save \
               unless asked.",
    },
    Prompt {
        name: "review_part",
        title: "Review the open part",
        what: "Check the active part for faults and weak construction",
        aim: "measure",
        arguments: &[],
        text: "Review the active OpenKangal document without changing it. Read get_state, look at \
               render_shaded from iso, front and top, and read list_parameters. Report, most serious first: \
               failed or warned features and why; sketches that are not fully constrained; features that \
               depend on faces likely to change; walls, holes and radii that are hard to make; numbers that \
               should be parameters. Name each object as the tree does and give the measured value.",
    },
    Prompt {
        name: "make_drawing",
        title: "Make a drawing",
        what: "Make a dimensioned drawing of the active part or product",
        aim: "drawing",
        arguments: &[Argument {
            name: "sheet",
            what: "Paper size and orientation, for example A3 landscape",
            required: false,
        }],
        text: "Make a drawing of the active OpenKangal document. Sheet: {sheet} (choose a fitting one \
               when this is empty). Find the drawing commands with list_commands (query: drawing, view, \
               dimension). Place a front view that shows most of the shape, the projected views and sections \
               that are needed and no more, then the dimensions a workshop needs to make the part, each once. \
               Update the drawing and report what is not dimensioned.",
    },
    Prompt {
        name: "check_strength",
        title: "Check the strength",
        what: "Set up and judge a static analysis of the active part",
        aim: "strength",
        arguments: &[Argument {
            name: "loads",
            what: "How the part is held and what acts on it, with forces in N",
            required: true,
        }],
        text: "Check the strength of the active OpenKangal part. Loads and supports:\n\n{loads}\n\n\
               Make an analysis of the part (find its commands with list_commands, query: analysis), give it \
               a material, the supports and the loads, mesh it and compute. Read what the analysis tree says \
               is missing before computing. Judge the result: the largest stress and where it is, the \
               displacement, whether a finer mesh changes them, and whether the peak is a real one or lies at \
               a support. State the assumptions; the numbers are only as good as they are.",
    },
    Prompt {
        name: "put_together",
        title: "Put parts together",
        what: "Make an assembly of saved parts with constraints",
        aim: "assembly",
        arguments: &[Argument {
            name: "parts",
            what: "The files of the parts and how they belong together",
            required: true,
        }],
        text: "Put these parts together in OpenKangal:\n\n{parts}\n\n\
               Make a product, insert the files, fix the part the others are held by, and constrain the \
               rest: axes with coincidence, faces with contact or offset. Take screws, nuts and bearings from \
               the library of standard parts. Then update, read list_constraints (each satisfied, how free \
               the parts still are) and run the clash check. Look at render_shaded. Report every clash, what \
               is still free to move, and what you had to assume.",
    },
    Prompt {
        name: "compute_study",
        title: "Compute a study",
        what: "Choose, set up and judge the study that answers a question",
        aim: "strength",
        arguments: &[
            Argument {
                name: "question",
                what: "What you want to know: how hot, how loud, at which frequency, how long it lasts",
                required: true,
            },
            Argument {
                name: "conditions",
                what: "What holds the part, what acts on it, temperatures, flows, with units",
                required: false,
            },
        ],
        text: "Answer this with a study in OpenKangal:\n\n{question}\n\nConditions: {conditions} (ask, or \
               state what you assume, when this is empty)\n\n\
               Find the kind of study with abilities and the question in 'aim'; its page lists the studies \
               with what each one answers. Make an analysis of the active part or product, add the study to \
               the map, connect geometry, material and mesh, and read study_map until nothing is missing. \
               Compute with a coarse mesh first, then a finer one: a result that moves with the mesh is none. \
               Compare it with a hand calculation where there is one. Answer the question in one sentence, \
               then the numbers, the assumptions and what the study does not cover.",
    },
    Prompt {
        name: "design_loop",
        title: "Design in a loop",
        what: "Let the program change dimensions, compute and choose until the limits hold",
        aim: "best_size",
        arguments: &[
            Argument {
                name: "goal",
                what: "What is to be least or most, for example the mass",
                required: true,
            },
            Argument {
                name: "limits",
                what: "What must hold, for example stress below 120 MPa, and what may change",
                required: true,
            },
        ],
        text: "Improve the active design in OpenKangal with a design graph.\n\nGoal: {goal}\nLimits and what \
               may change: {limits}\n\n\
               Compute the study once by hand and make sure it is right: a loop repeats every mistake. Save \
               part and analysis. Then make the graph: a variable for each dimension that may change (two or \
               three, with sensible ends), the results that count, a requirement for each limit, a goal \
               search. Run it, read graph_read, and look at the best design in the part. Do not apply it to \
               the part before you have told what changes and by how much, with the rounds as a table.",
    },
    Prompt {
        name: "sheet_metal_part",
        title: "Draw a sheet metal part",
        what: "Model a bent part and its flat blank",
        aim: "sheet_metal",
        arguments: &[Argument {
            name: "description",
            what: "What the part is, with thickness, bend radius and dimensions in mm",
            required: true,
        }],
        text: "Model this sheet metal part in OpenKangal:\n\n{description}\n\n\
               Set the sheet metal parameters first, then the base wall from a sketch, the walls on its \
               edges, and the openings with cutouts (not holes or pockets). Unfold it and look at the blank. \
               Run the sheet metal check and read every finding: holes near bends, short flanges, small \
               radii. Report the size of the blank, the number of bends, what the check says and what you had \
               to assume, such as the K factor.",
    },
    Prompt {
        name: "find_best_size",
        title: "Find the best size",
        what: "Find the value of one dimension at which a limit just holds",
        aim: "best_size",
        arguments: &[
            Argument {
                name: "dimension",
                what: "The dimension and the values it may have, for example the wall, 3 to 8 mm",
                required: true,
            },
            Argument {
                name: "limit",
                what: "What must hold, for example a safety factor of 2",
                required: true,
            },
        ],
        text: "Find the best value in OpenKangal.\n\nDimension: {dimension}\nIt must hold: {limit}\n\n\
               Take the shortest way: when a formula of a textbook answers it, use that and check it with one \
               study; when one dimension and one study do, compute a few values with ana_vary; only for more \
               make a design graph. Give the values you computed as a table, the one you propose, how far it \
               is from the limit, and whether the mesh is fine enough to tell two neighbours apart.",
    },
];

/// `prompts/list`.
pub fn list() -> Value {
    let rows: Vec<Value> = PROMPTS
        .iter()
        .map(|p| {
            let arguments: Vec<Value> = p
                .arguments
                .iter()
                .map(|a| json!({"name": a.name, "description": a.what, "required": a.required}))
                .collect();
            json!({"name": p.name, "title": p.title, "description": p.what, "arguments": arguments})
        })
        .collect();
    json!({ "prompts": rows })
}

/// `prompts/get`.
pub fn get(params: &Value) -> Result<Value, (i64, String)> {
    let bad = |text: String| (code::INVALID_PARAMS, text);
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let prompt = PROMPTS.iter().find(|p| p.name == name);
    let prompt = prompt.ok_or_else(|| bad(format!("Unknown prompt: {name}")))?;
    let mut parts = vec![prompt.text.to_owned()];
    for a in prompt.arguments {
        let given = params["arguments"][a.name].as_str().unwrap_or("").trim();
        if a.required && given.is_empty() {
            return Err(bad(format!("prompt {name} needs '{}': {}", a.name, a.what)));
        }
        // Only the prompt's own text is searched, never what was filled in.
        let mark = format!("{{{}}}", a.name);
        parts = parts
            .into_iter()
            .enumerate()
            .flat_map(|(i, part)| match part.split_once(&mark) {
                Some((before, after)) if i % 2 == 0 => {
                    vec![before.to_owned(), given.to_owned(), after.to_owned()]
                }
                _ => vec![part],
            })
            .collect();
    }
    // What the map knows of it: the page, and a recipe to begin from.
    if let Some(aim) = map::aim(prompt.aim) {
        let page = format!("\n\nRead abilities {{\"at\": \"{}\"}} first.", aim.key);
        parts.push(page);
        if let Some(key) = aim.recipes.first() {
            parts.push(format!(
                " A recipe that runs: {{\"at\": \"recipe/{key}\"}}."
            ));
        }
    }
    Ok(json!({
        "description": prompt.what,
        "messages": [{"role": "user", "content": {"type": "text", "text": parts.concat()}}],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_holds_what_was_filled_in_and_says_what_is_missing() {
        let asked = json!({"name": "draw_part", "arguments": {"description": "a {sheet} plate"}});
        let p = get(&asked).unwrap();
        let text = p["messages"][0]["content"]["text"].as_str().unwrap();
        assert!(text.contains("a {sheet} plate") && !text.contains("{description}"));
        let e = get(&json!({"name": "draw_part"})).unwrap_err();
        assert!(e.1.contains("description"), "{}", e.1);
        assert_eq!(
            get(&json!({"name": "x"})).unwrap_err().0,
            code::INVALID_PARAMS
        );
        for row in list()["prompts"].as_array().unwrap() {
            let name = row["name"].as_str().unwrap();
            let args: serde_json::Map<String, Value> = row["arguments"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| (a["name"].as_str().unwrap().to_owned(), json!("given")))
                .collect();
            let p = get(&json!({"name": name, "arguments": args})).unwrap();
            let text = p["messages"][0]["content"]["text"]
                .as_str()
                .unwrap()
                .to_owned();
            // What was left of the arguments; the calls of the map have quotes.
            let text = text.replace("{\"", "");
            assert!(!text.contains('{'), "{name}: {text}");
        }
    }
}
