//! Keep count and page predicates identical. SQL fragments are all constants.
//! User values are bound separately, including when search and filters combine.
use super::{lowercase, short_text, DbResult, Result};
use rusqlite::{types::Value, Connection};

#[derive(Default)]
pub(super) struct Filters {
    pub by_actor: Option<String>,
    pub by_session: Option<String>,
    pub by_method: Option<String>,
    pub since: Option<String>,
    pub before: Option<String>,
}

pub(super) struct Selection {
    pub clause: String,
    pub args: Vec<Value>,
}

impl Selection {
    pub fn children(id: i64, as_of: i64) -> Self {
        Self {
            clause: "parent_id=?1".into(),
            args: vec![id.into(), as_of.into()],
        }
    }

    pub fn search(
        db: &Connection,
        q: Option<String>,
        as_of: i64,
        filters: Filters,
    ) -> Result<Self> {
        let q = q.as_deref().unwrap_or("").trim();
        if q.chars().count() > 1024 || q.contains('\0') {
            return Err("Search accepts up to 1024 characters and no NULs.".into());
        }
        let term = lowercase(q);
        let (clause, needle) = match term.chars().count() {
            0 => ("?1 IS NULL", Value::Null),
            1..=2 => (
                "id IN (SELECT id FROM notes WHERE instr(search_text,?1)>0)",
                term.into(),
            ),
            _ => (
                "id IN (SELECT rowid FROM notes_search WHERE notes_search MATCH ?1)",
                format!("\"{}\"", term.replace('"', "\"\"")).into(),
            ),
        };
        let mut out = Self {
            clause: clause.into(),
            args: vec![needle, as_of.into()],
        };
        if let Some(name) = filters.by_actor {
            out.push("actor=", short_text(&name, "Contributor", 128)?.to_owned());
        }
        if let Some(id) = filters.by_session {
            if id.len() != 32 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
                return Err("Use the full 32-digit hexadecimal session ID.".into());
            }
            out.push("session_id=", id.to_ascii_lowercase());
        }
        if let Some(method) = filters.by_method {
            if !matches!(method.as_str(), "Desktop" | "CLI" | "MCP") {
                return Err("Choose Desktop, CLI or MCP.".into());
            }
            out.push("method=", method);
        }
        if let (Some(from), Some(until)) = (&filters.since, &filters.before) {
            if from >= until {
                return Err("The start must precede the end.".into());
            }
        }
        for (op, bound) in [
            ("created_at>=", filters.since),
            ("created_at<", filters.before),
        ] {
            if let Some(time) = bound {
                let valid: bool = time.len() == 24
                    && !time.contains('\0')
                    && db
                        .query_row(
                            "SELECT strftime('%Y-%m-%dT%H:%M:%fZ',?1,'+0 seconds') IS ?1",
                            [&time],
                            |r| r.get(0),
                        )
                        .app()?;
                if !valid {
                    return Err("Use a UTC timestamp like 2027-04-20T12:30:00.000Z.".into());
                }
                out.push(op, time);
            }
        }
        // Home only shows top-level notes. A filter alone spans both levels.
        if q.is_empty() && out.args.len() == 2 {
            out.clause = "parent_id IS ?1".into()
        }
        Ok(out)
    }

    fn push(&mut self, field: &str, value: String) {
        self.args.push(value.into());
        self.clause
            .push_str(&format!(" AND {field}?{}", self.args.len()));
    }
}
