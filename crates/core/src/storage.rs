//! JSON persistence in `~/Library/Application Support/Ferrocast`.

use crate::models::*;
use crate::ranking::Frecency;
use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};

/// `<file>.corrupt`, or `<file>.corrupt.2`, `.3` … when an earlier backup is already there: the
/// first copy of the user's data is the one most likely to be recoverable.
fn free_backup_name(p: &Path) -> PathBuf {
    let first = p.with_extension("json.corrupt");
    if !first.exists() {
        return first;
    }
    (2u32..).map(|n| p.with_extension(format!("json.corrupt.{n}"))).find(|c| !c.exists()).unwrap_or(first)
}

#[derive(Debug, Clone)]
pub struct Store {
    pub root: PathBuf,
}

impl Store {
    /// Default location (overridable with `FERROCAST_DATA_DIR`).
    pub fn default_location() -> Store {
        let root = std::env::var_os("FERROCAST_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("Ferrocast"));
        Store { root }
    }

    pub fn new(root: impl Into<PathBuf>) -> Store {
        Store { root: root.into() }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn images_dir(&self) -> PathBuf {
        self.root.join("clipboard-images")
    }

    pub fn scripts_dir(&self) -> PathBuf {
        self.root.join("scripts")
    }

    pub fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let p = self.path(name);
        match std::fs::read(&p) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                eprintln!("ferrocast: failed to parse {}: {e}; backing up", p.display());
                if let Err(e) = std::fs::rename(&p, free_backup_name(&p)) {
                    eprintln!("ferrocast: could not set {} aside: {e}", p.display());
                }
                // defaults are loaded instead of the user's data: sync must not read that as deletions
                crate::sync_io::mark_recovery_for_file(&self.root, name);
                T::default()
            }),
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    eprintln!("ferrocast: could not read {}: {e}", p.display());
                    crate::sync_io::mark_recovery_for_file(&self.root, name);
                }
                T::default()
            }
        }
    }

    /// Load a list whose items have an `id`. A file written before ids existed (items without one)
    /// gets its ids assigned and is saved right away, so the ids are the same on every launch:
    /// sync keys items by id and a new id per launch would look like a deletion plus an addition.
    pub fn load_with_ids<T: DeserializeOwned + Serialize>(&self, name: &str) -> Vec<T> {
        let list: Vec<T> = self.load(name);
        let missing = std::fs::read(self.path(name))
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<serde_json::Value>>(&b).ok())
            .is_some_and(|items| items.iter().any(|v| v.get("id").and_then(|i| i.as_str()).is_none_or(str::is_empty)));
        if missing {
            if let Err(e) = self.save(name, &list) {
                eprintln!("ferrocast: could not save ids to {name}: {e}");
            }
        }
        list
    }

    /// `load_with_ids` for snippets and quicklinks, then an item that is one of the built-in defaults
    /// (same content) but has another id, from a version that saved the defaults with random ids,
    /// takes the default's fixed id and the file is saved. Without it a Mac that starts fresh would
    /// add the defaults again on top of the renamed ones when syncing.
    fn load_default_ids<T: DeserializeOwned + Serialize + HasId>(
        &self,
        name: &str,
        defaults: Vec<T>,
        same: impl Fn(&T, &T) -> bool,
    ) -> Vec<T> {
        let mut list = self.load_with_ids::<T>(name);
        let mut changed = false;
        for d in &defaults {
            if list.iter().any(|x| x.id() == d.id()) {
                continue;
            }
            if let Some(x) = list.iter_mut().find(|x| same(x, d)) {
                x.set_id(d.id());
                changed = true;
            }
        }
        if changed {
            if let Err(e) = self.save(name, &list) {
                eprintln!("ferrocast: could not save ids to {name}: {e}");
            }
        }
        list
    }

    /// Atomic write (temp file + rename).
    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> anyhow::Result<()> {
        std::fs::create_dir_all(&self.root)?;
        write_durable(&self.path(name), &serde_json::to_vec_pretty(value)?)
    }

    pub fn load_all(&self) -> Data {
        let mut d = Data {
            settings: self.load("settings.json"),
            snippets: self.load_default_ids("snippets.json", default_snippets(), |s: &Snippet, d: &Snippet| {
                s.name == d.name && s.text == d.text && s.keyword == d.keyword
            }),
            quicklinks: self.load_default_ids("quicklinks.json", default_quicklinks(), |q: &Quicklink, d: &Quicklink| {
                q.name == d.name && q.link == d.link
            }),
            notes: self.load_with_ids("notes.json"),
            clipboard: self.load_with_ids("clipboard.json"),
            frecency: self.load::<Frecency>("frecency.json"),
        };
        if !self.path("quicklinks.json").exists() {
            d.quicklinks = default_quicklinks();
        }
        if !self.path("snippets.json").exists() {
            d.snippets = default_snippets();
        }
        d
    }
}

