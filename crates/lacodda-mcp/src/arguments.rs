//! A call's arguments, held to the schema the tool was listed with.
//!
//! A schema is the only thing a model is told about a tool's arguments, and
//! reading it was left to each tool: a misspelt `dat` was dropped on the
//! floor, and the tool answered about today while the model believed it had
//! asked about Monday. So the schema that is listed is the one that is
//! checked, here and before the tool runs, and a refusal says what was wrong
//! in words the model can act on.
//!
//! This is the part of JSON Schema the tools of a command-line program are
//! written in, not the whole of it. A keyword it does not know is reported by
//! [`crate::Server::faults`], so that a schema never promises what nothing
//! holds.

use serde_json::{Map, Value};

/// How many things wrong with one call are named; the rest are counted.
const NAMED: usize = 5;

/// How much of a value a refusal says back.
const SAID_BACK: usize = 80;

/// The keywords that are checked.
const CHECKED: [&str; 9] = [
    "type",
    "enum",
    "properties",
    "required",
    "additionalProperties",
    "items",
    "anyOf",
    "minimum",
    "maximum",
];

/// The keywords that only say something to the reader. `format` is one of
/// them: JSON Schema has it describe a text unless told otherwise, and a tool
/// that takes a date reads it as one and says what it wanted.
const SAID: [&str; 6] = ["description", "title", "default", "examples", "format", "deprecated"];

/// Closes every object the schema spells out: one that lists its properties
/// and does not say whether it takes others takes no others.
///
/// It is written into the schema rather than only checked, so that a client
/// is told what the server does.
pub(crate) fn close(schema: &mut Value) {
    let Some(map) = schema.as_object_mut() else {
        return;
    };
    if map.contains_key("properties") && !map.contains_key("additionalProperties") {
        map.insert("additionalProperties".into(), Value::Bool(false));
    }
    if let Some(Value::Object(properties)) = map.get_mut("properties") {
        properties.values_mut().for_each(close);
    }
    for inner in ["items", "additionalProperties"] {
        if let Some(inner) = map.get_mut(inner) {
            close(inner);
        }
    }
    if let Some(Value::Array(either)) = map.get_mut("anyOf") {
        either.iter_mut().for_each(close);
    }
}

/// Holds the arguments of a call to the tool's schema, and settles them: an
/// argument given as `null` where the schema has no `null` was not given, and
/// a whole number written `3.0` is `3`. A tool then reads what is there
/// without asking again.
///
/// Everything wrong is said at once, so that a model puts it right in one go.
pub(crate) fn check(tool: &str, schema: &Value, given: &mut Map<String, Value>) -> Result<(), String> {
    let mut wrong = Vec::new();
    object(schema, given, &Place::tool(tool), &mut wrong);
    if wrong.is_empty() {
        return Ok(());
    }
    let more = wrong.len().saturating_sub(NAMED);
    wrong.truncate(NAMED);
    if more > 0 {
        wrong.push(format!("and {more} more like these"));
    }
    Err(wrong.join("; "))
}

/// Where in a call a value stands: the tool itself, or a path in it such as
/// `scenes[0].label`.
struct Place {
    path: String,
    is_tool: bool,
}

impl Place {
    fn tool(name: &str) -> Place {
        Place {
            path: name.to_string(),
            is_tool: true,
        }
    }

    /// A tool's own arguments go by their names alone.
    fn property(&self, name: &str) -> Place {
        let path = if self.is_tool { name.to_string() } else { format!("{}.{name}", self.path) };
        Place { path, is_tool: false }
    }

    fn item(&self, at: usize) -> Place {
        Place {
            path: format!("{}[{at}]", self.path),
            is_tool: false,
        }
    }
}

fn object(schema: &Value, given: &mut Map<String, Value>, place: &Place, wrong: &mut Vec<String>) {
    let none = Map::new();
    let properties = schema.get("properties").and_then(Value::as_object).unwrap_or(&none);
    given.retain(|name, value| !value.is_null() || properties.get(name).is_none_or(admits_null));

    for name in schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if !given.contains_key(name) {
            // The description is what the model needs next, so it is said
            // here instead of being left in the list of tools.
            let about = properties.get(name).and_then(|p| p.get("description")).and_then(Value::as_str);
            wrong.push(match about {
                Some(about) => format!("`{}` needs `{name}`: {about}", place.path),
                None => format!("`{}` needs `{name}`", place.path),
            });
        }
    }

    let others = schema.get("additionalProperties");
    let mut strange = Vec::new();
    for (name, value) in given.iter_mut() {
        match (properties.get(name), others) {
            (Some(property), _) => settle(property, value, &place.property(name), wrong),
            (None, Some(Value::Bool(false))) => strange.push(format!("`{name}`")),
            (None, Some(other)) => settle(other, value, &place.property(name), wrong),
            (None, None) => {}
        }
    }
    if !strange.is_empty() {
        let takes = match properties.is_empty() {
            true if place.is_tool => "takes no arguments".to_string(),
            true => "takes nothing".to_string(),
            false => format!("takes {}", properties.keys().map(|k| format!("`{k}`")).collect::<Vec<_>>().join(", ")),
        };
        wrong.push(format!("`{}` {takes}; it does not know {}", place.path, strange.join(", ")));
    }
}

