use super::*;

fn store() -> Store {
    Store::open(Path::new(":memory:")).unwrap()
}

fn send(s: &mut Store, req: Value) -> Value {
    s.run(req, "Tester", false).unwrap()
}

fn reject(s: &mut Store, req: Value) {
    assert!(s.run(req, "Tester", false).is_err());
}

#[test]
fn preserves_body_attribution_and_searches_literal_substrings() {
    let mut s = store();
    let body = format!(
        "  {}\nÉcole 日本語 🐈 abc %_2 \"quote\" final  ",
        "Blue".repeat(90)
    );
    let saved = send(&mut s, json!({"op":"add","text":body}));
    assert_eq!(saved["text"], body);
    assert!(saved["created_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(saved["actor"], "Tester");
    for term in [
        "écOLE",
        "日",
        "日本",
        "日本語",
        "🐈",
        "🐈 a",
        "%_2",
        "\"quote\"",
        "UEblue",
        "  FinaL ",
    ] {
        let result = send(&mut s, json!({"op":"list","q":term}));
        assert_eq!(result["total"], 1, "missing {term}");
    }
    for term in [
        "%",
        "___",
        "NEAR(abc)",
        "OR 1=1",
        "ab*",
        "abc OR final",
        "x%_2",
    ] {
        let result = send(&mut s, json!({"op":"list","q":term}));
        assert_eq!(result["total"], if term == "%" { 1 } else { 0 }, "{term}");
    }
}

#[test]
fn a_stay_is_one_name_and_a_sequence_of_plain_entries() {
    let mut s = store();
    let name = send(&mut s, json!({"op":"add","text":"Jane Smith"}));
    assert!(name["parent_id"].is_null());
    send(&mut s, json!({"op":"add","text":"Jane Smith"}));
    let entries = [
        "Interested in May–December",
        "Sent contracts",
        "Passed background check",
        "Paid reserve",
        "Paid the rest",
        "Arrived",
        "Broke a dish",
        "Replacement dish bought for $22",
        "Sent bill for month 2",
        "Paid for month 2",
    ];
    for text in entries {
        let child = s
            .run(
                json!({"op":"add","text":text,"parent_id":1}),
                "Other",
                false,
            )
            .unwrap();
        assert_eq!(child["parent_text"], "Jane Smith");
        assert_eq!(child["parent_id"], 1);
        assert_eq!(child["actor"], "Other");
    }
    for req in [json!({"op":"list"}), json!({"op":"list","q":"  "})] {
        let home = send(&mut s, req);
        assert_eq!(home["total"], 2);
        assert_eq!(home["items"][0]["id"], 2);
        assert_eq!(home["items"][0]["child_count"], 0);
        assert_eq!(home["items"][1]["child_count"], 10);
    }
    let detail = send(&mut s, json!({"op":"get","id":1}));
    for (pos, text) in entries.iter().rev().enumerate() {
        assert_eq!(detail["children"][pos]["text"], *text);
    }
    let found = send(&mut s, json!({"op":"list","q":"$22"}));
    assert_eq!(found["total"], 1);
    assert_eq!(found["items"][0]["parent_id"], 1);
    assert_eq!(found["items"][0]["text"], entries[7]);
    assert_eq!(
        send(&mut s, json!({"op":"stats"})),
        json!({"total":12,"entries":10,"top_level":2})
    );
}

#[test]
fn old_matches_open_the_correct_page() {
    let mut s = store();
    send(&mut s, json!({"op":"add","text":"First"}));
    send(&mut s, json!({"op":"add","text":"Second"}));
    for i in 1..=235 {
        send(
            &mut s,
            json!({"op":"add","parent_id":1,"text":format!("Entry {i}")}),
        );
    }
    let page = send(&mut s, json!({"op":"get","id":1,"around_id":3}));
    assert_eq!(page["offset"], 200);
    assert_eq!(page["children"][34]["id"], 3);
    assert_eq!(page, send(&mut s, json!({"op":"get","id":1,"offset":200})));
    let child = send(&mut s, json!({"op":"get","id":3}));
    assert_eq!(child["parent_text"], "First");
    assert_eq!(child["children"], json!([]));
    reject(&mut s, json!({"op":"get","id":2,"around_id":3}));
    reject(
        &mut s,
        json!({"op":"get","id":1,"around_id":3,"offset":100}),
    );
}

#[test]
fn plain_notes_have_no_roles_or_rewrite_api() {
    let mut s = store();
    send(&mut s, json!({"op":"add","text":"Name"}));
    let original = send(&mut s, json!({"op":"get","id":1}));
    let tables: i64 =
        s.db.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name IN
       ('customers','expenses','links','link_events','tags')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tables, 0);
    for req in [
        json!({"op":"link","from_id":1,"to_id":2}),
        json!({"op":"unlink","from_id":1,"to_id":2}),
        json!({"op":"relink","from_id":1,"to_id":2,"new_to_id":3}),
        json!({"op":"history","id":1}),
        json!({"op":"add","text":"Some text","parent_id":1,"kind":"about"}),
        json!({"op":"stats","tag":"guest"}),
        json!({"op":"edit","id":1,"text":"rewrite"}),
        json!({"op":"delete","id":1}),
        json!({"op":"customer","id":1,"enabled":true}),
        json!({"op":"expense","id":1,"amount_cents":123}),
        json!({"op":"list","role":"customer"}),
        json!({"op":"set_customer","id":1}),
        json!({"op":"set_fiance","id":1}),
        json!({"op":"create_table","name":"anything"}),
        json!({"op":"add","id":1,"text":"replacement"}),
        json!({"op":"add","kind":"corrects","text":"missing parent"}),
    ] {
        reject(&mut s, req);
    }
    assert_eq!(original, send(&mut s, json!({"op":"get","id":1})));
}

#[test]
fn sqlite_rejects_rewrites_and_keeps_the_search_index_intact() {
    let mut s = store();
    send(&mut s, json!({"op":"add","text":"original"}));
    send(&mut s, json!({"op":"add","text":"second","parent_id":1}));
    s.db.pragma_update(None, "foreign_keys", false).unwrap();
    for recursive in [false, true] {
        s.db.pragma_update(None, "recursive_triggers", recursive)
            .unwrap();
        for stmt in [
            "UPDATE notes SET text='changed' WHERE id=1",
            "UPDATE notes SET session_id=(SELECT session_id FROM notes WHERE id=2) WHERE id=1",
            "DELETE FROM notes WHERE id=2",
            "INSERT OR REPLACE INTO notes(id,text,search_text,session_id) VALUES(1,'fake','fake',(SELECT session_id FROM notes WHERE id=1))",
            "INSERT INTO notes(id,text,search_text,session_id) VALUES(1,'fake','fake',(SELECT session_id FROM notes WHERE id=1)) ON CONFLICT(id) DO UPDATE SET text='fake'",
            "UPDATE notes SET parent_id=NULL WHERE id=2",
            "UPDATE notes SET parent_id=2 WHERE id=1",
            "INSERT INTO notes(parent_id,text,search_text,session_id) VALUES(2,'deep','deep',(SELECT session_id FROM notes WHERE id=1))",
            "INSERT INTO notes(parent_id,text,search_text,session_id) VALUES(999,'orphan','orphan',(SELECT session_id FROM notes WHERE id=1))",
        ]{
            assert!(s.db.execute(stmt,[]).is_err(), "accepted {stmt}");
        }
    }
    assert_eq!(
        send(&mut s, json!({"op":"list","q":"original"}))["total"],
        1
    );
    assert_eq!(send(&mut s, json!({"op":"list","q":"fake"}))["total"], 0);
    assert_eq!(
        send(&mut s, json!({"op":"get","id":1}))["children"][0]["text"],
        "second"
    );
    assert_eq!(send(&mut s, json!({"op":"stats"}))["total"], 2);
}

#[test]
fn external_normalized_records_can_reference_an_entry_without_changing_it() {
    let mut s = store();
    send(&mut s, json!({"op":"add","text":"Workshop"}));
    let entry = send(&mut s, json!({"op":"get","id":1}));
    s.db.execute_batch("CREATE TABLE example_places(note_id INTEGER PRIMARY KEY REFERENCES notes(id), room INTEGER NOT NULL) STRICT;
    INSERT INTO example_places VALUES(1,3);").unwrap();
    assert!(s
        .db
        .execute("INSERT INTO example_places VALUES(2,1)", [])
        .is_err());
    assert_eq!(send(&mut s, json!({"op":"get","id":1})), entry);
    s.db.execute("DROP TABLE example_places", []).unwrap();
    assert_eq!(send(&mut s, json!({"op":"get","id":1})), entry);
}

#[test]
fn rejects_bad_input_and_disallows_writes_for_observers() {
    let mut s = store();
    for req in [
        json!({"op":"add","text":"   "}),
        json!({"op":"add","text":"secret","actor":"Other"}),
        json!({"op":"add","text":"ab\u{0}cd"}),
        json!({"op":"add","text":"Q".repeat(1048577)}),
        json!({"op":"edit","id":55,"text":"Missing ID"}),
        json!({"op":"list","role":"unregistered"}),
        json!({"op":"list","limit":0}),
        json!({"op":"list","offset":-1}),
    ] {
        reject(&mut s, req);
    }
    send(&mut s, json!({"op":"add","text":"Safe"}));
    for req in [
        json!({"op":"add","text":"Readonly"}),
        json!({"op":"add","parent_id":1,"text":"Readonly"}),
    ] {
        let msg = s.run(req, "Observer", true).unwrap_err();
        assert!(msg.contains("read-only"));
    }
    assert_eq!(
        s.run(json!({"op":"get","id":1}), "Observer", true).unwrap()["text"],
        "Safe"
    );
}

fn scratch_dir(label: &str) -> PathBuf {
    let path = env::temp_dir().join(format!(
        "softethos-test-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&path).unwrap();
    path
}

#[test]
fn simultaneous_first_launch_and_writes() {
    let home = scratch_dir("writers");
    let path = home.join("new.sqlite");
    let barrier = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        for n in 0..8 {
            let (path, barrier) = (&path, &barrier);
            scope.spawn(move || {
                barrier.wait();
                let mut s = Store::open(path).unwrap();
                for j in 1..=5 {
                    send(
                        &mut s,
                        json!({"op":"add","text":format!("Worker {n}: note {j}")}),
                    );
                }
            });
        }
    });
    let mut reader = Store::open_read_only(&path).unwrap();
    assert_eq!(send(&mut reader, json!({"op":"stats"}))["total"], 40);
    drop(reader);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn shared_disk_database_persists_and_readers_see_commits() {
    let home = scratch_dir("readers");
    let path = home.join("notes.sqlite");
    assert!(Store::open_read_only(&path).is_err());
    assert!(!path.exists());
    {
        let mut w = Store::open(&path).unwrap();
        let mode: String =
            w.db.query_row("PRAGMA journal_mode", [], |r| r.get(0))
                .unwrap();
        assert_eq!(mode, "wal");
        let mut r = Store::open_read_only(&path).unwrap();
        reject(&mut r, json!({"op":"add","text":"Disallowed"}));
        for n in 0..4 {
            send(&mut w, json!({"op":"add","text":format!("note {n}")}));
            assert_eq!(send(&mut r, json!({"op":"stats"}))["total"], n + 1);
        }
    }
    let mut s = Store::open(&path).unwrap();
    let page = send(&mut s, json!({"op":"list","q":"note","limit":2,"offset":1}));
    assert_eq!(page["total"], 4);
    assert_eq!(page["items"][0]["text"], "note 2");
    assert_eq!(page["items"][1]["text"], "note 1");
    drop(s);
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn unrelated_databases_are_not_adopted() {
    let db = Connection::open_in_memory().unwrap();
    db.execute("CREATE TABLE unrelated(x TEXT)", []).unwrap();
    assert!(check_schema(&db).is_err());
}

#[test]
fn copy_reads_committed_wal_preserves_history_and_stays_independent() {
    let dir = scratch_dir("copy");
    let src = dir.join("main.db");
    let dst = dir.join("copy with spaces.db");
    {
        let mut writer = Store::open(&src).unwrap();
        writer
            .db
            .pragma_update(None, "wal_autocheckpoint", 0)
            .unwrap();
        send(&mut writer, json!({"op":"add","text":"A"}));
        send(&mut writer, json!({"op":"add","text":"B","parent_id":1}));
        assert!(dir.join("main.db-wal").metadata().unwrap().len() > 0);
        let reader = Store::open_read_only(&src).unwrap();
        reader.copy_to(&dst).unwrap();
        assert!(!dir.join("copy with spaces.db-wal").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(dst.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        let mut snapshot = Store::open(&dst).unwrap();
        for req in [
            json!({"op":"get","id":1}),
            json!({"op":"list"}),
            json!({"op":"stats"}),
        ] {
            assert_eq!(send(&mut snapshot, req.clone()), send(&mut writer, req));
        }
        send(&mut snapshot, json!({"op":"add","text":"After copy"}));
        assert_eq!(send(&mut writer, json!({"op":"stats"}))["total"], 2);
        assert_eq!(send(&mut snapshot, json!({"op":"stats"}))["total"], 3);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn copying_never_overwrites_or_accepts_client_supplied_paths() {
    let dir = scratch_dir("duplicate");
    let mut s = store();
    let existing = dir.join("archive.db");
    fs::write(&existing, b"unchanged").unwrap();
    assert!(s.copy_to(&existing).is_err());
    assert_eq!(fs::read(&existing).unwrap(), b"unchanged");
    fs::write(dir.join("orphan.db-wal"), b"other database").unwrap();
    assert!(s.copy_to(&dir.join("orphan.db")).is_err());
    assert!(!dir.join("orphan.db").exists());
    let target = dir.join("new.db");
    reject(&mut s, json!({"op":"copy","destination":target}));
    assert!(!target.exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stock_clients_decline_a_specialized_copy_with_its_own_id() {
    let dir = scratch_dir("specialized");
    let path = dir.join("project.db");
    {
        let mut stock = Store::open(&path).unwrap();
        send(&mut stock, json!({"op":"add","text":"1967 Mustang"}));
        stock
            .db
            .pragma_update(None, "application_id", 0x43415253i64)
            .unwrap();
    }
    assert!(Store::open(&path).is_err());
    assert!(Store::open_read_only(&path).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn long_lived_clients_stop_on_a_format_change_or_missing_guard() {
    let dir = scratch_dir("format-change");
    let path = dir.join("test.db");
    let mut writer = Store::open(&path).unwrap();
    let mut reader = Store::open_read_only(&path).unwrap();
    send(&mut writer, json!({"op":"add","text":"original"}));
    reader.check().unwrap();
    let admin = Connection::open(&path).unwrap();
    admin
        .pragma_update(None, "application_id", 0x43415253_i64)
        .unwrap();
    reject(&mut writer, json!({"op":"add","text":"oops"}));
    reject(&mut reader, json!({"op":"list"}));
    admin.pragma_update(None, "application_id", APP_ID).unwrap();
    admin.execute("DROP TRIGGER notes_no_update", []).unwrap();
    reject(&mut writer, json!({"op":"add","text":"oops"}));
    assert!(reader.check().is_err());
    assert!(Store::open(&path).is_err());
    assert_eq!(
        admin
            .query_row("SELECT count(*) FROM notes", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    drop((admin, reader, writer));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unsupported_versions_are_refused_before_writes() {
    let dir = scratch_dir("version");
    for version in [SCHEMA_VERSION - 1, SCHEMA_VERSION + 1] {
        let path = dir.join(format!("{version}.db"));
        {
            let mut writer = Store::open(&path).unwrap();
            send(&mut writer, json!({"op":"add","text":"original"}));
            writer
                .db
                .pragma_update(None, "user_version", version)
                .unwrap();
            reject(&mut writer, json!({"op":"add","text":"stale"}));
        }
        let original = fs::read(&path).unwrap();
        assert!(Store::open(&path).is_err());
        assert!(Store::open_existing(&path).is_err());
        assert!(Store::open_read_only(&path).is_err());
        assert_eq!(original, fs::read(&path).unwrap());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_old_page_keeps_its_membership_and_child_counts() {
    let mut s = store();
    let empty = send(&mut s, json!({"op":"list"}));
    for text in ["One", "Two", "Three"] {
        send(&mut s, json!({"op":"add","text":text}));
    }
    let first = send(&mut s, json!({"op":"list","limit":2}));
    assert_eq!(first["next_offset"], 2);
    let snapshot = &first["as_of"];
    send(&mut s, json!({"op":"add","text":"Four"}));
    send(&mut s, json!({"op":"add","parent_id":1,"text":"Child"}));
    let last = send(
        &mut s,
        json!({"op":"list","offset":first["next_offset"],"as_of":snapshot}),
    );
    assert_eq!(last["total"], 3);
    assert_eq!(last["items"][0]["id"], 1);
    assert_eq!(last["items"][0]["child_count"], 0);
    assert!(last.get("next_offset").is_none());
    assert_eq!(
        send(&mut s, json!({"op":"get","id":1,"as_of":snapshot}))["children"],
        json!([])
    );
    assert_eq!(send(&mut s, json!({"op":"list","as_of":0})), empty);
    assert_eq!(send(&mut s, json!({"op":"get","id":1}))["child_count"], 1);
    reject(&mut s, json!({"op":"get","id":4,"as_of":snapshot}));
    reject(
        &mut s,
        json!({"op":"get","id":1,"around_id":5,"as_of":snapshot}),
    );
    reject(&mut s, json!({"op":"list","as_of":6}));
}

#[test]
fn new_never_replaces_and_open_never_creates() {
    let root = std::env::temp_dir().join(format!(
        "notebook-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let a = root.join("Long View.sqlite3");
    let b = root.join("Taxes 2026.sqlite3");
    assert!(Store::open_existing(&a).is_err());
    assert!(!root.exists());
    std::fs::create_dir(&root).unwrap();
    std::fs::write(&a, []).unwrap();
    assert!(Store::open_existing(&a).is_err());
    assert!(Store::create_new(&a).is_err());
    assert_eq!(std::fs::metadata(&a).unwrap().len(), 0);
    std::fs::write(&a, b"unrelated file").unwrap();
    assert!(Store::open_existing(&a).is_err());
    assert!(Store::create_new(&a).is_err());
    assert_eq!(std::fs::read(&a).unwrap(), b"unrelated file");
    std::fs::remove_file(&a).unwrap();
    let wal = root.join("Long View.sqlite3-wal");
    std::fs::write(&wal, b"old").unwrap();
    assert!(Store::create_new(&a).is_err());
    assert!(!a.exists());
    std::fs::remove_file(wal).unwrap();
    {
        let mut first = Store::create_new(&a).unwrap();
        let mut other = Store::create_new(&b).unwrap();
        send(&mut first, json!({"op":"add","text":"Jane"}));
        send(&mut other, json!({"op":"add","text":"Receipt"}));
        assert!(Store::create_new(&a).is_err());
    }
    for (file, body) in [(&a, "Jane"), (&b, "Receipt")] {
        let mut s = Store::open_existing(file).unwrap();
        let page = send(&mut s, json!({"op":"list"}));
        assert_eq!(page["total"], 1);
        assert_eq!(page["items"][0]["text"], body);
        s.check().unwrap();
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn writing_session_is_bound_at_launch_and_cannot_be_replaced() {
    let mut s = store();
    for name in ["", "   ", "a\nb", &"X".repeat(129)] {
        assert!(Session::new(Method::Cli, name).is_err());
    }
    let a = Session::new(Method::Mcp, " Enki ").unwrap();
    let b = Session::new(Method::Desktop, "Enki").unwrap();
    assert_ne!(a.id(), b.id());
    assert_eq!(a.actor(), "Enki");
    for field in ["actor", "method", "session_id", "created_at"] {
        let mut forged = json!({"op":"add","text":"forged"});
        forged[field] = json!("wrong");
        assert!(s.run_as(forged, &a, false).is_err());
    }
    assert!(s
        .run_as(
            json!({"op":"add","text":"orphan","parent_id":99}),
            &a,
            false
        )
        .is_err());
    assert_eq!(
        s.db.query_row("SELECT count(*) FROM sessions", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    for t in ["first", "second"] {
        let n = s.run_as(json!({"op":"add","text":t}), &a, false).unwrap();
        assert_eq!(n["session_id"], a.id());
        assert_eq!(n["actor"], a.actor());
        assert_eq!(n["method"], "MCP");
        assert!(n["created_at"].as_str().unwrap().ends_with('Z'));
    }
    assert_eq!(
        s.db.query_row("SELECT count(*) FROM sessions", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    for sql in [
        "UPDATE sessions SET actor='x'",
        "DELETE FROM sessions",
        "REPLACE INTO sessions SELECT * FROM sessions",
        "INSERT INTO notes(text,search_text) VALUES('x','x')",
        "INSERT INTO notes(text,search_text,session_id) VALUES('x','x','missing')",
        "UPDATE notes SET session_id=NULL",
    ] {
        assert!(s.db.execute(sql, []).is_err(), "{sql}");
    }
    s.db.execute("DROP TRIGGER sessions_no_delete", []).unwrap();
    assert!(s
        .run_as(json!({"op":"add","text":"unsafe"}), &b, false)
        .is_err());
}

#[test]
fn provenance_filters_span_levels_and_keep_the_same_snapshot() {
    let mut s = store();
    let a = Session::new(Method::Mcp, "Enki").unwrap();
    let b = Session::new(Method::Desktop, "Enki").unwrap();
    let top = s
        .run_as(json!({"op":"add","text":"Jane Smith"}), &b, false)
        .unwrap();
    for text in ["paid reserve", "paid rent"] {
        s.run_as(json!({"op":"add","parent_id":1,"text":text}), &a, false)
            .unwrap();
    }
    let f = json!({"op":"list","by_session":a.id(),"by_actor":"Enki","by_method":"MCP",
        "since":top["created_at"],"before":"9999-12-31T23:59:59.000Z","q":"Paid","limit":1});
    let first = send(&mut s, f.clone());
    assert_eq!(first["total"], 2);
    assert_eq!(first["items"][0]["id"], 3);
    s.run_as(
        json!({"op":"add","parent_id":1,"text":"paid later"}),
        &a,
        false,
    )
    .unwrap();
    let mut next = f;
    next["offset"] = first["next_offset"].clone();
    next["as_of"] = first["as_of"].clone();
    let last = send(&mut s, next);
    assert_eq!(last["total"], 2);
    assert_eq!(last["items"][0]["id"], 2);
    assert_eq!(last["items"][0]["parent_text"], "Jane Smith");
    assert_eq!(
        send(&mut s, json!({"op":"list","by_actor":"Enki"}))["total"],
        4
    );
    assert_eq!(
        send(&mut s, json!({"op":"list","by_method":"Desktop"}))["total"],
        1
    );
    assert_eq!(
        send(&mut s, json!({"op":"list","before":top["created_at"]}))["total"],
        0
    );
    assert_eq!(
        send(&mut s, json!({"op":"list","by_actor":"' OR 1=1 --"}))["total"],
        0
    );
    for invalid in [
        json!({"op":"list","by_method":"Other"}),
        json!({"op":"list","by_session":"abc"}),
        json!({"op":"list","since":"2027-02-30T00:00:00.000Z"}),
        json!({"op":"list","before":"yesterday"}),
    ] {
        reject(&mut s, invalid);
    }
}

#[test]
fn session_is_required_and_contributor_lives_only_on_session() {
    let mut s = store();
    let a = Session::new(Method::Mcp, "Enki").unwrap();
    let b = Session::new(Method::Cli, "Enki").unwrap();
    let n = s
        .run_as(json!({"op":"add","text":"Test"}), &a, false)
        .unwrap();
    s.run_as(json!({"op":"add","text":"Another"}), &b, false)
        .unwrap();
    let check = |sql: &str| s.db.query_row(sql, [], |r| r.get::<_, bool>(0)).unwrap();
    assert!(check(
        "SELECT count(*)=1 FROM pragma_table_info('notes') WHERE name='session_id' AND [notnull]=1"
    ));
    assert!(check(
        "SELECT count(*)=0 FROM pragma_table_info('notes') WHERE name='actor'"
    ));
    assert!(check("SELECT count(*)=1 FROM pragma_foreign_key_list('notes') WHERE [from]='session_id' AND [table]='sessions' AND [to]='id'"));
    assert!(check("SELECT count(*)=2 FROM sessions WHERE actor='Enki'"));
    assert!(check("SELECT count(*)=2 FROM note_view WHERE actor='Enki'"));
    assert_eq!(n["session_id"], a.id());
    s.db.pragma_update(None, "foreign_keys", false).unwrap();
    assert!(s
        .db
        .execute(
            "INSERT INTO notes(text,search_text,session_id) VALUES('bad','bad','missing')",
            []
        )
        .is_err());
    s.check().unwrap();
}
