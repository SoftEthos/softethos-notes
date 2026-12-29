//! The process owns exactly one notebook for its entire lifetime. Only the
//! operating system and the native picker can supply a path, never web content.
use super::{
    location, Database, APP_TITLE, DB_VAR, EXTENSION, OTHER_APP, OTHER_EXTENSION, TRIAL_VAR,
};
use notes_core::Store;
use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};
use tauri::Manager;

type Result<T> = std::result::Result<T, String>;

pub struct Notebook {
    pub path: PathBuf,
    trial: bool,
    pub store: Store,
}

fn validate_extension(path: &Path) -> Result<()> {
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(OTHER_EXTENSION))
    {
        return Err(format!(
            "Open .{OTHER_EXTENSION} notebooks with {OTHER_APP}."
        ));
    }
    Ok(())
}

fn new_path(mut path: PathBuf) -> Result<PathBuf> {
    validate_extension(&path)?;
    let name = path
        .file_name()
        .ok_or("Choose a notebook name.")?
        .to_string_lossy();
    if name.trim().is_empty() || name.eq_ignore_ascii_case(&format!(".{EXTENSION}")) {
        return Err("Choose a notebook name.".into());
    }
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(EXTENSION))
    {
        path.set_extension(EXTENSION);
    } else {
        // Preserve names with periods, e.g. "Tax season 2026.1".
        path.as_mut_os_string().push(format!(".{EXTENSION}"));
    }
    Ok(path)
}

fn name(path: &Path, trial: bool) -> String {
    if trial {
        "Trial notebook".into()
    } else {
        path.file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

fn title(path: &Path, trial: bool) -> String {
    format!("{} — {APP_TITLE}", name(path, trial))
}

// A fresh desktop launch must never create a hidden notebook.
pub enum Startup {
    Welcome,
    Book(Notebook),
    Cancelled,
}

#[derive(Default)]
pub struct Picker(tauri::async_runtime::Mutex<()>);

pub fn start() -> Result<Startup> {
    let mut args = env::args_os().skip(1).peekable();
    let explicit = args.peek().is_some();
    if !explicit && env::var_os(DB_VAR).is_none_or(|path| path.is_empty()) {
        return Ok(Startup::Welcome);
    }
    match Notebook::load(args, pick_at_startup)? {
        None => Ok(Startup::Cancelled),
        Some(book) => {
            // Trial and automation launches must not reset the user's folder.
            if explicit {
                location::remember(&book.path);
            }
            Ok(Startup::Book(book))
        }
    }
}

fn existing(path: &Path) -> Result<Store> {
    validate_extension(path)?;
    if !path.is_file() {
        return Err("Select an existing notebook on a local disk.".into());
    }
    Store::open_existing(path)
}

impl Notebook {
    pub fn title(&self) -> String {
        title(&self.path, self.trial)
    }

    pub fn into_database(self) -> Database {
        Database {
            name: name(&self.path, self.trial),
            path: self.path,
            store: std::sync::Arc::new(std::sync::Mutex::new(Some(self.store))),
        }
    }

    fn selected(path: PathBuf, create: bool) -> Result<Self> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let path = if create { new_path(path)? } else { path };
        let store = if create {
            Store::create_new(&path)?
        } else {
            existing(&path)?
        };
        Ok(Self {
            path,
            store,
            trial: false,
        })
    }

    fn load(
        mut args: impl Iterator<Item = OsString>,
        choose: impl FnOnce(bool) -> Result<Option<PathBuf>>,
    ) -> Result<Option<Self>> {
        let explicit = args.next();
        if args.next().is_some() {
            return Err("Open one notebook at a time.".into());
        }
        if let Some(arg) = explicit {
            let create = arg == "--new-notebook";
            if create || arg == "--open-notebook" {
                return choose(create)?
                    .map(|p| Self::selected(p, create))
                    .transpose();
            }
            return Self::selected(arg.into(), false).map(Some);
        }
        // This route is reserved for an explicit DB override, including try-*.
        let path = env::var_os(DB_VAR)
            .filter(|v| !v.is_empty())
            .ok_or("Choose a notebook.")?;
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        validate_extension(&path)?;
        let store = Store::open(&path)?;
        let trial = env::var(TRIAL_VAR).as_deref() == Ok("1");
        Ok(Some(Self { trial, path, store }))
    }
}

pub fn startup_error(message: &str) -> ! {
    eprintln!("{APP_TITLE}: {message}");
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::*;
        if init_dialogs().is_ok() {
            let d = gtk::MessageDialog::new(
                None::<&gtk::Window>,
                gtk::DialogFlags::MODAL,
                gtk::MessageType::Error,
                gtk::ButtonsType::Close,
                &format!("Could not open notebook\n\n{message}"),
            );
            d.set_title(APP_TITLE);
            d.run();
        }
    }
    std::process::exit(1)
}

