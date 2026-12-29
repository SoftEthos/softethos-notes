#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use contributor::Contributor;
use notes_core::Store;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tauri::Manager;
mod contributor;
mod location;
mod notebook;
const EXTENSION: &str = "bnotes";
const OTHER_EXTENSION: &str = "bfiles";
const OTHER_APP: &str = "SoftEthos Files";
const APP_TITLE: &str = "SoftEthos Notes";
const DB_VAR: &str = "SOFTETHOS_NOTES_DB";
const TRIAL_VAR: &str = "SOFTETHOS_NOTES_TRIAL";

// Only installed after a notebook has been chosen and validated.
struct Database {
    store: Arc<Mutex<Option<Store>>>,
    path: std::path::PathBuf,
    name: String,
}

#[tauri::command]
async fn notes(
    request: Value,
    db: tauri::State<'_, Database>,
    contributor: tauri::State<'_, Arc<Contributor>>,
) -> Result<Value, String> {
    let session = contributor.session()?;
    // Lock contention or a slow disk must not stall WebKit's event loop.
    let state = db.store.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut handle = state
            .lock()
            .map_err(|_| "Database unavailable. Please reopen Notes.")?;
        handle
            .as_mut()
            .ok_or("Notebook is closing.")?
            .run_as(request, &session, false)
    })
    .await
    .map_err(|e| format!("Cannot run notebook operation: {e}"))?
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "--version") && args.next().is_none() {
        println!("{APP_TITLE} {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    let startup = notebook::start().unwrap_or_else(|e| notebook::startup_error(&e));
    #[cfg(target_os = "linux")]
    if !matches!(startup, notebook::Startup::Cancelled)
        && std::env::var_os("DISPLAY").is_none()
        && std::env::var_os("WAYLAND_DISPLAY").is_none()
    {
        eprintln!(
            "{APP_TITLE} needs a graphical desktop. Use the CLI or MCP server for headless access."
        );
        std::process::exit(1);
    }
    let mut context = tauri::generate_context!();
    let window = &mut context.config_mut().app.windows[0];
    let builder = tauri::Builder::default().manage(notebook::Picker::default());
    let builder = match startup {
        notebook::Startup::Welcome => {
            window.url = tauri::WebviewUrl::App("start.html".into());
            builder
        }
        notebook::Startup::Book(book) => {
            window.title = book.title();
            builder.manage(book.into_database())
        }
        notebook::Startup::Cancelled => return,
    };
    builder
        .setup(|app| {
            app.manage(Contributor::open(app.path().app_config_dir().ok())?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            notes,
            contributor::set_contributor,
            notebook::choose_notebook,
            notebook::notebook_location,
            notebook::show_in_files,
            notebook::copy_file_path,
        ])
        .build(context)
        .expect("Unable to open SoftEthos Notes")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                // The runtime may exit without dropping managed state. Close the
                // connection explicitly so the last writer checkpoints SQLite's WAL.
                let Some(db) = app.try_state::<Database>() else {
                    return;
                };
                drop(
                    db.store
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner())
                        .take(),
                );
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{get_ipc_response, mock_builder, INVOKE_KEY};

    #[test]
    fn packaged_ui_can_call_the_real_command() {
        let ctx = tauri::generate_context!();
        for file in [
            "index.html",
            "start.html",
            "start.js",
            "app.js",
            "style.css",
            "icon.png",
            "close-guard.js",
        ] {
            assert!(
                ctx.assets().get(&file.into()).is_some(),
                "missing asset: {file}"
            );
        }
        let temp = std::env::temp_dir().join(format!(
            "softethos-ipc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let app = mock_builder()
            .manage(Contributor::open(Some(temp.join("config"))).unwrap())
            .manage(Database {
                name: "Test".into(),
                path: std::path::PathBuf::from("test.bnotes"),
                store: Arc::new(Mutex::new(Some(
                    Store::open(std::path::Path::new(":memory:")).unwrap(),
                ))),
            })
            .invoke_handler(tauri::generate_handler![
                notes,
                contributor::set_contributor,
                notebook::notebook_location
            ])
            .build(ctx)
            .unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        let ipc = |cmd: &str, body: Value| {
            get_ipc_response(
                &window,
                tauri::webview::InvokeRequest {
                    cmd: cmd.into(),
                    callback: CallbackFn(1),
                    error: CallbackFn(2),
                    url: "tauri://localhost".parse().unwrap(),
                    body: InvokeBody::Json(body),
                    headers: Default::default(),
                    invoke_key: INVOKE_KEY.into(),
                },
            )
        };
        let invoke =
            |cmd: &str, body: Value| ipc(cmd, body).unwrap().deserialize::<Value>().unwrap();
        let call = |request: Value| invoke("notes", json!({"request":request}));
        assert_eq!(invoke("notebook_location", json!({}))["contributor"], "");
        let jane = call(json!({"op":"add","text":"Jane"}));
        assert_eq!(jane["actor"], "Unknown");
        assert_eq!(jane["method"], "Desktop");
        assert!(jane["session_id"].is_string());
        assert!(ipc(
            "notes",
            json!({"request":{"op":"add","text":"No","actor":"Override"}})
        )
        .is_err());
        assert_eq!(invoke("set_contributor", json!({"name":" Anne "})), "Anne");
        assert_eq!(
            invoke("notebook_location", json!({}))["contributor"],
            "Anne"
        );
        let first = call(json!({"op":"add","text":"Broke a dish","parent_id":jane["id"]}));
        let second = call(
            json!({"op":"add","text":"Replacement dish bought for $22","parent_id":jane["id"]}),
        );
        assert_eq!(first["actor"], "Anne");
        assert_ne!(first["session_id"], jane["session_id"]);
        assert_eq!(first["session_id"], second["session_id"]);
        let home = call(json!({"op":"list"}));
        assert_eq!(home["items"][0]["actor"], "Unknown");
        assert_eq!(home["total"], 1);
        assert_eq!(home["items"][0]["child_count"], 2);
        let open = call(json!({"op":"get","id":jane["id"]}));
        assert_eq!(open["children"], json!([second, first]));
        let found = call(json!({"op":"list","q":"$22"}));
        assert_eq!(found["items"][0]["parent_text"], "Jane");
        assert_eq!(found["total"], 1);
        drop((window, app));
        std::fs::remove_dir_all(temp).unwrap();
    }
}
