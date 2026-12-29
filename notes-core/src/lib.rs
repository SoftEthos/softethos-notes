//! Shared, GUI-independent note operations. One request = one transaction.
//! A caller supplies the session and access policy separately from untrusted
//! request JSON. Actor names record attribution, they are not credentials.

use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row, TransactionBehavior};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};

mod provenance;
pub use provenance::{Method, Session};
mod selection;
use selection::{Filters, Selection};
mod snapshot;

#[cfg(test)]
mod tests;

// A specialized build must use its own file identity and storage location.
// See EXTENDING.md for the one-time migration of a copy.
const APP_ID: i64 = 0x424e5453;
const SCHEMA_VERSION: i64 = 3;
type Result<T> = std::result::Result<T, String>;

/// An explicit SOFTETHOS_NOTES_DB file wins. The default is per user, shared by all clients.
pub fn default_db_path() -> Result<PathBuf> {
    fn location(name: &str) -> Option<PathBuf> {
        env::var_os(name)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    }
    if let Some(path) = location("SOFTETHOS_NOTES_DB") {
        return Ok(path);
    }
    #[cfg(target_os = "windows")]
    let root = location("LOCALAPPDATA").or_else(|| location("APPDATA"));
    #[cfg(target_os = "macos")]
    let root = location("HOME").map(|p| p.join("Library/Application Support"));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let root = location("XDG_DATA_HOME")
        .filter(|p| p.is_absolute())
        .or_else(|| location("HOME").map(|p| p.join(".local/share")));
    let root =
        root.ok_or("No user data directory found. Set SOFTETHOS_NOTES_DB to a database path.")?;
    Ok(root.join("softethos-notes").join("Notes.bnotes"))
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    List {
        q: Option<String>,
        by_actor: Option<String>,
        by_session: Option<String>,
        by_method: Option<String>,
        since: Option<String>,
        before: Option<String>,
        limit: Option<i64>,
        offset: Option<i64>,
        as_of: Option<i64>,
    },
    Get {
        id: i64,
        limit: Option<i64>,
        offset: Option<i64>,
        as_of: Option<i64>,
        around_id: Option<i64>,
        text_only: Option<bool>,
    },
    Stats {},
    Add {
        text: String,
        parent_id: Option<i64>,
    },
}

trait DbResult<T> {
    fn app(self) -> Result<T>;
}
impl<T> DbResult<T> for rusqlite::Result<T> {
    fn app(self) -> Result<T> {
        self.map_err(|e| format!("SoftEthos Notes database error: {e}"))
    }
}

pub struct Store {
    db: Connection,
    read_only: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Access {
    ReadOnly,
    Existing,
    OpenOrCreate,
    CreateNew,
}

impl Store {
    /// The CLI, MCP and default/trial notebook keep their original first-run behavior.
    pub fn open(path: &Path) -> Result<Self> {
        Self::connect(path, Access::OpenOrCreate)
    }

    /// Open and validate an existing notebook. Never initialize an empty file.
    pub fn open_existing(path: &Path) -> Result<Self> {
        Self::connect(path, Access::Existing)
    }

    /// Claim an unused filename atomically. Never overwrite, including on a race.
    pub fn create_new(path: &Path) -> Result<Self> {
        Self::connect(path, Access::CreateNew)
    }

    pub fn open_read_only(path: &Path) -> Result<Self> {
        Self::connect(path, Access::ReadOnly)
    }

