//! One folder preference per edition. File operations use the notebook's real
//! path, never the shortened label or a path supplied by the webview.
use std::path::{Path, PathBuf};

pub fn display(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    short_path(path, home.as_deref())
}

fn short_path(path: &Path, home: Option<&Path>) -> String {
    if let Some(rest) = home
        .filter(|p| p.is_absolute())
        .and_then(|h| path.strip_prefix(h).ok())
    {
        return Path::new("~").join(rest).to_string_lossy().into_owned();
    }
    path.to_string_lossy().into_owned()
}

#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "linux")]
mod linux {
    use super::{Path, PathBuf};
    use gtk::{gio, gio::prelude::*, glib};
    use std::{
        ffi::OsString,
        fs,
        os::unix::{
            ffi::{OsStrExt, OsStringExt},
            fs::DirBuilderExt,
        },
    };

    fn preference() -> PathBuf {
        // Use the same application identifier as Tauri, including before window startup.
        glib::user_config_dir()
            .join("com.softethos.notes")
            .join("last-folder")
    }

    fn folder(pref: &Path, documents: Option<PathBuf>, home: PathBuf) -> Option<PathBuf> {
        let saved = fs::symlink_metadata(pref)
            .ok()
            .filter(|m| m.is_file() && m.len() <= 4096)
            .and_then(|_| fs::read(pref).ok())
            .map(|b| PathBuf::from(OsString::from_vec(b)));
        saved
            .into_iter()
            .chain(documents)
            .chain([home.join("Documents"), home])
            .find(|p| p.is_absolute() && p.is_dir())
    }

    pub fn initial_folder() -> Option<PathBuf> {
        folder(
            &preference(),
            glib::user_special_dir(glib::UserDirectory::Documents),
            glib::home_dir(),
        )
    }

    fn save_folder(pref: &Path, path: &Path) {
        let Some(parent) = path.parent().filter(|p| p.is_absolute()) else {
            return;
        };
        let Some(config) = pref.parent().filter(|p| p.is_absolute()) else {
            return;
        };
        if fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(config)
            .is_ok()
        {
            // Independent windows can write concurrently. An unwritable preference
            // directory must never prevent someone from opening a notebook.
            let _ = glib::file_set_contents_full(
                pref,
                parent.as_os_str().as_bytes(),
                glib::FileSetContentsFlags::CONSISTENT,
                0o600,
            );
        }
    }

    pub fn remember(path: &Path) {
        save_folder(&preference(), path);
    }

    fn show_items(path: &Path) -> glib::Variant {
        let uri = gio::File::for_path(path).uri();
        (vec![uri.as_str()], "").to_variant()
    }

    pub fn show_in_files(path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .filter(|p| p.is_absolute() && p.is_dir())
            .ok_or("The notebook folder is no longer available.")?;
        const MANAGER: &str = "org.freedesktop.FileManager1";
        let shown =
            gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).and_then(|bus| {
                bus.call_sync(
                    Some(MANAGER),
                    "/org/freedesktop/FileManager1",
                    MANAGER,
                    "ShowItems",
                    Some(&show_items(path)),
                    None,
                    gio::DBusCallFlags::NONE,
                    3000,
                    gio::Cancellable::NONE,
                )
            });
        if shown.is_ok() {
            return Ok(());
        }
        // File managers without ShowItems can still display the folder. Never
        // launch the notebook URI itself, which would open another window.
        gio::AppInfo::launch_default_for_uri(
            &gio::File::for_path(parent).uri(),
            gio::AppLaunchContext::NONE,
        )
        .map_err(|e| format!("Could not open the notebook folder. {e}"))
    }

    pub fn copy_file_path(path: &Path) -> Result<(), String> {
        if !gtk::is_initialized_main_thread() {
            return Err("The clipboard is unavailable.".into());
        }
        let text = path
            .to_str()
            .ok_or("This path cannot be copied as UTF-8 text.")?;
        let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
        clipboard.set_text(text);
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        #[test]
        fn preference_is_private_and_only_remembers_an_existing_folder() {
            let home = std::env::temp_dir().join(format!(
                "softethos-folders-{}-{}",
                std::process::id(),
                std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
            ));
            fs::create_dir(&home).unwrap();
            let pref = home.join("config/last-folder");
            let docs = home.join("Documents");
            let local = home.join("Documents personnalisés");
            let pick = || folder(&pref, Some(local.clone()), home.clone()).unwrap();
            assert_eq!(pick(), home);
            fs::create_dir(&docs).unwrap();
            assert_eq!(pick(), docs);
            fs::create_dir(&local).unwrap();
            assert_eq!(pick(), local);
            let chosen = home.join(OsString::from_vec(b"Tax\xff 2026\n".to_vec()));
            fs::create_dir(&chosen).unwrap();
            save_folder(&pref, &chosen.join("first.bnotes"));
            assert_eq!(fs::read(&pref).unwrap(), chosen.as_os_str().as_bytes());
            assert_eq!(fs::metadata(&pref).unwrap().permissions().mode() & 0o077, 0);
            assert_eq!(pick(), chosen);
            fs::remove_dir(&chosen).unwrap();
            assert_eq!(pick(), local);
            fs::write(&pref, ".").unwrap();
            assert_eq!(pick(), local);
            save_folder(&pref, &docs.join("second.bnotes"));
            assert_eq!(pick(), docs);
            fs::remove_dir_all(home).unwrap();
        }

        #[test]
        fn reveal_is_a_single_local_file_uri() {
            let p = show_items(Path::new("/tmp/A #1%/Notes.bfiles"));
            assert_eq!(p.type_().as_str(), "(ass)");
            let (uris, startup) = p.get::<(Vec<String>, String)>().unwrap();
            assert_eq!(uris, ["file:///tmp/A%20%231%25/Notes.bfiles"]);
            assert!(startup.is_empty());
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub fn remember(_: &Path) {}
#[cfg(not(target_os = "linux"))]
pub fn initial_folder() -> Option<PathBuf> {
    None
}
#[cfg(not(target_os = "linux"))]
pub fn show_in_files(_: &Path) -> Result<(), String> {
    Err("Show in Files is available on Linux.".into())
}
#[cfg(not(target_os = "linux"))]
pub fn copy_file_path(_: &Path) -> Result<(), String> {
    Err("Copy File Path is available on Linux.".into())
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn shorten_only_full_home_components() {
    let home = Some(Path::new("/home/anne"));
    assert_eq!(
        short_path(Path::new("/home/anne/Long View.bnotes"), home),
        "~/Long View.bnotes"
    );
    assert_eq!(
        short_path(Path::new("/home/annette/Tax.bnotes"), home),
        "/home/annette/Tax.bnotes"
    );
}
