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
            "Where the project stands: what shipped, what is being built, what waits for the owner, what happened recently, and the line the last session left behind. Read this before doing anything else in a project. Its open tasks and themes come with the ids `close_task` and `close_theme` take. Questions, wishes and events come one line each with an [id]; `event` reads one whole.",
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
        changes(
            "set_priority",
            "Change how often a project comes round when the owner says so: `up`, `down`, or a weight. 3 comes round three times as often as 1; 0 leaves the queue.",
            json!({
                "project": project_arg(),
                "change": { "type": "string", "description": "`up`, `down`, or a whole number" },
            }),
            &["project", "change"],
        ),
        adds(
            "raise_idea",
            "Raise a big idea for the owner: a new surface, a companion program, a change to the data model or to what the product is. It waits for the next questionnaire across the line, not in the inbox. Small ideas go straight into the plan instead; `rigger tail ritual` says which is which.",
            json!({
                "project": project_arg(),
                "text": text_arg("The idea, why, what it would cost, and where it came from"),
            }),
            &["project", "text"],
        ),
        adds(
            "refactor_done",
            "Say a project was refactored, or looked at and did not need it, as `rigger refactor ritual` asks. That starts the count to its next one, and takes this week's slot.",
            json!({
                "project": project_arg(),
                "text": text_arg("The theme: what was measured, before and after"),
            }),
            &["project", "text"],
        ),
        adds(
            "tail_done",
            "Say the plan has been gone through at the start of a turn, as `rigger tail ritual` asks, so this turn does not ask again.",
            json!({
                "project": project_arg(),
                "text": text_arg("What changed: versions added, wishes sorted, ideas raised"),
            }),
            &["project", "text"],
        ),
        adds(
            "move_first",
            "Put a project first in the queue until its next release, when the owner says it cannot wait for its turn.",
            json!({
                "project": project_arg(),
                "why": { "type": "string", "description": "Why it cannot wait; the owner's words" },
            }),
            &["project"],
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
            "The stage being built and the alpha beside it: their open tasks, themes and conditions, each with the id `close_task`, `close_theme` or `meet_condition` takes; and what waits for its release.",
            json!({ "project": project_arg() }),
            &["project"],
        ),
        adds(
            "record_decision",
            "Record a decision and the reason behind it. Reasons outlive the decision, so write why, not only what. Name the `principle` when the decision is one more instance of something this line already believes - `why_principle` then reads the whole thread.",
            json!({
                "project": subject_arg(),
                "task": task_arg(),
                "text": text_arg("What happened, in full sentences"),
                "principle": { "type": "string", "description": "The principle this stands on, in the words the record already uses; `principles` lists them" },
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
            "record_state",
            "Put one line at the top of the hub's state block: where the project stands after this sitting, the way a README's «Состояние» tells it. Only when the state shifted - a release, a block closed, a plan reground.",
            json!({ "project": project_arg(), "text": text_arg("One sentence, bold headline first, for the README's state block") }),
            &["project", "text"],
        ),
        adds(
            "set_next_step",
            "Leave the next session one line to start from. The newest one wins; it is not a list. With `task`, the line belongs to the card.",
            json!({ "project": subject_arg(), "task": task_arg(), "text": text_arg("The one line the next session starts from") }),
            &["text"],
        ),
        adds(
            "ask_owner",
            "Ask the owner something only they can settle. The question waits in the packet until they answer it - it does not reach them now, so do not block on it. Say what it asks of them with `kind`; offer the answers there are as `options`, which they pick from without opening the question; say in `advice` which you would take and in `opens` what an answer lets through. Asking the same text again adds to the question. Give `due` when the answer is needed by a day. A mockup is shown with `theme_mockup`.",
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
        reads(
            "principles",
            "The principles the record stands on, with how often each has been invoked. Read this before naming one, so a decision joins a thread rather than starting a synonym of it.",
            json!({}),
            &[],
        ),
        reads(
            "why_principle",
            "Every decision across the line that stands on one principle, oldest first: how the line came to believe it, and what it has cost.",
            json!({ "principle": { "type": "string", "description": "The name, as `principles` spells it" } }),
            &["principle"],
        ),
        changes(
            "link",
            "Tie two projects together so the record can see the line as a graph. `pair` is two halves of one capability and neither ships alone; `consumer` is this project drawing on the other; `donor` is the other drawing on this one. Anchor a version on a side by writing it as `sample@v1.13.0`. Only pairs are checked for drift - `queue` says when one half shipped without the other. A consumer's tie can say what it reads of the other - its commit scopes, and paths written with a `/` - so that a breaking release moves it only when it reaches one of them, and can say its reading is still to come, so that none moves it yet; a reading a version of the consumer brings is anchored there instead and waits for it. Said of a tie already recorded, `reads` and `waits` replace what it said. A tie the record already holds bare or with other versions is named in the answer: both are kept, and the one not meant is for the owner to remove.",
            json!({
                "from": { "type": "string", "description": "Project on this side, or `project@version`" },
                "to": { "type": "string", "description": "Project on the other side, or `project@version`" },
                "kind": { "type": "string", "description": "pair, consumer or donor; pair when omitted" },
                "note": { "type": "string", "description": "A sentence saying what the two share" },
                "reads": { "type": "array", "items": { "type": "string" }, "description": "What the consumer reads of the other: commit scopes such as `version`, and paths of its repository such as `src/line.rs`; all of it when omitted" },
                "waits": { "type": "boolean", "description": "The consumer reads none of it yet, and no version of it is named for the reading" },
            }),
            &["from", "to"],
        ),
        reads(
            "links",
            "What a project is tied to, read from its side: its pairs, what it draws on, what draws on it, and the orders its neighbours have placed.",
            json!({ "project": project_arg() }),
            &["project"],
        ),
        changes(
            "correct",
            "Put a record right when it proves wrong: a decision, a finding or any other event says the new words in place of the old, under the same id, and the old ones are kept beside it. Better than a second record that says the first was mistaken: whoever searches finds both. What was read from a commit stays as the commit says it. What an open question says beside its text - its options, its advice, what it opens, its place, its day - is put right the same way.",
            json!({
                "id": { "type": "integer", "description": "Id of the event, as the packet lists it; it says which project it is of" },
                "text": text_arg("What is true, whole: it stands in place of what was there. Omit when only the parts of a question below change"),
                "kind": { "type": "string", "enum": ["decide", "look", "give", "check"], "description": "Of an open question: what it asks of the owner" },
                "options": { "type": "array", "items": { "type": "string" }, "description": "Of an open question: the answers to choose from, in place of those it had" },
                "advice": text_arg("Of an open question: which answer you would take, and why"),
                "opens": { "type": "array", "items": { "type": "string" }, "description": "Of an open question: what an answer lets through, in place of what it said" },
                "at": text_arg("Of an open question: where the owner has to be to answer it"),
                "due": { "type": "string", "description": "Of an open question: the day the answer is needed by" },
            }),
            &["id"],
        ),
        changes(
            "resolve",
            "Answer a question waiting for the owner, or mark a wish sorted into the plan, so it leaves the packet. Ids come from the packet. Answer a question only when the owner has actually said something - this records their answer, not your guess at it. A question asked in another open one now is closed with `into`.",
            json!({
                "id": { "type": "integer", "description": "Id of the question, wish or blocker, as the packet lists it; it says which project it is of" },
                "answer": text_arg("What the owner decided; recorded as a decision. A question is closed by nothing else. Omit for a wish, or with `built` say what was built."),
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
            "snooze_task",
            "Put a task out of sight until a day: it leaves the packet and the stage until then, and a stage whose every open task is frozen or asleep stops being the current one. Omit `until` to wake it now. Ids come from `plan`, which lists sleeping tasks too.",
            json!({
                "project": project_arg(),
                "task": { "type": "integer", "description": "Task id, as `plan` lists it" },
                "until": { "type": "string", "description": "The day it comes back: 2026-10-05, monday, +3d, 3d, 2w. Omit to wake it" },
            }),
            &["project", "task"],
        ),
        changes(
            "close_task",
            "Mark tasks of the current stage done: one by `task`, or several at once by `tasks`. Ids come from `context` or `plan`.",
            json!({
                "project": project_arg(),
                "task": { "type": "integer", "description": "Task id, as `plan` lists it" },
                "tasks": { "type": "array", "items": { "type": "integer" }, "description": "Several of them at once: all or, when one is refused, none" },
            }),
            &["project"],
        ),
        changes(
            "theme_mockup",
            "Say where the mockup of one or more themes is, so the owner is asked to look at it: the code of those themes waits for their yes. Without `url` it says they begin with a mockup still to be drawn. A theme that adds or visibly changes a screen begins with one. Ids come from `plan`.",
            json!({
                "themes": { "type": "array", "items": { "type": "integer" }, "description": "Theme ids, as `plan` lists them; one mockup can be of several" },
                "url": { "type": "string", "description": "Where the mockup is" },
                "text": text_arg("What to ask of the owner, in your own words; optional"),
            }),
            &["themes"],
        ),
        changes(
            "close_theme",
            "Mark every open task of a theme done, when the theme is: one coherent thing of the version, which is what a turn finishes. Its id comes from `context` or `plan`.",
            json!({ "theme": { "type": "integer", "description": "Theme id, as `plan` shows it after the title" } }),
            &["theme"],
        ),
        changes(
            "meet_condition",
            "Say that a condition of a milestone is met, once you have seen it so: a milestone goes out when all of them are. `not` takes it back.",
            json!({
                "condition": { "type": "integer", "description": "Condition id, as `plan` shows it" },
                "not": { "type": "boolean", "description": "It is not met after all" },
            }),
            &["condition"],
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
