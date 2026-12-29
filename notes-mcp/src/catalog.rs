//! Every public tool maps to exactly one operation. Neither the operation name
//! nor the writing session, permissions or database path can come from client arguments.
use serde_json::{json, Value};

pub struct Tool {
    pub name: &'static str,
    operation: &'static str,
    description: &'static str,
    schema: Value,
}

impl Tool {
    fn new(
        name: &'static str,
        operation: &'static str,
        description: &'static str,
        properties: Value,
        required: &[&str],
    ) -> Self {
        Self {
            name,
            operation,
            description,
            schema: json!({
                "type":"object", "properties":properties, "required":required, "additionalProperties":false
            }),
        }
    }

    pub fn describe(&self) -> Value {
        json!({
            "name":self.name, "description":self.description, "inputSchema":self.schema,
            "annotations":{"readOnlyHint":self.operation!="add", "destructiveHint":false, "openWorldHint":false}
        })
    }

    // The fixed schema vocabulary below consists solely of primitive scalar
    // types, integer ranges, string enums and lengths. The store checks all
    // application invariants, including blank input and UTF-8 byte lengths.
    pub fn request(&self, mut args: Value) -> Result<Value, String> {
        let map = args
            .as_object_mut()
            .ok_or("Expected an arguments object.")?;
        for required in self.schema["required"].as_array().unwrap() {
            let key = required.as_str().unwrap();
            if !map.contains_key(key) {
                return Err(format!("Missing argument '{key}'."));
            }
        }
        for (key, value) in map.iter() {
            let prop = self.schema["properties"].get(key).ok_or_else(|| {
                format!(
                    "Unexpected argument '{}'.",
                    key.chars().take(80).collect::<String>()
                )
            })?;
            let valid = match prop["type"].as_str() {
                Some("string") => value.as_str().is_some_and(|s| {
                    let n = s.chars().count();
                    n >= prop["minLength"].as_u64().unwrap_or(0) as usize
                        && n <= prop["maxLength"].as_u64().unwrap_or(u64::MAX) as usize
                        && prop["enum"]
                            .as_array()
                            .is_none_or(|options| options.contains(value))
                }),
                Some("integer") => value.as_i64().is_some_and(|n| {
                    n >= prop["minimum"].as_i64().unwrap_or(i64::MIN)
                        && n <= prop["maximum"].as_i64().unwrap_or(i64::MAX)
                }),
                _ => false,
            };
            if !valid {
                return Err(format!(
                    "Invalid value for '{key}'. Check the tool input schema."
                ));
            }
        }
        map.insert("op".to_string(), json!(self.operation));
        Ok(args)
    }
}

pub fn catalog(write: bool) -> Vec<Tool> {
    let id = json!({"type":"integer","minimum":1});
    let limit = json!({"type":"integer","minimum":1,"maximum":500,"default":100});
    let offset = json!({"type":"integer","minimum":0,"default":0});
    let as_of = json!({"type":"integer","minimum":0,"description":"Reuse the first page’s as_of with offset=next_offset to keep the same results while others write."});
    let text_offset = json!({"type":"integer","minimum":0,"maximum":1048576,"description":"Read only the text starting at this Unicode character. Pass next_text_offset from the same note ID to continue."});
    let utc = json!({"type":"string", "minLength":24, "maxLength":24, "description":"UTC timestamp YYYY-MM-DDTHH:MM:SS.sssZ."});
    let mut tools = vec![
        Tool::new(
            "search_notes", "list",
            "List top-level notes or search both levels with q or a filter. Filters combine. The time range includes since and excludes before. Newest first. Follow next_offset with as_of for more. For a preview with next_text_offset, call read_note with that id and text_offset.",
            json!({
                "q":{"type":"string","maxLength":1024},
                "by_actor":{"type":"string","minLength":1,"maxLength":128,"description":"Exact declared contributor name."},
                "by_session":{"type":"string","minLength":32,"maxLength":32,"description":"Exact session_id from a note."},
                "by_method":{"type":"string","enum":["Desktop","CLI","MCP"]},
                "since":utc,"before":utc,
                "limit":limit,"offset":offset,"as_of":as_of
            }), &[],
        ),
        Tool::new(
            "read_note", "get",
            "Read one note with a page of its entries, newest first. Follow next_offset with as_of for more entries. Continue clipped text by passing its id and next_text_offset as text_offset. This reads the text only.",
            json!({"id":id,"limit":limit,"offset":offset,"as_of":as_of,"text_offset":text_offset}), &["id"],
        ),
        Tool::new(
            "note_stats", "stats", "Count top-level notes, entries and the combined total.",
            json!({}), &[],
        ),
    ];
    if write {
        tools.push(Tool::new(
            "create_note", "add",
            "Append permanent text. Omit parent_id for a new top-level note. Supply a top-level note ID to add an entry under it. The full text is saved even when the reply shows a preview.",
            json!({"text":{"type":"string","minLength":1,"description":"Nonblank text up to 1 MiB of UTF-8."},"parent_id":id}), &["text"],
        ));
    }
    tools
}
