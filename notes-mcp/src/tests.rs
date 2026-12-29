use super::*;
use std::path::Path;

fn server(write: bool) -> Server {
    Server::new(
        Store::open(Path::new(":memory:")).unwrap(),
        write,
        Session::new(Method::Mcp, "Automaton").unwrap(),
    )
}

fn legacy(server: &mut Server) {
    let reply=server.handle(&json!({
        "jsonrpc":"2.0","id":1,"method":"initialize",
        "params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"tests","version":"1"}}
    })).unwrap();
    assert_eq!(reply["result"]["protocolVersion"], "2025-06-18");
    assert!(server
        .handle(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
        .is_none());
}

fn call(server: &mut Server, name: &str, arguments: Value) -> Value {
    server.handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":name,"arguments":arguments}})).unwrap()
}

#[test]
fn read_only_by_default_and_tool_isolation() {
    let opts = Options::try_parse_from(["notes-mcp"]).unwrap();
    assert!(!opts.write);
    assert_eq!(opts.actor, "Unknown");
    let mut s = server(false);
    legacy(&mut s);
    let listed = s
        .handle(&json!({"jsonrpc":"2.0","id":"a","method":"tools/list"}))
        .unwrap();
    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 3);
    assert!(tools
        .iter()
        .all(|t| t["annotations"]["readOnlyHint"] == true));
    assert!(call(&mut s, "create_note", json!({"text":"no"}))
        .get("error")
        .is_some());
    assert_eq!(
        call(&mut s, "search_notes", json!({"op":"add","text":"no"}))["result"]["isError"],
        true
    );
    assert_eq!(
        call(&mut s, "note_stats", json!({}))["result"]["structuredContent"]["total"],
        0
    );
}

#[test]
fn stdio_messages_recover_after_parse_error_and_skip_notifications() {
    let mut s = server(true);
    let raw = concat!(
        "bad json\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"create_note","arguments":{"text":"skip"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":"end","method":"tools/call","params":{"name":"note_stats"}}"#,
        "\n"
    );
    let mut out = Vec::new();
    s.serve(raw.as_bytes(), &mut out).unwrap();
    let rows: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0]["error"]["code"], -32700);
    assert_eq!(rows[1]["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(rows[2]["result"], json!({}));
    assert_eq!(rows[3]["id"], "end");
    assert_eq!(rows[3]["result"]["structuredContent"]["total"], 0);
}

#[test]
fn plain_entries_are_visible_under_their_top_level_note() {
    let mut s = server(true);
    legacy(&mut s);
    let mut invoke = |name: &str, args: Value| {
        let result = call(&mut s, name, args);
        assert_eq!(result["result"]["isError"], false, "{result}");
        result["result"]["structuredContent"].clone()
    };
    let first = invoke("create_note", json!({"text":"Jane Smith"}));
    assert_eq!(first["actor"], "Automaton");
    assert_eq!(first["method"], "MCP");
    assert_eq!(first["session_id"].as_str().unwrap().len(), 32);
    let second = invoke(
        "create_note",
        json!({"text":"Sent contracts","parent_id":1}),
    );
    assert_eq!(first["session_id"], second["session_id"]);
    invoke("create_note", json!({"text":"Arrived","parent_id":1}));
    let roots = invoke("search_notes", json!({}));
    assert_eq!(roots["total"], 1);
    assert_eq!(roots["items"][0]["child_count"], 2);
    let matches = invoke("search_notes", json!({"q":"contracts"}));
    assert_eq!(matches["items"][0]["parent_text"], "Jane Smith");
    let contributed = invoke(
        "search_notes",
        json!({
            "by_actor":"Automaton", "by_method":"MCP", "by_session":first["session_id"],
            "since":first["created_at"], "before":"9999-12-31T23:59:59.999Z"
        }),
    );
    assert_eq!(contributed["total"], 3);
    assert_eq!(
        invoke("search_notes", json!({"by_method":"Desktop"}))["total"],
        0
    );
    let recent = invoke("read_note", json!({"id":1, "limit":1}));
    assert_eq!(recent["children"].as_array().unwrap().len(), 1);
    assert_eq!(recent["children"][0]["text"], "Arrived");
    let older = invoke("read_note", json!({"id":1,"offset":1}));
    assert_eq!(older["children"][0]["text"], "Sent contracts");
    let child = invoke("read_note", json!({"id":2}));
    assert_eq!(child["parent_id"], 1);
    assert_eq!(child["children"], json!([]));
    assert_eq!(
        invoke("note_stats", json!({})),
        json!({"total":3,"top_level":1,"entries":2})
    );
}

#[test]
fn write_access_grants_only_append() {
    let mut s = server(true);
    legacy(&mut s);
    let listed = s
        .handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}))
        .unwrap();
    let mut names: Vec<_> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["create_note", "note_stats", "read_note", "search_notes"]
    );
    call(&mut s, "create_note", json!({"text":"Original"}));
    call(&mut s, "create_note", json!({"text":"Child","parent_id":1}));
    let original = call(&mut s, "read_note", json!({"id":1}));
    for forbidden in [
        "link_history",
        "link_notes",
        "unlink_notes",
        "relink_note",
        "edit_note",
        "delete_note",
        "set_customer",
        "set_expense",
        "set_fiance",
        "set_table",
        "create_table",
        "request",
    ] {
        let response = call(&mut s, forbidden, json!({"id":1,"text":"rewrite"}));
        assert_eq!(response["error"]["code"], -32602, "{forbidden}");
    }
    for (name, args) in [
        ("create_note", json!({"id":1,"text":"overwrite"})),
        ("create_note", json!({"op":"edit","text":"overwrite"})),
        (
            "create_note",
            json!({"actor":"Someone","text":"forged attribution"}),
        ),
        (
            "create_note",
            json!({"text":"no","session_id":"a".repeat(32)}),
        ),
        ("create_note", json!({"text":"no","method":"Desktop"})),
        (
            "create_note",
            json!({"text":"no","created_at":"2000-01-01T00:00:00.000Z"}),
        ),
        ("create_note", json!({"text":"no","by_actor":"Enki"})),
        ("search_notes", json!({"by_session":"invalid"})),
        ("search_notes", json!({"by_method":"invalid"})),
        ("search_notes", json!({"role":"customer"})),
        (
            "create_note",
            json!({"text":"bad","parent_id":1,"kind":"corrects"}),
        ),
        ("create_note", json!({"text":"bad","parent_id":2})),
        ("create_note", json!({"text":"bad","parent_id":90})),
        ("read_note", json!({"id":1,"limit":501})),
        ("read_note", json!({"id":1,"offset":-1})),
    ] {
        assert_eq!(call(&mut s, name, args)["result"]["isError"], true);
    }
    assert_eq!(
        call(&mut s, "read_note", json!({"id":1}))["result"],
        original["result"]
    );
    assert_eq!(
        call(&mut s, "note_stats", json!({}))["result"]["structuredContent"],
        json!({"total":2,"top_level":1,"entries":1})
    );
}