#[cfg(target_os = "linux")]
fn init_dialogs() -> Result<()> {
    gtk::init().map_err(|e| e.to_string())?;
    // Launcher actions and early errors appear before Tauri has a parent window.
    if let Ok(icon) = gtk::gdk_pixbuf::Pixbuf::from_read(&include_bytes!("../../ui/icon.png")[..]) {
        gtk::Window::set_default_icon(&icon);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn pick_at_startup(create: bool) -> Result<Option<PathBuf>> {
    init_dialogs()?;
    pick(None, create)
}

#[cfg(not(target_os = "linux"))]
pub fn pick_at_startup(_create: bool) -> Result<Option<PathBuf>> {
    Err("Launcher actions are available on Linux.".into())
}

#[cfg(target_os = "linux")]
fn pick(window: Option<&tauri::WebviewWindow>, create: bool) -> Result<Option<PathBuf>> {
    use gtk::{prelude::*, FileChooserAction, FileChooserNative, FileFilter, ResponseType};
    let parent = window
        .map(|w| w.gtk_window())
        .transpose()
        .map_err(|e| e.to_string())?;
    let (caption, action, button) = if create {
        ("New Notebook", FileChooserAction::Save, "Create")
    } else {
        ("Open Notebook", FileChooserAction::Open, "Open")
    };
    let dialog = FileChooserNative::new(
        Some(caption),
        parent.as_ref(),
        action,
        Some(button),
        Some("Cancel"),
    );
    dialog.set_modal(true);
    dialog.set_local_only(true);
    if let Some(folder) = location::initial_folder() {
        // A missing or inaccessible suggestion must not prevent browsing.
        let _ = dialog.set_current_folder(&folder);
    }
    let filter = FileFilter::new();
    filter.set_name(Some(&format!("{APP_TITLE} (*.{EXTENSION})")));
    filter.add_pattern(&format!("*.{EXTENSION}"));
    if create {
        dialog.set_current_name(&format!("Untitled.{EXTENSION}"));
        // No Replace option. The core creates with exclusive access.
        dialog.set_do_overwrite_confirmation(false);
    }
    dialog.add_filter(filter);
    if !create {
        let all = FileFilter::new();
        all.set_name(Some("All files"));
        all.add_pattern("*");
        dialog.add_filter(all);
    }
    let selection = if dialog.run() == ResponseType::Accept {
        dialog
            .filename()
            .map(Some)
            .ok_or_else(|| "Choose a local notebook file.".to_string())
    } else {
        Ok(None)
    };
    dialog.destroy();
    selection
}

#[cfg(target_os = "linux")]
fn launch(path: PathBuf, create: bool) -> Result<()> {
    use std::process::Command;
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let path = if create {
        let path = new_path(path)?;
        // Finish initializing a standalone notebook before a second process opens it.
        drop(Store::create_new(&path)?);
        path
    } else {
        validate_extension(&path)?;
        if !path.is_file() {
            return Err("Select an existing notebook file.".into());
        }
        // Preflight without initializing or converting an arbitrary selected file.
        drop(Store::open_read_only(&path)?);
        path
    };
    let mut child = Command::new(exe)
        .arg(&path)
        .env_remove(DB_VAR)
        .env_remove(TRIAL_VAR)
        .spawn()
        .map_err(|e| format!("Could not open {} in a new window: {e}", path.display()))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

// Only the native picker can bind a path. The webview cannot supply one.
#[cfg(target_os = "linux")]
async fn on_ui<T: Send + 'static>(
    window: &tauri::WebviewWindow,
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let (tx, mut rx) = tauri::async_runtime::channel(1);
    window
        .run_on_main_thread(move || {
            let _ = tx.try_send(f());
        })
        .map_err(|e| e.to_string())?;
    rx.recv().await.ok_or("Window closed.")?
}

// Return true only when the welcome page becomes a notebook in this window.
// Once attached, the store can never be replaced, even by a second IPC call.
#[cfg(target_os = "linux")]
async fn attach(window: tauri::WebviewWindow, path: PathBuf, create: bool) -> Result<bool> {
    if window.try_state::<Database>().is_some() {
        return Err("This window already has a notebook.".into());
    }
    let book = tauri::async_runtime::spawn_blocking(move || {
        let book = Notebook::selected(path, create)?;
        location::remember(&book.path);
        Ok::<_, String>(book)
    })
    .await
    .map_err(|e| e.to_string())??;
    window.set_title(&book.title()).map_err(|e| e.to_string())?;
    if !window.manage(book.into_database()) {
        return Err("This window already has a notebook.".into());
    }
    Ok(true)
}

#[cfg(target_os = "linux")]
#[tauri::command]
pub async fn choose_notebook(
    window: tauri::WebviewWindow,
    create: bool,
    picker: tauri::State<'_, Picker>,
) -> Result<bool> {
    let _guard = picker
        .0
        .try_lock()
        .map_err(|_| "A notebook selection is in progress.")?;
    let parent = window.clone();
    let Some(path) = on_ui(&window, move || pick(Some(&parent), create)).await? else {
        return Ok(false);
    };
    if window.try_state::<Database>().is_none() {
        return attach(window, path, create).await;
    }
    tauri::async_runtime::spawn_blocking(move || launch(path, create))
        .await
        .map_err(|e| e.to_string())??;
    Ok(false)
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub fn choose_notebook(_create: bool) -> Result<bool> {
    Err("This build supports opening notebooks by filename only.".into())
}

#[tauri::command]
pub fn notebook_location(
    db: tauri::State<'_, Database>,
    contributor: tauri::State<'_, std::sync::Arc<crate::Contributor>>,
) -> Result<serde_json::Value> {
    Ok(serde_json::json!({
        "path": db.path.to_string_lossy(),
        "display": location::display(&db.path),
        "name": db.name,
        "contributor": contributor.name()?,
    }))
}

#[tauri::command]
pub async fn show_in_files(db: tauri::State<'_, Database>) -> Result<()> {
    let path = db.path.clone();
    tauri::async_runtime::spawn_blocking(move || location::show_in_files(&path))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn copy_file_path(
    window: tauri::WebviewWindow,
    db: tauri::State<'_, Database>,
) -> Result<()> {
    let path = db.path.clone();
    on_ui(&window, move || location::copy_file_path(&path)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_name_and_titles() {
        let raw = PathBuf::from("Long View.2026");
        let full = new_path(raw.clone()).unwrap();
        assert_eq!(full, PathBuf::from(format!("Long View.2026.{EXTENSION}")));
        assert_eq!(new_path(full.clone()).unwrap(), full);
        assert_eq!(title(&full, false), format!("Long View.2026 — {APP_TITLE}"));
        assert_eq!(title(&full, true), format!("Trial notebook — {APP_TITLE}"));
        assert!(new_path(raw.with_extension(OTHER_EXTENSION)).is_err());
        assert!(new_path(format!(".{EXTENSION}").into()).is_err());
    }

    fn unexpected_dialog(_: bool) -> Result<Option<PathBuf>> {
        panic!("File arguments must not invoke a picker")
    }

    #[test]
    fn launcher_cancellation_and_bad_arguments() {
        for (flag, new) in [("--new-notebook", true), ("--open-notebook", false)] {
            let result = Notebook::load([flag.into()].into_iter(), |create| {
                assert_eq!(create, new);
                Ok(None)
            });
            assert!(matches!(result, Ok(None)));
            assert!(
                Notebook::load([flag.into(), "extra".into()].into_iter(), unexpected_dialog)
                    .is_err()
            );
            assert!(
                Notebook::load([flag.into()].into_iter(), |_| Err("no display".into())).is_err()
            );
        }
    }

    #[test]
    fn launcher_uses_the_selected_notebook_only() {
        let dir = env::temp_dir().join(format!(
            "quick-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let session = notes_core::Session::new(notes_core::Method::Desktop, "Anne").unwrap();
        let bare = dir.join("Long View");
        let expected = bare.with_extension(EXTENSION);
        let action = |arg: &str, path: &Path| {
            Notebook::load([arg.into()].into_iter(), |_| Ok(Some(path.to_owned())))
        };
        assert!(action("--open-notebook", &expected).is_err());
        assert!(!dir.exists());
        {
            let mut book = action("--new-notebook", &bare).unwrap().unwrap();
            assert_eq!(book.path, expected);
            assert_eq!(book.title(), format!("Long View — {APP_TITLE}"));
            book.store
                .run_as(
                    serde_json::json!({"op":"add","text":"First stay"}),
                    &session,
                    false,
                )
                .unwrap();
        }
        assert!(action("--new-notebook", &bare).is_err());
        assert!(action("--new-notebook", &bare.with_extension(OTHER_EXTENSION)).is_err());
        {
            let mut reopened = action("--open-notebook", &expected).unwrap().unwrap();
            let list = reopened
                .store
                .run_as(serde_json::json!({"op":"list"}), &session, false)
                .unwrap();
            assert_eq!(list["items"][0]["text"], "First stay");
            assert_eq!(list["items"][0]["session_id"], session.id());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn opening_arguments_never_creates_or_falls_back() {
        let dir = env::temp_dir().join(format!(
            "book-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join(format!("Tax Season.{EXTENSION}"));
        let arg = path.clone().into_os_string();
        assert!(Notebook::load([arg.clone()].into_iter(), unexpected_dialog).is_err());
        assert!(!dir.exists());
        drop(Store::create_new(&path).unwrap());
        assert!(Notebook::load([arg.clone(), arg.clone()].into_iter(), unexpected_dialog).is_err());
        {
            let opened = Notebook::load([arg].into_iter(), unexpected_dialog)
                .unwrap()
                .unwrap();
            assert_eq!(opened.path, path);
            assert_eq!(opened.title(), format!("Tax Season — {APP_TITLE}"));
        }
        // A renamed file still needs a valid schema and the correct edition.
        let wrong = path.with_extension(OTHER_EXTENSION);
        std::fs::rename(&path, &wrong).unwrap();
        assert!(existing(&wrong).is_err());
        std::fs::write(&path, b"unrelated file").unwrap();
        assert!(existing(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"unrelated file");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
