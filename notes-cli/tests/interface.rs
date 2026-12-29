use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn input(db: &str, args: &[&str], data: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_notes"))
        .args(["--db", db, "--actor", "Test CLI"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    command
        .stdin
        .take()
        .unwrap()
        .write_all(data.as_bytes())
        .unwrap();
    command.wait_with_output().unwrap()
}

#[test]
fn request_returns_one_json_value_or_a_nonzero_exit_code() {
    let result = input(
        ":memory:",
        &["request"],
        r#"{"op":"add","text":"Hello\nthere"}"#,
    );
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    let note: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(note["text"], "Hello\nthere");
    assert_eq!(note["actor"], "Test CLI");
    assert_eq!(
        result.stdout.iter().filter(|&&byte| byte == b'\n').count(),
        1
    );
    let invalid = input(":memory:", &["request"], r#"{"op":"get","id":11}"#);
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
    assert!(!invalid.stderr.is_empty());
}

#[test]
fn capture_saves_one_note_per_nonblank_line() {
    let result = input(
        ":memory:",
        &["capture", "--json"],
        "Hello\n\n  \n¿qué tal?\n",
    );
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    let rows: Vec<Value> = text
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["text"], "Hello");
    assert_eq!(rows[1]["text"], "¿qué tal?");
    assert_eq!(rows[1]["id"], json!(2));
}

#[test]
fn append_only_commands_and_json_requests_share_the_same_rules() {
    let directory = std::env::temp_dir().join(format!(
        "notes-cli-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&directory).unwrap();
    let db = directory.join("test.sqlite3");
    let db = db.to_str().unwrap();
    let invoke = |args: &[&str]| -> Value {
        let result = Command::new(env!("CARGO_BIN_EXE_notes"))
            .args(["--db", db, "--json"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice(&result.stdout).unwrap()
    };
    invoke(&["add", "Jane Smith"]);
    let lines = input(
        db,
        &["capture", "--parent", "1"],
        "Sent contracts\n\nPaid reserve\n",
    );
    assert!(lines.status.success());
    invoke(&["add", "Arrived", "--parent", "1"]);
    let before = invoke(&["show", "1"]);
    assert_eq!(before["child_count"], 3);
    assert_eq!(before["children"][0]["text"], "Arrived");
    assert_eq!(invoke(&["list"])["total"], 1);
    assert_eq!(
        invoke(&["search", "reserve"])["items"][0]["parent_text"],
        "Jane Smith"
    );
    let human = |args: &[&str]| {
        let result = input(db, args, "");
        assert!(result.status.success());
        String::from_utf8(result.stdout).unwrap()
    };
    let page = human(&["show", "1", "--limit", "2"]);
    assert!(!page.contains("Sent contracts"));
    assert!(page.find("Paid reserve").unwrap() < page.find("Arrived").unwrap());
    assert!(page.contains("--offset 2 --as-of 4"));
    assert!(human(&["show", "1", "--offset", "2"]).contains("Sent contracts"));
    for req in [
        json!({"op":"edit","id":1,"text":"rewrite"}),
        json!({"op":"delete","id":1}),
        json!({"op":"link","from_id":1,"to_id":2}),
        json!({"op":"unlink","from_id":2,"to_id":1}),
        json!({"op":"relink","from_id":2,"to_id":1,"new_to_id":3}),
        json!({"op":"history","id":1}),
        json!({"op":"list","role":"customer"}),
        json!({"op":"set","table":"test","id":1}),
        json!({"op":"add","id":1,"text":"overwrite"}),
        json!({"op":"add","text":"spoof","actor":"Someone else"}),
        json!({"op":"add","text":"changed","parent_id":1,"kind":"corrects"}),
        json!({"op":"add","text":"grandchild","parent_id":2}),
        json!({"op":"add","text":"missing","parent_id":90}),
    ] {
        let result = input(db, &["request"], &req.to_string());
        assert!(!result.status.success(), "unexpectedly accepted {req}");
        assert!(result.stdout.is_empty());
    }
    assert_eq!(invoke(&["show", "1"]), before);
    assert_eq!(
        invoke(&["stats"]),
        json!({"total":4,"top_level":1,"entries":3})
    );
    // A new entry would shift the next page and repeat "Paid reserve".
    invoke(&["add", "New entry", "--parent", "1"]);
    let last = human(&["show", "1", "--limit", "2", "--offset", "2", "--as-of", "4"]);
    assert!(last.contains("Sent contracts"));
    assert!(!last.contains("Paid reserve"));
    assert!(!last.contains("--offset"));
    invoke(&["add", "New name"]);
    assert_eq!(invoke(&["list", "--as-of", "4"])["total"], 1);
    assert_eq!(invoke(&["search", "New", "--as-of", "4"])["total"], 0);
    assert!(human(&["search", "New", "--limit", "1"]).contains("--offset 1 --as-of 6"));
    std::fs::remove_dir_all(directory).unwrap();
}