#[test]
fn modern_discovery_without_handshake() {
    let mut s = server(false);
    let mut discover = json!({"jsonrpc":"2.0","id":2,"method":"server/discover",
        "params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}});
    let response = s.handle(&discover).unwrap();
    assert_eq!(response["result"]["resultType"], "complete");
    assert_eq!(response["result"]["supportedVersions"][0], MODERN);
    discover["params"]["_meta"][VERSION_KEY] = json!("2050");
    assert_eq!(s.handle(&discover).unwrap()["error"]["code"], -32022);
}

#[test]
fn escaped_text_and_short_pages_are_lossless() {
    let mut s = server(true);
    legacy(&mut s);
    let original = "\u{1}\"\\🦊".repeat(4000);
    let root = call(&mut s, "create_note", json!({"text":original}));
    assert!(root.to_string().len() < 65536);
    let id = &root["result"]["structuredContent"]["id"];
    for _ in 0..60 {
        let result = call(
            &mut s,
            "create_note",
            json!({"parent_id":id,"text":"\u{1}".repeat(256)}),
        );
        assert_eq!(result["result"]["isError"], false);
    }
    // Ask for all 60 at once. A short page must still have a continuation.
    let first = call(&mut s, "read_note", json!({"id":id,"limit":500}));
    assert!(first.to_string().len() < 65536);
    let data = &first["result"]["structuredContent"];
    let n = data["children"].as_array().unwrap().len();
    assert!((1..60).contains(&n));
    assert_eq!(data["next_offset"], n);
    let mut ids = Vec::new();
    let mut page = data.clone();
    loop {
        ids.extend(
            page["children"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["id"].as_i64().unwrap()),
        );
        let Some(next) = page.get("next_offset") else {
            break;
        };
        assert_eq!(*next, ids.len());
        let reply = call(
            &mut s,
            "read_note",
            json!({"id":id,"limit":500,"offset":next,"as_of":data["as_of"]}),
        );
        assert!(reply.to_string().len() < 65536);
        page = reply["result"]["structuredContent"].clone();
    }
    assert_eq!(ids, (2..=61).rev().collect::<Vec<_>>());
    let mut joined = data["text"].as_str().unwrap().to_owned();
    let mut next = data["next_text_offset"].as_u64();
    while let Some(offset) = next {
        assert_eq!(offset, joined.chars().count() as u64);
        let reply = call(&mut s, "read_note", json!({"id":id,"text_offset":offset}));
        let part = &reply["result"]["structuredContent"];
        assert!(part.get("children").is_none());
        joined.push_str(part["text"].as_str().unwrap());
        next = part["next_text_offset"].as_u64();
    }
    assert_eq!(joined, original);
    for args in [
        json!({"id":id,"text_offset":-1}),
        json!({"id":id,"text_offset":1000000}),
        json!({"id":id,"as_of":-1}),
    ] {
        assert_eq!(call(&mut s, "read_note", args)["result"]["isError"], true);
    }
}
