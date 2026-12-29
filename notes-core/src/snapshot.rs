//! Local administrative operation only. Paths are never accepted via the
//! JSON request protocol, desktop webview or MCP tool catalog.
use super::{check_schema, DbResult, Result, Store};
use rusqlite::{backup::NO_PROGRESS, Connection, MAIN_DB};
use std::{fs, path::Path, time::SystemTime};

impl Store {
    /// Check a consistent read snapshot without changing the notebook.
    /// This detects structural errors, not deliberate tampering.
    pub fn check(&mut self) -> Result<()> {
        let tx = self.db.transaction().app()?;
        if !check_schema(&tx)? {
            return Err("Missing notebook schema.".into());
        }
        let ok: String = tx
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .app()?;
        if ok != "ok" {
            return Err(format!("Notebook integrity check failed: {ok}"));
        }
        if tx
            .prepare("PRAGMA foreign_key_check")
            .app()?
            .exists([])
            .app()?
        {
            return Err("The notebook contains unresolved foreign keys.".into());
        }
        tx.commit().app()
    }

    /// Publish a consistent, standalone copy. Never replace a destination.
    pub fn copy_to(&self, destination: &Path) -> Result<()> {
        let filename = destination
            .file_name()
            .ok_or("Choose a new file for the copy.")?;
        let suffixes = ["-wal", "-shm", "-journal"];
        if suffixes
            .iter()
            .any(|s| filename.to_string_lossy().ends_with(s))
        {
            return Err("Choose a notebook filename, not a SQLite sidecar name.".into());
        }
        for suffix in ["", "-wal", "-shm", "-journal"] {
            let mut name = filename.to_owned();
            name.push(suffix);
            if destination.with_file_name(name).symlink_metadata().is_ok() {
                return Err(
                    "The destination or a SQLite sidecar exists. Choose a new filename.".into(),
                );
            }
        }

        // Stage beside the destination. A hard link publishes the finished
        // file in one step and fails even if a concurrent copy won the race.
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let dir =
            destination.with_file_name(format!(".softethos-copy-{}-{nonce}", std::process::id()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&dir)
            .map_err(|e| format!("Cannot create staging directory: {e}"))?;
        let result = self.stage_copy(&dir.join("snapshot.sqlite3"), destination);
        let _ = fs::remove_dir_all(&dir);
        result
    }

    fn stage_copy(&self, tmp: &Path, destination: &Path) -> Result<()> {
        super::prepare_path(tmp, true)?;
        self.db.backup(MAIN_DB, tmp, NO_PROGRESS).app()?;
        {
            let db = Connection::open(tmp).app()?;
            let mode: String = db
                .query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))
                .app()?;
            let ok: String = db.query_row("PRAGMA quick_check", [], |r| r.get(0)).app()?;
            if mode != "delete" || ok != "ok" || !check_schema(&db)? {
                return Err(
                    "The copy failed verification. No destination file was created.".into(),
                );
            }
            if db
                .prepare("PRAGMA foreign_key_check")
                .app()?
                .exists([])
                .app()?
            {
                return Err("The copy has unresolved foreign keys.".into());
            }
        }
        fs::hard_link(tmp, destination).map_err(|e| {
            format!("Cannot save the copy. Use a new local path with hard-link support. {e}")
        })
    }
}
