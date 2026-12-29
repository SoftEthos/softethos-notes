//! Keep MCP replies small without limiting saved text or changing local reads.
use notes_core::{Session, Store};
use serde_json::{json, Value};

// Each record travels twice, as structuredContent and in a JSON string.
// Reserve the rest of 64 KiB for metadata, parent context and the envelope.
const ROWS: usize = 32 * 1024;
const DIRECT: usize = 22 * 1024;
const PREVIEW: usize = 1024;

pub fn run(
    store: &mut Store,
    mut request: Value,
    session: &Session,
    readonly: bool,
) -> Result<Value, String> {
    let start = request.as_object_mut().unwrap().remove("text_offset");
    if start.is_some() {
        // The catalog accepts a text offset only on read_note. Do not send
        // the same list of children again for each successive text chunk.
        request["text_only"] = json!(true);
    }
    let mut remaining = ROWS;
    let mut data = store.run_with_page_as(request, session, readonly, |row| {
        clip(row, 0, PREVIEW);
        let record = row.to_string();
        let size = record.len() + json!(record).to_string().len() + 2;
        if size > remaining {
            return false;
        }
        remaining -= size;
        true
    })?;
    if data.get("text").is_some() {
        let offset = start.and_then(|n| n.as_u64()).unwrap_or(0) as usize;
        if !clip(&mut data, offset, DIRECT) {
            return Err("text_offset is past the end of this note.".into());
        }
    }
    Ok(data)
}

// Count the UTF-8 bytes for both JSON encodings and stop on a character
// boundary. A control character can cost six bytes plus seven when escaped.
fn clip(note: &mut Value, start: usize, mut budget: usize) -> bool {
    let text = note["text"].as_str().unwrap();
    let mut chars = text.chars();
    if start > 0 && chars.nth(start - 1).is_none() {
        return false;
    }
    let rest = chars.as_str();
    let mut count = start;
    for (i, c) in rest.char_indices() {
        let cost = match c {
            '"' | '\\' => 6,
            '\x00'..='\x1f' => 13,
            _ => 2 * c.len_utf8(),
        };
        if cost > budget {
            note["text"] = Value::String(rest[..i].to_owned());
            note["next_text_offset"] = json!(count);
            return true;
        }
        budget -= cost;
        count += 1;
    }
    if start > 0 {
        note["text"] = Value::String(rest.to_owned());
    }
    true
}