    fn connect(path: &Path, access: Access) -> Result<Self> {
        let read_only = access == Access::ReadOnly;
        let existing = matches!(access, Access::ReadOnly | Access::Existing);
        if path.as_os_str().is_empty() {
            return Err("A database path is required.".into());
        }
        if access == Access::CreateNew {
            if path == Path::new(":memory:") {
                return Err("Choose a local notebook file.".into());
            }
            for suffix in ["-wal", "-shm", "-journal"] {
                let mut sidecar = path.as_os_str().to_owned();
                sidecar.push(suffix);
                if fs::symlink_metadata(&sidecar).is_ok() {
                    return Err(
                        "A SQLite sidecar already exists here. Choose another notebook name."
                            .into(),
                    );
                }
            }
        }
        if !existing && path != Path::new(":memory:") {
            prepare_path(path, access == Access::CreateNew)?;
        }
        let flags = match access {
            Access::ReadOnly => OpenFlags::SQLITE_OPEN_READ_ONLY,
            Access::Existing | Access::CreateNew => OpenFlags::SQLITE_OPEN_READ_WRITE,
            Access::OpenOrCreate => {
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
            }
        };
        let mut db = Connection::open_with_flags(path, flags).app()?;
        if !read_only && db.is_readonly(rusqlite::MAIN_DB).app()? {
            return Err("This notebook is read-only. Open a writable copy instead.".into());
        }
        db.busy_timeout(Duration::from_secs(5)).app()?;
        db.pragma_update(None, "foreign_keys", true).app()?;
        let ready = check_schema(&db)?;
        if existing && !ready {
            return Err("This file is empty. Use New Notebook to create a notebook.".into());
        }
        if read_only {
            db.pragma_update(None, "query_only", true).app()?;
        } else {
            enable_wal(&db)?;
            // A successful Enter acknowledges a committed write, including in WAL mode.
            db.pragma_update(None, "synchronous", "FULL").app()?;
            if !ready {
                let tx = db
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .app()?;
                // A second app may have finished setup while this one waited.
                if !check_schema(&tx)? {
                    tx.execute_batch(include_str!("schema.sql")).app()?;
                    tx.pragma_update(None, "application_id", APP_ID).app()?;
                    tx.pragma_update(None, "user_version", SCHEMA_VERSION)
                        .app()?;
                }
                tx.commit().app()?;
            }
        }
        Ok(Store { db, read_only })
    }

    #[cfg(test)]
    fn run(&mut self, request: Value, actor: &str, readonly: bool) -> Result<Value> {
        self.run_as(request, &Session::new(Method::Cli, actor)?, readonly)
    }

    pub fn run_as(&mut self, request: Value, session: &Session, readonly: bool) -> Result<Value> {
        self.run_with_page_as(request, session, readonly, |_| true)
    }

    /// Format one list item or child at a time. A size-limited transport can
    /// stop before a row by returning false. The next page starts at that row.
    pub fn run_with_page_as(
        &mut self,
        request: Value,
        session: &Session,
        readonly: bool,
        mut include: impl FnMut(&mut Value) -> bool,
    ) -> Result<Value> {
        let req: Request =
            serde_json::from_value(request).map_err(|e| format!("Invalid request: {e}"))?;
        let writes = matches!(req, Request::Add { .. });
        if writes && (readonly || self.read_only) {
            return Err("This connection is read-only.".into());
        }
        let mode = if writes {
            TransactionBehavior::Immediate
        } else {
            TransactionBehavior::Deferred
        };
        let tx = self.db.transaction_with_behavior(mode).app()?;
        // A long-lived desktop or MCP session might have been left open
        // during a migration. Validate inside the same transaction as the request.
        if !check_schema(&tx)? {
            return Err("This notebook is no longer initialized.".into());
        }
        let response = execute(&tx, req, session, &mut include)?;
        tx.commit().app()?;
        Ok(response)
    }
}

/// Switching a new database from rollback journaling to WAL needs an
/// exclusive lock. SQLite can return BUSY here without invoking its timeout
/// handler if another copy is concurrently upgrading a read lock.
fn enable_wal(db: &Connection) -> Result<()> {
    let start = std::time::Instant::now();
    let mut delay = Duration::from_millis(5);
    loop {
        let result = db.query_row("PRAGMA journal_mode=WAL", [], |r| r.get::<_, String>(0));
        match result {
            Err(e)
                if e.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy)
                    && start.elapsed() < Duration::from_secs(5) =>
            {
                std::thread::sleep(delay);
                delay = (delay * 2).min(Duration::from_millis(100));
            }
            Ok(mode) if mode == "wal" || mode == "memory" => return Ok(()),
            Ok(mode) => return Err(format!("Could not enable WAL, journal is in {mode} mode.")),
            Err(e) => return Err(format!("Cannot enable write-ahead logging: {e}")),
        }
    }
}

fn prepare_path(path: &Path, exclusive: bool) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .recursive(true)
            .create(parent)
            .map_err(|e| format!("Cannot create data directory: {e}"))?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    if let Err(e) = options.open(path) {
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            return Err(format!("Cannot create database: {e}"));
        }
        if exclusive {
            return Err(
                "A file already exists with that name. Choose another name or use Open Notebook."
                    .into(),
            );
        }
    }
    Ok(())
}

