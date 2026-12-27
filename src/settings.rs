//! The settings file of the assistant: a hook added, and everything else left
//! as the person wrote it.
//!
//! The file is theirs. Read into a tree and printed again it comes back with
//! its keys in another order and its own spacing gone, and a file that could
//! not be read was once taken for an empty one and written over. So the values
//! are carried through as the text they are, and what does not read as
//! expected is refused rather than repaired.

use std::fmt;

use anyhow::{Context, Result, bail};
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;

/// An object as its keys and the text of their values, in the order written.
struct Fields(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Read;
        impl<'de> Visitor<'de> for Read {
            type Value = Fields;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Fields, A::Error> {
                let mut fields = Vec::new();
                while let Some(field) = map.next_entry()? {
                    fields.push(field);
                }
                Ok(Fields(fields))
            }
        }
        deserializer.deserialize_map(Read)
    }
}

impl Fields {
    fn read(text: &str, what: &str) -> Result<Fields> {
        serde_json::from_str(text).with_context(|| format!("{what} is not an object of JSON"))
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.0.iter().find(|(name, _)| name == key).map(|(_, value)| value.get())
    }

    fn set(&mut self, key: &str, text: String) -> Result<()> {
        let value = RawValue::from_string(text)?;
        match self.0.iter_mut().find(|(name, _)| name == key) {
            Some((_, held)) => *held = value,
            None => self.0.push((key.to_string(), value)),
        }
        Ok(())
    }

    fn write(&self, layout: &Layout, depth: usize) -> Result<String> {
        let mut lines = Vec::new();
        for (key, value) in &self.0 {
            lines.push(format!("{}: {}", serde_json::to_string(key)?, value.get()));
        }
        Ok(layout.block('{', &lines, '}', depth))
    }
}

/// How the file is laid out: what a level is indented by, and how a line ends.
struct Layout {
    indent: String,
    newline: &'static str,
}

impl Layout {
    fn of(text: &str) -> Layout {
        let indent = text.lines().skip(1).find(|line| !line.trim().is_empty()).map(|line| {
            let depth = line.len() - line.trim_start().len();
            line[..depth].to_string()
        });
        Layout {
            indent: indent.filter(|indent| !indent.is_empty()).unwrap_or_else(|| "  ".to_string()),
            newline: if text.contains("\r\n") { "\r\n" } else { "\n" },
        }
    }

    /// Lines between brackets, one level deeper than `depth`.
    fn block(&self, open: char, lines: &[String], close: char, depth: usize) -> String {
        if lines.is_empty() {
            return format!("{open}{close}");
        }
        let inner = self.indent.repeat(depth + 1);
        let outer = self.indent.repeat(depth);
        let nl = self.newline;
        let body = lines.iter().map(|line| format!("{inner}{line}")).collect::<Vec<_>>().join(&format!(",{nl}"));
        format!("{open}{nl}{body}{nl}{outer}{close}")
    }
}

/// The settings with `command` run whenever the assistant stops, or `None` when
/// a hook there already runs something that `is_it`.
pub fn with_stop_hook(settings: &str, command: &str, is_it: &str) -> Result<Option<String>> {
    let settings = settings.trim_start_matches('\u{feff}');
    let layout = Layout::of(settings);
    let mut whole = match settings.trim().is_empty() {
        true => Fields(Vec::new()),
        false => Fields::read(settings, "the file")?,
    };
    let mut hooks = match whole.get("hooks") {
        Some(text) => Fields::read(text, "`hooks`")?,
        None => Fields(Vec::new()),
    };
    let stop: Vec<Box<RawValue>> = match hooks.get("Stop") {
        Some(text) => serde_json::from_str(text).context("`hooks.Stop` is not a list")?,
        None => Vec::new(),
    };
    for entry in &stop {
        let entry: serde_json::Value = serde_json::from_str(entry.get())?;
        if runs(&entry, is_it) {
            return Ok(None);
        }
    }
    let mut entries: Vec<String> = stop.iter().map(|entry| entry.get().to_string()).collect();
    entries.push(serde_json::json!({ "hooks": [{ "type": "command", "command": command }] }).to_string());
    hooks.set("Stop", layout.block('[', &entries, ']', 2))?;
    whole.set("hooks", hooks.write(&layout, 1)?)?;
    let written = whole.write(&layout, 0)? + layout.newline;
    // Read back before it is anybody's settings.
    if serde_json::from_str::<serde_json::Value>(&written).is_err() {
        bail!("the file would not have read back");
    }
    Ok(Some(written))
}

/// Whether some command in an entry of the hooks says `what`.
fn runs(entry: &serde_json::Value, what: &str) -> bool {
    match entry {
        serde_json::Value::Object(fields) => fields.iter().any(|(key, value)| match value.as_str() {
            Some(text) => key == "command" && text.contains(what),
            None => runs(value, what),
        }),
        serde_json::Value::Array(items) => items.iter().any(|item| runs(item, what)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMAND: &str = "rigger session end --remind";

    fn added(settings: &str) -> String {
        with_stop_hook(settings, COMMAND, "rigger session end").unwrap().unwrap()
    }

    #[test]
    fn a_hook_goes_into_a_file_that_is_not_there_yet() {
        let written = added("");
        let read: serde_json::Value = serde_json::from_str(&written).unwrap();
        assert_eq!(read["hooks"]["Stop"][0]["hooks"][0]["command"], COMMAND);
        assert!(with_stop_hook(&written, COMMAND, "rigger session end").unwrap().is_none(), "added twice");
    }

    /// What the person wrote stays as they wrote it: the order, the layout,
    /// the numbers, and the hooks of their own.
    #[test]
    fn everything_else_stays_as_it_was_written() {
        let theirs = "{\r\n    \"theme\": \"dark\",\r\n    \"apple\": 1.50,\r\n    \"hooks\": {\r\n        \"Start\": [ 1 ],\r\n        \"Stop\": [\r\n            { \"hooks\": [ { \"type\": \"command\", \"command\": \"beep\" } ] }\r\n        ]\r\n    },\r\n    \"env\": {  }\r\n}\r\n";
        let written = added(theirs);
        let ours = "{\"hooks\":[{\"command\":\"rigger session end --remind\",\"type\":\"command\"}]}";
        let expected = theirs.replace("\"beep\" } ] }\r\n", &format!("\"beep\" }} ] }},\r\n            {ours}\r\n"));
        assert_eq!(written, expected);
    }

    #[test]
    fn a_file_that_does_not_read_is_refused_and_not_replaced() {
        for (settings, why) in [
            ("{ \"theme\": ", "the file is not an object"),
            ("{ // mine\n }", "the file is not an object"),
            ("[]", "the file is not an object"),
            ("{\"hooks\": []}", "`hooks` is not an object"),
            ("{\"hooks\": {\"Stop\": {}}}", "`hooks.Stop` is not a list"),
        ] {
            let refused = with_stop_hook(settings, COMMAND, "rigger session end").unwrap_err();
            assert!(refused.to_string().contains(why), "{settings}: {refused}");
        }
    }

    #[test]
    fn a_mark_at_the_head_of_the_file_is_no_reason_to_refuse_it() {
        assert!(added("\u{feff}{\"theme\": \"dark\"}").contains("\"theme\": \"dark\""));
    }
}