fn settle(schema: &Value, value: &mut Value, place: &Place, wrong: &mut Vec<String>) {
    if let Some(either) = either(schema) {
        return settle_either(schema, either, value, place, wrong);
    }
    let refused = |wrong: &mut Vec<String>, value: &Value| wrong.push(format!("`{}` is {}; got {}", place.path, wanted(schema), said_back(value)));

    if let Some(allowed) = schema.get("enum").and_then(Value::as_array) {
        if !allowed.contains(value) {
            refused(wrong, value);
        }
        return;
    }
    let types = types(schema);
    if !types.is_empty() && !types.iter().any(|kind| is_of(kind, value)) {
        return refused(wrong, value);
    }
    if types.contains(&"integer") && !types.contains(&"number") {
        whole(value);
    }
    match value {
        Value::Number(number) => {
            let number = number.as_f64().unwrap_or_default();
            let bound = |key: &str| schema.get(key).and_then(Value::as_f64);
            if bound("minimum").is_some_and(|least| number < least) || bound("maximum").is_some_and(|most| number > most) {
                refused(wrong, value);
            }
        }
        Value::Array(items) => {
            if let Some(schema) = schema.get("items") {
                for (at, item) in items.iter_mut().enumerate() {
                    settle(schema, item, &place.item(at), wrong);
                }
            }
        }
        Value::Object(given) => object(schema, given, place, wrong),
        _ => {}
    }
}

/// One of several shapes. A value that fits none is refused in the words of
/// the one shape of its own kind, where there is one: "`scene` needs
/// `starts_at`" says more than "`scene` is a number or an object".
fn settle_either(schema: &Value, either: &[Value], value: &mut Value, place: &Place, wrong: &mut Vec<String>) {
    let mut close = Vec::new();
    for shape in either {
        let mut settled = value.clone();
        let mut faults = Vec::new();
        settle(shape, &mut settled, place, &mut faults);
        if faults.is_empty() {
            *value = settled;
            return;
        }
        if types(shape).iter().any(|kind| is_of(kind, value)) {
            close.push(faults);
        }
    }
    match <[Vec<String>; 1]>::try_from(close) {
        Ok([faults]) => wrong.extend(faults),
        Err(_) => wrong.push(format!("`{}` is {}; got {}", place.path, wanted(schema), said_back(value))),
    }
}

fn either(schema: &Value) -> Option<&[Value]> {
    schema.get("anyOf")?.as_array().map(Vec::as_slice)
}

