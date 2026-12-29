//! Attribution belongs to the writing client. Requests cannot set it.
use super::{short_text, DbResult, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug)]
pub enum Method {
    Desktop,
    Cli,
    Mcp,
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::Cli => "CLI",
            Self::Mcp => "MCP",
        }
    }
}

/// Create once per process/connection, or when changing contributor.
/// A label is declared locally. It carries no authority or permissions.
#[derive(Clone, Debug)]
pub struct Session {
    id: String,
    actor: String,
    method: Method,
    started_ms: i64,
}

impl Session {
    pub fn new(method: Method, actor: &str) -> Result<Self> {
        if actor.chars().any(char::is_control) {
            return Err("Contributor names cannot contain control characters.".into());
        }
        let actor = short_text(actor, "Contributor", 128)?.to_owned();
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(|e| format!("Cannot start a session: {e}"))?;
        let started_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "Check your system clock.")?
            .as_millis() as i64;
        Ok(Self {
            id: format!("{:032x}", u128::from_be_bytes(random)),
            actor,
            method,
            started_ms,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn actor(&self) -> &str {
        &self.actor
    }

    // Caller holds the same immediate transaction that inserts the note.
    // A second use of an ID must describe the same session.
    pub(super) fn record(&self, db: &Connection) -> Result<()> {
        let fields = params![self.id, self.actor, self.method.name(), self.started_ms];
        let matches: Option<bool> = db
            .prepare_cached(
                "SELECT actor=?2 AND method=?3 AND
                started_at=strftime('%Y-%m-%dT%H:%M:%fZ',?4/1000.0,'unixepoch')
                FROM sessions WHERE id=?1",
            )
            .app()?
            .query_row(fields, |r| r.get(0))
            .optional()
            .app()?;
        match matches {
            Some(true) => Ok(()),
            Some(false) => Err("Session ID conflict. Reopen the notebook.".into()),
            None => {
                db.execute(
                    "INSERT INTO sessions(id,actor,method,started_at)
                    VALUES(?1,?2,?3,strftime('%Y-%m-%dT%H:%M:%fZ',?4/1000.0,'unixepoch'))",
                    fields,
                )
                .app()?;
                Ok(())
            }
        }
    }
}
