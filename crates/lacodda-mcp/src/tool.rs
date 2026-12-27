//! A tool as a product declares it, the call it is handed and the answer it
//! gives.

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::arguments;

/// What a client is told of one tool: its name, what it is for, the shape of
/// its arguments, and what a call of it does.
///
/// The last one has no default. A client asks a person before it runs a tool
/// that says nothing of itself, and lets one that only reads go ahead; so a
/// tool is made by saying which it is - [`reads`](Tool::reads),
/// [`adds`](Tool::adds) or [`changes`](Tool::changes).
#[derive(Debug, Clone)]
pub struct Tool {
    pub(crate) name: String,
    title: Option<String>,
    description: String,
    pub(crate) schema: Value,
    effect: Effect,
    reaches_out: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    Reads,
    Adds,
    Changes,
}

impl Tool {
    /// A tool that only reads: calling it changes nothing, however often.
    pub fn reads(name: impl Into<String>, description: impl Into<String>) -> Tool {
        Tool::new(name.into(), description.into(), Effect::Reads)
    }

    /// A tool that adds to what is there and takes nothing away: a note, a
    /// proposal, a line in a journal.
    pub fn adds(name: impl Into<String>, description: impl Into<String>) -> Tool {
        Tool::new(name.into(), description.into(), Effect::Adds)
    }

    /// A tool that may replace or remove what is there.
    pub fn changes(name: impl Into<String>, description: impl Into<String>) -> Tool {
        Tool::new(name.into(), description.into(), Effect::Changes)
    }

    fn new(name: String, description: String, effect: Effect) -> Tool {
        Tool {
            name,
            title: None,
            description,
            schema: json!({}),
            effect,
            reaches_out: false,
        }
        .takes(json!({}), &[])
    }

    /// The name a person is shown, where a client shows one.
    pub fn title(mut self, title: impl Into<String>) -> Tool {
        self.title = Some(title.into());
        self
    }

    /// The arguments: JSON Schema of each by name, and the ones a call cannot
    /// do without. A tool that is not told takes none.
    ///
    /// What is written here is what is listed and what is checked: an
    /// argument by another name, or of another kind, never reaches the tool.
    /// An object inside is held to its own `properties` the same way, unless
    /// it says `"additionalProperties": true`.
    pub fn takes(mut self, properties: Value, required: &[&str]) -> Tool {
        self.schema = json!({ "type": "object", "properties": properties, "required": required });
        arguments::close(&mut self.schema);
        self
    }

    /// The tool asks something beyond this machine: a server, a stand.
    pub fn reaches_out(mut self) -> Tool {
        self.reaches_out = true;
        self
    }

    /// The name a client calls it by.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Holds arguments to the schema, as the server does before a call, and
    /// settles them. For a tool that runs other tools with arguments of its
    /// own: a batch of calls in one.
    pub fn check(&self, arguments: &mut Map<String, Value>) -> Result<(), String> {
        arguments::check(&self.name, &self.schema, arguments)
    }

    /// The entry in the list of tools.
    pub(crate) fn listed(&self) -> Value {
        let mut annotations = json!({
            "readOnlyHint": self.effect == Effect::Reads,
            "destructiveHint": self.effect == Effect::Changes,
            "idempotentHint": self.effect == Effect::Reads,
            "openWorldHint": self.reaches_out,
        });
        let mut listed = json!({ "name": self.name, "description": self.description, "inputSchema": self.schema });
        if let Some(title) = &self.title {
            listed["title"] = json!(title);
            // Where a client older than the field above looks for it.
            annotations["title"] = json!(title);
        }
        listed["annotations"] = annotations;
        listed
    }

    /// What is wrong with the declaration, for [`crate::Server::faults`].
    pub(crate) fn faults(&self) -> Vec<String> {
        let mut faults = Vec::new();
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
        if self.name.is_empty() || self.name.len() > 128 || !self.name.chars().all(plain) {
            faults.push(format!(
                "`{}` is not a name for a tool: letters, digits, `_`, `-` and `.`, up to 128 of them",
                self.name
            ));
        }
        if self.description.len() < 30 {
            faults.push(format!("`{}` is described in too few words for a model to know when to call it", self.name));
        }
        arguments::faults(&self.schema, &format!("`{}`", self.name), &mut faults);
        faults
    }
}