/// One path component reduced to `[A-Za-z0-9._-]`, never `.`/`..`/empty.
fn safe_component(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' }).collect();
    if safe.is_empty() || safe.chars().all(|c| c == '.') {
        "_".to_string()
    } else {
        safe
    }
}

/// Root folder for Ferrocast-owned widget extensions: `<data_root>/widgets`. The child name is a
/// fixed literal, so the path cannot escape the data root. Discovery and the widget installer
/// share this helper so they always agree on the location.
pub fn widgets_extensions_dir(data_root: &Path) -> PathBuf {
    data_root.join("widgets")
}

/// Folder for cached extension widget cards: `<data_root>/extensions/widget-cards`.
pub fn widget_cards_dir(data_root: &Path) -> PathBuf {
    data_root.join("extensions").join("widget-cards")
}

/// Confined path of the last complete card of one extension widget, keyed by safe manifest and
/// widget names. The name of each component is reduced to `[A-Za-z0-9._-]` so it cannot escape the
/// data root; the folder is separate from extension support/preferences files.
pub fn widget_card_path(data_root: &Path, extension: &str, widget: &str) -> PathBuf {
    widget_cards_dir(data_root).join(safe_component(extension)).join(format!("{}.json", safe_component(widget)))
}

/// Built-in items have fixed ids so every Mac (and every launch) means the same item.
fn with_id<T>(mut item: T, set: impl FnOnce(&mut T, String), id: &str) -> T {
    set(&mut item, id.to_string());
    item
}

/// Items with an `id` field.
pub trait HasId {
    fn id(&self) -> &str;
    fn set_id(&mut self, id: &str);
}

impl HasId for Snippet {
    fn id(&self) -> &str {
        &self.id
    }
    fn set_id(&mut self, id: &str) {
        self.id = id.to_string();
    }
}

impl HasId for Quicklink {
    fn id(&self) -> &str {
        &self.id
    }
    fn set_id(&mut self, id: &str) {
        self.id = id.to_string();
    }
}

pub fn default_quicklinks() -> Vec<Quicklink> {
    let q = |id: &str, name: &str, link: &str| with_id(Quicklink::new(name, link), |q, id| q.id = id, id);
    vec![
        q("default-quicklink-google", "Search Google", "https://www.google.com/search?q={argument name=\"query\"}"),
        q("default-quicklink-github", "Search GitHub", "https://github.com/search?q={argument name=\"query\"}"),
        q("default-quicklink-youtube", "Search YouTube", "https://www.youtube.com/results?search_query={argument name=\"query\"}"),
        q("default-quicklink-crates", "Search crates.io", "https://crates.io/search?q={argument name=\"crate\"}"),
        q("default-quicklink-docsrs", "Rust Docs", "https://docs.rs/{argument name=\"crate\"}"),
        q(
            "default-quicklink-translate",
            "Translate",
            "https://translate.google.com/?sl=auto&tl={argument name=\"to\" default=\"en\"}&text={argument name=\"text\"}",
        ),
    ]
}

pub fn default_snippets() -> Vec<Snippet> {
    let s = |id: &str, name: &str, text: &str, kw: &str| with_id(Snippet::new(name, text, kw), |s, id| s.id = id, id);
    vec![
        s("default-snippet-shrug", "Shrug", "¯\\_(ツ)_/¯", "!shrug"),
        s("default-snippet-today", "Today's date", "{date format=\"yyyy-MM-dd\"}", "!today"),
        s("default-snippet-console-log", "Console log", "console.log({cursor})", ";;log"),
    ]
}