fn types(schema: &Value) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(one)) => vec![one],
        Some(Value::Array(several)) => several.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn is_of(kind: &str, value: &Value) -> bool {
    match kind {
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64() || value.is_u64() || value.as_f64().is_some_and(is_whole),
        "number" => value.is_number(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        "null" => value.is_null(),
        _ => false,
    }
}

/// Whether a number with a point is a whole one, near enough to zero for
/// every whole number around it to have a value of its own.
fn is_whole(number: f64) -> bool {
    number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_992.0
}

/// JSON Schema counts `3.0` as a whole number, and a tool that asks for one
/// would find none there.
fn whole(value: &mut Value) {
    if !value.is_i64()
        && !value.is_u64()
        && let Some(number) = value.as_f64().filter(|n| is_whole(*n))
    {
        *value = Value::from(number as i64);
    }
}

fn admits_null(schema: &Value) -> bool {
    if let Some(either) = either(schema) {
        return either.iter().any(admits_null);
    }
    match (schema.get("enum").and_then(Value::as_array), types(schema)) {
        (Some(allowed), _) => allowed.contains(&Value::Null),
        (None, types) => types.is_empty() || types.contains(&"null"),
    }
}

/// What a value was wanted to be, in words: "a whole number, 1 or more".
fn wanted(schema: &Value) -> String {
    if let Some(either) = either(schema) {
        return either.iter().map(wanted).collect::<Vec<_>>().join(" or ");
    }
    if let Some(allowed) = schema.get("enum").and_then(Value::as_array) {
        let names: Vec<String> = allowed.iter().map(|one| one.as_str().map_or_else(|| one.to_string(), str::to_string)).collect();
        return format!("one of {}", names.join(", "));
    }
    let types = types(schema);
    if types.is_empty() {
        return "anything".into();
    }
    let mut words = types.iter().map(|kind| one_of_kind(kind, schema)).collect::<Vec<_>>().join(" or ");
    for (key, way) in [("minimum", "or more"), ("maximum", "or less")] {
        if let Some(bound) = schema.get(key) {
            words.push_str(&format!(", {bound} {way}"));
        }
    }
    words
}

fn one_of_kind(kind: &str, schema: &Value) -> String {
    let several = |kind: &str| match kind {
        "string" => Some("strings"),
        "boolean" => Some("true and false"),
        "integer" => Some("whole numbers"),
        "number" => Some("numbers"),
        "array" => Some("lists"),
        "object" => Some("objects"),
        _ => None,
    };
    match kind {
        "string" => "a string".into(),
        "boolean" => "true or false".into(),
        "integer" => "a whole number".into(),
        "number" => "a number".into(),
        "object" => "an object".into(),
        "array" => match schema.get("items").map(types).as_deref() {
            Some([only]) if several(only).is_some() => format!("a list of {}", several(only).unwrap_or_default()),
            _ => "a list".into(),
        },
        other => other.to_string(),
    }
}

/// A value as a refusal says it back: enough to recognise it by. A whole
/// document put where a number belongs is not read back to who sent it.
fn said_back(value: &Value) -> String {
    let text = value.to_string();
    match text.char_indices().nth(SAID_BACK) {
        Some((at, _)) => format!("{}...", &text[..at]),
        None => text,
    }
}

/// What is wrong with a schema itself, as [`crate::Server::faults`] says it.
pub(crate) fn faults(schema: &Value, place: &str, faults: &mut Vec<String>) {
    let Some(map) = schema.as_object() else {
        if !schema.is_boolean() {
            faults.push(format!("{place} has a schema that is not an object"));
        }
        return;
    };
    for keyword in map.keys().filter(|k| !CHECKED.contains(&k.as_str()) && !SAID.contains(&k.as_str())) {
        faults.push(format!("{place} says `{keyword}` in its schema, which nothing checks"));
    }
    for kind in types(schema) {
        if !["string", "boolean", "integer", "number", "array", "object", "null"].contains(&kind) {
            faults.push(format!("{place} is of the type `{kind}`, which JSON does not have"));
        }
    }
    let none = Map::new();
    let properties = map.get("properties").and_then(Value::as_object).unwrap_or(&none);
    for name in map.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        if !properties.contains_key(name) {
            faults.push(format!("{place} requires `{name}` without describing it"));
        }
    }
    for (name, property) in properties {
        self::faults(property, &format!("{place}, `{name}`"), faults);
    }
    for inner in ["items", "additionalProperties"] {
        if let Some(inner) = map.get(inner) {
            self::faults(inner, place, faults);
        }
    }
    for shape in either(schema).into_iter().flatten() {
        self::faults(shape, place, faults);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Checks arguments against properties, the way a tool declares them.
    fn checked(properties: Value, required: &[&str], given: Value) -> Result<Value, String> {
        let mut schema = json!({ "type": "object", "properties": properties, "required": required });
        close(&mut schema);
        let mut given = given.as_object().cloned().unwrap();
        check("report", &schema, &mut given).map(|()| Value::Object(given))
    }

    #[test]
    fn a_misspelt_name_is_refused_with_the_names_there_are() {
        let takes = json!({ "date": { "type": "string" }, "limit": { "type": "integer" } });
        let refused = checked(takes, &[], json!({ "dat": "2026-10-19" })).unwrap_err();
        assert_eq!(refused, "`report` takes `date`, `limit`; it does not know `dat`");
        let refused = checked(json!({}), &[], json!({ "verbose": true })).unwrap_err();
        assert_eq!(refused, "`report` takes no arguments; it does not know `verbose`");
    }

    #[test]
    fn a_missing_argument_is_named_with_what_it_is() {
        let takes = json!({ "key": { "type": "string", "description": "The issue key, as AB-12" }, "why": {} });
        let refused = checked(takes, &["key", "why"], json!({})).unwrap_err();
        assert_eq!(refused, "`report` needs `key`: The issue key, as AB-12; `report` needs `why`");
    }

    #[test]
    fn a_value_of_the_wrong_kind_is_refused_by_name() {
        for (schema, given, said) in [
            (json!({ "type": "string" }), json!(7), "`x` is a string; got 7"),
            (json!({ "type": "boolean" }), json!("yes"), "`x` is true or false; got \"yes\""),
            (json!({ "type": "integer" }), json!("ten"), "`x` is a whole number; got \"ten\""),
            (json!({ "type": "integer" }), json!(1.5), "`x` is a whole number; got 1.5"),
            (json!({ "type": "integer", "minimum": 1 }), json!(0), "`x` is a whole number, 1 or more; got 0"),
            (json!({ "type": "number", "maximum": 9.5 }), json!(10), "`x` is a number, 9.5 or less; got 10"),
            (json!({ "type": "object" }), json!([]), "`x` is an object; got []"),
            (json!({ "type": ["string", "null"] }), json!(1), "`x` is a string or null; got 1"),
            (json!({ "enum": ["day", "week"] }), json!("year"), "`x` is one of day, week; got \"year\""),
            (
                json!({ "type": "array", "items": { "type": "string" } }),
                json!("one"),
                "`x` is a list of strings; got \"one\"",
            ),
        ] {
            let refused = checked(json!({ "x": schema }), &[], json!({ "x": given })).unwrap_err();
            assert_eq!(refused, said);
        }
    }

    #[test]
    fn what_a_list_holds_is_checked_item_by_item() {
        let takes = json!({ "ids": { "type": "array", "items": { "type": "integer" } } });
        assert!(checked(takes.clone(), &[], json!({ "ids": [1, 2] })).is_ok());
        let refused = checked(takes, &[], json!({ "ids": [1, "two"] })).unwrap_err();
        assert_eq!(refused, "`ids[1]` is a whole number; got \"two\"");
    }

    /// A name dropped inside an object is lost as surely as one beside it.
    #[test]
    fn an_object_inside_is_held_to_its_own_schema() {
        let scene = json!({ "type": "object", "properties": { "label": { "type": "string" }, "at": { "type": "number" } }, "required": ["at"] });
        let takes = json!({ "scenes": { "type": "array", "items": scene } });
        let refused = checked(takes, &[], json!({ "scenes": [{ "at": 1 }, { "labl": "sea" }] })).unwrap_err();
        assert_eq!(refused, "`scenes[1]` needs `at`; `scenes[1]` takes `at`, `label`; it does not know `labl`");
    }

    #[test]
    fn an_object_that_says_it_is_open_is() {
        let texts = json!({ "type": "object", "additionalProperties": { "type": "string" } });
        assert!(checked(json!({ "blocks": texts }), &[], json!({ "blocks": { "any": "text" } })).is_ok());
        let refused = checked(json!({ "blocks": texts }), &[], json!({ "blocks": { "any": 1 } })).unwrap_err();
        assert_eq!(refused, "`blocks.any` is a string; got 1");
        // Without a list of its properties an object promises none.
        assert!(checked(json!({ "data": { "type": "object" } }), &[], json!({ "data": { "any": 1 } })).is_ok());
    }

    /// A model that leaves an argument out often sends `null` for it, and a
    /// tool that has a use for `null` says so in its schema.
    #[test]
    fn null_is_an_argument_not_given_unless_the_schema_has_a_use_for_it() {
        let takes = json!({ "until": { "type": "string" }, "title": { "type": ["string", "null"] }, "any": {} });
        let settled = checked(takes.clone(), &[], json!({ "until": null, "title": null, "any": null })).unwrap();
        assert_eq!(settled, json!({ "title": null, "any": null }));
        assert!(checked(takes, &["until"], json!({ "until": null })).unwrap_err().contains("needs `until`"));
    }

    #[test]
    fn a_whole_number_with_a_point_is_handed_over_whole() {
        let takes = json!({ "limit": { "type": "integer" }, "score": { "type": "number" } });
        let settled = checked(takes, &[], json!({ "limit": 3.0, "score": 3.0 })).unwrap();
        assert_eq!(settled["limit"].as_i64(), Some(3));
        assert_eq!(settled["score"].as_f64(), Some(3.0));
    }

    #[test]
    fn a_value_may_be_one_of_several_shapes() {
        let lines = json!({ "anyOf": [{ "type": "integer" }, { "type": "array", "items": { "type": "integer" } }] });
        let takes = json!({ "lines": lines });
        for given in [json!(3), json!([3, 6])] {
            assert!(checked(takes.clone(), &[], json!({ "lines": given })).is_ok());
        }
        let refused = checked(takes.clone(), &[], json!({ "lines": "all" })).unwrap_err();
        assert_eq!(refused, "`lines` is a whole number or a list of whole numbers; got \"all\"");
        // Of the kind of one shape, it is told what that shape wants.
        let refused = checked(takes, &[], json!({ "lines": [3, "six"] })).unwrap_err();
        assert_eq!(refused, "`lines[1]` is a whole number; got \"six\"");
    }

    #[test]
    fn a_call_with_much_wrong_is_answered_in_a_few_words() {
        let takes = json!({ "ids": { "type": "array", "items": { "type": "integer" } } });
        let refused = checked(takes, &[], json!({ "ids": vec!["x".repeat(500); 40] })).unwrap_err();
        assert!(refused.ends_with("; and 35 more like these"), "{refused}");
        assert!(refused.len() < 700, "{} bytes", refused.len());
    }
}