/// Return false only for an empty database. Never stamp unrelated SQLite files.
fn check_schema(db: &Connection) -> Result<bool> {
    let (app, version, empty): (i64, i64, bool) = db
        .query_row(
            "SELECT application_id, user_version, NOT EXISTS(SELECT 1 FROM sqlite_schema)
         FROM pragma_application_id, pragma_user_version",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .app()?;
    match (app, version, empty) {
        (APP_ID, SCHEMA_VERSION, _) => {
            // Verify the append guards on every request, including long-lived clients.
            let intact: bool = db.prepare_cached(
                "SELECT count(*)=17 FROM sqlite_schema WHERE
                  (type='table' AND name IN ('notes','notes_search','sessions')) OR
                  (type='index' AND tbl_name='notes' AND name IN ('notes_by_parent','notes_by_session')) OR
                  (type='index' AND tbl_name='sessions' AND name='sessions_by_actor') OR
                  (type='trigger' AND tbl_name='sessions' AND name IN
                    ('sessions_no_replace','sessions_no_update','sessions_no_delete')) OR
                  (type='view' AND name='note_view') OR
                  (type='trigger' AND tbl_name='notes' AND name IN
                    ('notes_no_replace','notes_no_update','notes_no_delete','notes_require_session',
                     'notes_parent','notes_in_order','notes_after_insert'))"
            ).app()?.query_row([], |row| row.get(0)).app()?;
            if !intact {
                return Err("Incomplete notebook schema. Keep the original and check a backup before continuing.".into());
            }
            Ok(true)
        }
        (0, 0, true) => Ok(false),
        (0x424e4650, _, _) => Err("Open this notebook with SoftEthos Files.".into()),
        (APP_ID, other, _) => Err(format!(
            "Unsupported notebook version {other}. Use the app that created this notebook."
        )),
        _ => Err("This file is not a SoftEthos Notes database.".into()),
    }
}

fn short_text<'a>(text: &'a str, field: &str, max: usize) -> Result<&'a str> {
    let t = text.trim();
    if t.is_empty() || t.contains('\0') || t.chars().count() > max {
        return Err(format!("{field} must have 1–{max} characters and no NULs."));
    }
    Ok(t)
}

fn validate_body(text: &str) -> Result<()> {
    if text.trim().is_empty() || text.contains('\0') || text.len() > 1_048_576 {
        return Err("Enter a nonblank note of at most 1 MiB, with no NULs.".into());
    }
    Ok(())
}

