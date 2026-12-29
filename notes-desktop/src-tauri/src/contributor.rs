//! The local preference contains just the optional display name. A running
//! window keeps its own session even if a second window changes the default.
use notes_core::{Method, Session};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

struct Active {
    name: String,
    session: Session,
}

impl Active {
    fn new(name: &str) -> Result<Self, String> {
        let name = name.trim();
        let actor = if name.is_empty() { "Unknown" } else { name };
        Ok(Self {
            name: name.to_owned(),
            session: Session::new(Method::Desktop, actor)?,
        })
    }
}

pub struct Contributor {
    path: Option<PathBuf>,
    active: Mutex<Active>,
}

impl Contributor {
    pub fn open(config: Option<PathBuf>) -> Result<Arc<Self>, String> {
        let path = config
            .filter(|p| p.is_absolute())
            .map(|p| p.join("contributor"));
        // Missing, corrupt or inaccessible preferences never block a notebook.
        let active = match path.as_deref().and_then(read_name) {
            Some(active) => active,
            None => Active::new("")?,
        };
        Ok(Arc::new(Self {
            path,
            active: Mutex::new(active),
        }))
    }

    fn current(&self) -> Result<std::sync::MutexGuard<'_, Active>, String> {
        self.active
            .lock()
            .map_err(|_| "Please reopen the notebook.".into())
    }

    pub fn name(&self) -> Result<String, String> {
        Ok(self.current()?.name.clone())
    }

    pub fn session(&self) -> Result<Session, String> {
        Ok(self.current()?.session.clone())
    }

    fn set(&self, name: &str) -> Result<String, String> {
        let path = self
            .path
            .as_deref()
            .ok_or("The settings folder is unavailable.")?;
        let mut current = self.current()?;
        // Another window can change the default. An explicit Save restores it
        // even for an unchanged name, without splitting this window's session.
        let next = (current.name != name.trim())
            .then(|| Active::new(name))
            .transpose()?;
        let chosen = next.as_ref().unwrap_or(&current);
        save_name(path, &chosen.name, chosen.session.id())
            .map_err(|e| format!("Could not save the contributor name. {e}"))?;
        if let Some(next) = next {
            *current = next;
        }
        Ok(current.name.clone())
    }
}

#[tauri::command]
pub async fn set_contributor(
    name: String,
    contributor: tauri::State<'_, Arc<Contributor>>,
) -> Result<String, String> {
    let contributor = contributor.inner().clone();
    tauri::async_runtime::spawn_blocking(move || contributor.set(&name))
        .await
        .map_err(|e| format!("Could not save the contributor name. {e}"))?
}

fn read_name(path: &Path) -> Option<Active> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 512 {
        return None;
    }
    Active::new(&fs::read_to_string(path).ok()?).ok()
}

// Each window replaces the preference atomically. Never write through an
// existing link or leave a partially written name for another launch.
fn save_name(path: &Path, name: &str, id: &str) -> io::Result<()> {
    let mut dir = fs::DirBuilder::new();
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        dir.mode(0o700);
        options.mode(0o600);
    }
    dir.recursive(true).create(path.parent().unwrap())?;
    let temp = path.with_extension(format!("{id}.tmp"));
    let mut file = options.write(true).create_new(true).open(&temp)?;
    let written = file.write_all(name.as_bytes());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_only_the_name_and_rotates_sessions_on_change_or_restart() {
        let temp = std::env::temp_dir().join(format!(
            "contributor-{}-{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        let open = || Contributor::open(Some(temp.clone())).unwrap();
        let file = temp.join("contributor");
        let first = open();
        assert!(!temp.exists());
        let original = first.session().unwrap();
        assert_eq!(original.actor(), "Unknown");
        assert_eq!(first.set("  Anne  ").unwrap(), "Anne");
        assert_eq!(fs::read_to_string(&file).unwrap(), "Anne");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o077, 0);
        }
        let anne = first.session().unwrap();
        assert_ne!(original.id(), anne.id());
        assert_eq!(anne.actor(), "Anne");
        assert_eq!(first.set("Anne").unwrap(), "Anne");
        assert!(first.set("Bad\nName").is_err());
        assert!(first.set(&"x".repeat(129)).is_err());
        assert_eq!(first.session().unwrap().id(), anne.id());
        let second = open();
        assert_eq!(second.name().unwrap(), "Anne");
        assert_ne!(anne.id(), second.session().unwrap().id());
        second.set(" ").unwrap();
        assert_eq!(second.session().unwrap().actor(), "Unknown");
        assert!(open().name().unwrap().is_empty());
        first.set("Anne").unwrap();
        assert_eq!(open().name().unwrap(), "Anne");
        assert_eq!(first.session().unwrap().id(), anne.id());
        fs::write(&file, "bad\nname").unwrap();
        assert!(open().name().unwrap().is_empty());
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(first.set("David").is_err());
        assert_eq!(first.session().unwrap().id(), anne.id());
        fs::remove_dir_all(temp).unwrap();
    }
}