/// Who is at the other end, in its own words. For a line in a journal or the
/// name on a proposal, never for deciding what it may do: nothing checks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub name: String,
    pub version: Option<String>,
}

impl Client {
    pub(crate) fn read(info: Option<&Value>) -> Option<Client> {
        let said = |key: &str| {
            let text = info?.get(key)?.as_str()?.trim();
            (!text.is_empty()).then(|| text.to_string())
        };
        Some(Client {
            name: said("name")?,
            version: said("version"),
        })
    }
}

/// One call of a tool, its arguments already held to the schema.
///
/// The readers below answer `None` for an argument that was not given; one of
/// the wrong kind was refused before the tool ran.
#[derive(Debug)]
pub struct Call<'a> {
    pub(crate) name: &'a str,
    pub(crate) arguments: Map<String, Value>,
    pub(crate) client: Option<&'a Client>,
}

impl Call<'_> {
    /// The tool that was called: for one handler that answers for several.
    pub fn name(&self) -> &str {
        self.name
    }

    /// Who called, when the client said so.
    pub fn client(&self) -> Option<&Client> {
        self.client
    }

    /// Everything that was given, as it was given.
    pub fn arguments(&self) -> &Map<String, Value> {
        &self.arguments
    }

    /// A text with the space around it taken off. One of nothing but space is
    /// a text that was not given.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.arguments.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
    }

    /// The texts of a list, each as [`text`](Call::text) reads one. Where the
    /// schema lets a single text stand for a list of one, it is read as that.
    pub fn texts(&self, key: &str) -> Vec<&str> {
        let given = match self.arguments.get(key) {
            Some(Value::Array(items)) => items.as_slice(),
            Some(one) => std::slice::from_ref(one),
            None => &[],
        };
        given.iter().filter_map(Value::as_str).map(str::trim).filter(|text| !text.is_empty()).collect()
    }

    /// A switch; one not given is off.
    pub fn flag(&self, key: &str) -> bool {
        self.arguments.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    /// A whole number, of either sign: an id.
    pub fn integer(&self, key: &str) -> Option<i64> {
        self.arguments.get(key).and_then(Value::as_i64)
    }

    /// How many of something. A schema that lets a number below zero through
    /// gets `None` here, so say `"minimum": 0` in it.
    pub fn count(&self, key: &str) -> Option<usize> {
        self.arguments.get(key).and_then(Value::as_u64).and_then(|count| usize::try_from(count).ok())
    }

    /// Any number.
    pub fn number(&self, key: &str) -> Option<f64> {
        self.arguments.get(key).and_then(Value::as_f64)
    }
}

/// What a tool answers with.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Answer {
    /// Words for the model to read.
    Text(String),
    /// A document, best the very one the matching command prints with
    /// `--json`. It is sent as text and as structured content both, so a
    /// client that reads either reads the same thing.
    Document(Value),
}

impl Answer {
    /// A document from whatever the product already serialises.
    pub fn document(document: impl Serialize) -> Result<Answer, serde_json::Error> {
        serde_json::to_value(document).map(Answer::Document)
    }

    /// The result of a call. `any_structure` is whether the client's revision
    /// takes any JSON as structured content: before 2026-07-28 it had to be an
    /// object, and a client of those days refuses the whole answer over a
    /// list. It gets the list as text.
    pub(crate) fn result(self, any_structure: bool) -> Value {
        match self {
            Answer::Text(text) => json!({ "content": [{ "type": "text", "text": text }] }),
            Answer::Document(document) => {
                // On one line: the reader is a program or a model, and the
                // indents are a third of a long document.
                let mut result = json!({ "content": [{ "type": "text", "text": document.to_string() }] });
                if any_structure || document.is_object() {
                    result["structuredContent"] = document;
                }
                result
            }
        }
    }
}

impl From<String> for Answer {
    fn from(text: String) -> Answer {
        Answer::Text(text)
    }
}

impl From<&str> for Answer {
    fn from(text: &str) -> Answer {
        Answer::Text(text.to_string())
    }
}
