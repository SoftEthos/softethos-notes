//! Each command uses the shared notebook store. One line, one transaction.
use clap::{Args, Parser, Subcommand};
use notes_core::{default_db_path, Method, Session, Store};
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    name = "notes",
    version,
    about = "Write notes and add entries under them in SoftEthos Notes",
    after_help = "Examples:\n  notes add 'Jane Smith'\n  notes add 'Interested in May' --parent 1\n  notes capture --parent 1\n  notes list\n  notes show 1\n  notes search May --json"
)]
struct Cli {
    /// Database path. Overrides SOFTETHOS_NOTES_DB.
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    /// Declared author for this invocation. This name is not authenticated.
    #[arg(long, global = true, default_value = "Unknown")]
    actor: String,
    /// Show declared contributor, method and session alongside each timestamp.
    #[arg(long, global = true)]
    provenance: bool,
    /// Machine-readable output, one JSON object per result (includes provenance).
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Parent {
    /// Add under this top-level note. Omit to start a new top-level note.
    #[arg(long, value_name = "ID")]
    parent: Option<i64>,
}

#[derive(Args)]
struct Page {
    /// Maximum number of results (1 to 500).
    #[arg(long, default_value_t = 100, value_parser = clap::value_parser!(u32).range(1..=500))]
    limit: u32,
    /// Skip this many results, counting from the newest.
    #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(i64).range(0..))]
    offset: i64,
    /// Use the previous page's snapshot ID with --offset to keep new entries from shifting the results.
    #[arg(long, value_name = "ID", value_parser = clap::value_parser!(i64).range(0..))]
    as_of: Option<i64>,
}

impl Page {
    fn request(self, mut req: Value) -> Value {
        req["limit"] = json!(self.limit);
        req["offset"] = json!(self.offset);
        if let Some(id) = self.as_of {
            req["as_of"] = json!(id);
        }
        req
    }
}

#[derive(Args)]
struct Results {
    #[command(flatten)]
    page: Page,
    /// Exact contributor name. Filters search both levels.
    #[arg(long, value_name = "NAME")]
    by_actor: Option<String>,
    /// Exact session ID from --provenance or --json.
    #[arg(long, value_name = "ID")]
    by_session: Option<String>,
    /// How the entry was saved.
    #[arg(long, value_parser = ["Desktop", "CLI", "MCP"])]
    by_method: Option<String>,
    /// At or after this UTC timestamp (YYYY-MM-DDTHH:MM:SS.sssZ).
    #[arg(long, value_name = "UTC")]
    since: Option<String>,
    /// Before this UTC timestamp (YYYY-MM-DDTHH:MM:SS.sssZ).
    #[arg(long, value_name = "UTC")]
    before: Option<String>,
}

impl Results {
    fn request(self, query: Option<String>) -> Value {
        let mut req = json!({"op":"list"});
        for (key, value) in [
            ("q", query),
            ("by_actor", self.by_actor),
            ("by_session", self.by_session),
            ("by_method", self.by_method),
            ("since", self.since),
            ("before", self.before),
        ] {
            if let Some(value) = value {
                req[key] = Value::String(value);
            }
        }
        self.page.request(req)
    }
}

#[derive(Subcommand)]
enum Command {
    /// Save one note or entry. Quote text containing spaces.
    Add {
        text: String,
        #[command(flatten)]
        parent: Parent,
    },
    /// Save each nonblank line on Enter. End with Ctrl+D on Linux/macOS.
    Capture(Parent),
    /// Show top-level notes, newest first. With filters, search both levels.
    List(Results),
    /// Search both levels and show where each entry belongs.
    Search {
        query: String,
        #[command(flatten)]
        results: Results,
    },
    /// Read a note and its entries, or one entry with its parent.
    #[command(visible_alias = "get")]
    Show {
        id: i64,
        #[command(flatten)]
        page: Page,
    },
    /// Save an independent snapshot to a new local file.
    Copy { destination: PathBuf },
    /// Check notebook integrity and references without writing.
    Check,
    /// Count all records, top-level notes and entries.
    Stats,
    /// Read one core request from stdin and emit one JSON result.
    Request,
}

fn add(text: &str, parent: &Parent) -> Value {
    let mut req = json!({"op":"add","text":text});
    if let Some(id) = parent.parent {
        req["parent_id"] = json!(id);
    }
    req
}

fn clean(v: &Value) -> String {
    v.as_str()
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn note_line(note: &Value) -> String {
    format!("#{}  {}", note["id"], clean(&note["text"]))
}

fn summary(note: &Value) -> String {
    let line = note_line(note);
    if let Some(id) = note["parent_id"].as_i64() {
        format!("{line}  ·  under #{id}  {}", clean(&note["parent_text"]))
    } else {
        line
    }
}

fn metadata(note: &Value, provenance: bool) -> String {
    let mut fields = vec![clean(&note["created_at"])];
    if provenance {
        fields.push(clean(&note["actor"]));
        fields.push(clean(&note["method"]));
        fields.push(format!("Session {}", clean(&note["session_id"])));
    }
    fields.join("  ·  ")
}

fn print_value(out: &mut impl Write, v: &Value, as_json: bool, provenance: bool) -> io::Result<()> {
    if as_json {
        return writeln!(out, "{v}");
    }
    if let Some(rows) = v["items"].as_array() {
        for row in rows {
            writeln!(out, "{}  ·  {}", summary(row), metadata(row, provenance))?;
        }
        writeln!(out, "Showing {} of {}.", rows.len(), v["total"])?;
    } else if v.get("id").is_some() {
        writeln!(out, "{}", summary(v))?;
        writeln!(out, "    {}", metadata(v, provenance))?;
        if let Some(entries) = v["children"].as_array() {
            let total = v["child_count"].as_u64().unwrap_or(0);
            if total > entries.len() as u64 {
                writeln!(out, "    Showing {} of {total} entries.", entries.len())?;
            }
            for item in entries.iter().rev() {
                writeln!(
                    out,
                    "    {}  ·  {}",
                    note_line(item),
                    metadata(item, provenance)
                )?;
            }
        }
    } else {
        writeln!(
            out,
            "Top-level notes {} · Entries {} · Total {}",
            v["top_level"], v["entries"], v["total"]
        )?;
    }
    if let (Some(offset), Some(as_of)) = (v["next_offset"].as_u64(), v["as_of"].as_u64()) {
        writeln!(
            out,
            "For the next page use --offset {offset} --as-of {as_of}"
        )?;
    }
    Ok(())
}

fn run(cli: Cli) -> Result<(), String> {
    let path = match cli.db {
        Some(p) => p,
        None => default_db_path()?,
    };
    if matches!(cli.command, Command::Check) {
        Store::open_read_only(&path)?.check()?;
        if cli.json {
            println!("{}", json!({"ok":true}));
        } else {
            println!("Notebook schema, SQLite integrity and foreign keys passed.");
        }
        return Ok(());
    }
    if let Command::Copy { destination } = &cli.command {
        Store::open_read_only(&path)?.copy_to(destination)?;
        if cli.json {
            println!("{}", json!({"ok":true}));
        } else {
            println!("Saved an independent copy in {}", destination.display());
        }
        return Ok(());
    }
    let session = Session::new(Method::Cli, &cli.actor)?;
    let mut store = Store::open(&path)?;
    let mut out = io::stdout().lock();
    let as_json = cli.json || matches!(cli.command, Command::Request);
    let mut submit = |req| {
        let value = store.run_as(req, &session, false)?;
        print_value(&mut out, &value, as_json, cli.provenance)
            .and_then(|()| out.flush())
            .map_err(|e| e.to_string())
    };
    match cli.command {
        Command::Capture(parent) => {
            for line in io::stdin().lock().lines() {
                let text = line.map_err(|e| e.to_string())?;
                if !text.trim().is_empty() {
                    submit(add(&text, &parent))?;
                }
            }
            Ok(())
        }
        Command::Add { text, parent } => submit(add(&text, &parent)),
        Command::List(results) => submit(results.request(None)),
        Command::Search { query, results } => submit(results.request(Some(query))),
        Command::Show { id, page } => submit(page.request(json!({"op":"get","id":id}))),
        Command::Stats => submit(json!({"op":"stats"})),
        Command::Request => submit(
            serde_json::from_reader(io::stdin().lock())
                .map_err(|e| format!("Invalid request: {e}"))?,
        ),
        Command::Check | Command::Copy { .. } => {
            unreachable!("handled before opening the notebook for writes")
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("notes: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_are_read_only_and_timestamp_is_always_visible() {
        let cli = Cli::try_parse_from([
            "notes",
            "search",
            "June",
            "--by-actor",
            "Enki",
            "--by-method",
            "MCP",
            "--since",
            "2027-04-20T00:00:00.000Z",
            "--provenance",
        ])
        .unwrap();
        assert_eq!(cli.actor, "Unknown");
        assert!(cli.provenance);
        let Command::Search { query, results } = cli.command else {
            panic!("Expected search")
        };
        let request = results.request(Some(query));
        assert_eq!(
            request,
            json!({"op":"list","q":"June","by_actor":"Enki","by_method":"MCP",
            "since":"2027-04-20T00:00:00.000Z","limit":100,"offset":0})
        );
        let row = json!({"id":1,"text":"June","actor":"Enki","method":"MCP",
            "session_id":"abcd","created_at":"2027-04-20T12:30:00.000Z"});
        let page = json!({"items":[row],"total":1});
        for provenance in [false, true] {
            let mut out = Vec::new();
            print_value(&mut out, &page, false, provenance).unwrap();
            let out = String::from_utf8(out).unwrap();
            assert!(out.contains("2027-04-20T12:30:00.000Z"));
            for field in ["Enki", "MCP", "Session abcd"] {
                assert_eq!(out.contains(field), provenance);
            }
        }
    }

    #[test]
    fn no_rewriting_or_classification_commands() {
        for args in [
            vec!["notes", "edit", "1", "rewrite"],
            vec!["notes", "delete", "1"],
            vec!["notes", "link", "1", "2"],
            vec!["notes", "unlink", "1", "2"],
            vec!["notes", "relink", "1", "2", "3"],
            vec!["notes", "history", "1"],
            vec!["notes", "add", "X", "--parent", "1", "--kind", "corrects"],
            vec!["notes", "capture", "--kind", "about"],
            vec!["notes", "add", "X", "--by-actor", "Enki"],
            vec!["notes", "capture", "--by-session", "abcd"],
            vec!["notes", "list", "--role", "customer"],
            vec!["notes", "show", "1", "--limit", "501"],
        ] {
            assert!(Cli::try_parse_from(args).is_err());
        }
    }
}