/// Delete clipboard image files no longer referenced.
pub fn prune_images(dir: &Path, entries: &[ClipEntry]) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !entries.iter().any(|c| c.kind == ClipKind::Image && c.content == name) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Write `bytes` to `path` through a uniquely named temp file in the same folder: the bytes are
/// flushed to disk before the rename and the folder entry after it, so a crash leaves the old file
/// or the whole new one, and two writers never share a temp file.
pub fn write_durable(path: &std::path::Path, bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    let written = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let dir = std::env::temp_dir().join(format!("ferrocast-test-{}", uuid::Uuid::new_v4()));
        let store = Store::new(&dir);
        let d = store.load_all();
        assert!(!d.quicklinks.is_empty());
        let s = vec![Snippet::new("a", "b", "c")];
        store.save("snippets.json", &s).unwrap();
        let back: Vec<Snippet> = store.load("snippets.json");
        assert_eq!(back, s);
        std::fs::write(store.path("notes.json"), "{bad").unwrap();
        let notes: Vec<Note> = store.load("notes.json");
        assert!(notes.is_empty());
        assert!(store.path("notes.json.corrupt").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_second_corrupt_file_keeps_the_first_backup() {
        let dir = std::env::temp_dir().join(format!("ferrocast-store-{}", uuid::Uuid::new_v4()));
        let store = Store::new(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(store.path("notes.json"), "{first").unwrap();
        let _: Vec<Note> = store.load("notes.json");
        std::fs::write(store.path("notes.json"), "{second").unwrap();
        let _: Vec<Note> = store.load("notes.json");
        std::fs::write(store.path("notes.json"), "{third").unwrap();
        let _: Vec<Note> = store.load("notes.json");
        let mut backups: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("notes.json.corrupt"))
            .collect();
        backups.sort();
        assert_eq!(backups.len(), 3, "{backups:?}");
        assert_eq!(std::fs::read_to_string(store.path("notes.json.corrupt")).unwrap(), "{first");
        let mut bodies: Vec<String> = backups.iter().map(|n| std::fs::read_to_string(dir.join(n)).unwrap()).collect();
        bodies.sort();
        assert_eq!(bodies, ["{first", "{second", "{third"]);
        assert!(!store.path("notes.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn widgets_extensions_dir_is_a_fixed_child_of_the_data_root() {
        assert_eq!(widgets_extensions_dir(Path::new("/data")), PathBuf::from("/data/widgets"));
        assert_eq!(widgets_extensions_dir(Path::new("/data/")), PathBuf::from("/data/widgets"));
        assert_eq!(widgets_extensions_dir(Path::new("/")), PathBuf::from("/widgets"));
    }

    #[test]
    fn widget_cards_are_under_a_fixed_child_and_confined_per_widget() {
        assert_eq!(widget_cards_dir(Path::new("/data")), PathBuf::from("/data/extensions/widget-cards"));
        assert_eq!(
            widget_card_path(Path::new("/data"), "github-tools", "pull-requests"),
            PathBuf::from("/data/extensions/widget-cards/github-tools/pull-requests.json")
        );
        assert_eq!(
            widget_card_path(Path::new("/data"), "../../etc", "../x"),
            PathBuf::from("/data/extensions/widget-cards/.._.._etc/.._x.json")
        );
        assert_eq!(widget_card_path(Path::new("/data"), "..", ""), PathBuf::from("/data/extensions/widget-cards/_/_.json"));
    }

    #[test]
    fn a_file_that_cannot_be_loaded_marks_its_sync_domain_for_recovery() {
        let dir = std::env::temp_dir().join(format!("ferrocast-store-{}", uuid::Uuid::new_v4()));
        let store = Store::new(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let marker = |d: &str| dir.join("sync-state").join(format!("{d}.recover"));
        // a missing file is a fresh install: nothing to recover
        let _: Vec<Note> = store.load("notes.json");
        assert!(!marker("notes").exists());
        // unparsable
        std::fs::write(store.path("notes.json"), "{bad").unwrap();
        let _: Vec<Note> = store.load("notes.json");
        assert!(marker("notes").exists());
        // unreadable (a directory where the file should be): no .corrupt file, still marked
        std::fs::create_dir(store.path("snippets.json")).unwrap();
        let _: Vec<Snippet> = store.load("snippets.json");
        assert!(marker("snippets").exists());
        assert!(!store.path("snippets.json.corrupt").exists());
        // unparsable and the rename fails (a non-empty directory is in the way)
        std::fs::write(store.path("settings.json"), "{bad").unwrap();
        std::fs::create_dir_all(store.path("settings.json.corrupt")).unwrap();
        std::fs::write(store.path("settings.json.corrupt").join("x"), "x").unwrap();
        let _: crate::models::Settings = store.load("settings.json");
        assert!(marker("settings").exists());
        // files that never sync leave no marker
        std::fs::write(store.path("frecency.json"), "{bad").unwrap();
        let _: Frecency = store.load("frecency.json");
        assert!(!dir.join("sync-state").join("frecency.recover").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
