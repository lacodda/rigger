//! The tools, as they are listed: what each is for and what it takes.

use lacodda_mcp::Tool;
use serde_json::{Value, json};

/// A tool that only reads the record.
fn reads(name: &str, description: &str, properties: Value, required: &[&str]) -> Tool {
    Tool::reads(name, description).takes(properties, required)
}

/// A tool that writes to the record and takes nothing out of it.
fn adds(name: &str, description: &str, properties: Value, required: &[&str]) -> Tool {
    Tool::adds(name, description).takes(properties, required)
}

/// A tool that puts something in place of what the record says.
fn changes(name: &str, description: &str, properties: Value, required: &[&str]) -> Tool {
    Tool::changes(name, description).takes(properties, required)
}

/// The argument every tool takes: which project it speaks about.
fn project_arg() -> Value {
    json!({ "type": "string", "description": "Project name, as `rigger project list` shows it" })
}

/// What a name may be where a ticket will do as well as a project.
pub(super) const SUBJECT: &str = "Project name, as `rigger project list` shows it; or a ticket's key, where the work goes by tickets";

fn subject_arg() -> Value {
    json!({ "type": "string", "description": SUBJECT })
}

fn text_arg(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn task_arg() -> Value {
    json!({ "type": "string", "description": "What it is about, when that is one thing: the id `plan` lists for a line of the plan, or a card's key, alias or id" })
}

/// The tools, in the order a session uses them: read the record, then write
/// to it.
pub(super) fn tools() -> Vec<Tool> {
    let record = |kind: &str, what: &str| {
        adds(
            &format!("record_{kind}"),
            what,
            json!({ "project": subject_arg(), "task": task_arg(), "text": text_arg("What happened, in full sentences") }),
            &["text"],
        )
    };
    vec![
        reads(
            "context",
            "Where the project stands: what shipped, what is being built, what waits for the owner, what happened recently, and the line the last session left behind. Read this before doing anything else in a project. Its open tasks and themes come with the ids `close_task` takes. Questions, wishes and events come one line each with an [id]; `event` reads one whole.",
            json!({
                "project": subject_arg(),
                "budget": { "type": "integer", "description": "Token budget for the packet; the default is 3000" },
            }),
            &["project"],
        ),
        adds(
            "queue",
            "What comes next across the whole line: every project in the order it gets a turn, with its stage and the reason it comes where it does. Reads git first. Use it when the owner asks to get on with the line without naming a project - then read the first project's `context` and take its stage to a release. Where the work goes by tickets it is the tickets in their order, and what else is on the desk.",
            json!({}),
            &[],
        ),
        reads(
            "event",
            "Read one recorded event whole by the [id] the packet or the queue printed: a wish before building it, a question before acting near it, a decision the packet shortened to its first sentence, a neighbour's change the queue says to take up. The id alone names it; what is printed says whose it is.",
            json!({
                "id": { "type": "integer", "description": "Id of the event, as the packet or the queue lists it in brackets" },
            }),
            &["id"],
        ),
        reads(
            "plan",
            "The stage being built and the alpha beside it: their open tasks, themes and conditions, each with its id; and what waits for its release.",
            json!({ "project": project_arg() }),
            &["project"],
        ),
        adds(
            "record_decision",
            "Record a decision and the reason behind it. Reasons outlive the decision, so write why, not only what. Name the `principle` when the decision is one more instance of something this line already believes.",
            json!({
                "project": subject_arg(),
                "task": task_arg(),
                "text": text_arg("What happened, in full sentences"),
                "principle": { "type": "string", "description": "The principle this stands on, in the words the record already uses; `rigger why --principles` lists them" },
            }),
            &["text"],
        ),
        record(
            "finding",
            "Record something learnt about the code or the domain that the next session would otherwise learn again.",
        ),
        record("pitfall", "Record a trap worth remembering: what looked right, what actually happened."),
        adds(
            "record_blocker",
            "Record what stops this project's tag and is out of your reach: a missing key or access, a pipeline red for reasons outside the project, someone else's broken service. Not for what is hard, long or unclear. The project leaves the queue with this as its reason, so the line goes on, until `resolve` clears it or a later release settles it. One that waits for a service comes back to the queue in a few days to be looked at again; one that waits for the owner stands in their inbox.",
            json!({
                "project": project_arg(),
                "text": text_arg("What stops the tag, and what is already checked"),
                "waits_for": { "type": "string", "enum": ["owner", "service"], "description": "`owner` when only the owner can put it right; `service` for a pipeline or a service outside" },
            }),
            &["project", "text", "waits_for"],
        ),
        record("change", "Record something that changed in the product."),
        reads(
            "task_find",
            "Find the card a line of text means - by ticket id, by title, by case number - and say whether to take it, ask, or make a new one. Give the task exactly as it was handed over.",
            json!({ "query": text_arg("The task as it was handed over: id, title, numbers, any of them") }),
            &["query"],
        ),
        reads(
            "task_context",
            "Where a task stands: what it is, where it is worked, and everything written against it - decisions, findings, pitfalls, the plan of edits, changes, the next step. A session on a card starts here. For a line of a plan: its version and theme, the lines beside it, and what was written about it and while it was being done.",
            json!({
                "task": { "type": "string", "description": "Card key, alias or id, or the id `plan` lists for a line of the plan" },
                "budget": { "type": "integer", "description": "Token budget for the packet; the default is 3000" },
            }),
            &["task"],
        ),
        adds(
            "record_plan",
            "A step of the plan of edits for a card: what will be changed, where, in what order. Give `task`.",
            json!({ "project": subject_arg(), "task": task_arg(), "text": text_arg("The step, in full sentences") }),
            &["text"],
        ),
        adds(
            "set_next_step",
            "Leave the next session one line to start from. The newest one wins; it is not a list. With `task`, the line belongs to the card.",
            json!({ "project": subject_arg(), "task": task_arg(), "text": text_arg("The one line the next session starts from") }),
            &["text"],
        ),
        adds(
            "ask_owner",
            "Ask the owner something only they can settle. The question waits in the packet until they answer it - it does not reach them now, so do not block on it. Say what it asks of them with `kind`; offer the answers there are as `options`, which they pick from without opening the question; say in `advice` which you would take and in `opens` what an answer lets through. Asking the same text again adds to the question. Give `due` when the answer is needed by a day.",
            json!({
                "project": subject_arg(),
                "text": text_arg("The question, with enough context to answer it cold"),
                "kind": { "type": "string", "enum": ["decide", "look", "give", "check"], "description": "decide: choose or say what they think; look: look at something and say whether it will do; give: a key, an account, money, a file; check: try something by hand that no check can" },
                "options": { "type": "array", "items": { "type": "string" }, "description": "The answers to choose from, a few words each" },
                "advice": text_arg("Which answer you would take, and why, in one sentence"),
                "opens": { "type": "array", "items": { "type": "string" }, "description": "What an answer lets through: a version, a theme, a step of the work" },
                "at": text_arg("Where the owner has to be to answer it: the work machine, a phone, a second display. Omit when it can be answered anywhere"),
                "due": { "type": "string", "description": "The day the answer is needed by: 2026-09-25, tomorrow, +3d, friday" },
            }),
            &["project", "text"],
        ),
        adds(
            "record_shipped",
            "Record a release as the release engine made it: the tag, whether a release with its archives went out, which registries it reached, and whether it was installed for the owner or deployed. The version closes on this word rather than on a guess from the tag, and `sync` does not overwrite what is recorded here.",
            json!({
                "project": project_arg(),
                "tag": { "type": "string", "description": "The tag the release went out under, as v0.23.0" },
                "release": { "type": "boolean", "description": "Whether a release with its archives was published" },
                "registries": { "type": "array", "items": { "type": "string" }, "description": "The registries it reached: crates.io, npm" },
                "installed": { "type": "boolean", "description": "Whether it was installed for the owner" },
                "deployed": { "type": "boolean", "description": "Whether it was deployed" },
                "text": text_arg("Anything worth keeping about how it went; optional"),
            }),
            &["project", "tag"],
        ),
        adds(
            "wish",
            "Record something to sort into the plan later. Give `from` when one project is asking another for something: the order then shows on the neighbour's packet and in the owner's inbox as theirs.",
            json!({
                "project": project_arg(),
                "text": text_arg("What you want, and why it would help"),
                "from": { "type": "string", "description": "The project asking, when a neighbour is placing the order" },
                "waits": { "type": "boolean", "description": "With `from`: that project's stage cannot go on without this, so this project moves up in the queue" },
            }),
            &["project", "text"],
        ),
        changes(
            "correct",
            "Put a record right when it proves wrong: a decision, a finding or any other event says the new words in place of the old, under the same id, and the old ones are kept beside it. Better than a second record that says the first was mistaken: whoever searches finds both. What was read from a commit stays as the commit says it. The other parts of an open question - its options, its advice, its day - are put right by asking it again.",
            json!({
                "id": { "type": "integer", "description": "Id of the event, as the packet lists it; it says which project it is of" },
                "text": text_arg("What is true, whole: it stands in place of what was there"),
            }),
            &["id", "text"],
        ),
        changes(
            "resolve",
            "Answer a question waiting for the owner, or mark a wish sorted into the plan, so it leaves the packet. Ids come from the packet. Answer a question only when the owner has actually said something - this records their answer, not your guess at it. A question asked in another open one now is closed with `into`. An answer the packet lists to be taken up is resolved by its own id, once what it opens is done or has its place in the plan.",
            json!({
                "id": { "type": "integer", "description": "Id of the question, wish, blocker or answer to take up, as the packet lists it; it says which project it is of" },
                "answer": text_arg("What the owner decided; recorded as a decision. A question is closed by nothing else. Omit for a wish, or with `built` say what was built; for an answer taken up, say what was done."),
                "built": { "type": "boolean", "description": "A neighbour's order is built, not only sorted into the plan: the neighbour moves up once this is released and it has waited its share" },
                "option": { "type": "integer", "description": "The number of the option the owner picked; `answer` then holds what they said beside it" },
                "approve": { "type": "boolean", "description": "The owner said the mockup this question asks about will do: its themes may go into code" },
                "into": { "type": "integer", "description": "The question is asked in this other open one of its project now: it is closed, and the answer to that one is its answer. No word of the owner is needed" },
                "later": { "type": "string", "description": "The owner said not now: the day the question comes back to their inbox, as 2026-09-25, +7d, monday" },
                "still": { "type": "boolean", "description": "A blocker was looked at and still stands: nothing is closed, and the project stays out of the queue for a few more days" },
            }),
            &["id"],
        ),
        changes(
            "set_task_status",
            "Give a task of the current stage, or several at once, a status: new, active, waiting-handoff, frozen, done or dropped. Ids come from `context` or `plan`. `active` is the one being worked on; `waiting-handoff` is handed to someone else; `frozen` is set aside on purpose; `dropped` strikes it, such as a copy that stands in another stage too.",
            json!({
                "project": project_arg(),
                "task": { "type": "integer", "description": "Task id, as `plan` lists it" },
                "tasks": { "type": "array", "items": { "type": "integer" }, "description": "Several of them at once: all or, when one is refused, none" },
                "status": { "type": "string", "description": "One of new, active, waiting-handoff, frozen, done, dropped" },
            }),
            &["project", "status"],
        ),
        changes(
            "close_task",
            "Mark work of the plan done: a line by `task`, several at once by `tasks`, or by `theme` every open line of one - one coherent thing of the version, which is what a turn finishes. Ids come from `context` or `plan`.",
            json!({
                "project": project_arg(),
                "task": { "type": "integer", "description": "Task id, as `plan` lists it" },
                "tasks": { "type": "array", "items": { "type": "integer" }, "description": "Several of them at once: all or, when one is refused, none" },
                "theme": { "type": "integer", "description": "Theme id, as `plan` shows it after the title" },
            }),
            &["project"],
        ),
        reads(
            "doc_show",
            "Read a handwritten text of the project: its vision, its rituals, a research note - \
             or a piece of the prose in the files its hub is written from, such as the opening of \
             the plan (`План.md`) or a section of it (`План.md#<heading>`). \
             Without a `slug`, lists what there is and the day each was last changed.",
            json!({
                "project": project_arg(),
                "slug": { "type": "string", "description": "Which text; omit to list them. The start of a heading is enough" },
                "about": { "type": "string", "description": "Only the passages that say these words, each whole and under its heading: `release`, `backup restore`. A part of the text, so never what `doc_write` is given" },
            }),
            &["project"],
        ),
        changes(
            "doc_write",
            "Write a handwritten text into the record: a research note you were asked to make, \
             or a correction to the vision, or to the prose of a plan or a README. Replaces the \
             whole text at that address, so read it with `doc_show` first and send back the whole \
             of it; a piece of prose opens with its heading, and a heading added below starts a \
             piece of its own.",
            json!({
                "project": project_arg(),
                "slug": { "type": "string", "description": "Which text, as `doc_show` lists it; a new document is made if there is none" },
                "kind": { "type": "string", "description": "vision, decisions, research, rituals or other; only for a new one" },
                "title": { "type": "string", "description": "What it is called; only needed for a new one" },
                "body": { "type": "string", "description": "The whole text of the document, in markdown" },
            }),
            &["project", "slug", "body"],
        ),
    ]
}