fn lowercase(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

fn execute(
    db: &Connection,
    request: Request,
    session: &Session,
    include: &mut dyn FnMut(&mut Value) -> bool,
) -> Result<Value> {
    match request {
        Request::Stats {} => db
            .query_row("SELECT count(*),count(parent_id) FROM notes", [], |r| {
                let total: i64 = r.get(0)?;
                let entries: i64 = r.get(1)?;
                Ok(json!({"total":total,"top_level":total-entries,"entries":entries}))
            })
            .app(),
        Request::Add { text, parent_id } => {
            validate_body(&text)?;
            session.record(db)?;
            db.execute(
                "INSERT INTO notes(text,search_text,parent_id,session_id) VALUES(?1,?2,?3,?4)",
                params![text, lowercase(&text), parent_id, session.id()],
            )
            .app()?;
            get(db, db.last_insert_rowid(), db.last_insert_rowid())
        }
        Request::List {
            q,
            by_actor,
            by_session,
            by_method,
            since,
            before,
            limit,
            offset,
            as_of,
        } => {
            let page = Page::new(db, limit, offset, as_of)?;
            let selection = Selection::search(
                db,
                q,
                page.as_of,
                Filters {
                    by_actor,
                    by_session,
                    by_method,
                    since,
                    before,
                },
            )?;
            let total: i64 = db
                .query_row(
                    &format!(
                        "SELECT count(*) FROM note_view WHERE id<=?2 AND {}",
                        selection.clause
                    ),
                    rusqlite::params_from_iter(&selection.args),
                    |r| r.get(0),
                )
                .app()?;
            let mut result = json!({"total":total});
            result["items"] = page.rows(db, selection, include)?;
            page.finish(&mut result, "items", total);
            Ok(result)
        }
        Request::Get {
            id,
            limit,
            offset,
            around_id,
            text_only,
            as_of,
        } => {
            let mut page = Page::new(db, limit, offset, as_of)?;
            let mut entry = get(db, id, page.as_of)?;
            if text_only == Some(true) {
                return Ok(entry);
            }
            if let Some(child) = around_id {
                if page.offset != 0 {
                    return Err("Use either a page offset or a specific entry.".into());
                }
                let newer:i64=db.query_row(
                    "SELECT (SELECT count(*) FROM notes WHERE parent_id=?1 AND id>?2 AND id<=?3)
                     FROM notes WHERE id=?2 AND parent_id=?1 AND id<=?3",
                    params![id,child,page.as_of],|r|r.get(0)
                ).optional().app()?.ok_or("That entry is not under this note.")?;
                page.offset = (newer / page.limit) * page.limit;
            }
            let total = entry["child_count"].as_i64().unwrap();
            entry["children"] = page.rows(db, Selection::children(id, page.as_of), include)?;
            page.finish(&mut entry, "children", total);
            Ok(entry)
        }
    }
}

// IDs are permanent and increase strictly. A single upper bound holds a
// complete view across requests, without a long-lived read transaction.
struct Page {
    limit: i64,
    offset: i64,
    as_of: i64,
}
impl Page {
    fn new(
        db: &Connection,
        limit: Option<i64>,
        offset: Option<i64>,
        as_of: Option<i64>,
    ) -> Result<Self> {
        let (limit, offset) = (limit.unwrap_or(100), offset.unwrap_or(0));
        if !(1..=500).contains(&limit) || offset < 0 {
            return Err("Use a limit of 1 to 500 and a nonnegative offset.".into());
        }
        let last: i64 = db
            .query_row("SELECT coalesce(max(id),0) FROM notes", [], |r| r.get(0))
            .app()?;
        let as_of = as_of.unwrap_or(last);
        if !(0..=last).contains(&as_of) {
            return Err("Invalid as_of for this notebook. Start a fresh page.".into());
        }
        Ok(Self {
            limit,
            offset,
            as_of,
        })
    }

    fn finish(&self, out: &mut Value, key: &str, total: i64) {
        let next = self.offset + out[key].as_array().unwrap().len() as i64;
        out["offset"] = json!(self.offset);
        out["as_of"] = json!(self.as_of);
        if next < total {
            out["next_offset"] = json!(next);
        }
    }

    // Clauses come from fixed internal choices. Bind all user input.
    fn rows(
        &self,
        db: &Connection,
        mut selection: Selection,
        include: &mut dyn FnMut(&mut Value) -> bool,
    ) -> Result<Value> {
        let mut stmt = db
            .prepare_cached(&format!(
                "{} AND {} ORDER BY id DESC LIMIT ? OFFSET ?",
                SELECT_NOTE, selection.clause
            ))
            .app()?;
        selection
            .args
            .extend([self.limit.into(), self.offset.into()]);
        let mut rows = stmt
            .query(rusqlite::params_from_iter(&selection.args))
            .app()?;
        let mut items = Vec::new();
        while let Some(row) = rows.next().app()? {
            let mut item = note(row).app()?;
            if !include(&mut item) {
                if items.is_empty() {
                    return Err("A single entry exceeds the page budget.".into());
                }
                break;
            }
            items.push(item);
        }
        Ok(Value::Array(items))
    }
}

// Count children at the same boundary as the rows themselves.
const SELECT_NOTE: &str = "SELECT n.*,
        CASE WHEN n.parent_id IS NULL THEN
         (SELECT count(*) FROM notes c WHERE c.parent_id=n.id AND c.id<=?2)
        ELSE 0 END AS child_count FROM note_view n WHERE n.id<=?2";

fn note(r: &Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id":r.get::<_,i64>("id")?,
        "parent_id":r.get::<_,Option<i64>>("parent_id")?,
        "parent_text":r.get::<_,Option<String>>("parent_text")?,
        "text":r.get::<_,String>("text")?,
        "actor":r.get::<_,String>("actor")?,
        "session_id":r.get::<_,String>("session_id")?,
        "method":r.get::<_,String>("method")?,
        "created_at":r.get::<_,String>("created_at")?,
        "child_count":r.get::<_,i64>("child_count")?
    }))
}

fn get(db: &Connection, id: i64, as_of: i64) -> Result<Value> {
    db.query_row(
        &format!("{} AND id=?1", SELECT_NOTE),
        params![id, as_of],
        note,
    )
    .optional()
    .app()?
    .ok_or_else(|| format!("Note {id} not found."))
}
