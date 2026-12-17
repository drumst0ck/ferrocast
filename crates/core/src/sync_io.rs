//! Sync between Macs: the file side of `sync` (iCloud Drive folder, device id, trackers, documents,
//! clipboard images) and the helpers that turn each persisted file into sync items.
//!
//! Nothing here runs unless the user turned sync on: callers never build a `SyncIo` while it is off.
//! Each Mac writes only `devices/<device-id>/<domain>.json` (and its own `clipboard-images/`), so no
//! file is ever written by two Macs and iCloud never needs to create conflict copies. The one
//! exception is Forget this Mac (`SyncIo::forget_device`), which removes another Mac's folder.

use crate::capture::CaptureSettings;
use crate::models::{ClipEntry, ClipKind, CommandConfig, Settings};
use crate::sync::{self, DeviceDoc, Tracker};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Every synced file, as the domain name used in the sync folder and in the tracker file names.
pub const DOMAINS: [&str; 7] = ["settings", "snippets", "quicklinks", "notes", "clipboard", "chats", "themes"];

/// The local data file that holds a domain.
pub fn domain_file(domain: &str) -> &'static str {
    match domain {
        "settings" => "settings.json",
        "snippets" => "snippets.json",
        "quicklinks" => "quicklinks.json",
        "notes" => "notes.json",
        "clipboard" => "clipboard.json",
        "chats" => "chats.json",
        "themes" => "themes.json",
        _ => "",
    }
}

/// Domain of a data file name (`None` for files that never sync).
pub fn domain_of_file(name: &str) -> Option<&'static str> {
    DOMAINS.iter().copied().find(|d| domain_file(d) == name)
}

/// Why the sync folder cannot be used.
#[derive(Debug, Clone, PartialEq)]
pub enum Unavailable {
    /// iCloud Drive is off or not signed in: its folder does not exist.
    ICloudMissing,
    /// The folder could not be created.
    Folder(String),
}

impl Unavailable {
    pub fn message(&self) -> String {
        match self {
            Unavailable::ICloudMissing => {
                crate::i18n::tr("iCloud Drive folder not found: turn on iCloud Drive in System Settings").into_owned()
            }
            Unavailable::Folder(e) => crate::i18n::trf("Cannot use the sync folder: {e}", &[("e", e)]),
        }
    }
}

/// The sync folder: `FERROCAST_SYNC_DIR` when set, else `Ferrocast` inside iCloud Drive. Created when
/// missing, except when iCloud Drive itself is missing (nothing is made up in that case).
pub fn resolve_dir() -> Result<PathBuf, Unavailable> {
    if let Some(p) = std::env::var_os("FERROCAST_SYNC_DIR") {
        let p = PathBuf::from(p);
        return std::fs::create_dir_all(&p).map(|_| p).map_err(|e| Unavailable::Folder(e.to_string()));
    }
    let home = dirs::home_dir().ok_or_else(|| Unavailable::Folder("no home folder".into()))?;
    resolve_icloud_under(&home)
}

/// `~/Library/Mobile Documents/com~apple~CloudDocs/Ferrocast` under `home`.
pub fn resolve_icloud_under(home: &Path) -> Result<PathBuf, Unavailable> {
    let drive = home.join("Library").join("Mobile Documents").join("com~apple~CloudDocs");
    if !drive.is_dir() {
        return Err(Unavailable::ICloudMissing);
    }
    let dir = drive.join("Ferrocast");
    std::fs::create_dir_all(&dir).map(|_| dir).map_err(|e| Unavailable::Folder(e.to_string()))
}

/// The hardware UUID of this Mac (`IOPlatformUUID`), `None` when `ioreg` cannot be read.
pub fn hardware_id() -> Option<String> {
    static ID: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        let text =
            run_with_timeout(std::process::Command::new("/usr/sbin/ioreg").args(["-rd1", "-c", "IOPlatformExpertDevice"]), TOOL_TIMEOUT)?;
        let line = text.lines().find(|l| l.contains("IOPlatformUUID"))?;
        line.split('"').nth(3).map(str::to_string).filter(|s| !s.is_empty())
    })
    .clone()
}

/// The name of this Mac in System Settings (`scutil --get ComputerName`), `None` when it cannot be read.
pub fn computer_name() -> Option<String> {
    static NAME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let out = run_with_timeout(std::process::Command::new("/usr/sbin/scutil").args(["--get", "ComputerName"]), TOOL_TIMEOUT)?;
        Some(out.trim().to_string()).filter(|n| !n.is_empty())
    })
    .clone()
}

/// Stable id of this Mac's data folder, bound to this Mac's hardware.
pub fn device_id(data_dir: &Path) -> String {
    device_id_with(data_dir, hardware_id().as_deref())
}

fn short_hash(s: &str) -> String {
    sync::hash(&Value::String(s.to_string())).chars().take(16).collect()
}

/// The id file holds the id and a hash of the hardware UUID it was made on. A data folder copied to
/// another Mac (Migration Assistant, a restored backup) carries another Mac's id: the hardware does
/// not match, so this Mac gets its own. A file without a hardware line (older version) or an
/// unreadable hardware UUID keeps the stored id. When the id file cannot be written, a fallback
/// derived from the hardware (or the folder path) is returned, so the id never changes between runs.
pub fn device_id_with(data_dir: &Path, hardware: Option<&str>) -> String {
    let p = data_dir.join("sync-device-id");
    let hw = hardware.map(short_hash);
    let valid = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let stored = std::fs::read_to_string(&p).ok().and_then(|t| {
        let mut lines = t.lines();
        let id = lines.next()?.trim().to_string();
        valid(&id).then(|| (id, lines.next().map(|l| l.trim().to_string()).filter(|l| !l.is_empty())))
    });
    let write = |id: &str| {
        let text = match &hw {
            Some(h) => format!("{id}\n{h}\n"),
            None => format!("{id}\n"),
        };
        write_atomic(&p, text.as_bytes())
    };
    if let Some((id, stored_hw)) = &stored {
        match (&hw, stored_hw) {
            (Some(h), Some(sh)) if h != sh => eprintln!("ferrocast: sync: data folder was made on another Mac; new device id"),
            (Some(_), None) => {
                let _ = write(id); // adopt: remember this Mac's hardware
                return id.clone();
            }
            _ => return id.clone(),
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    match write(&id) {
        Ok(()) => id,
        Err(e) => {
            let fallback = format!("fb-{}", hw.unwrap_or_else(|| short_hash(&data_dir.display().to_string())));
            eprintln!("ferrocast: sync: cannot save the device id ({e}); using {fallback}");
            fallback
        }
    }
}

fn tracker_path(data_dir: &Path, domain: &str) -> PathBuf {
    data_dir.join("sync-state").join(format!("{domain}.json"))
}

/// The tracker of a domain (kept in the local data dir, never in iCloud). Missing or unreadable = empty.
pub fn load_tracker(data_dir: &Path, domain: &str) -> Tracker {
    std::fs::read(tracker_path(data_dir, domain)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_tracker(data_dir: &Path, domain: &str, t: &Tracker) -> anyhow::Result<()> {
    write_atomic(&tracker_path(data_dir, domain), &serde_json::to_vec(t)?)
}

/// Temp file + rename in the same folder. The temp name is unique (two writers of one file never
/// share it) and the bytes are flushed to disk before the rename, so a crash leaves the old file or
/// the whole new one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    crate::storage::write_durable(path, bytes)
}

/// Copy `src` to `dst` through a temp file in the same folder and rename it into place, so `dst` is
/// never seen half written (an interrupted copy or a file iCloud is still writing).
fn copy_atomic(src: &Path, dst: &Path) -> std::io::Result<()> {
    let name = dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = dst.with_file_name(format!(".{name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    let done = std::fs::copy(src, &tmp).and_then(|_| std::fs::rename(&tmp, dst));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Where and as whom this Mac reads and writes.
#[derive(Debug, Clone)]
pub struct SyncIo {
    pub dir: PathBuf,
    pub device: String,
    /// Local `clipboard-images/`.
    pub images_dir: PathBuf,
    /// Cleared when the user turns sync off: a run in progress writes nothing more.
    pub enabled: Arc<AtomicBool>,
    /// Asks iCloud to download an evicted file (`brctl download`).
    pub download: fn(&Path),
    /// Local `attachments/` of the notes (None: attachments are not synced).
    pub attachments_dir: Option<PathBuf>,
    /// Tells whether iCloud keeps a file only in the cloud (reading it would block until it is
    /// downloaded). Replaced in tests.
    pub dataless: fn(&Path) -> bool,
    /// Name of this Mac, written into its documents so other Macs can name it in a conflict copy.
    pub name: Option<String>,
    /// Peer documents read from disk by this value (not served from the cache).
    pub doc_reads: Arc<std::sync::atomic::AtomicUsize>,
}

/// How long `ioreg` and `brctl` may run before they are killed.
const TOOL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Run a tool and return its stdout; `None` when it could not start or was still running after
/// `limit` (then it is killed), so a hung tool can never stop sync.
pub fn run_with_timeout(cmd: &mut std::process::Command, limit: std::time::Duration) -> Option<String> {
    use std::io::Read;
    let mut child =
        cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    let deadline = std::time::Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    rx.recv_timeout(std::time::Duration::from_secs(1)).ok().map(|b| String::from_utf8_lossy(&b).to_string())
}

/// Ask iCloud Drive to download a file that is only a placeholder here.
pub fn brctl_download(path: &Path) {
    let _ = run_with_timeout(std::process::Command::new("/usr/bin/brctl").arg("download").arg(path), TOOL_TIMEOUT);
}

/// `dir/name` has not been downloaded when iCloud left `dir/.name.icloud` in its place.
fn is_placeholder(path: &Path) -> bool {
    match (path.parent(), path.file_name()) {
        (Some(dir), Some(name)) => !path.exists() && dir.join(format!(".{}.icloud", name.to_string_lossy())).exists(),
        _ => false,
    }
}

/// macOS marks a file whose content is only in iCloud with the `SF_DATALESS` flag: reading it makes
/// the kernel wait for the download, for as long as that takes.
#[cfg(target_os = "macos")]
fn is_dataless(path: &Path) -> bool {
    use std::os::macos::fs::MetadataExt;
    const SF_DATALESS: u32 = 0x4000_0000;
    std::fs::metadata(path).is_ok_and(|m| m.st_flags() & SF_DATALESS != 0)
}

#[cfg(not(target_os = "macos"))]
fn is_dataless(_path: &Path) -> bool {
    false
}

/// What identifies one version of a file on disk: modification time, size, inode and change time
/// (the change time and inode move on a same-size rewrite that restores the modification time).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    mtime: std::time::SystemTime,
    len: u64,
    ino: u64,
    ctime: (i64, i64),
}

impl FileStamp {
    fn of(path: &Path) -> Option<FileStamp> {
        let m = std::fs::metadata(path).ok()?;
        #[cfg(unix)]
        let (ino, ctime) = {
            use std::os::unix::fs::MetadataExt;
            (m.ino(), (m.ctime(), m.ctime_nsec()))
        };
        #[cfg(not(unix))]
        let (ino, ctime) = (0, (0, 0));
        Some(FileStamp { mtime: m.modified().ok()?, len: m.len(), ino, ctime })
    }
}

/// Parsed peer documents by path, valid while the file's modification time and size are the same:
/// every run would otherwise read and parse every other Mac's documents again (the clipboard one
/// can be large), although they change rarely.
type DocCache = std::sync::Mutex<std::collections::HashMap<PathBuf, (FileStamp, DeviceDoc)>>;

fn doc_cache() -> &'static DocCache {
    static C: std::sync::OnceLock<DocCache> = std::sync::OnceLock::new();
    C.get_or_init(Default::default)
}

/// Parse a device document; the old settings document (all settings as the one item `settings`)
/// is read as one record per field.
fn parse_doc(domain: &str, bytes: &[u8]) -> serde_json::Result<DeviceDoc> {
    let mut doc: DeviceDoc = serde_json::from_slice(bytes)?;
    if domain == "settings" {
        expand_legacy_settings(&mut doc);
    }
    Ok(doc)
}

/// Replace the single `settings` item of an old document by one record per field, each with the old
/// record's time, pristine and adopted flags. An old deletion of the whole item is dropped.
pub fn expand_legacy_settings(doc: &mut DeviceDoc) {
    let Some(rec) = doc.items.remove(SETTINGS_ID) else { return };
    let Some(value) = rec.value.filter(|_| !rec.deleted) else { return };
    for (id, v) in flatten_settings(&value) {
        doc.items.entry(id).or_insert(sync::Record {
            modified: rec.modified,
            deleted: false,
            value: Some(v),
            pristine: rec.pristine,
            adopted: rec.adopted,
        });
    }
}

/// A Mac that has published sync data (see `SyncIo::devices`).
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// Folder name under `devices/`.
    pub id: String,
    /// The name the Mac published, if any.
    pub name: Option<String>,
    /// Unix ms of its newest document's run time (an older build: the file's time).
    pub last_seen: Option<i64>,
    /// This Mac.
    pub current: bool,
}

/// What reading the other Macs' documents found.
pub struct ReadDocs {
    pub docs: Vec<DeviceDoc>,
    /// Documents that could not be parsed.
    pub corrupt: Vec<String>,
    /// Documents still being downloaded from iCloud.
    pub downloading: usize,
}

impl SyncIo {
    pub fn new(dir: PathBuf, device: String, images_dir: PathBuf) -> SyncIo {
        SyncIo {
            dir,
            device,
            images_dir,
            enabled: Arc::new(AtomicBool::new(true)),
            download: brctl_download,
            attachments_dir: None,
            dataless: is_dataless,
            name: None,
            doc_reads: Arc::default(),
        }
    }

    /// Publish this Mac's name with its documents.
    pub fn with_name(mut self, name: Option<String>) -> SyncIo {
        self.name = name.filter(|n| !n.trim().is_empty());
        self
    }

    /// Number of peer documents read from disk so far through this value.
    pub fn doc_reads(&self) -> usize {
        self.doc_reads.load(Ordering::Relaxed)
    }

    /// `path` is only in the cloud: ask iCloud for it and report true, so the caller skips it
    /// instead of blocking on a read.
    fn needs_download(&self, path: &Path) -> bool {
        if (self.dataless)(path) {
            (self.download)(path);
            true
        } else {
            false
        }
    }

    /// Also sync the images of notes, kept locally in `dir`.
    pub fn with_attachments(mut self, dir: PathBuf) -> SyncIo {
        self.attachments_dir = Some(dir);
        self
    }

    fn on(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    fn device_dir(&self, device: &str) -> PathBuf {
        self.dir.join("devices").join(device)
    }

    fn own_images(&self) -> PathBuf {
        self.device_dir(&self.device).join("clipboard-images")
    }

    /// Number of other Macs that have a folder here.
    pub fn peers(&self) -> usize {
        std::fs::read_dir(self.dir.join("devices"))
            .map(|rd| rd.flatten().filter(|e| e.path().is_dir() && e.file_name().to_string_lossy() != self.device).count())
            .unwrap_or(0)
    }

    /// Folders of the other Macs under `devices/`: every Mac that has published and was not
    /// forgotten, whatever its documents look like.
    pub fn device_folders(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.dir.join("devices"))
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().is_dir())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| !n.starts_with('.') && !n.eq_ignore_ascii_case(&self.device))
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    /// Documents of the other Macs for a domain; unreadable or corrupt ones are skipped and named in
    /// the second value.
    pub fn read_docs(&self, domain: &str) -> ReadDocs {
        let mut docs = Vec::new();
        let mut bad = Vec::new();
        let mut downloading = 0;
        let Ok(rd) = std::fs::read_dir(self.dir.join("devices")) else { return ReadDocs { docs, corrupt: bad, downloading } };
        let mut names: Vec<_> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort();
        for dev in names {
            if dev == self.device {
                continue;
            }
            let p = self.device_dir(&dev).join(format!("{domain}.json"));
            let stamp = FileStamp::of(&p);
            if let Some(st) = stamp {
                let hit = doc_cache().lock().ok().and_then(|c| c.get(&p).filter(|(cs, _)| *cs == st).map(|(_, d)| d.clone()));
                if let Some(mut doc) = hit {
                    doc.device = dev;
                    docs.push(doc);
                    continue;
                }
                if self.needs_download(&p) {
                    downloading += 1;
                    continue;
                }
            }
            self.doc_reads.fetch_add(1, Ordering::Relaxed);
            let bytes = match std::fs::read(&p) {
                Ok(b) => b,
                Err(e) => {
                    if is_placeholder(&p) {
                        (self.download)(&p);
                        downloading += 1;
                    } else if e.kind() != std::io::ErrorKind::NotFound {
                        // present but unreadable (permissions, I/O): that Mac may have data we cannot see
                        eprintln!("ferrocast: sync: cannot read {}: {e}", p.display());
                        bad.push(p.display().to_string());
                    }
                    continue;
                }
            };
            match parse_doc(domain, &bytes) {
                Ok(mut doc) => {
                    if let (Some(st), Ok(mut c)) = (stamp, doc_cache().lock()) {
                        c.insert(p.clone(), (st, doc.clone()));
                    }
                    doc.device = dev; // the folder name is the authority
                    docs.push(doc);
                }
                Err(e) => {
                    eprintln!("ferrocast: sync: ignoring {}: {e}", p.display());
                    bad.push(p.display().to_string());
                }
            }
        }
        ReadDocs { docs, corrupt: bad, downloading }
    }

    /// Newest modification time (unix ms) of the documents in a Mac's folder (stands in for the run
    /// time of an older build).
    fn newest_file_time(&self, device: &str) -> Option<i64> {
        let rd = std::fs::read_dir(self.device_dir(device)).ok()?;
        rd.flatten()
            // a document that is only a placeholder right now is still activity of that Mac
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.ends_with(".json") || n.ends_with(".json.icloud")
            })
            .filter_map(|e| e.metadata().ok()?.modified().ok())
            .filter_map(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .max()
    }

    /// The Macs that have published sync data (this one included), most recently seen first after
    /// this Mac. Reads only a few header fields of each document.
    pub fn devices(&self) -> Vec<Device> {
        #[derive(serde::Deserialize)]
        struct Meta {
            name: Option<String>,
            run_at: Option<i64>,
        }
        let Ok(rd) = std::fs::read_dir(self.dir.join("devices")) else { return vec![] };
        let mut out = Vec::new();
        for e in rd.flatten().filter(|e| e.path().is_dir()) {
            let id = e.file_name().to_string_lossy().to_string();
            let (mut name, mut run_at) = (None, None);
            for domain in DOMAINS {
                let p = self.device_dir(&id).join(format!("{domain}.json"));
                if !p.is_file() || (self.dataless)(&p) {
                    continue;
                }
                if let Some(m) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Meta>(&b).ok()) {
                    name = name.or(m.name.filter(|n| !n.trim().is_empty()));
                    run_at = run_at.max(m.run_at);
                }
            }
            let last_seen = run_at.or_else(|| self.newest_file_time(&id));
            out.push(Device { current: id == self.device, id, name, last_seen });
        }
        out.sort_by(|a, b| b.current.cmp(&a.current).then(b.last_seen.cmp(&a.last_seen)).then(a.id.cmp(&b.id)));
        out
    }

    /// Remove another Mac's folder (its documents and images) from the sync folder. Never this Mac's
    /// own folder, never anything but a real folder directly under `devices/`. A Mac that is still
    /// running comes back by publishing again.
    pub fn forget_device(&self, id: &str) -> anyhow::Result<()> {
        anyhow::ensure!(self.on(), "sync turned off");
        anyhow::ensure!(safe_name(id) && id != "." && !id.starts_with('.'), "not a Mac folder: {id}");
        anyhow::ensure!(!id.eq_ignore_ascii_case(&self.device), "this Mac cannot be forgotten"); // APFS ignores case
        let p = self.device_dir(id);
        anyhow::ensure!(std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()), "no such Mac: {id}");
        // Say so in this Mac's documents first: the forgotten Mac, if it is still running, finds its
        // name there with the last document of it this Mac saw, and starts over as a newcomer
        // instead of publishing its old copies again. (A failure to write does not stop the removal.)
        #[derive(serde::Deserialize)]
        struct Stamp {
            written_at: Option<i64>,
        }
        for domain in DOMAINS.iter().filter(|d| **d != "clipboard") {
            let theirs = p.join(format!("{domain}.json"));
            let last = (!(self.dataless)(&theirs))
                .then(|| std::fs::read(&theirs).ok())
                .flatten()
                .and_then(|b| serde_json::from_slice::<Stamp>(&b).ok())
                .and_then(|s| s.written_at);
            if let (Some(w), Some(mut own)) = (last, self.read_own_doc(domain)) {
                own.forgotten.insert(id.to_string(), w);
                if let Err(e) = self.write_doc(domain, &own) {
                    eprintln!("ferrocast: sync: cannot record that {id} was forgotten in {domain}: {e:#}");
                }
            }
        }
        std::fs::remove_dir_all(&p)?;
        Ok(())
    }

    /// This Mac's own published document of a domain, if it exists and can be read.
    pub fn read_own_doc(&self, domain: &str) -> Option<DeviceDoc> {
        let p = self.device_dir(&self.device).join(format!("{domain}.json"));
        if self.needs_download(&p) {
            return None;
        }
        let bytes = std::fs::read(p).ok()?;
        parse_doc(domain, &bytes).ok()
    }

    /// Write this Mac's document; an identical one is left alone (no needless iCloud uploads).
    /// `run_at`: `None` keeps the one already in the file; a time replaces it only when the one in
    /// the file is older than [`RUN_AT_REFRESH_MS`].
    /// `written_at` keeps the file's value while nothing else changed, and otherwise is at least one
    /// more than the file's, so it never goes back and equal values mean equal content. Returns the
    /// `written_at` the file has afterwards (`None` for a document that carries none).
    pub fn write_doc(&self, domain: &str, doc: &DeviceDoc) -> anyhow::Result<Option<i64>> {
        anyhow::ensure!(self.on(), "sync turned off");
        let p = self.device_dir(&self.device).join(format!("{domain}.json"));
        // a file that is only in the cloud is replaced without reading it (reading would wait for it)
        let old = if (self.dataless)(&p) { None } else { std::fs::read(&p).ok() };
        #[derive(serde::Deserialize)]
        struct Stamp {
            run_at: Option<i64>,
        }
        let old_stamp = old.as_deref().and_then(|b| serde_json::from_slice::<Stamp>(b).ok());
        let old_run = old_stamp.as_ref().and_then(|s| s.run_at);
        let run_at = match (doc.run_at, old_run) {
            (Some(new), Some(o)) if new.saturating_sub(o) < RUN_AT_REFRESH_MS && new >= o => Some(o),
            (Some(new), _) => Some(new),
            (None, o) => o,
        };
        let mut out = doc.clone();
        out.run_at = run_at;
        if self.name.is_some() && out.name != self.name {
            out.name = self.name.clone();
        }
        let old_doc = old.as_deref().and_then(|b| serde_json::from_slice::<DeviceDoc>(b).ok());
        if let (Some(new), Some(o)) = (out.written_at, old_doc.as_ref().and_then(|d| d.written_at)) {
            let same = old_doc.as_ref().is_some_and(|d| {
                d.items == out.items
                    && d.acks == out.acks
                    && d.collected == out.collected
                    && d.first_sync_at == out.first_sync_at
                    && d.name == out.name
            });
            out.written_at = Some(if same { o } else { new.max(o.saturating_add(1)) });
        }
        // compact: the documents are read by machines, and the clipboard one is large
        let bytes = serde_json::to_vec(&out)?;
        if old.is_some_and(|o| o == bytes) {
            return Ok(out.written_at);
        }
        write_atomic(&p, &bytes)?;
        Ok(out.written_at)
    }
}

/// A document's `run_at` is refreshed at most this often, so an idle Mac does not rewrite its
/// documents (and re-upload them) on every run.
const RUN_AT_REFRESH_MS: i64 = 6 * 3600 * 1000;

/// The clipboard keeps its deletions for 400 days, longer than the longest retention (a year);
/// everything else keeps them for ever (see `sync::publish_ttl`).
const CLIPBOARD_HORIZON_MS: i64 = 400 * 24 * 3600 * 1000;

fn tombstone_ttl(domain: &str) -> Option<i64> {
    (domain == "clipboard").then_some(CLIPBOARD_HORIZON_MS)
}

/// What one sync of one domain produced.
#[derive(Debug, Clone)]
pub struct Outcome {
    /// The merged items when they differ from the snapshot; `None` = nothing to apply.
    pub merged: Option<Vec<(String, Value)>>,
    /// Tracker after publishing the snapshot: persist it when `merged` is not applied.
    pub tracker_published: Tracker,
    /// Tracker that already knows the merged items: persist it once `merged` is applied
    /// (equal to `tracker_published` when there is nothing to apply).
    pub tracker_merged: Tracker,
    pub peers: usize,
    /// Documents that could not be read.
    pub corrupt: Vec<String>,
    /// Files (documents or images) still being downloaded from iCloud.
    pub downloading: usize,
    /// This Mac's document holding the merged state. It is not written by `sync_domain` when there is
    /// something to apply: the caller writes it (`SyncIo::write_doc`) only once the merge was applied
    /// to the local data. Until then the own document keeps the published snapshot, so a tracker
    /// rebuilt from it cannot turn an older local value into a new edit. `None` for the clipboard
    /// (its document keeps to what was copied here) and when nothing is to be applied.
    pub applied_doc: Option<DeviceDoc>,
    /// The run started over from this Mac's data as if it had never synced (see [`needs_recovery`]).
    pub recovered: bool,
    /// Note images copied from other Macs into the local `attachments/` in this run.
    pub attachments_added: usize,
    /// Notes edited on two Macs since their shared version: the text that lost was kept as a
    /// conflict copy note in `merged` (only the notes domain reports any).
    pub conflicts: usize,
}

/// Publish the snapshot of local items, read the other Macs' documents and merge. Writes only this
/// Mac's document and images in the sync folder. Pure with respect to local data files: the caller
/// applies `merged` and persists a tracker.
pub fn sync_domain(io: &SyncIo, domain: &str, snapshot: &[(String, Value)], tracker: &Tracker, now: i64) -> anyhow::Result<Outcome> {
    sync_domain_recovering(io, domain, snapshot, tracker, now, false)
}

fn recovery_marker(data_dir: &Path, domain: &str) -> PathBuf {
    data_dir.join("sync-state").join(format!("{domain}.recover"))
}

/// Record that this Mac's data file of `domain` could not be loaded (unreadable or unparsable, set
/// aside as `<file>.corrupt` when possible). What is loaded instead is not what this Mac had synced,
/// so comparing it with the tracker would publish every missing item as a deletion on all Macs: the
/// next sync of the domain starts over instead (see [`sync_domain_recovering`]). An explicit marker,
/// not file times, so copying a data folder (with an old `.corrupt` file in it) triggers nothing.
pub fn mark_recovery(data_dir: &Path, domain: &str) {
    let p = recovery_marker(data_dir, domain);
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // flushed to disk before the data file is saved, so a crash cannot leave the data without it
    if let Err(e) = crate::storage::write_durable(&p, b"") {
        eprintln!("ferrocast: could not write {}: {e}", p.display());
    }
}

/// True for `.<name>.<32 hex digits>.tmp`, the name `write_durable` and `copy_atomic` give a temp file.
fn is_own_temp_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix('.').and_then(|n| n.strip_suffix(".tmp")) else { return false };
    match rest.rsplit_once('.') {
        Some((base, id)) => !base.is_empty() && id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        None => false,
    }
}

/// Remove the temp files an interrupted `write_durable`/`copy_atomic` left in `dirs` (not their
/// subfolders): only files with that temp naming pattern that were last written more than
/// `older_than` ago, so a write in progress is never touched.
pub fn cleanup_stale_temp_files(dirs: &[&Path], older_than: std::time::Duration) {
    let now = std::time::SystemTime::now();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            if !is_own_temp_name(&e.file_name().to_string_lossy()) {
                continue;
            }
            let old = e
                .metadata()
                .ok()
                .filter(|m| m.is_file())
                .and_then(|m| m.modified().ok())
                .is_some_and(|t| now.duration_since(t).is_ok_and(|age| age > older_than));
            if old {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// How old a leftover temp file must be before a run removes it.
pub const STALE_TEMP_AGE: std::time::Duration = std::time::Duration::from_secs(600);

impl SyncIo {
    /// Remove stale temp files of this build in the local data folder and in this Mac's folder of
    /// the sync folder (the other Macs clean up their own).
    pub fn cleanup_temp_files(&self, data_dir: &Path) {
        let own = self.device_dir(&self.device);
        let mut dirs: Vec<PathBuf> =
            vec![data_dir.to_path_buf(), data_dir.join("sync-state"), own.clone(), own.join("clipboard-images"), own.join("attachments")];
        dirs.push(self.images_dir.clone());
        if let Some(a) = &self.attachments_dir {
            dirs.push(a.clone());
        }
        let refs: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
        cleanup_stale_temp_files(&refs, STALE_TEMP_AGE);
    }
}

/// [`mark_recovery`] for a data file name (`None` of the files that never sync does nothing).
pub fn mark_recovery_for_file(data_dir: &Path, file: &str) {
    if let Some(domain) = domain_of_file(file) {
        mark_recovery(data_dir, domain);
    }
}

/// True while the marker of [`mark_recovery`] exists.
pub fn needs_recovery(data_dir: &Path, domain: &str) -> bool {
    recovery_marker(data_dir, domain).exists()
}

/// Remove the marker once the recovered state is saved (or there was nothing to apply).
pub fn clear_recovery(data_dir: &Path, domain: &str) {
    let _ = std::fs::remove_file(recovery_marker(data_dir, domain));
}

/// A setting this Mac changed because another Mac's data said so (not an edit): record the new
/// value as the one already synced, keeping its time, so the next run does not stamp it as a local
/// edit that could beat a newer value from another Mac. Does nothing when the field was never synced.
pub fn adopt_setting(data_dir: &Path, key: &str, settings: &Settings) {
    let mut tracker = load_tracker(data_dir, "settings");
    let Some(value) = settings_items(settings).into_iter().find(|(k, _)| k == key).map(|(_, v)| v) else { return };
    if let Some(t) = tracker.items.get_mut(key) {
        t.hash = sync::hash(&value);
        let _ = save_tracker(data_dir, "settings", &tracker);
    }
}

/// [`sync_domain`]; with `recover` the run ignores the tracker and this Mac's own document and
/// treats the local data as a first sync: nothing is published as a deletion, what the other Macs
/// have is adopted, and the saved tracker is newer than the `.corrupt` file afterwards.
pub fn sync_domain_recovering(
    io: &SyncIo,
    domain: &str,
    snapshot: &[(String, Value)],
    tracker: &Tracker,
    now: i64,
    recover: bool,
) -> anyhow::Result<Outcome> {
    anyhow::ensure!(io.on(), "sync turned off");
    // This Mac's own document is only in iCloud: ask for it and do nothing else. Rebuilding the
    // tracker or recovering without it would take what is local for everything this Mac published.
    let own_path = io.device_dir(&io.device).join(format!("{domain}.json"));
    if io.needs_download(&own_path) {
        return Ok(Outcome {
            merged: None,
            tracker_published: tracker.clone(),
            tracker_merged: tracker.clone(),
            peers: io.peers(),
            corrupt: vec![],
            downloading: 1,
            applied_doc: None,
            recovered: false,
            attachments_added: 0,
            conflicts: 0,
        });
    }
    let fresh = Tracker::default();
    let original = tracker;
    let tracker = if recover { &fresh } else { tracker };
    let clipboard = domain == "clipboard";
    // Acknowledgement-based clean-up of deletions (not for the clipboard, which ages its own).
    let acking = !clipboard;
    let own_prev = if acking { io.read_own_doc(domain) } else { None };
    let folders = if acking { io.device_folders() } else { vec![] };
    // The other Macs' documents are read before this Mac publishes: what they carry decides what this
    // Mac's clipboard document leaves out, and how far they have all read decides which tombstones
    // can go.
    let pre = io.read_docs(domain);
    // What has been cleaned up anywhere, as far as this Mac can tell: its own memory, its own
    // document and every other Mac's document. A Mac that starts over (a new one, a lost tracker, a
    // restored backup, a forgotten Mac that comes back) learns what was cleaned up from this.
    let remembered = if acking { sync::collected_union(&original.collected, own_prev.as_ref(), &pre.docs) } else { Default::default() };
    // This Mac starts over when its own document in the folder is newer than what its tracker has
    // seen (a restore of older local data, or a lost tracker) or another Mac says it was forgotten
    // after the tracker's last document. Its old acknowledgements are not trusted then.
    let last = original.last_written;
    let restarted = acking
        && !recover
        && (own_prev.as_ref().and_then(|d| d.written_at).is_some_and(|w| last.is_none_or(|l| w > l))
            || pre.docs.iter().filter_map(|d| d.forgotten.get(&io.device)).any(|f| last.is_none_or(|l| *f >= l)));
    // First-sync rule (see `sync::restamp_baseline`):
    //  1. On this Mac's first sync of a domain (also after a missing or corrupt tracker) its items,
    //     and deletions of built-in defaults it lacks, are published at modified 0, whether or not
    //     iCloud has listed the other Macs' folders yet. Any real time beats 0.
    //  2. On every later run, after merging, records still at 0 (they are the winner or nobody else
    //     has them) are moved once to the time of this Mac's first sync and published.
    //  3. A tie at 0 (two Macs that first-sync before either has run twice) goes to the greater
    //     device id on both Macs, so they still converge.
    // Net effect: the Mac that synced first keeps its data, a Mac that joins later adopts it, items
    // only the newcomer has are added, and genuine edits made afterwards win by their time.
    // A lost or corrupt tracker (and the tracker of the old one-item settings) is rebuilt from this
    // Mac's own document, so edits and deletions made since the last sync are not forgotten.
    let rebuilt;
    let tracker = if !recover && (!tracker.seeded || (domain == "settings" && tracker.items.contains_key(SETTINGS_ID))) {
        match io.read_own_doc(domain) {
            Some(own) => {
                let mut r = sync::tracker_from_own_doc(&own);
                if clipboard {
                    track_unlisted(&mut r, snapshot, &pre.docs);
                }
                rebuilt = r;
                &rebuilt
            }
            None if tracker.seeded => {
                let mut r = Tracker::default();
                if clipboard {
                    track_unlisted(&mut r, snapshot, &pre.docs);
                }
                rebuilt = r;
                &rebuilt
            }
            None => tracker,
        }
    } else {
        tracker
    };
    // What was cleaned up anywhere is remembered here even when the tracker was rebuilt or the run
    // starts over; the acknowledgements published are the tracker's (saved with the data), never the
    // ones of the document in the folder, which a restore of older data leaves ahead of the data.
    let mut work = tracker.clone();
    for (k, v) in &remembered {
        let c = work.collected.entry(k.clone()).or_insert(*v);
        *c = (*c).max(*v);
    }
    work.last_written = work.last_written.max(last);
    if restarted {
        work.acks.clear();
    }
    work.acks.retain(|k, _| folders.contains(k));
    // An item this Mac holds whose deletion was cleaned up anywhere is a stale copy: it is removed
    // here and never published. Edits made after the deletion carry a later stamp and stay. A Mac
    // that has no history of the item (a newcomer, a lost tracker) cannot tell, so it takes the
    // item as the copy it is.
    let blind = !original.seeded || restarted;
    let covered: Vec<String> = snapshot
        .iter()
        .filter(|(id, v)| {
            work.collected.get(id).is_some_and(|c| match work.items.get(id) {
                Some(t) if !t.deleted && t.hash == sync::hash(v) => t.modified <= *c,
                Some(_) => false,
                // no history of it: a stale copy, unless the own document already carries it live
                // above the collected stamp (a run that published it and crashed before the save)
                None => blind && !own_prev.as_ref().and_then(|d| d.items.get(id)).is_some_and(|r| !r.deleted && r.modified > *c),
            })
        })
        .map(|(id, _)| id.clone())
        .collect();
    let snap_owned: Vec<(String, Value)>;
    let snap: &[(String, Value)] = if covered.is_empty() {
        snapshot
    } else {
        snap_owned = snapshot.iter().filter(|(id, _)| !covered.contains(id)).cloned().collect();
        for id in &covered {
            work.items.remove(id);
        }
        &snap_owned
    };
    let tracker = &work;
    // This Mac's clock for the document: never at or below the one it last wrote (the file, the
    // tracker), nor at or below a value a peer acknowledged or the forgotten list names, so a lost
    // or restored own document and a clock set back cannot make old acknowledgements count.
    let floor = [
        own_prev.as_ref().and_then(|d| d.written_at),
        tracker.last_written,
        pre.docs.iter().filter_map(|d| d.acks.get(&io.device).copied()).max(),
        pre.docs.iter().filter_map(|d| d.forgotten.get(&io.device).copied()).max(),
    ]
    .into_iter()
    .flatten()
    .max();
    let written_at = acking.then(|| now.max(floor.unwrap_or(i64::MIN).saturating_add(1)));
    let mut acks: std::collections::BTreeMap<String, i64> = tracker.acks.clone();
    // Macs this one forgot, and what the others forgot (until that Mac publishes again)
    let forgotten: std::collections::BTreeMap<String, i64> = if acking {
        let mut f = own_prev.as_ref().map(|d| d.forgotten.clone()).unwrap_or_default();
        for d in &pre.docs {
            for (k, v) in &d.forgotten {
                let e = f.entry(k.clone()).or_insert(*v);
                *e = (*e).max(*v);
            }
        }
        f.retain(|k, v| *k != io.device && !pre.docs.iter().any(|d| &d.device == k && d.written_at.is_some_and(|w| w > *v)));
        f
    } else {
        Default::default()
    };
    let first = !tracker.seeded;
    let mut opts = sync::PublishOpts {
        first_stamp: 0,
        ttl: tombstone_ttl(domain),
        baseline_deleted: if first { default_ids(domain) } else { vec![] },
        relay_tombstones: !clipboard,
        max_tombstones: clipboard.then_some(MAX_CLIPBOARD_TOMBSTONES),
        pristine: pristine_check(domain),
        carried: clipboard.then(|| sync::carried_elsewhere(&io.device, &pre.docs)),
        written_at,
        acks: acks.clone(),
        collect_upto: None,
        keep: default_ids(domain).into_iter().collect(),
        forgotten,
    };
    // What the other Macs' documents say about this Mac's, read before this run publishes: the
    // newest of this Mac's documents each has merged, and the oldest of those over every Mac that
    // has not been forgotten (a Mac without a clean document, or whose document has no
    // acknowledgement for this Mac, blocks: `None`).
    let ack_floor: Option<i64> = (acking && !recover && !folders.is_empty())
        .then(|| {
            folders
                .iter()
                .map(|f| pre.docs.iter().find(|d| &d.device == f).and_then(|d| d.acks.get(&io.device).copied()))
                .try_fold(i64::MAX, |m, a| a.map(|a| m.min(a)))
        })
        .flatten();
    let heard: std::collections::BTreeMap<String, i64> =
        pre.docs.iter().filter(|d| folders.contains(&d.device)).filter_map(|d| Some((d.device.clone(), d.written_at?))).collect();
    // A recovering run reads this Mac's own document before anything is written: it is the intact
    // copy of what this Mac had published (items only it had, edits not pulled yet), and it takes
    // part in the merge like another Mac's document. It is not overwritten with the loaded data;
    // the merged document is written once the merge is applied (`Outcome::applied_doc`).
    let own_copy = if recover { io.read_own_doc(domain) } else { None };
    let (doc, mut t1) = sync::publish_opts(&io.device, snap, tracker, now, &opts);
    if clipboard {
        // only the images of the entries this Mac publishes travel in its folder
        let published: Vec<(String, Value)> = doc.items.iter().filter_map(|(id, r)| Some((id.clone(), r.value.clone()?))).collect();
        export_images(io, &published);
    }
    if !recover {
        let on_disk = io.write_doc(domain, &doc)?;
        // every tombstone is in the document just written: its time is the `W` of the ack rule
        if let Some(w) = on_disk {
            t1.last_written = t1.last_written.max(Some(w));
            for id in t1.items.iter().filter(|(_, t)| t.deleted).map(|(id, _)| id.clone()).collect::<Vec<_>>() {
                t1.first_pub.entry(id).or_insert(w);
            }
        }
    }
    let ReadDocs { mut docs, corrupt, mut downloading } = pre;
    // deletions recorded in the own copy (the merge skips a tombstone for an id this Mac no longer
    // has, and a tombstone that wins over a loaded item is recorded as someone else's)
    let own_tombstones: Vec<(String, i64)> =
        own_copy.iter().flat_map(|o| o.items.iter().filter(|(_, r)| r.deleted).map(|(id, r)| (id.clone(), r.modified))).collect();
    if let Some(mut own) = own_copy {
        own.device = io.device.clone();
        docs.push(own);
    }
    if acking {
        sync::ignore_collected(&mut docs, &tracker.collected);
    }
    if clipboard {
        // Clipboard tombstones expire (after the longest retention), so entries from before that
        // horizon cannot be told from deleted ones and are not adopted from other Macs.
        let horizon = CLIPBOARD_HORIZON_MS / 1000;
        for d in docs.iter_mut() {
            d.items.retain(|_, r| {
                r.deleted
                    || r.value.as_ref().and_then(|v| v.get("copied_at")).and_then(Value::as_i64).is_none_or(|at| now / 1000 - at <= horizon)
            });
        }
    }
    let (mut merged, t2) = sync::merge_as(&io.device, snap, &docs, &t1);
    // An item this Mac could not read and that has not changed since is not part of the local data
    // on purpose: leaving it in `merged` would make every run look like a change to apply (a local
    // save and a rewritten own document each time). A new version from the other Mac (another hash)
    // stays in, so it is offered again and shows up once it can be read.
    merged.retain(|(id, _)| {
        !t1.items.get(id).zip(t2.items.get(id)).is_some_and(|(a, b)| a.unparsed && !a.deleted && b.unparsed && a.hash == b.hash)
    });
    let mut t2 = t2;
    // Notes edited on two Macs: the text that lost is kept as a copy (see `conflict_copies`).
    let copies = if domain == "notes" && !recover { conflict_copies(io, tracker, snap, &docs, &merged) } else { vec![] };
    let conflicted: Vec<String> = copies.iter().map(|c| c.note_id.clone()).collect();
    let conflicts = copies.len();
    merged.extend(copies.into_iter().map(|c| (c.id, c.value)));
    // Own deletions survive a recovery: published again as this Mac's own (not `remote`, so the
    // clipboard, which does not relay others' deletions, still carries them). Done after the merge,
    // never before: a tombstone in the tracker for an id the reloaded defaults contain would look
    // like a new edit and bring the item back.
    let kept: std::collections::HashSet<&str> = merged.iter().map(|(id, _)| id.as_str()).collect();
    for (id, modified) in own_tombstones.iter().filter(|(id, _)| !kept.contains(id.as_str())) {
        match t2.items.get_mut(id) {
            Some(t) if t.deleted => t.remote = false,
            Some(_) => {}
            None => {
                t2.items.insert(
                    id.clone(),
                    sync::Tracked {
                        hash: String::new(),
                        modified: *modified,
                        deleted: true,
                        remote: false,
                        pristine: false,
                        adopted: false,
                        unparsed: false,
                        seen: None,
                        base: None,
                    },
                );
            }
        }
    }
    if !first {
        sync::restamp_baseline(&mut t2);
    }
    let mut attachments_added = 0;
    if clipboard {
        downloading += import_images(io, &merged, &docs);
    }
    if domain == "notes" && io.attachments_dir.is_some() {
        // Images of notes (see `sync_attachments`). Pruning needs every Mac's notes to be known.
        let docs_complete = corrupt.is_empty() && downloading == 0 && !recover;
        let (pending, added) = sync_attachments(io, snap, &merged, &docs, docs_complete, now / 1000);
        downloading += pending;
        attachments_added = added;
    }
    // what this Mac publishes now: the merged state with the re-stamped baseline
    if acking && !recover {
        // Macs read cleanly in this run are acknowledged once the caller has applied the merge and
        // writes this document (`applied_doc`), or right below when there is nothing to apply
        acks.extend(heard.iter().map(|(k, v)| (k.clone(), *v)));
        acks.retain(|k, _| folders.contains(k));
        for f in &folders {
            if !heard.contains_key(f) && pre_clean_without_stamp(&docs, f) {
                acks.remove(f); // a document without `written_at` (older build) is not acknowledged
            }
        }
        opts.acks = acks;
        opts.collect_upto = ack_floor;
    }
    // the merged document replaces the one written above: one step later, which is what the file will
    // carry (and what the tracker then records as the last one written)
    opts.written_at = opts.written_at.map(|w| t2.last_written.map_or(w, |l| w.max(l.saturating_add(1))));
    let (mut doc2, t3) = sync::publish_opts(&io.device, &merged, &t2, now, &opts);
    // every other Mac's document has been merged in this run (the caller writes this document once
    // the merge is applied): it vouches for the deletions it has read up to now
    // (not when a peer's document could not be read or is still downloading, nor when this run started
    // over from reloaded data: it has not seen everything it would be vouching for)
    doc2.run_at = (corrupt.is_empty() && downloading == 0 && !recover).then_some(now);
    // Own document = the merged state (unchanged bytes are not rewritten), but only once it matches
    // the local data, which is what a tracker rebuilt from it needs: with nothing to apply it is
    // written now; otherwise it goes out as `applied_doc` and the caller writes it after applying.
    // (The clipboard document keeps to what was copied or edited here: entries taken over from other
    // Macs stay out of it while another document carries them, see `PublishOpts::carried`.)
    if merged == snapshot {
        io.write_doc(domain, &doc2)?;
        return Ok(Outcome {
            merged: None,
            tracker_published: t3.clone(),
            tracker_merged: t3,
            peers: io.peers(),
            corrupt,
            downloading,
            applied_doc: None,
            recovered: recover,
            attachments_added,
            conflicts: 0,
        });
    }
    // A merge that is not applied (typing in the note) leaves the conflict to be found again: the
    // saved tracker keeps the version both edits started from, not this Mac's published edit.
    for id in &conflicted {
        if let Some(before) = tracker.items.get(id) {
            t1.items.insert(id.clone(), before.clone());
        }
    }
    let applied_doc = (!clipboard || recover).then_some(doc2);
    Ok(Outcome {
        merged: Some(merged),
        tracker_published: t1,
        tracker_merged: t3,
        peers: io.peers(),
        corrupt,
        downloading,
        applied_doc,
        recovered: recover,
        attachments_added,
        conflicts,
    })
}

/// True when `docs` has a document of `device` (read cleanly) that carries no `written_at`.
fn pre_clean_without_stamp(docs: &[DeviceDoc], device: &str) -> bool {
    docs.iter().any(|d| d.device == device && d.written_at.is_none())
}

/// Rebuilding a clipboard tracker from the own document, which does not list the entries this Mac
/// only adopted: every local entry missing from it is tracked as taken over from a peer whose
/// document has the identical record (with that peer's stamp), else as a baseline at 0, so it
/// neither beats a newer deletion or edit of a peer nor counts as a new edit.
fn track_unlisted(t: &mut Tracker, snapshot: &[(String, Value)], docs: &[DeviceDoc]) {
    for (id, v) in snapshot {
        if t.items.contains_key(id) {
            continue;
        }
        let h = sync::hash(v);
        let peer = docs
            .iter()
            .filter_map(|d| d.items.get(id))
            .filter(|r| !r.deleted && r.value.as_ref().is_some_and(|x| sync::hash(x) == h))
            .map(|r| r.modified)
            .max();
        let (modified, adopted) = peer.map_or((0, false), |m| (m, true));
        t.items.insert(
            id.clone(),
            sync::Tracked {
                hash: h,
                modified,
                deleted: false,
                remote: false,
                pristine: false,
                adopted,
                unparsed: false,
                seen: None,
                base: Some(modified),
            },
        );
    }
}

/// A conflict copy to add to the merged notes.
struct ConflictCopy {
    /// The note that was edited on two Macs.
    note_id: String,
    /// Id of the copy: the same on every Mac that finds this conflict, so the copy is made once.
    id: String,
    value: Value,
}

/// Notes that this Mac edited since the version it last published or received and that another Mac
/// also changed (to something else): the merge keeps the text of the newer record, and the text that
/// lost is added as a new note whose first line ends with "(conflict copy from <Mac>)". Every Mac
/// that meets the conflict derives the same copy id, so it exists once. Only a record the other Mac
/// wrote after the shared version counts: a peer document that is merely older (that Mac was asleep
/// while this one edited twice) is not a conflict. A deletion on the other side makes no copy
/// either: it is not text, and the merge keeps whichever record is newest.
fn conflict_copies(
    io: &SyncIo,
    prev: &Tracker,
    snapshot: &[(String, Value)],
    docs: &[DeviceDoc],
    merged: &[(String, Value)],
) -> Vec<ConflictCopy> {
    let win = sync::winners(docs);
    let mut out = Vec::new();
    for (id, local) in snapshot {
        let Some(t) = prev.items.get(id).filter(|t| !t.deleted && !t.unparsed) else { continue };
        let local_hash = sync::hash(local);
        if t.hash == local_hash {
            continue; // not edited here since the shared version
        }
        let Some((dev, rec)) = win.get(id) else { continue };
        let Some(theirs) = rec.value.as_ref().filter(|_| !rec.deleted) else { continue };
        // The shared version is the last one both Macs had (`Tracked::base`), not this Mac's own
        // last publish: a record the other Mac wrote after it is a concurrent edit even when this
        // Mac published again since. One written at or before it is just an older document.
        if rec.modified <= t.base.unwrap_or(t.modified) {
            continue;
        }
        let their_hash = sync::hash(theirs);
        if their_hash == t.hash || their_hash == local_hash {
            continue; // the other Mac did not change it, or both made the same edit
        }
        let Some((_, kept)) = merged.iter().find(|(i, _)| i == id) else { continue };
        let kept_hash = sync::hash(kept);
        let short = |d: &str| d.chars().take(8).collect::<String>();
        let (lost, lost_hash, from) = if kept_hash == local_hash {
            let name = docs.iter().find(|d| d.device == *dev).and_then(|d| d.name.clone()).unwrap_or_else(|| short(dev));
            (theirs, their_hash, name)
        } else if kept_hash == their_hash {
            (local, local_hash, io.name.clone().unwrap_or_else(|| short(&io.device)))
        } else {
            continue;
        };
        let Some(text) = lost.get("text").and_then(Value::as_str).filter(|t| !t.trim().is_empty()) else { continue };
        let copy_id = format!("conflict-{}", sync::hash(&Value::String(format!("{id}:{lost_hash}"))).chars().take(24).collect::<String>());
        let exists = snapshot.iter().any(|(i, _)| *i == copy_id)
            || merged.iter().any(|(i, _)| *i == copy_id)
            || prev.items.contains_key(&copy_id)
            || win.contains_key(&copy_id);
        if exists {
            continue;
        }
        let suffix = crate::i18n::trf("(conflict copy from {mac})", &[("mac", &from)]);
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        let at = lines.iter().position(|l| !l.trim().is_empty()).unwrap_or(0);
        lines[at] = format!("{} {suffix}", lines[at].trim_end());
        let mut value = lost.clone();
        if let Some(obj) = value.as_object_mut() {
            obj.insert("id".into(), Value::String(copy_id.clone()));
            obj.insert("text".into(), Value::String(lines.join("\n")));
            obj.remove("pinned_at"); // `deleted_at` stays: a trashed text does not come back as a live note
        }
        out.push(ConflictCopy { note_id: id.clone(), id: copy_id, value });
    }
    out
}

/// Pristine = the value is the built-in default of its item (see `sync::Record::pristine`): the
/// shared part of the settings (local-only fields removed) equals `Settings::default()`, a built-in
/// snippet or quicklink equals its default content. Everything else is never pristine.
fn pristine_check(domain: &str) -> Option<fn(&str, &Value) -> bool> {
    match domain {
        "settings" => Some(|id, v| default_settings_items().get(id) == Some(v)),
        "snippets" => {
            Some(|id, v| crate::storage::default_snippets().iter().any(|d| d.id == id && serde_json::to_value(d).ok().as_ref() == Some(v)))
        }
        "quicklinks" => Some(|id, v| {
            crate::storage::default_quicklinks().iter().any(|d| d.id == id && serde_json::to_value(d).ok().as_ref() == Some(v))
        }),
        _ => None,
    }
}

fn default_settings_items() -> &'static std::collections::BTreeMap<String, Value> {
    static D: std::sync::OnceLock<std::collections::BTreeMap<String, Value>> = std::sync::OnceLock::new();
    D.get_or_init(|| settings_items(&Settings::default()).into_iter().collect())
}

/// Ids of the built-in default items of a domain (present on every fresh install).
fn default_ids(domain: &str) -> Vec<String> {
    match domain {
        "snippets" => crate::storage::default_snippets().into_iter().map(|s| s.id).collect(),
        "quicklinks" => crate::storage::default_quicklinks().into_iter().map(|q| q.id).collect(),
        _ => vec![],
    }
}

/// The clipboard document keeps at most this many deletions (the newest): heavy copying would
/// otherwise grow it for ever. An entry whose deletion was forgotten can come back only from a
/// device that was offline longer than the oldest kept deletion, and the retention and cap remove it
/// again.
const MAX_CLIPBOARD_TOMBSTONES: usize = 3000;

fn safe_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.contains('\\') && !name.contains("..")
}

fn image_names(items: &[(String, Value)]) -> Vec<String> {
    items
        .iter()
        .filter(|(_, v)| v.get("kind").and_then(Value::as_str) == Some("Image"))
        .filter_map(|(_, v)| v.get("content").and_then(Value::as_str))
        .filter(|n| safe_name(n))
        .map(str::to_string)
        .collect()
}

/// Copy the images the local entries reference into this Mac's folder; drop the ones no entry uses.
fn export_images(io: &SyncIo, items: &[(String, Value)]) {
    let names = image_names(items);
    let dir = io.own_images();
    for n in &names {
        let (src, dst) = (io.images_dir.join(n), dir.join(n));
        if io.on() && src.is_file() && !dst.exists() {
            let _ = std::fs::create_dir_all(&dir);
            if let Err(e) = copy_atomic(&src, &dst) {
                eprintln!("ferrocast: sync: copying {n}: {e}");
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(&dir).map(|rd| rd.take_while(|_| io.on())) {
        for e in rd.flatten() {
            if !names.contains(&e.file_name().to_string_lossy().to_string()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Bring images of merged entries that are missing locally from the other Macs' folders. Returns how
/// many are still placeholders being downloaded from iCloud.
fn import_images(io: &SyncIo, items: &[(String, Value)], docs: &[DeviceDoc]) -> usize {
    let mut downloading = 0;
    for n in image_names(items) {
        let dst = io.images_dir.join(&n);
        if dst.exists() {
            continue;
        }
        let mut pending = false;
        for d in docs {
            let src = io.device_dir(&d.device).join("clipboard-images").join(&n);
            if src.is_file() && io.needs_download(&src) {
                pending = true;
            } else if src.is_file() {
                if !io.on() {
                    return downloading;
                }
                let _ = std::fs::create_dir_all(&io.images_dir);
                if copy_atomic(&src, &dst).is_ok() {
                    pending = false;
                    break;
                }
            } else if is_placeholder(&src) {
                (io.download)(&src);
                pending = true;
            }
        }
        if pending {
            downloading += 1;
        }
    }
    downloading
}

// ------------------------------------------------------------------------- note attachments
//
// Images of notes (`attachments/<hash>.<ext>` in the note text) are separate files in the sync
// folder, content addressed, kept per device like every other file: a Mac writes only its own
// `devices/<id>/attachments/`, so two Macs never write the same file and iCloud never makes a
// conflict copy. Rules:
//  * a Mac uploads an image only when a note links it, it has the file, and no Mac's folder has it
//    yet (a downloaded image is never uploaded again);
//  * an image a merged note links and this Mac lacks is copied from any Mac's folder, after its
//    content is checked against its name; a placeholder is requested from iCloud and counted;
//  * a Mac removes from its own folder only a file that no note links (the local notes, the merged
//    ones and every other Mac's published notes), once it is older than the grace period, and never
//    in a run that started over from reloaded data or while another Mac's document could not be read.

/// Attachment names the notes in `items` link.
fn note_attachment_refs<'a>(texts: impl Iterator<Item = &'a Value>) -> std::collections::HashSet<String> {
    crate::attachments::referenced(texts.filter_map(|v| v.get("text").and_then(Value::as_str)))
}

impl SyncIo {
    fn attachments_of(&self, device: &str) -> PathBuf {
        self.device_dir(device).join(crate::attachments::DIR)
    }

    fn device_names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dir.join("devices"))
            .map(|rd| rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().to_string()).collect())
            .unwrap_or_default();
        names.sort();
        names
    }
}

/// Upload, download and prune the images of notes. Returns how many wanted images are still
/// placeholders being downloaded from iCloud, and how many were copied here from another Mac.
fn sync_attachments(
    io: &SyncIo,
    snapshot: &[(String, Value)],
    merged: &[(String, Value)],
    docs: &[DeviceDoc],
    docs_complete: bool,
    now_secs: i64,
) -> (usize, usize) {
    let Some(local) = io.attachments_dir.clone() else { return (0, 0) };
    let mut wanted = note_attachment_refs(merged.iter().map(|(_, v)| v));
    wanted.extend(note_attachment_refs(snapshot.iter().map(|(_, v)| v)));
    let devices = io.device_names();
    let others: Vec<&String> = devices.iter().filter(|d| **d != io.device).collect();
    let mut names: Vec<&String> = wanted.iter().collect();
    names.sort();
    let mut pending = 0;
    let mut added = 0;
    for name in names {
        let mine = local.join(name);
        let remote = |dev: &str| io.attachments_of(dev).join(name);
        if mine.is_file() {
            // upload once: nobody (this Mac included) has it in the sync folder yet
            let size = std::fs::metadata(&mine).map(|m| m.len()).unwrap_or(u64::MAX);
            let held = devices.iter().any(|d| remote(d).is_file() || is_placeholder(&remote(d)));
            if !held && size <= crate::attachments::MAX_BYTES && io.on() {
                let dst = remote(&io.device);
                if let Err(e) = std::fs::read(&mine).map_err(anyhow::Error::from).and_then(|b| {
                    anyhow::ensure!(crate::attachments::content_matches(name, &b), "{name} does not match its name");
                    write_atomic(&dst, &b)
                }) {
                    eprintln!("ferrocast: sync: uploading {name}: {e}");
                }
            }
            continue;
        }
        // download: from any Mac (this Mac's own folder too, after a local cleanup)
        let mut waiting = false;
        for dev in others.iter().map(|d| d.as_str()).chain(std::iter::once(io.device.as_str())) {
            let src = remote(dev);
            if src.is_file() && io.needs_download(&src) {
                waiting = true;
            } else if src.is_file() {
                let ok = std::fs::metadata(&src).is_ok_and(|m| m.len() <= crate::attachments::MAX_BYTES)
                    && std::fs::read(&src).is_ok_and(|b| {
                        if !crate::attachments::content_matches(name, &b) || !io.on() {
                            return false;
                        }
                        write_atomic(&mine, &b).is_ok()
                    });
                if ok {
                    waiting = false;
                    added += 1;
                    break;
                }
            } else if is_placeholder(&src) {
                (io.download)(&src);
                waiting = true;
            }
        }
        if waiting {
            pending += 1;
        }
    }
    if docs_complete && io.on() {
        let mut keep = wanted;
        for d in docs {
            keep.extend(note_attachment_refs(d.items.values().filter(|r| !r.deleted).filter_map(|r| r.value.as_ref())));
        }
        // when each file of this Mac's folder was first seen unlinked lives in the data dir, not in iCloud
        let state = local.parent().unwrap_or(&local).join("sync-state").join("attachments-unlinked.json");
        let own = io.attachments_of(&io.device);
        crate::attachments::cleanup_dir(&own, &state, &keep, now_secs, crate::attachments::GRACE_SECS);
    }
    (pending, added)
}

/// Delete local note images that no note links, once they are older than the grace period.
/// `notes` are all notes (the trash included). Nothing is deleted when there are no notes (a data
/// file that failed to load must not wipe the images), while the notes domain is marked for recovery,
/// or, with sync on (`sync_dir`), when any Mac's published notes cannot be read: they may link a file
/// only they know. Returns how many files were removed.
pub fn gc_attachments(root: &Path, notes: &[crate::models::Note], sync_dir: Option<&Path>, now_secs: i64) -> usize {
    if notes.is_empty() || needs_recovery(root, "notes") {
        return 0;
    }
    let mut keep = crate::attachments::referenced(notes.iter().map(|n| n.text.as_str()));
    if let Some(dir) = sync_dir {
        let Ok(rd) = std::fs::read_dir(dir.join("devices")) else { return 0 };
        for dev in rd.flatten().filter(|e| e.path().is_dir()) {
            let p = dev.path().join("notes.json");
            match std::fs::read(&p) {
                Ok(bytes) => match parse_doc("notes", &bytes) {
                    Ok(doc) => {
                        keep.extend(note_attachment_refs(doc.items.values().filter(|r| !r.deleted).filter_map(|r| r.value.as_ref())))
                    }
                    Err(_) => return 0,
                },
                Err(_) if is_placeholder(&p) => return 0,
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return 0,
                Err(_) => {} // that Mac has not published notes
            }
        }
    }
    crate::attachments::cleanup(root, &keep, now_secs, crate::attachments::GRACE_SECS)
}

// ------------------------------------------------------------------------- items <-> files

/// Items of a list keyed by their `id` field (entries without one are skipped).
pub fn to_items<T: Serialize>(list: &[T]) -> Vec<(String, Value)> {
    list.iter()
        .filter_map(|x| {
            let v = serde_json::to_value(x).ok()?;
            let id = v.get("id")?.as_str()?.to_string();
            Some((id, v))
        })
        .collect()
}

/// The list back from items; values that do not deserialize are dropped.
pub fn from_items<T: DeserializeOwned>(items: Vec<(String, Value)>) -> Vec<T> {
    from_items_report(items).0
}

/// [`from_items`] that also returns the ids of the values that did not deserialize (a newer build
/// wrote them). Pass those to `sync::mark_unparsed` so they are never published as deleted.
pub fn from_items_report<T: DeserializeOwned>(items: Vec<(String, Value)>) -> (Vec<T>, Vec<String>) {
    let mut list = Vec::new();
    let mut dropped = Vec::new();
    for (id, v) in items {
        match serde_json::from_value(v) {
            Ok(x) => list.push(x),
            Err(_) => dropped.push(id),
        }
    }
    (list, dropped)
}

/// Settings fields that stay on each Mac (S6): machine paths, login item, onboarding, update state,
/// UI state, the sync switch itself, and the two tiling fields that depend on the Mac (the switch
/// that moves windows and the layout per display index), and the Raycast extensions switches (Node and
/// the installed extensions exist per Mac).
pub const LOCAL_ONLY: [&str; 16] = [
    "language",
    "script_directories",
    "obsidian_vault",
    "launch_at_login",
    "onboarded",
    "update_check",
    "update_install",
    "update_skipped",
    "update_last_check",
    "notes_last",
    "notes_zoom",
    "sync_enabled",
    "tiling_enabled",
    "tiling_display_layouts",
    "run_raycast_extensions",
    "raycast_extensions_disabled",
];
/// Local-only fields inside `capture`: the devices and the folders differ per Mac.
pub const LOCAL_ONLY_CAPTURE: [&str; 4] = ["camera_id", "mic_id", "folder", "recordings_folder"];

/// Id of the single item the first version synced all settings as; still read from old documents.
pub const SETTINGS_ID: &str = "settings";

/// The shared settings, one sync item per field, without the local-only fields. Top-level fields are
/// items named after the field; the nested `capture` settings and the per-command `commands` map get
/// one item per nested key (`capture.fps`, `commands.<id>`). Per-field items let two Macs that
/// changed different settings keep both.
pub fn settings_items(s: &Settings) -> Vec<(String, Value)> {
    flatten_settings(&serde_json::to_value(s).unwrap_or(Value::Null))
}

fn flatten_settings(v: &Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    let Some(o) = v.as_object() else { return out };
    for (k, val) in o {
        if LOCAL_ONLY.contains(&k.as_str()) {
            continue;
        }
        match (k.as_str(), val.as_object()) {
            ("capture", Some(c)) => out.extend(
                c.iter().filter(|(ck, _)| !LOCAL_ONLY_CAPTURE.contains(&ck.as_str())).map(|(ck, cv)| (format!("capture.{ck}"), cv.clone())),
            ),
            ("commands", Some(c)) => out.extend(c.iter().map(|(ck, cv)| (format!("commands.{ck}"), cv.clone()))),
            _ => out.push((k.clone(), val.clone())),
        }
    }
    // The width map is omitted from legacy settings JSON when empty; publish it explicitly so
    // clearing overrides propagates through settings sync like any other shared field.
    if !out.iter().any(|(k, _)| k == crate::widgets::WIDGET_WIDTHS_FIELD) {
        out.push((crate::widgets::WIDGET_WIDTHS_FIELD.to_string(), Value::Object(serde_json::Map::new())));
    }
    out
}

/// Merged settings with this Mac's local-only values kept. Fields missing from `merged` keep this
/// Mac's value, except the per-command map, which is exactly what was merged. `None` when the result
/// does not deserialize (then nothing is applied).
pub fn settings_from_items(merged: &[(String, Value)], local: &Settings) -> Option<Settings> {
    let mut o = serde_json::to_value(local).ok()?.as_object()?.clone();
    let mut capture = o.get("capture").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut commands = serde_json::Map::new();
    let local_commands = o.get("commands").and_then(Value::as_object).cloned().unwrap_or_default();
    let one = |k: &str, v: &Value| Value::Object(std::iter::once((k.to_string(), v.clone())).collect());
    for (id, v) in merged {
        // a value this build cannot read (written by a newer one) keeps this Mac's own value
        if let Some(k) = id.strip_prefix("capture.") {
            if !LOCAL_ONLY_CAPTURE.contains(&k) && CaptureSettings::deserialize(one(k, v)).is_ok() {
                capture.insert(k.to_string(), v.clone());
            }
        } else if let Some(k) = id.strip_prefix("commands.") {
            if serde_json::from_value::<CommandConfig>(v.clone()).is_ok() {
                commands.insert(k.to_string(), v.clone());
            } else if let Some(mine) = local_commands.get(k) {
                commands.insert(k.to_string(), mine.clone());
            }
        } else if id != SETTINGS_ID && !LOCAL_ONLY.contains(&id.as_str()) && Settings::deserialize(one(id, v)).is_ok() {
            o.insert(id.clone(), v.clone());
        }
    }
    o.insert("capture".into(), Value::Object(capture));
    o.insert("commands".into(), Value::Object(commands));
    serde_json::from_value(Value::Object(o)).ok()
}

/// Keep a copy of this Mac's `settings.json` as `settings.before-sync.json` the first time sync is
/// about to merge, as a safety net. An existing copy is never overwritten; nothing is made up when
/// there is no settings file.
pub fn backup_settings_once(data_dir: &Path) {
    let (from, to) = (data_dir.join("settings.json"), data_dir.join("settings.before-sync.json"));
    if from.is_file() && !to.exists() {
        if let Err(e) = std::fs::copy(&from, &to) {
            eprintln!("ferrocast: sync: could not back up settings.json: {e}");
        }
    }
}

/// Clipboard list after a merge: entries past the retention go (pinned stay), Macs that copied the
/// same thing keep one entry (the newest, then the greater id, so every Mac keeps the same one), and
/// the list keeps at most 1000 unpinned entries.
pub fn clipboard_normalize(mut list: Vec<ClipEntry>, now_secs: i64, retention_secs: Option<i64>) -> Vec<ClipEntry> {
    if let Some(secs) = retention_secs {
        list.retain(|e| e.pinned || now_secs - e.copied_at < secs);
    }
    let kind_key = |k: &ClipKind| format!("{k:?}");
    let mut best: std::collections::HashMap<(String, String), (i64, String)> = std::collections::HashMap::new();
    let mut pinned_any: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
    for e in &list {
        let key = (kind_key(&e.kind), e.content.clone());
        if e.pinned {
            pinned_any.insert(key.clone());
        }
        let cand = (e.copied_at, e.id.clone());
        if best.get(&key).is_none_or(|b| cand > *b) {
            best.insert(key, cand);
        }
    }
    list.retain(|e| best.get(&(kind_key(&e.kind), e.content.clone())).is_some_and(|b| b.1 == e.id));
    for e in list.iter_mut() {
        // a pin on any of the merged copies is kept
        if pinned_any.contains(&(kind_key(&e.kind), e.content.clone())) {
            e.pinned = true;
        }
    }
    // newest first, so the cap below drops the oldest whichever Mac copied it; pinned entries keep their place
    let mut unpinned: Vec<ClipEntry> = list.iter().filter(|e| !e.pinned).cloned().collect();
    unpinned.sort_by_key(|e| std::cmp::Reverse(e.copied_at));
    let mut sorted = unpinned.into_iter();
    for slot in list.iter_mut().filter(|e| !e.pinned) {
        if let Some(e) = sorted.next() {
            *slot = e;
        }
    }
    let mut unpinned = 0;
    list.retain(|e| {
        if e.pinned {
            return true;
        }
        unpinned += 1;
        unpinned <= 1000
    });
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_atomic_replaces_the_file_instead_of_writing_in_place() {
        let dir = std::env::temp_dir().join(format!("ferrocast-copy-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let (src, dst, other) = (dir.join("src.png"), dir.join("dst.png"), dir.join("other.png"));
        std::fs::write(&src, b"complete image").unwrap();
        std::fs::write(&other, b"old").unwrap();
        std::fs::hard_link(&other, &dst).unwrap();
        copy_atomic(&src, &dst).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"complete image");
        // an in-place write would have changed the other name of the old inode too
        assert_eq!(std::fs::read(&other).unwrap(), b"old");
        // nothing else is left in the folder
        let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        names.sort();
        assert_eq!(names, ["dst.png", "other.png", "src.png"]);
        // a missing source fails and leaves the destination alone
        assert!(copy_atomic(&dir.join("missing.png"), &dst).is_err());
        assert_eq!(std::fs::read(&dst).unwrap(), b"complete image");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        std::fs::remove_dir_all(dir).unwrap();
    }
    use crate::models::{Note, Quicklink, Snippet};
    use crate::storage::Store;
    use serde_json::json;

    fn clip(id: &str, content: &str, copied_at: i64, pinned: bool) -> ClipEntry {
        ClipEntry {
            id: id.into(),
            kind: ClipKind::Text,
            content: content.into(),
            title: None,
            copied_at,
            pinned,
            source_app: None,
            times_copied: 1,
            width: 0,
            height: 0,
        }
    }

    #[test]
    fn normalize_orders_unpinned_entries_newest_first_and_the_cap_drops_the_oldest() {
        let list =
            vec![clip("new", "a", 100, false), clip("old", "b", 10, false), clip("r1", "c", 200, false), clip("r2", "d", 300, false)];
        let ids: Vec<_> = clipboard_normalize(list, 400, None).into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["r2", "r1", "new", "old"]);
        // 1002 unpinned entries, oldest listed first: the cap keeps the newest 1000 and a pin stays
        let mut list: Vec<ClipEntry> = (0..1002).map(|i| clip(&format!("e{i:04}"), &format!("c{i}"), i, false)).collect();
        list.push(clip("pin", "pinned", 0, true));
        let out = clipboard_normalize(list, 5000, None);
        assert_eq!(out.iter().filter(|e| !e.pinned).count(), 1000);
        assert!(out.iter().any(|e| e.id == "pin"));
        assert!(!out.iter().any(|e| e.id == "e0000" || e.id == "e0001"), "the two oldest are the ones dropped");
        assert!(out.iter().any(|e| e.id == "e1001"));
    }

    #[test]
    fn an_unknown_setting_value_from_another_mac_is_skipped_not_fatal() {
        // a non-default local value tells "keep mine" from "reset to default"
        let local = Settings { theme: crate::models::Theme::Dark, ..Default::default() };
        let mut items = settings_items(&Settings { compact_mode: true, ..Default::default() });
        items.retain(|(k, _)| k != "theme");
        items.push(("theme".into(), json!("Sepia")));
        let s = settings_from_items(&items, &local).expect("one unreadable value must not block the others");
        assert!(s.compact_mode);
        assert_eq!(s.theme, local.theme);
    }

    #[test]
    fn weather_and_migrated_widgets_round_trip_through_shared_settings_sync_items() {
        let custom: Settings = serde_json::from_str(
            r#"{"launcher_widgets":["music","notes"],"weather":{"city":"Madrid","location":{"latitude":40.4168,"longitude":-3.7038,"timezone":"Europe/Madrid"},"unit":"fahrenheit"}}"#,
        )
        .unwrap();
        let items = settings_items(&custom);
        assert!(
            items.iter().any(|(k, v)| k == "launcher_widgets" && v == &json!(["now_playing", "notes"])),
            "legacy music migrates before settings items are published"
        );
        assert!(
            items.iter().any(|(k, v)| {
                k == "weather"
                    && v == &json!({"city":"Madrid","location":{"latitude":40.4168,"longitude":-3.7038,"timezone":"Europe/Madrid"},"unit":"fahrenheit"})
            }),
            "weather is a shared settings item"
        );
        let merged = settings_from_items(&items, &Settings::default()).unwrap();
        assert_eq!(serde_json::to_string(&merged.launcher_widgets).unwrap(), r#"["now_playing","notes"]"#);
        assert_eq!(
            serde_json::to_value(&merged).unwrap()["weather"],
            serde_json::json!({"city":"Madrid","location":{"latitude":40.4168,"longitude":-3.7038,"timezone":"Europe/Madrid"},"unit":"fahrenheit"})
        );
    }

    #[test]
    fn remote_legacy_music_oversized_widgets_and_bad_weather_merge_leniently() {
        let mut local: Settings = serde_json::from_str(
            r#"{"launcher_widgets":["weather"],"weather":{"city":"Lima","location":{"latitude":-12.0464,"longitude":-77.0428,"timezone":"America/Lima"},"unit":"celsius"}}"#,
        )
        .unwrap();
        let mut items = settings_items(&local);
        items.retain(|(k, _)| k != "launcher_widgets" && k != "weather");
        items.push(("launcher_widgets".into(), json!(["music"])));
        let merged = settings_from_items(&items, &local).unwrap();
        assert_eq!(serde_json::to_string(&merged.launcher_widgets).unwrap(), r#"["now_playing"]"#);

        let mut items = settings_items(&local);
        items.retain(|(k, _)| k != "launcher_widgets");
        items.push(("launcher_widgets".into(), json!(["notes", "weather", "my_schedule", "next_event", "recent_chats"])));
        let merged = settings_from_items(&items, &local).unwrap();
        assert_eq!(
            serde_json::to_string(&merged.launcher_widgets).unwrap(),
            r#"["notes","weather","my_schedule","next_event"]"#,
            "an oversized shared list is capped on merge"
        );

        local.capture.fps = 30;
        let mut items = settings_items(&local);
        items.retain(|(k, _)| k != "weather");
        items.push(("weather".into(), json!({"city": 7, "unit": "kelvin"})));
        let merged = settings_from_items(&items, &local).unwrap();
        assert_eq!(
            serde_json::to_value(&merged).unwrap()["weather"],
            serde_json::to_value(&local).unwrap()["weather"],
            "an unreadable shared weather item keeps this Mac's weather config"
        );
        assert_eq!(merged.capture.fps, 30);
    }

    #[test]
    fn launcher_widgets_round_trip_through_settings_sync_items_including_empty_and_custom_order() {
        let mut local = Settings::default();
        let empty = Settings { launcher_widgets: crate::widgets::Widgets::empty(), ..Settings::default() };
        let items = settings_items(&empty);
        assert!(items.iter().any(|(k, v)| k == "launcher_widgets" && v == &json!([])), "empty selection is a synced settings item");
        assert!(settings_from_items(&items, &local).unwrap().launcher_widgets.is_empty());

        let mut wanted = crate::widgets::Widgets::empty();
        wanted.add(crate::widgets::Widget::NowPlaying);
        wanted.add(crate::widgets::Widget::Activity);
        local.launcher_widgets = wanted.clone();
        let items = settings_items(&local);
        let merged = settings_from_items(&items, &Settings::default()).unwrap();
        assert_eq!(merged.launcher_widgets.as_slice(), &[crate::widgets::Widget::NowPlaying, crate::widgets::Widget::Activity]);

        let mut bad = settings_items(&Settings::default());
        bad.retain(|(k, _)| k != "launcher_widgets");
        bad.push(("launcher_widgets".into(), json!("music")));
        let merged = settings_from_items(&bad, &local).unwrap();
        assert_eq!(
            merged.launcher_widgets.as_slice(),
            &[crate::widgets::Widget::NowPlaying, crate::widgets::Widget::Activity],
            "a value this build cannot read keeps the local selection"
        );
    }

    #[test]
    fn launcher_widget_widths_sync_as_settings_and_empty_map_clears() {
        let local = Settings::default();
        let mut configured = Settings::default();
        configured.launcher_widget_widths.insert("notes".into(), 9);
        configured.launcher_widget_widths.insert("ext:acme:board".into(), 12);
        let items = settings_items(&configured);
        assert!(
            items.iter().any(|(k, v)| k == "launcher_widget_widths" && v == &json!({"notes":9,"ext:acme:board":12})),
            "widths are a shared settings item"
        );
        let merged = settings_from_items(&items, &local).unwrap();
        assert_eq!(merged.launcher_widget_widths, configured.launcher_widget_widths);

        let defaults = settings_items(&Settings::default());
        assert!(
            defaults.iter().any(|(k, v)| k == "launcher_widget_widths" && v == &json!({})),
            "empty widths are published so clearing syncs"
        );
        let mut clearing = settings_items(&configured);
        clearing.retain(|(k, _)| k != "launcher_widget_widths");
        clearing.push(("launcher_widget_widths".into(), json!({})));
        let cleared = settings_from_items(&clearing, &configured).unwrap();
        assert!(cleared.launcher_widget_widths.is_empty(), "an empty remote width map clears local overrides");

        let mut bad = settings_items(&local);
        bad.retain(|(k, _)| k != "launcher_widget_widths");
        bad.push(("launcher_widget_widths".into(), json!({"notes":5,"ext:ok:widget":4})));
        let merged = settings_from_items(&bad, &configured).unwrap();
        assert_eq!(
            merged.launcher_widget_widths,
            std::collections::HashMap::from([("ext:ok:widget".to_string(), 4)]),
            "invalid remote widths are dropped on merge"
        );

        assert!(!LOCAL_ONLY.contains(&"launcher_widget_widths"), "widths are ordinary shared settings");
    }

    #[test]
    fn an_unknown_capture_value_from_another_mac_keeps_local_folders_and_the_other_capture_fields() {
        let mut local = Settings::default();
        local.capture.folder = "/mine/shots".into();
        local.capture.recordings_folder = "/mine/rec".into();
        local.capture.camera_id = "cam-1".into();
        local.capture.mic_id = "mic-1".into();
        local.capture.fps = 30;
        let mut remote = Settings::default();
        remote.capture.fps = 60;
        remote.capture.countdown = 5;
        let mut items = settings_items(&remote);
        items.retain(|(k, _)| k != "capture.screenshot_format");
        items.push(("capture.screenshot_format".into(), json!("Webp")));
        let s = settings_from_items(&items, &local).expect("applies");
        assert_eq!((s.capture.folder.as_str(), s.capture.recordings_folder.as_str()), ("/mine/shots", "/mine/rec"));
        assert_eq!((s.capture.camera_id.as_str(), s.capture.mic_id.as_str()), ("cam-1", "mic-1"));
        assert_eq!((s.capture.fps, s.capture.countdown), (60, 5), "the readable capture values still apply");
        assert_eq!(s.capture.screenshot_format, local.capture.screenshot_format);
    }

    #[test]
    fn a_settings_file_with_an_unknown_capture_variant_keeps_the_rest_of_capture() {
        let s: Settings = serde_json::from_str(
            r#"{"capture":{"folder":"/f","recordings_folder":"/r","camera_id":"c","mic_id":"m","fps":30,"screenshot_format":"Webp"},"compact_mode":true}"#,
        )
        .unwrap();
        assert!(s.compact_mode);
        assert_eq!((s.capture.folder.as_str(), s.capture.recordings_folder.as_str()), ("/f", "/r"));
        assert_eq!((s.capture.camera_id.as_str(), s.capture.mic_id.as_str(), s.capture.fps), ("c", "m", 30));
        assert_eq!(s.capture.screenshot_format, crate::capture::ScreenshotFormat::Png);
    }

    #[test]
    fn one_bad_command_or_display_layout_drops_only_that_entry() {
        let s: Settings =
            serde_json::from_str(r#"{"commands":{"ok":{"alias":"a"},"bad":{"alias":5}},"tiling_display_layouts":{"0":2,"1":"x"}}"#)
                .unwrap();
        assert_eq!(s.commands.len(), 1);
        assert_eq!(s.commands["ok"].alias.as_deref(), Some("a"));
        assert_eq!(s.tiling_display_layouts.len(), 1);
        assert_eq!(s.tiling_display_layouts["0"], 2);
    }

    #[test]
    fn a_settings_file_with_an_unknown_value_is_not_set_aside() {
        let dir = tmp("unknown-enum");
        let store = Store::new(dir.clone());
        std::fs::write(store.path("settings.json"), r#"{"theme":"Sepia","compact_mode":true}"#).unwrap();
        let s: Settings = store.load("settings.json");
        assert!(s.compact_mode, "the other settings survive");
        assert!(store.path("settings.json").exists(), "the file stays in place");
        assert!(!store.path("settings.json").with_extension("json.corrupt").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ferrocast-sync-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Both orders of two device ids: the outcome must not depend on which id is greater.
    const ID_ORDERS: [(&str, &str); 2] = [("aa", "zz"), ("zz", "aa")];

    /// One simulated Mac: its own data dir and device id, sharing the sync dir.
    struct Mac {
        store: Store,
        io: SyncIo,
        snippets: Vec<Snippet>,
        quicklinks: Vec<Quicklink>,
        settings: Settings,
        clipboard: Vec<ClipEntry>,
        notes: Vec<Note>,
    }

    impl Mac {
        fn new(data: &Path, shared: &Path) -> Mac {
            let store = Store::new(data);
            let io =
                SyncIo::new(shared.to_path_buf(), device_id(data), store.images_dir()).with_attachments(data.join(crate::attachments::DIR));
            Mac { store, io, snippets: vec![], quicklinks: vec![], settings: Settings::default(), clipboard: vec![], notes: vec![] }
        }

        /// Only the notes domain, applying the merge like the app (`recover` as the app's marker would say).
        fn sync_notes(&mut self, now: i64) -> Outcome {
            let d = &self.store.root;
            let recover = needs_recovery(d, "notes");
            let o = sync_domain_recovering(&self.io, "notes", &to_items(&self.notes), &load_tracker(d, "notes"), now, recover).unwrap();
            save_tracker(d, "notes", &o.tracker_merged).unwrap();
            if o.recovered {
                clear_recovery(d, "notes");
            }
            if let Some(m) = &o.merged {
                self.notes = from_items(m.clone());
                self.io.write_doc("notes", o.applied_doc.as_ref().unwrap()).unwrap();
            }
            o
        }

        /// A picture the user added to a note on this Mac: stored locally and linked.
        fn add_image(&mut self, note_id: &str, bytes: &[u8], modified: i64) -> String {
            let name = crate::attachments::store(&self.store.root, bytes, Some("png")).unwrap().name;
            let link = crate::attachments::markdown_link("pic", &name);
            match self.notes.iter_mut().find(|n| n.id == note_id) {
                Some(n) => {
                    n.text = format!("{}\n\n{link}", n.text);
                    n.modified = modified;
                }
                None => self.notes.push(Note {
                    id: note_id.into(),
                    text: format!("note\n\n{link}"),
                    created: modified,
                    modified,
                    pinned_at: None,
                    deleted_at: None,
                }),
            }
            name
        }

        fn dir_file(&self, domain: &str) -> PathBuf {
            self.io.device_dir(&self.io.device).join(format!("{domain}.json"))
        }

        fn uploaded(&self, shared: &Path, name: &str) -> bool {
            shared.join("devices").join(&self.io.device).join("attachments").join(name).is_file()
        }

        fn has_local(&self, name: &str) -> bool {
            self.store.root.join(crate::attachments::DIR).join(name).is_file()
        }

        /// Only the clipboard domain, applying the merge the way the app does (retention, dedupe, cap).
        fn sync_clipboard(&mut self, now: i64) {
            let d = &self.store.root;
            let o = sync_domain(&self.io, "clipboard", &to_items(&self.clipboard), &load_tracker(d, "clipboard"), now).unwrap();
            save_tracker(d, "clipboard", &o.tracker_merged).unwrap();
            if let Some(m) = o.merged {
                self.clipboard = clipboard_normalize(from_items(m), now / 1000, Some(30 * 86_400));
            }
        }

        /// A Mac that loads its data like the app does at launch (defaults on a fresh install).
        fn launch(data: &Path, shared: &Path) -> Mac {
            let mut m = Mac::new(data, shared);
            m.restart();
            m
        }

        /// Quit and relaunch: everything comes back from the data folder.
        fn restart(&mut self) {
            let d = self.store.load_all();
            self.snippets = d.snippets;
            self.quicklinks = d.quicklinks;
            self.settings = d.settings;
            self.clipboard = d.clipboard;
        }

        /// One full sync cycle of the three domains the tests use, applying the merge like the app.
        fn sync(&mut self, now: i64) {
            let d = &self.store.root;
            let recover = needs_recovery(d, "snippets");
            let o = sync_domain_recovering(&self.io, "snippets", &to_items(&self.snippets), &load_tracker(d, "snippets"), now, recover)
                .unwrap();
            save_tracker(d, "snippets", &o.tracker_merged).unwrap();
            if o.recovered {
                clear_recovery(d, "snippets");
            }
            if let Some(m) = o.merged {
                self.snippets = from_items(m);
                self.store.save("snippets.json", &self.snippets).unwrap();
                self.io.write_doc("snippets", o.applied_doc.as_ref().unwrap()).unwrap();
            }
            let o = sync_domain(&self.io, "quicklinks", &to_items(&self.quicklinks), &load_tracker(d, "quicklinks"), now).unwrap();
            save_tracker(d, "quicklinks", &o.tracker_merged).unwrap();
            if let Some(m) = o.merged {
                self.quicklinks = from_items(m);
                self.store.save("quicklinks.json", &self.quicklinks).unwrap();
                self.io.write_doc("quicklinks", o.applied_doc.as_ref().unwrap()).unwrap();
            }
            let o = sync_domain(&self.io, "settings", &settings_items(&self.settings), &load_tracker(d, "settings"), now).unwrap();
            save_tracker(d, "settings", &o.tracker_merged).unwrap();
            if let Some(m) = o.merged {
                self.settings = settings_from_items(&m, &self.settings).unwrap();
                self.store.save("settings.json", &self.settings).unwrap();
                self.io.write_doc("settings", o.applied_doc.as_ref().unwrap()).unwrap();
            }
            let o = sync_domain(&self.io, "clipboard", &to_items(&self.clipboard), &load_tracker(d, "clipboard"), now).unwrap();
            save_tracker(d, "clipboard", &o.tracker_merged).unwrap();
            if let Some(m) = o.merged {
                self.clipboard = from_items(m);
            }
        }
    }

    fn snip(id: &str, name: &str) -> Snippet {
        Snippet { id: id.into(), name: name.into(), text: format!("text of {name}"), keyword: String::new(), tags: vec![] }
    }

    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Thing {
        id: String,
        kind: ThingKind,
    }
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    enum ThingKind {
        Text,
    }

    /// One run of `domain` on `mac` applying the merge like the app (`sync_apply`): items that do not
    /// deserialize are dropped from the list and flagged in the tracker.
    fn run_things(mac: &Mac, list: &mut Vec<Thing>, now: i64) -> Outcome {
        let d = &mac.store.root;
        let o = sync_domain(&mac.io, "snippets", &to_items(list), &load_tracker(d, "snippets"), now).unwrap();
        let mut t = o.tracker_merged.clone();
        if let Some(m) = &o.merged {
            let (l, dropped) = from_items_report::<Thing>(m.clone());
            *list = l;
            sync::mark_unparsed(&mut t, &dropped);
            mac.io.write_doc("snippets", o.applied_doc.as_ref().unwrap()).unwrap();
        }
        save_tracker(d, "snippets", &t).unwrap();
        o
    }

    fn publish_remote(b: &Mac, items: &[(&str, Value, i64)]) {
        let doc = DeviceDoc {
            device: b.io.device.clone(),
            items: items
                .iter()
                .map(|(id, v, at)| {
                    (
                        id.to_string(),
                        sync::Record { modified: *at, deleted: false, value: Some(v.clone()), pristine: false, adopted: false },
                    )
                })
                .collect(),
            first_sync_at: Some(1),
            name: None,
            run_at: None,
            gc_at: None,
            collected: Default::default(),
            forgotten: Default::default(),
            written_at: None,
            acks: Default::default(),
        };
        b.io.write_doc("snippets", &doc).unwrap();
    }

    #[test]
    fn an_item_an_older_build_cannot_read_is_never_published_as_deleted() {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let (a, b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
        let remote = json!({"id": "x", "kind": "RichText"});
        publish_remote(&b, &[("x", remote.clone(), 5000)]);
        let mut list: Vec<Thing> = vec![];
        run_things(&a, &mut list, 5100);
        assert!(list.is_empty(), "A cannot read the new variant");
        run_things(&a, &mut list, 9000);
        let own = a.io.read_own_doc("snippets").unwrap();
        assert!(own.items.get("x").is_none_or(|r| !r.deleted), "never a tombstone: {:?}", own.items.get("x"));
        let docs = a.io.read_docs("snippets").docs;
        let (_, win) = &sync::winners(&docs)["x"];
        assert!(!win.deleted && win.value.as_ref() == Some(&remote) && win.modified == 5000, "the remote record stays the winner: {win:?}");
        // B merges afterwards and still holds x live
        let ob = sync_domain(&b.io, "snippets", &[("x".into(), remote.clone())], &load_tracker(&db, "snippets"), 9500).unwrap();
        assert!(ob.merged.is_none(), "B has nothing to change");
        assert!(!b.io.read_own_doc("snippets").unwrap().items["x"].deleted);
        let mut docs = b.io.read_docs("snippets").docs;
        docs.push(b.io.read_own_doc("snippets").unwrap());
        let (_, win) = &sync::winners(&docs)["x"];
        assert!(!win.deleted && win.value.as_ref() == Some(&remote), "x is live for B: {win:?}");
        // and again later, the item is still intact
        run_things(&a, &mut list, 12_000);
        let docs = a.io.read_docs("snippets").docs;
        assert_eq!(sync::winners(&docs)["x"].1.value.as_ref(), Some(&remote));
    }

    #[test]
    fn repeated_runs_with_an_unreadable_item_and_no_edits_write_nothing() {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let (a, b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
        publish_remote(&b, &[("x", json!({"id": "x", "kind": "RichText"}), 5000)]);
        let mut list: Vec<Thing> = vec![];
        run_things(&a, &mut list, 5100);
        run_things(&a, &mut list, 9000); // settles the own document
        let doc = a.dir_file("snippets");
        let before = (std::fs::read(&doc).unwrap(), std::fs::metadata(&doc).unwrap().modified().unwrap());
        for now in [12_000, 15_000] {
            let o = run_things(&a, &mut list, now);
            assert!(o.merged.is_none(), "nothing to apply, so no local save");
            assert!(o.applied_doc.is_none(), "and no document queued");
            let after = (std::fs::read(&doc).unwrap(), std::fs::metadata(&doc).unwrap().modified().unwrap());
            assert!(before == after, "the own document is not rewritten");
            assert!(load_tracker(&da, "snippets").items["x"].unparsed, "still remembered");
        }
    }

    #[test]
    fn an_unreadable_item_that_the_other_mac_edits_is_offered_again_and_deleted_ones_are_forgotten() {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let (a, b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
        publish_remote(&b, &[("x", json!({"id": "x", "kind": "RichText"}), 5000)]);
        let mut list: Vec<Thing> = vec![];
        run_things(&a, &mut list, 5100);
        run_things(&a, &mut list, 9000);
        // B edits it into something A can read: it shows up
        publish_remote(&b, &[("x", json!({"id": "x", "kind": "Text"}), 10_000)]);
        run_things(&a, &mut list, 11_000);
        assert_eq!(list.len(), 1, "a readable new version is applied");
        assert!(!load_tracker(&da, "snippets").items["x"].unparsed);
        // B writes unreadable again, then deletes it
        publish_remote(&b, &[("x", json!({"id": "x", "kind": "RichText"}), 12_000)]);
        run_things(&a, &mut list, 13_000);
        run_things(&a, &mut list, 14_000);
        assert!(load_tracker(&da, "snippets").items["x"].unparsed);
        let gone = DeviceDoc {
            device: b.io.device.clone(),
            items: [("x".to_string(), sync::Record { modified: 15_000, deleted: true, value: None, pristine: false, adopted: false })]
                .into(),
            first_sync_at: Some(1),
            name: None,
            run_at: None,
            gc_at: None,
            collected: Default::default(),
            forgotten: Default::default(),
            written_at: None,
            acks: Default::default(),
        };
        b.io.write_doc("snippets", &gone).unwrap();
        for now in [16_000, 17_000] {
            run_things(&a, &mut list, now);
            assert!(list.is_empty(), "no resurrection");
            assert!(load_tracker(&da, "snippets").items.get("x").is_none_or(|t| t.deleted), "A's tracker forgets x");
            assert!(a.io.read_own_doc("snippets").unwrap().items.get("x").is_none_or(|r| r.deleted), "A never publishes it live again");
        }
    }

    #[test]
    fn readable_items_still_propagate_edits_and_deletions() {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let (a, b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
        publish_remote(&b, &[("y", json!({"id": "y", "kind": "Text"}), 5000)]);
        let mut list: Vec<Thing> = vec![];
        run_things(&a, &mut list, 5100);
        assert_eq!(list.len(), 1, "a readable remote item is adopted");
        list.clear(); // the user deletes it
        run_things(&a, &mut list, 9000);
        let own = a.io.read_own_doc("snippets").unwrap();
        assert!(own.items["y"].deleted && own.items["y"].modified == 9000, "a real deletion is still a tombstone");
        // a normal update
        let mut list = vec![Thing { id: "z".into(), kind: ThingKind::Text }];
        run_things(&a, &mut list, 10_000);
        assert_eq!(a.io.read_own_doc("snippets").unwrap().items["z"].modified, 10_000);
    }

    #[test]
    fn two_macs_share_edits_deletions_and_concurrent_edits() {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
        assert_ne!(a.io.device, b.io.device);

        // each Mac adds its own snippet; both end up with both
        a.snippets = vec![snip("s1", "one"), snip("s2", "two")];
        b.snippets = vec![snip("s3", "three")];
        a.sync(1_000);
        b.sync(1_100);
        a.sync(1_200);
        let names = |m: &Mac| {
            let mut n: Vec<_> = m.snippets.iter().map(|s| s.name.clone()).collect();
            n.sort();
            n
        };
        assert_eq!(names(&a), ["one", "three", "two"]);
        assert_eq!(names(&b), ["one", "three", "two"]);

        // a deletion on B reaches A and nobody gets the snippet back
        b.snippets.retain(|s| s.id != "s2");
        b.sync(2_000);
        a.sync(2_100);
        b.sync(2_200);
        assert_eq!(names(&a), ["one", "three"]);
        assert_eq!(names(&b), ["one", "three"]);

        // the same snippet edited on both before they meet: the newest edit wins on both
        a.snippets.iter_mut().find(|s| s.id == "s1").unwrap().text = "A edit".into();
        a.sync(3_000);
        b.snippets.iter_mut().find(|s| s.id == "s1").unwrap().text = "B edit".into();
        b.sync(3_500); // newer than A's edit
        a.sync(4_000);
        b.sync(4_100);
        for m in [&a, &b] {
            assert_eq!(m.snippets.iter().find(|s| s.id == "s1").unwrap().text, "B edit");
        }
        // merged items are not republished as new edits: the next cycle changes nothing
        a.sync(5_000); // the first cycle after applying republishes the merged state as it is
        let before = std::fs::read(shared.join("devices").join(&a.io.device).join("snippets.json")).unwrap();
        a.sync(9_000);
        assert_eq!(std::fs::read(shared.join("devices").join(&a.io.device).join("snippets.json")).unwrap(), before);

        for d in [da, db, shared] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn the_tiling_switch_and_display_layouts_stay_on_each_mac_but_tiling_preferences_sync() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.io.device = ida.into();
            b.io.device = idb.into();
            a.settings.tiling_enabled = true;
            a.settings.tiling_display_layouts.insert("1".into(), 3);
            a.settings.tiling_layout = 2;
            a.settings.tiling_gap = 14.0;
            a.settings.tiling_excluded = vec!["com.example.app".into()];
            a.settings.tiling_border = true;
            a.settings.tiling_border_color = "#112233".into();
            a.settings.tiling_quick_actions = true;
            a.settings.tiling_hover_activate = true;
            a.sync(1_000);
            a.sync(1_500);
            b.sync(2_000);
            // preferences travel
            assert_eq!(b.settings.tiling_layout, 2);
            assert_eq!(b.settings.tiling_gap, 14.0);
            assert_eq!(b.settings.tiling_excluded, vec!["com.example.app".to_string()]);
            assert!(b.settings.tiling_border && b.settings.tiling_quick_actions && b.settings.tiling_hover_activate);
            assert_eq!(b.settings.tiling_border_color, "#112233");
            // moving windows is switched on per Mac, and display indices differ per Mac
            assert!(!b.settings.tiling_enabled, "tiling is never switched on by another Mac");
            assert!(b.settings.tiling_display_layouts.is_empty(), "display layouts are per Mac");
            a.sync(3_000);
            assert!(a.settings.tiling_enabled && a.settings.tiling_display_layouts.get("1") == Some(&3));
            // the shared item list has neither field
            let names: Vec<String> = settings_items(&a.settings).into_iter().map(|i| i.0).collect();
            assert!(!names.iter().any(|n| n == "tiling_enabled" || n == "tiling_display_layouts"), "{names:?}");
            assert!(names.iter().any(|n| n == "tiling_gap"));
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn settings_sync_but_local_only_fields_stay_on_each_mac() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.io.device = ida.into();
            b.io.device = idb.into();
            a.settings.theme = crate::models::Theme::Dark;
            a.settings.launcher_hotkey = "Ctrl+Space".into();
            a.settings.script_directories = vec!["/Users/a/scripts".into()];
            a.settings.launch_at_login = true;
            a.settings.language = "de".into();
            a.settings.onboarded = true;
            a.settings.capture.camera_id = "cam-a".into();
            a.settings.capture.mic_id = "mic-a".into();
            a.settings.capture.fps = 30;
            a.settings.notes_last = Some("note-a".into());
            a.settings.sync_enabled = true;
            a.settings.capture.folder = "/Users/a/Shots".into();
            a.settings.capture.recordings_folder = "/Users/a/Recs".into();
            b.settings.script_directories = vec!["/Users/b/scripts".into()];
            b.settings.capture.camera_id = "cam-b".into();
            b.settings.capture.folder = "/Users/b/Shots".into();
            b.settings.capture.recordings_folder = "/Users/b/Recs".into();
            b.settings.notes_last = Some("note-b".into());
            // A customises and syncs; B still has the defaults and turns sync on later
            a.sync(1_000);
            a.sync(1_500); // A has run twice before B joins
            b.sync(2_000);
            assert_eq!(b.settings.theme, crate::models::Theme::Dark, "B adopts A's settings on its first sync");
            assert_eq!(b.settings.launcher_hotkey, "Ctrl+Space", "hotkeys sync");
            assert_eq!(b.settings.capture.fps, 30);
            a.sync(3_000);
            assert_eq!(a.settings.launcher_hotkey, "Ctrl+Space", "A keeps its own settings");
            assert_eq!(a.settings.theme, crate::models::Theme::Dark);
            assert_eq!(b.settings.capture.folder, "/Users/b/Shots", "capture folders are per Mac");
            assert_eq!(b.settings.capture.recordings_folder, "/Users/b/Recs");
            // local-only values of B are untouched
            assert_eq!(b.settings.script_directories, vec!["/Users/b/scripts".to_string()]);
            assert_eq!(b.settings.capture.camera_id, "cam-b");
            assert_eq!(b.settings.capture.mic_id, "");
            assert_eq!(b.settings.notes_last.as_deref(), Some("note-b"));
            assert_eq!(b.settings.language, "system", "the interface language is per Mac");
            assert!(!b.settings.launch_at_login && !b.settings.onboarded && !b.settings.sync_enabled);
            // and none of them ever reached the shared folder
            let doc = std::fs::read_to_string(shared.join("devices").join(&a.io.device).join("settings.json")).unwrap();
            for leaked in [
                "/Users/a/scripts",
                "/Users/a/Shots",
                "/Users/a/Recs",
                "cam-a",
                "mic-a",
                "note-a",
                "launch_at_login",
                "sync_enabled",
                "onboarded",
            ] {
                assert!(!doc.contains(leaked), "{leaked} leaked into the sync folder");
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn first_sync_never_beats_what_other_macs_published_but_keeps_new_items() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.io.device = ida.into();
            b.io.device = idb.into();
            a.snippets = vec![snip("s1", "from a")];
            a.sync(5_000);
            a.sync(6_000); // A has run twice before B joins
                           // B has a different version of s1 (older or newer by its own clock) and an item of its own
            let mut theirs = snip("s1", "b version");
            theirs.text = "b edit".into();
            b.snippets = vec![theirs, snip("s9", "only on b")];
            b.sync(9_000_000); // B's clock is far ahead: still a first sync, so A's record wins
            assert_eq!(b.snippets.iter().find(|s| s.id == "s1").unwrap().name, "from a");
            assert!(b.snippets.iter().any(|s| s.id == "s9"), "items nobody else has are kept");
            a.sync(10_000_000);
            assert!(a.snippets.iter().any(|s| s.id == "s9"), "and published");
            assert_eq!(a.snippets.iter().find(|s| s.id == "s1").unwrap().name, "from a");
            // a missing or corrupt tracker is a first sync again
            std::fs::write(db.join("sync-state").join("snippets.json"), "garbage").unwrap();
            a.snippets.iter_mut().find(|s| s.id == "s1").unwrap().name = "a later".into();
            a.sync(20_000_000);
            b.sync(30_000_000);
            assert_eq!(b.snippets.iter().find(|s| s.id == "s1").unwrap().name, "a later");
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn a_first_sync_before_icloud_lists_the_other_mac_still_adopts_its_settings() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.io.device = ida.into();
            b.io.device = idb.into();
            a.settings.launcher_hotkey = "Ctrl+Space".into();
            a.settings.theme = crate::models::Theme::Dark;
            a.sync(1_000);
            a.sync(1_500); // A has run twice before B joins
                           // iCloud has not listed A's folder on B yet
            let hidden = shared.join("hidden");
            std::fs::rename(shared.join("devices").join(ida), &hidden).unwrap();
            b.sync(2_000);
            std::fs::rename(&hidden, shared.join("devices").join(ida)).unwrap();
            b.sync(3_000);
            a.sync(4_000);
            for m in [&a, &b] {
                assert_eq!(m.settings.launcher_hotkey, "Ctrl+Space");
                assert_eq!(m.settings.theme, crate::models::Theme::Dark);
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn a_later_mac_never_overwrites_an_older_macs_customised_settings_whatever_the_device_ids() {
        for (ida, idb) in ID_ORDERS {
            for idc in ["00", "mm", "zzz"] {
                let (da, db, dc, shared) = (tmp("a"), tmp("b"), tmp("c"), tmp("shared"));
                let (mut a, mut b, mut c) = (Mac::launch(&da, &shared), Mac::launch(&db, &shared), Mac::launch(&dc, &shared));
                (a.io.device, b.io.device, c.io.device) = (ida.into(), idb.into(), idc.into());
                a.settings.launcher_hotkey = "Ctrl+Space".into();
                a.settings.theme = crate::models::Theme::Dark;
                a.sync(1_000);
                a.sync(1_500);
                b.sync(2_000); // fresh Mac, defaults
                a.sync(3_000);
                b.sync(3_500);
                for m in [&a, &b] {
                    assert_eq!(m.settings.launcher_hotkey, "Ctrl+Space", "ids {ida}/{idb}");
                    assert_eq!(m.settings.theme, crate::models::Theme::Dark, "ids {ida}/{idb}");
                }
                // a third Mac with any id and a snippet of its own
                c.snippets.push(snip("only-c", "unique to c"));
                c.sync(4_000);
                a.sync(5_000);
                b.sync(5_500);
                c.sync(6_000);
                for m in [&a, &b, &c] {
                    assert_eq!(m.settings.launcher_hotkey, "Ctrl+Space", "ids {ida}/{idb}/{idc}");
                    assert_eq!(m.settings.theme, crate::models::Theme::Dark);
                    assert!(m.snippets.iter().any(|s| s.id == "only-c"), "C's own snippet is kept");
                }
                // B's genuine edit after joining wins
                b.settings.theme = crate::models::Theme::Light;
                b.sync(9_000);
                a.sync(9_500);
                c.sync(9_600);
                for m in [&a, &b, &c] {
                    assert_eq!(m.settings.theme, crate::models::Theme::Light);
                }
                for d in [da, db, dc, shared] {
                    std::fs::remove_dir_all(d).unwrap();
                }
            }
        }
    }

    #[test]
    fn an_edited_default_snippet_on_the_older_mac_survives_a_new_mac_joining() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::launch(&da, &shared), Mac::launch(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            a.snippets.iter_mut().find(|s| s.id == "default-snippet-shrug").unwrap().text = "my shrug".into();
            a.sync(1_000);
            a.sync(1_500);
            b.sync(2_000);
            a.sync(3_000);
            b.sync(3_500);
            for m in [&a, &b] {
                assert_eq!(m.snippets.iter().find(|s| s.id == "default-snippet-shrug").unwrap().text, "my shrug", "ids {ida}/{idb}");
                assert_eq!(m.snippets.len(), 3);
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn two_macs_that_first_sync_together_converge_on_one_value_and_real_edits_still_win() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            a.settings.launcher_hotkey = "Ctrl+A".into();
            b.settings.launcher_hotkey = "Ctrl+B".into();
            // neither has run twice before the other starts: a tie at 0
            a.sync(1_000);
            b.sync(1_100);
            a.sync(2_000);
            b.sync(2_100);
            for t in [3_000, 4_000, 5_000] {
                a.sync(t);
                b.sync(t + 50);
            }
            assert_eq!(a.settings.launcher_hotkey, b.settings.launcher_hotkey, "converged, ids {ida}/{idb}");
            let winner = if ida > idb { "Ctrl+A" } else { "Ctrl+B" };
            assert_eq!(a.settings.launcher_hotkey, winner, "the greater device id wins the tie");
            b.settings.launcher_hotkey = "Ctrl+Z".into();
            b.sync(9_000);
            a.sync(9_500);
            assert_eq!(a.settings.launcher_hotkey, "Ctrl+Z");
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn a_default_the_user_deleted_before_syncing_does_not_come_back_with_a_new_mac() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::launch(&da, &shared), Mac::launch(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            a.snippets.retain(|s| s.id != "default-snippet-shrug");
            a.quicklinks.retain(|q| q.id != "default-quicklink-google");
            a.sync(1_000);
            a.sync(1_500);
            b.sync(2_000);
            a.sync(3_000);
            b.sync(3_500);
            for m in [&a, &b] {
                assert!(!m.snippets.iter().any(|s| s.id == "default-snippet-shrug"), "ids {ida}/{idb}");
                assert!(!m.quicklinks.iter().any(|q| q.id == "default-quicklink-google"));
                assert_eq!((m.snippets.len(), m.quicklinks.len()), (2, 5));
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn a_customised_mac_joining_later_beats_a_fresh_mac_that_synced_first() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::launch(&da, &shared), Mac::launch(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            // the old Mac is customised before it ever syncs
            a.settings.launcher_hotkey = "Ctrl+Space".into();
            a.settings.theme = crate::models::Theme::Dark;
            a.snippets.iter_mut().find(|s| s.id == "default-snippet-shrug").unwrap().text = "my shrug".into();
            a.quicklinks.retain(|q| q.id != "default-quicklink-google");
            // the new Mac, still pristine, turns sync on first and syncs twice
            b.sync(1_000);
            b.sync(1_500);
            a.sync(2_000);
            b.sync(3_000);
            a.sync(3_500);
            b.sync(4_000);
            for m in [&a, &b] {
                assert_eq!(m.settings.launcher_hotkey, "Ctrl+Space", "ids {ida}/{idb}");
                assert_eq!(m.settings.theme, crate::models::Theme::Dark, "ids {ida}/{idb}");
                assert_eq!(m.snippets.iter().find(|s| s.id == "default-snippet-shrug").unwrap().text, "my shrug", "ids {ida}/{idb}");
                assert!(!m.quicklinks.iter().any(|q| q.id == "default-quicklink-google"), "ids {ida}/{idb}");
            }
            // a genuine edit on B afterwards wins
            b.settings.theme = crate::models::Theme::Light;
            b.sync(9_000);
            a.sync(9_500);
            for m in [&a, &b] {
                assert_eq!(m.settings.theme, crate::models::Theme::Light, "ids {ida}/{idb}");
            }
            // setting a value back to its default on purpose is a real edit and wins as usual
            a.settings.launcher_hotkey = Settings::default().launcher_hotkey;
            a.sync(10_000);
            b.sync(10_500);
            a.sync(11_000);
            for m in [&a, &b] {
                assert_eq!(m.settings.launcher_hotkey, Settings::default().launcher_hotkey, "ids {ida}/{idb}");
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn two_pristine_macs_still_end_up_the_same_and_a_default_edited_later_wins() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::launch(&da, &shared), Mac::launch(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            a.sync(1_000);
            a.sync(1_500);
            b.sync(2_000);
            b.sync(2_500);
            b.snippets.iter_mut().find(|s| s.id == "default-snippet-today").unwrap().text = "edited on b".into();
            b.sync(3_000);
            a.sync(3_500);
            for m in [&a, &b] {
                assert_eq!(m.snippets.iter().find(|s| s.id == "default-snippet-today").unwrap().text, "edited on b", "ids {ida}/{idb}");
                assert_eq!((m.snippets.len(), m.quicklinks.len()), (3, 6));
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    /// All orders in which three Macs can join.
    const JOIN_ORDERS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];

    #[test]
    fn a_late_joiner_does_not_claim_another_macs_old_baseline_at_its_own_time() {
        for ids in [["aa", "mm", "zz"], ["zz", "mm", "aa"], ["mm", "zz", "aa"], ["mm", "aa", "zz"], ["aa", "zz", "mm"], ["zz", "aa", "mm"]]
        {
            for hide in [true, false] {
                let (da, db, dc, shared) = (tmp("a"), tmp("b"), tmp("c"), tmp("shared"));
                let (mut a, mut b, mut c) = (Mac::new(&da, &shared), Mac::new(&db, &shared), Mac::new(&dc, &shared));
                (a.io.device, b.io.device, c.io.device) = (ids[0].into(), ids[1].into(), ids[2].into());
                a.snippets = vec![snip("x", "A text")];
                a.sync(1_000); // A syncs once and sleeps
                c.sync(2_000); // C adopts x
                c.sync(2_500);
                c.snippets.iter_mut().find(|s| s.id == "x").unwrap().text = "C edit".into();
                c.sync(2 * DAY);
                let away = shared.join("away");
                if hide {
                    std::fs::rename(shared.join("devices").join(ids[2]), &away).unwrap();
                    // C's document is not visible yet
                }
                b.sync(3 * DAY); // B joins on day 3
                b.sync(3 * DAY + 500);
                if hide {
                    std::fs::rename(&away, shared.join("devices").join(ids[2])).unwrap();
                }
                for round in 0..3 {
                    let t = 4 * DAY + round * 1_000;
                    a.sync(t);
                    b.sync(t + 100);
                    c.sync(t + 200);
                }
                for m in [&a, &b, &c] {
                    assert_eq!(m.snippets.iter().find(|s| s.id == "x").unwrap().text, "C edit", "ids {ids:?} hidden {hide}");
                }
                for d in [da, db, dc, shared] {
                    std::fs::remove_dir_all(d).unwrap();
                }
            }
        }
    }

    #[test]
    fn a_lost_or_corrupt_tracker_keeps_this_macs_unsynced_edits_and_deletions() {
        for (ida, idb) in ID_ORDERS {
            for corrupt in [false, true] {
                let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
                let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
                (a.io.device, b.io.device) = (ida.into(), idb.into());
                a.snippets = vec![snip("s1", "one"), snip("s2", "two"), snip("s3", "three")];
                a.sync(1_000);
                a.sync(1_500);
                b.sync(2_000);
                b.sync(2_500);
                // edits and a deletion made on A but not synced yet, then the tracker is lost
                a.snippets.iter_mut().find(|s| s.id == "s1").unwrap().text = "A edit".into();
                a.snippets.retain(|s| s.id != "s2");
                let tracker = da.join("sync-state").join("snippets.json");
                if corrupt {
                    std::fs::write(&tracker, "{garbage").unwrap();
                } else {
                    std::fs::remove_file(&tracker).unwrap();
                }
                a.sync(3_000);
                b.sync(3_500);
                a.sync(4_000);
                for m in [&a, &b] {
                    assert_eq!(m.snippets.iter().find(|s| s.id == "s1").unwrap().text, "A edit", "ids {ida}/{idb} corrupt {corrupt}");
                    assert!(!m.snippets.iter().any(|s| s.id == "s2"), "the deletion survives, ids {ida}/{idb}");
                    assert_eq!(m.snippets.len(), 2);
                }
                for d in [da, db, shared] {
                    std::fs::remove_dir_all(d).unwrap();
                }
            }
        }
    }

    #[test]
    fn themes_sync_per_theme_with_renames_edits_and_deletions_in_both_id_orders() {
        use crate::themes::{CustomTheme, ThemeBase};
        let th = |id: &str, name: &str| CustomTheme {
            id: id.into(),
            name: name.into(),
            base: ThemeBase::Dark,
            accent: "#38BDF8".into(),
            background: "#0B1220".into(),
            surface: "#16213A".into(),
            text: "#E6EEFF".into(),
            secondary_text: "#9FB0D0".into(),
            separator: "#26324D".into(),
        };
        let run = |m: &Mac, list: &mut Vec<CustomTheme>, now: i64| {
            let d = &m.store.root;
            let o = sync_domain(&m.io, "themes", &to_items(list), &load_tracker(d, "themes"), now).unwrap();
            save_tracker(d, "themes", &o.tracker_merged).unwrap();
            if let Some(merged) = o.merged {
                *list = from_items(merged);
                m.io.write_doc("themes", o.applied_doc.as_ref().unwrap()).unwrap();
            }
        };
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            let (mut ta, mut tb) = (vec![th("t1", "Ocean"), th("t2", "Sunset")], vec![th("t3", "Mint")]);
            for now in [1_000, 1_500] {
                run(&a, &mut ta, now);
            }
            for now in [2_000, 2_500] {
                run(&b, &mut tb, now);
            }
            run(&a, &mut ta, 2_700);
            let names = |l: &Vec<CustomTheme>| {
                let mut n: Vec<_> = l.iter().map(|t| t.name.clone()).collect();
                n.sort();
                n
            };
            assert_eq!(names(&ta), ["Mint", "Ocean", "Sunset"], "ids {ida}/{idb}");
            assert_eq!(names(&tb), ["Mint", "Ocean", "Sunset"], "ids {ida}/{idb}");
            // B renames t1, A deletes t2
            tb.iter_mut().find(|t| t.id == "t1").unwrap().name = "Sea".into();
            run(&b, &mut tb, 3_000);
            ta.retain(|t| t.id != "t2");
            run(&a, &mut ta, 3_100);
            run(&a, &mut ta, 4_000);
            run(&b, &mut tb, 4_500);
            run(&a, &mut ta, 5_000);
            assert_eq!(names(&ta), ["Mint", "Sea"], "ids {ida}/{idb}");
            assert_eq!(names(&tb), ["Mint", "Sea"], "ids {ida}/{idb}");
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn a_corrupt_local_file_does_not_delete_the_items_on_the_other_macs_and_is_restored_from_them() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            a.snippets = vec![snip("s1", "one"), snip("s2", "two"), snip("s3", "three")];
            a.sync(1_000);
            a.sync(1_500);
            b.sync(2_000);
            b.sync(2_500);
            assert!(!needs_recovery(&da, "snippets"));
            // A's file becomes unreadable: the next launch sets it aside and starts from the defaults
            std::fs::write(da.join("snippets.json"), "{garbage").unwrap();
            a.restart();
            assert!(da.join("snippets.json.corrupt").exists());
            assert!(needs_recovery(&da, "snippets"), "ids {ida}/{idb}");
            a.sync(3_000);
            assert!(!needs_recovery(&da, "snippets"), "one run clears it");
            b.sync(3_500);
            a.sync(4_000);
            for m in [&a, &b] {
                let mut n: Vec<_> = m.snippets.iter().map(|s| s.id.as_str()).filter(|i| matches!(*i, "s1" | "s2" | "s3")).collect();
                n.sort();
                assert_eq!(n, ["s1", "s2", "s3"], "nothing was deleted, ids {ida}/{idb}");
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    /// A Mac whose snippets file became unreadable after it synced `s1..s3` (and, for `peer`, a
    /// second Mac that has or has not synced since).
    fn corrupt_a_after_syncing(ida: &str, idb: &str, b_syncs_first: bool) -> (PathBuf, PathBuf, PathBuf, Mac, Mac) {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
        (a.io.device, b.io.device) = (ida.into(), idb.into());
        a.snippets = vec![snip("s1", "one"), snip("s2", "two"), snip("s3", "three")];
        a.sync(1_000);
        a.sync(1_500);
        if b_syncs_first {
            b.sync(2_000);
            b.sync(2_500);
        }
        std::fs::write(da.join("snippets.json"), "{garbage").unwrap();
        a.restart();
        assert!(needs_recovery(&da, "snippets"));
        (da, db, shared, a, b)
    }

    fn custom_ids(m: &Mac) -> Vec<&str> {
        let mut n: Vec<_> = m.snippets.iter().map(|s| s.id.as_str()).filter(|i| matches!(*i, "s1" | "s2" | "s3")).collect();
        n.sort();
        n
    }

    #[test]
    fn items_only_this_mac_had_survive_a_recovery_that_no_other_mac_has_seen() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared, mut a, mut b) = corrupt_a_after_syncing(ida, idb, false);
            a.sync(3_000);
            assert_eq!(custom_ids(&a), ["s1", "s2", "s3"], "restored from its own document, ids {ida}/{idb}");
            b.sync(4_000);
            b.sync(4_500);
            a.sync(5_000);
            for m in [&a, &b] {
                assert_eq!(custom_ids(m), ["s1", "s2", "s3"], "ids {ida}/{idb}");
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn a_single_mac_gets_everything_back_from_its_own_document_after_recovery() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared, mut a, _b) = corrupt_a_after_syncing(ida, idb, false);
            a.snippets.iter().for_each(|s| assert!(!matches!(s.id.as_str(), "s1" | "s2" | "s3")));
            a.sync(3_000);
            a.sync(3_500);
            assert_eq!(custom_ids(&a), ["s1", "s2", "s3"], "ids {ida}/{idb}");
            assert!(!needs_recovery(&da, "snippets"));
            // a recovery whose merge was not applied keeps the marker and the own document intact
            std::fs::write(da.join("snippets.json"), "{garbage2").unwrap();
            a.restart();
            let o = sync_domain_recovering(&a.io, "snippets", &to_items(&a.snippets), &load_tracker(&da, "snippets"), 4_000, true).unwrap();
            assert!(o.merged.is_some() && o.applied_doc.is_some());
            let own = a.io.read_own_doc("snippets").unwrap();
            assert!(own.items.contains_key("s1") && !own.items["s1"].deleted, "own document untouched until the merge is applied");
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn a_deletion_made_here_while_the_other_mac_was_offline_survives_recovery() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            a.snippets = vec![snip("s1", "one"), snip("s2", "two"), snip("s3", "three")];
            a.sync(1_000);
            a.sync(1_500);
            b.sync(2_000);
            b.sync(2_500);
            // A deletes s2 while B is offline, then A's file is corrupted and recovered
            a.snippets.retain(|s| s.id != "s2");
            a.sync(3_000);
            std::fs::write(da.join("snippets.json"), "{garbage").unwrap();
            a.restart();
            a.sync(4_000);
            a.sync(4_500);
            b.sync(5_000);
            a.sync(5_500);
            b.sync(6_000);
            for m in [&a, &b] {
                assert_eq!(custom_ids(m), ["s1", "s3"], "s2 stays deleted, ids {ida}/{idb}");
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn a_clipboard_deletion_made_here_survives_recovery_too() {
        let entry = |id: &str, at: i64| ClipEntry {
            id: id.into(),
            kind: ClipKind::Text,
            content: id.into(),
            title: None,
            copied_at: at,
            pinned: false,
            source_app: None,
            times_copied: 1,
            width: 0,
            height: 0,
        };
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            let now = 1_000_000_i64;
            a.clipboard = vec![entry("c1", now / 1000 - 30), entry("c2", now / 1000 - 20)];
            a.sync_clipboard(now);
            a.sync_clipboard(now + 500);
            b.sync_clipboard(now + 1_000);
            b.sync_clipboard(now + 1_500);
            a.clipboard.retain(|c| c.id != "c2");
            a.sync_clipboard(now + 2_000);
            std::fs::write(da.join("clipboard.json"), "{garbage").unwrap();
            a.store.load_all();
            a.clipboard = vec![];
            assert!(needs_recovery(&da, "clipboard"));
            for step in 3..8 {
                let recover = needs_recovery(&da, "clipboard");
                let d = da.clone();
                let o = sync_domain_recovering(
                    &a.io,
                    "clipboard",
                    &to_items(&a.clipboard),
                    &load_tracker(&d, "clipboard"),
                    now + step * 1_000,
                    recover,
                )
                .unwrap();
                save_tracker(&d, "clipboard", &o.tracker_merged).unwrap();
                if recover {
                    clear_recovery(&d, "clipboard");
                }
                if let Some(m) = o.merged {
                    a.clipboard = from_items(m);
                    if let Some(doc) = &o.applied_doc {
                        a.io.write_doc("clipboard", doc).unwrap();
                    }
                }
                b.sync_clipboard(now + step * 1_000 + 500);
            }
            for m in [&a, &b] {
                let mut ids: Vec<_> = m.clipboard.iter().map(|c| c.id.as_str()).collect();
                ids.sort();
                assert_eq!(ids, ["c1"], "c2 stays deleted, ids {ida}/{idb}");
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn a_stale_corrupt_file_without_a_marker_does_not_trigger_recovery() {
        let d = tmp("stale");
        std::fs::write(d.join("snippets.json.corrupt"), "old").unwrap();
        assert!(!needs_recovery(&d, "snippets"), "a copied data folder with an old .corrupt file");
        mark_recovery(&d, "snippets");
        assert!(needs_recovery(&d, "snippets"));
        clear_recovery(&d, "snippets");
        assert!(!needs_recovery(&d, "snippets"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_merge_that_was_offered_but_not_applied_is_not_written_to_the_own_document_so_a_lost_tracker_keeps_the_remote_edit() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            a.snippets = vec![snip("s1", "one")];
            a.sync(1_000);
            a.sync(1_500);
            b.sync(2_000);
            b.sync(2_500);
            // B edits; A's run is offered the merge but the app does not apply it (typing, local change)
            b.snippets[0].text = "B edit".into();
            b.sync(3_000);
            let d = &a.store.root;
            let o = sync_domain(&a.io, "snippets", &to_items(&a.snippets), &load_tracker(d, "snippets"), 3_500).unwrap();
            assert!(o.merged.is_some(), "the remote edit is offered");
            save_tracker(d, "snippets", &o.tracker_published).unwrap();
            let own = a.io.read_own_doc("snippets").unwrap();
            assert_eq!(
                own.items["s1"].value.as_ref().unwrap()["text"],
                "text of one",
                "own document still holds what this Mac has, ids {ida}/{idb}"
            );
            // the tracker is lost right after; the older local value must not become a new edit
            std::fs::remove_file(da.join("sync-state").join("snippets.json")).unwrap();
            a.sync(5_000);
            b.sync(5_500);
            a.sync(6_000);
            for m in [&a, &b] {
                assert_eq!(m.snippets[0].text, "B edit", "ids {ida}/{idb}");
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn a_later_joining_customised_mac_keeps_its_settings_when_the_first_mac_changed_one_setting() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::launch(&da, &shared), Mac::launch(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            a.settings.launcher_hotkey = "Ctrl+Space".into();
            a.settings.theme = crate::models::Theme::Dark;
            b.sync(1_000);
            b.sync(1_500);
            b.settings.capture.fps = 30;
            b.sync(3_000);
            a.sync(4_000);
            b.sync(5_000);
            a.sync(6_000);
            for m in [&a, &b] {
                assert_eq!(m.settings.launcher_hotkey, "Ctrl+Space", "ids {ida}/{idb}");
                assert_eq!(m.settings.theme, crate::models::Theme::Dark, "ids {ida}/{idb}");
                assert_eq!(m.settings.capture.fps, 30, "B's later edit of another setting is kept, ids {ida}/{idb}");
            }
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn two_customised_macs_and_a_fresh_one_keep_every_customisation_in_every_join_order() {
        for ids in [["aa", "mm", "zz"], ["zz", "mm", "aa"]] {
            for order in JOIN_ORDERS {
                let dirs = [tmp("a"), tmp("b"), tmp("c"), tmp("shared")];
                let shared = dirs[3].clone();
                let mut macs: Vec<Mac> = (0..3).map(|i| Mac::launch(&dirs[i], &shared)).collect();
                for (i, m) in macs.iter_mut().enumerate() {
                    m.io.device = ids[i].into();
                }
                macs[0].settings.theme = crate::models::Theme::Dark; // A
                macs[1].settings.launcher_hotkey = "Ctrl+Space".into(); // B; C stays fresh
                for (step, &i) in order.iter().enumerate() {
                    macs[i].sync(1_000 + step as i64 * 1_000);
                    macs[i].sync(1_500 + step as i64 * 1_000);
                }
                for round in 0..3 {
                    for (i, m) in macs.iter_mut().enumerate() {
                        m.sync(10_000 + round * 1_000 + i as i64);
                    }
                }
                for m in &macs {
                    assert_eq!(m.settings.theme, crate::models::Theme::Dark, "ids {ids:?} order {order:?}");
                    assert_eq!(m.settings.launcher_hotkey, "Ctrl+Space", "ids {ids:?} order {order:?}");
                }
                for d in dirs {
                    std::fs::remove_dir_all(d).unwrap();
                }
            }
        }
    }

    /// The settings item of a version that synced all settings as one item.
    fn legacy_settings_value(s: &Settings) -> Value {
        let mut v = serde_json::to_value(s).unwrap();
        let o = v.as_object_mut().unwrap();
        for k in LOCAL_ONLY {
            o.remove(k);
        }
        for k in LOCAL_ONLY_CAPTURE {
            o.get_mut("capture").unwrap().as_object_mut().unwrap().remove(k);
        }
        v
    }

    #[test]
    fn a_document_with_the_old_single_settings_item_is_read_field_by_field_and_old_trackers_do_not_claim_now() {
        for (ida, idb) in ID_ORDERS {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            (a.io.device, b.io.device) = (ida.into(), idb.into());
            // B wrote its document with the old version: one item, customised hotkey, at time 2000
            let theirs = Settings { launcher_hotkey: "Ctrl+B".into(), ..Settings::default() };
            let old =
                format!(r#"{{"device":"{idb}","items":{{"settings":{{"modified":2000,"value":{}}}}}}}"#, legacy_settings_value(&theirs));
            std::fs::create_dir_all(shared.join("devices").join(idb)).unwrap();
            std::fs::write(shared.join("devices").join(idb).join("settings.json"), old).unwrap();
            // A, upgraded, has its own old document and tracker (one item, time 1000) and edited nothing since
            let mine = Settings::default();
            let own_doc =
                format!(r#"{{"device":"{ida}","items":{{"settings":{{"modified":1000,"value":{}}}}}}}"#, legacy_settings_value(&mine));
            std::fs::create_dir_all(shared.join("devices").join(ida)).unwrap();
            std::fs::write(shared.join("devices").join(ida).join("settings.json"), own_doc).unwrap();
            std::fs::create_dir_all(da.join("sync-state")).unwrap();
            std::fs::write(
                da.join("sync-state").join("settings.json"),
                r#"{"items":{"settings":{"hash":"old","modified":1000}},"seeded":true}"#,
            )
            .unwrap();
            a.sync(3_000);
            assert_eq!(
                a.settings.launcher_hotkey, "Ctrl+B",
                "B's newer value is adopted, A's migrated fields do not claim now; ids {ida}/{idb}"
            );
            let doc = std::fs::read_to_string(shared.join("devices").join(ida).join("settings.json")).unwrap();
            assert!(doc.contains("launcher_hotkey") && !doc.contains("\"settings\""), "published field by field: {doc}");
            for d in [da, db, shared] {
                std::fs::remove_dir_all(d).unwrap();
            }
        }
    }

    #[test]
    fn this_macs_settings_file_is_copied_once_before_the_first_merge() {
        let dir = tmp("backup");
        std::fs::write(dir.join("settings.json"), r#"{"theme":"Dark"}"#).unwrap();
        backup_settings_once(&dir);
        std::fs::write(dir.join("settings.json"), r#"{"theme":"Light"}"#).unwrap();
        backup_settings_once(&dir);
        assert_eq!(std::fs::read_to_string(dir.join("settings.before-sync.json")).unwrap(), r#"{"theme":"Dark"}"#);
        // nothing to copy: nothing is made up
        let empty = tmp("nobackup");
        backup_settings_once(&empty);
        assert!(!empty.join("settings.before-sync.json").exists());
        for d in [dir, empty] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn two_fresh_installs_end_with_three_snippets_and_six_quicklinks() {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let (mut a, mut b) = (Mac::launch(&da, &shared), Mac::launch(&db, &shared));
        assert_eq!((a.snippets.len(), a.quicklinks.len()), (3, 6));
        a.sync(1_000);
        b.sync(2_000);
        a.sync(3_000);
        for m in [&a, &b] {
            assert_eq!((m.snippets.len(), m.quicklinks.len()), (3, 6));
        }
        for d in [da, db, shared] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn default_items_keep_their_ids_across_launches() {
        let dir = tmp("ids");
        let store = Store::new(&dir);
        let (one, two) = (store.load_all(), store.load_all());
        assert_eq!(one.snippets.iter().map(|s| &s.id).collect::<Vec<_>>(), two.snippets.iter().map(|s| &s.id).collect::<Vec<_>>());
        assert_eq!(one.quicklinks.iter().map(|s| &s.id).collect::<Vec<_>>(), two.quicklinks.iter().map(|s| &s.id).collect::<Vec<_>>());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn old_files_without_ids_get_ids_once_and_a_restart_keeps_the_other_macs_edit() {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let mut b = Mac::new(&db, &shared);
        std::fs::create_dir_all(&db).unwrap();
        std::fs::write(b.store.path("snippets.json"), r#"[{"name":"Old","text":"t"}]"#).unwrap();
        std::fs::write(b.store.path("quicklinks.json"), r#"[{"name":"q","link":"https://x"}]"#).unwrap();
        std::fs::write(b.store.path("notes.json"), r#"[{"text":"n","created":1,"modified":2}]"#).unwrap();
        b.restart();
        let id = b.snippets[0].id.clone();
        b.restart();
        assert_eq!(b.snippets[0].id, id, "ids are saved the first time the file is loaded");
        assert_eq!(b.store.load_all().notes[0].id, b.store.load_all().notes[0].id);
        b.sync(1_000);
        let mut a = Mac::new(&da, &shared);
        a.sync(2_000);
        a.snippets.iter_mut().find(|s| s.id == id).unwrap().text = "A edit".into();
        a.sync(3_000);
        b.restart(); // relaunch before pulling
        b.sync(4_000);
        assert_eq!(b.snippets.len(), 1);
        assert_eq!(b.snippets[0].text, "A edit");
        for d in [da, db, shared] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    const DAY: i64 = 24 * 3600 * 1000;

    #[test]
    fn an_item_deleted_on_any_mac_does_not_come_back_from_a_stale_device_folder_after_92_days() {
        let (da, db, dc, shared) = (tmp("a"), tmp("b"), tmp("c"), tmp("shared"));
        let (mut a, mut b, mut c) = (Mac::new(&da, &shared), Mac::new(&db, &shared), Mac::new(&dc, &shared));
        a.snippets = vec![snip("s1", "one"), snip("s2", "two")];
        a.sync(1_000);
        c.sync(1_500); // C holds s1 and then is never opened again
        b.sync(2_000);
        b.snippets.retain(|s| s.id != "s1");
        b.sync(3_000);
        a.sync(4_000);
        assert_eq!(a.snippets.len(), 1);
        for t in [92 * DAY, 200 * DAY, 400 * DAY] {
            b.sync(t);
            a.sync(t + 1);
            b.sync(t + 2);
            for m in [&a, &b] {
                assert_eq!(m.snippets.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s2"], "day {}", t / DAY);
            }
        }
        // a fresh Mac that meets the stale folder after a year does not get it either
        let (dd, mut d) = (tmp("d"), None);
        d.get_or_insert_with(|| Mac::new(&dd, &shared)).sync(401 * DAY);
        assert_eq!(d.unwrap().snippets.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s2"]);
        for p in [da, db, dc, dd, shared] {
            std::fs::remove_dir_all(p).unwrap();
        }
    }

    #[test]
    fn clipboard_tombstones_outlive_the_longest_retention_and_older_remote_entries_are_ignored() {
        let (da, shared) = (tmp("a"), tmp("shared"));
        let a = Mac::new(&da, &shared);
        let other = shared.join("devices").join("other");
        std::fs::create_dir_all(&other).unwrap();
        let old = image_entry("old", "x.png", 5);
        let mut doc = DeviceDoc { device: "other".into(), items: Default::default(), ..Default::default() };
        doc.items.insert(
            "old".into(),
            sync::Record {
                modified: 10,
                deleted: false,
                value: Some(serde_json::to_value(&old).unwrap()),
                pristine: false,
                adopted: false,
            },
        );
        std::fs::write(other.join("clipboard.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
        let o = sync_domain(&a.io, "clipboard", &[], &Tracker::default(), 500 * DAY).unwrap();
        assert!(o.merged.is_none(), "an entry last edited before the horizon is not adopted");
        // a deletion made 300 days ago is still published (retention can be a year)
        let (_, t) = sync::publish_ttl(&a.io.device, &[("e".into(), json!(1))], &Tracker::default(), 0, 0, None);
        let o = sync_domain(&a.io, "clipboard", &[], &t, 300 * DAY).unwrap();
        let mine: DeviceDoc =
            serde_json::from_slice(&std::fs::read(shared.join("devices").join(&a.io.device).join("clipboard.json")).unwrap()).unwrap();
        assert!(mine.items["e"].deleted);
        assert!(o.merged.is_some(), "an entry 300 days old is still inside the horizon");
        for p in [da, shared] {
            std::fs::remove_dir_all(p).unwrap();
        }
    }

    #[test]
    fn clipboard_documents_stay_under_a_megabyte_over_400_days_of_heavy_copying() {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
        let text = |id: String, at: i64| ClipEntry {
            id: id.clone(),
            kind: ClipKind::Text,
            content: format!("copied text {id}"),
            title: None,
            copied_at: at,
            pinned: false,
            source_app: None,
            times_copied: 1,
            width: 0,
            height: 0,
        };
        let mut n = 0;
        for day in 0..400i64 {
            for m in [&mut a, &mut b] {
                for k in 0..100 {
                    n += 1;
                    m.clipboard.insert(0, text(format!("{:08}-{n}", day), day * 86_400 + k));
                }
                m.clipboard = clipboard_normalize(std::mem::take(&mut m.clipboard), day * 86_400 + 99, Some(30 * 86_400));
            }
            if day % 20 == 19 {
                let now = (day * 86_400 + 100) * 1000;
                a.sync_clipboard(now);
                b.sync_clipboard(now + 1);
            }
        }
        let size = |m: &Mac| std::fs::metadata(shared.join("devices").join(&m.io.device).join("clipboard.json")).unwrap().len();
        eprintln!("clipboard document sizes after 400 days: a = {} bytes, b = {} bytes", size(&a), size(&b));
        assert!(size(&a) < 1_000_000 && size(&b) < 1_000_000, "a = {}, b = {}", size(&a), size(&b));
        for d in [da, db, shared] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn built_in_defaults_saved_with_random_ids_are_renamed_so_a_fresh_mac_adds_no_duplicates() {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        // an existing user: defaults saved by an older version with random ids, plus own items
        let store = Store::new(&da);
        let mut snippets: Vec<Snippet> = crate::storage::default_snippets();
        let mut quicklinks: Vec<Quicklink> = crate::storage::default_quicklinks();
        for s in snippets.iter_mut() {
            s.id = uuid::Uuid::new_v4().to_string();
        }
        for q in quicklinks.iter_mut() {
            q.id = uuid::Uuid::new_v4().to_string();
        }
        snippets.push(snip("mine", "my own"));
        store.save("snippets.json", &snippets).unwrap();
        store.save("quicklinks.json", &quicklinks).unwrap();
        let (mut a, mut b) = (Mac::launch(&da, &shared), Mac::launch(&db, &shared));
        a.sync(1_000);
        b.sync(2_000);
        a.sync(3_000);
        for m in [&a, &b] {
            assert_eq!((m.snippets.len(), m.quicklinks.len()), (4, 6), "3 defaults + 1 own, 6 quicklinks");
        }
        // the renaming was saved: the next launch keeps the ids
        let again = Store::new(&da).load_all();
        assert!(again.snippets.iter().any(|s| s.id == "default-snippet-shrug"));
        // an edited default is not matched (it is the user's own item now)
        let mut edited = crate::storage::default_snippets();
        edited[0].id = "random-edited".into();
        edited[0].text = "changed".into();
        store.save("snippets.json", &edited).unwrap();
        assert!(Store::new(&da).load_all().snippets.iter().any(|s| s.id == "random-edited"));
        for d in [da, db, shared] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn external_tools_that_hang_are_killed_after_the_timeout() {
        let t = std::time::Instant::now();
        let mut cmd = std::process::Command::new("/bin/sleep");
        cmd.arg("30");
        assert!(run_with_timeout(&mut cmd, std::time::Duration::from_millis(300)).is_none());
        assert!(t.elapsed() < std::time::Duration::from_secs(5));
        let mut echo = std::process::Command::new("/bin/echo");
        echo.arg("hello");
        assert_eq!(run_with_timeout(&mut echo, std::time::Duration::from_secs(5)).unwrap().trim(), "hello");
    }

    #[test]
    fn raycast_extension_settings_are_device_local() {
        let mut s = Settings::default();
        let before = settings_items(&s);
        s.run_raycast_extensions = true;
        s.raycast_extensions_disabled.push("json-format".into());
        assert_eq!(settings_items(&s), before, "Node and the installed extensions are per Mac");
    }

    #[test]
    fn changing_a_local_only_field_is_not_an_edit() {
        let mut s = Settings::default();
        let before = settings_items(&s);
        s.script_directories.push("/x".into());
        s.capture.mic_id = "m".into();
        s.notes_zoom = 2.0;
        s.language = "ja".into();
        assert_eq!(settings_items(&s), before);
        s.theme = crate::models::Theme::Dark;
        assert_ne!(settings_items(&s), before);
    }

    #[test]
    fn old_format_data_files_still_load_and_ids_are_stable() {
        let dir = tmp("old");
        let store = Store::new(&dir);
        // a file written before sync existed: no id, no new fields
        std::fs::write(store.path("snippets.json"), r#"[{"name":"Old","text":"t"}]"#).unwrap();
        std::fs::write(store.path("settings.json"), r#"{"launcher_hotkey":"Alt+Space","theme":"Dark"}"#).unwrap();
        let d = store.load_all();
        assert_eq!(d.snippets.len(), 1);
        assert!(!d.settings.sync_enabled, "sync is off for an old settings file");
        assert_eq!(d.settings.launcher_hotkey, "Alt+Space");
        // a defaulted id is made once and written back by the next save, then stays
        let id = d.snippets[0].id.clone();
        store.save("snippets.json", &d.snippets).unwrap();
        let again: Vec<Snippet> = store.load("snippets.json");
        assert_eq!(again[0].id, id);
        // quicklinks/notes keep loading as before
        std::fs::write(store.path("quicklinks.json"), r#"[{"name":"q","link":"https://x"}]"#).unwrap();
        assert_eq!(store.load::<Vec<Quicklink>>("quicklinks.json").len(), 1);
        std::fs::write(store.path("notes.json"), r#"[{"text":"n","created":1,"modified":2}]"#).unwrap();
        assert_eq!(store.load::<Vec<Note>>("notes.json").len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_and_unreadable_documents_are_ignored() {
        let (da, shared) = (tmp("a"), tmp("shared"));
        let mut a = Mac::new(&da, &shared);
        let bad = shared.join("devices").join("zzz");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("snippets.json"), "{not json").unwrap();
        std::fs::create_dir_all(shared.join("devices").join("empty")).unwrap();
        a.snippets = vec![snip("s1", "one")];
        let o = sync_domain(&a.io, "snippets", &to_items(&a.snippets), &Tracker::default(), 1).unwrap();
        assert!(o.merged.is_none());
        assert_eq!(o.corrupt.len(), 1);
        assert_eq!(o.peers, 2);
        for d in [da, shared] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn device_id_is_stable_and_trackers_live_in_the_data_dir() {
        let dir = tmp("dev");
        let id = device_id(&dir);
        assert_eq!(device_id(&dir), id);
        let (_, t) = sync::publish(&id, &[("1".into(), json!("x"))], &Tracker::default(), 5);
        save_tracker(&dir, "notes", &t).unwrap();
        assert_eq!(load_tracker(&dir, "notes"), t);
        assert_eq!(load_tracker(&dir, "chats"), Tracker::default());
        std::fs::write(dir.join("sync-state").join("chats.json"), "garbage").unwrap();
        assert_eq!(load_tracker(&dir, "chats"), Tracker::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sync_dir_comes_from_the_environment_and_icloud_missing_is_reported() {
        let home = tmp("home");
        assert_eq!(resolve_icloud_under(&home), Err(Unavailable::ICloudMissing));
        std::fs::create_dir_all(home.join("Library/Mobile Documents/com~apple~CloudDocs")).unwrap();
        let dir = resolve_icloud_under(&home).unwrap();
        assert!(dir.ends_with("com~apple~CloudDocs/Ferrocast") && dir.is_dir());
        assert!(Unavailable::ICloudMissing.message().contains("iCloud Drive"));
        std::fs::remove_dir_all(home).unwrap();
    }

    fn image_entry(id: &str, name: &str, at: i64) -> ClipEntry {
        ClipEntry {
            id: id.into(),
            kind: ClipKind::Image,
            content: name.into(),
            title: None,
            copied_at: at,
            pinned: false,
            source_app: None,
            times_copied: 1,
            width: 1,
            height: 1,
        }
    }

    #[test]
    fn clipboard_images_travel_with_their_entries() {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
        std::fs::create_dir_all(a.store.images_dir()).unwrap();
        std::fs::write(a.store.images_dir().join("abc.png"), b"PNGDATA").unwrap();
        a.clipboard = vec![image_entry("c1", "abc.png", 100)];
        a.sync(1_000);
        assert!(shared.join("devices").join(&a.io.device).join("clipboard-images/abc.png").is_file());
        b.sync(2_000);
        assert_eq!(b.clipboard.len(), 1);
        assert_eq!(std::fs::read(b.store.images_dir().join("abc.png")).unwrap(), b"PNGDATA");
        // the entry is dropped on A: its copy in the sync folder goes away too
        a.clipboard.clear();
        a.sync(3_000);
        assert!(!shared.join("devices").join(&a.io.device).join("clipboard-images/abc.png").exists());
        // a path outside the images folder is never followed
        let evil = vec![("e".to_string(), serde_json::to_value(image_entry("e", "../../secret", 1)).unwrap())];
        assert!(image_names(&evil).is_empty());
        for d in [da, db, shared] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    // ---- note attachments

    const PNG_A: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3];
    const PNG_B: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 9, 9, 9];

    fn age_file(path: &Path) {
        let f = std::fs::File::options().write(true).open(path).unwrap();
        f.set_modified(std::time::UNIX_EPOCH).unwrap();
    }

    fn two_macs(ids: (&str, &str)) -> (Mac, Mac, Vec<PathBuf>) {
        let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
        let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
        a.io.device = ids.0.into();
        b.io.device = ids.1.into();
        (a, b, vec![da, db, shared])
    }

    fn cleanup_dirs(dirs: Vec<PathBuf>) {
        for d in dirs {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn a_note_image_is_uploaded_once_by_the_mac_that_has_it_and_downloaded_by_the_other() {
        for ids in ID_ORDERS {
            let (mut a, mut b, dirs) = two_macs(ids);
            let shared = dirs[2].clone();
            let name = a.add_image("n1", PNG_A, 100);
            a.sync_notes(1_000);
            assert!(a.uploaded(&shared, &name), "{ids:?}");
            let o = b.sync_notes(2_000);
            assert_eq!(b.notes.len(), 1);
            assert!(b.has_local(&name), "downloaded together with the note {ids:?}");
            assert_eq!(o.downloading, 0);
            assert_eq!(o.attachments_added, 1);
            assert_eq!(std::fs::read(b.store.root.join("attachments").join(&name)).unwrap(), PNG_A);
            // B never uploads what it only downloaded; further runs change nothing
            b.sync_notes(3_000);
            a.sync_notes(4_000);
            assert!(!b.uploaded(&shared, &name), "{ids:?}");
            assert!(!shared.join("devices").join(&b.io.device).join("attachments").exists());
            cleanup_dirs(dirs);
        }
    }

    #[test]
    fn only_images_that_notes_link_are_uploaded_and_links_outside_the_folder_are_ignored() {
        let (mut a, _b, dirs) = two_macs(("aa", "zz"));
        let shared = dirs[2].clone();
        let linked = a.add_image("n1", PNG_A, 100);
        let stray = crate::attachments::store(&a.store.root, PNG_B, Some("png")).unwrap().name;
        a.notes[0].text.push_str("\n\n![x](../../secret.png) ![y](attachments/../../secret.png)");
        std::fs::write(a.store.root.join("secret.png"), PNG_B).unwrap();
        a.sync_notes(1_000);
        assert!(a.uploaded(&shared, &linked));
        assert!(!a.uploaded(&shared, &stray), "an unlinked file is not uploaded");
        let up = shared.join("devices").join("aa").join("attachments");
        assert_eq!(std::fs::read_dir(up).unwrap().count(), 1);
        cleanup_dirs(dirs);
    }

    #[test]
    fn a_received_file_must_be_whole_and_the_one_the_link_names() {
        let (mut a, mut b, dirs) = two_macs(("aa", "zz"));
        let shared = dirs[2].clone();
        let name = a.add_image("n1", PNG_A, 100);
        a.sync_notes(1_000);
        // a half-synced or tampered file in the other Mac's folder
        let up = shared.join("devices").join("aa").join("attachments").join(&name);
        std::fs::write(&up, PNG_B).unwrap();
        b.sync_notes(2_000);
        assert_eq!(b.notes.len(), 1, "the note itself still arrives");
        assert!(!b.has_local(&name), "a file that does not hash to its name is not taken");
        // once the real file is there the next run takes it
        std::fs::write(&up, PNG_A).unwrap();
        b.sync_notes(3_000);
        assert!(b.has_local(&name));
        cleanup_dirs(dirs);
    }

    #[test]
    fn a_file_that_is_still_an_icloud_placeholder_is_requested_and_counted_then_arrives() {
        let (mut a, mut b, dirs) = two_macs(("aa", "zz"));
        let shared = dirs[2].clone();
        let name = a.add_image("n1", PNG_A, 100);
        a.sync_notes(1_000);
        let real = shared.join("devices").join("aa").join("attachments").join(&name);
        let hidden = real.with_file_name(format!(".{name}.icloud"));
        std::fs::rename(&real, &hidden).unwrap();
        thread_local!(static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
        b.io.download = |_| ASKED.with(|c| c.set(c.get() + 1));
        let o = b.sync_notes(2_000);
        assert_eq!(o.downloading, 1);
        assert_eq!(ASKED.with(|c| c.get()), 1);
        assert!(!b.has_local(&name));
        std::fs::rename(&hidden, &real).unwrap();
        let o = b.sync_notes(3_000);
        assert_eq!(o.downloading, 0);
        assert!(b.has_local(&name));
        cleanup_dirs(dirs);
    }

    #[test]
    fn an_image_is_not_deleted_from_icloud_while_any_macs_notes_still_link_it() {
        for ids in ID_ORDERS {
            let (mut a, mut b, dirs) = two_macs(ids);
            let shared = dirs[2].clone();
            let name = a.add_image("n1", PNG_A, 100);
            a.sync_notes(1_000);
            b.sync_notes(2_000);
            // A removes the picture from the note, but B has not seen that edit: its published note still links it
            a.notes[0].text = "note".into();
            a.notes[0].modified = 3_000;
            let long_after = 90 * 86_400 * 1000;
            age_file(&shared.join("devices").join(&a.io.device).join("attachments").join(&name));
            a.sync_notes(long_after);
            assert!(a.uploaded(&shared, &name), "B's document still links it {ids:?}");
            // B takes the edit; nobody links it any more, so the next run past the grace period removes it
            b.sync_notes(long_after + 1_000);
            assert_eq!(b.notes[0].text, "note");
            a.sync_notes(long_after + 2_000);
            assert!(a.uploaded(&shared, &name), "first seen unlinked: only the time is noted {ids:?}");
            // the link comes back (undo on A) before a week has passed: the clock is dropped
            a.notes[0].text = format!("note\n\n{}", crate::attachments::markdown_link("pic", &name));
            a.notes[0].modified = long_after + 3_000;
            a.sync_notes(long_after + 4 * 86_400 * 1000);
            a.notes[0].text = "note".into();
            a.notes[0].modified = long_after + 4 * 86_400 * 1000 + 1;
            a.sync_notes(long_after + 4 * 86_400 * 1000 + 2);
            a.sync_notes(long_after + 9 * 86_400 * 1000);
            assert!(a.uploaded(&shared, &name), "a fresh clock after the relink {ids:?}");
            a.sync_notes(long_after + 12 * 86_400 * 1000 + 3);
            assert!(!a.uploaded(&shared, &name), "{ids:?}");
            cleanup_dirs(dirs);
        }
    }

    #[test]
    fn a_recent_unlinked_upload_stays_so_an_undo_still_finds_it_and_recovery_never_prunes() {
        let (mut a, _b, dirs) = two_macs(("aa", "zz"));
        let shared = dirs[2].clone();
        let name = a.add_image("n1", PNG_A, 100);
        a.sync_notes(1_000);
        a.notes[0].text = "note".into();
        a.notes[0].modified = 2_000;
        a.sync_notes(3_000);
        assert!(a.uploaded(&shared, &name), "inside the grace period");
        // an old, unlinked file is still kept by a run that starts over from reloaded data
        age_file(&shared.join("devices").join("aa").join("attachments").join(&name));
        mark_recovery(&a.store.root, "notes");
        a.sync_notes(90 * 86_400 * 1000);
        assert!(a.uploaded(&shared, &name), "recovering run");
        a.sync_notes(90 * 86_400 * 1000 + 1);
        assert!(!a.uploaded(&shared, &name));
        cleanup_dirs(dirs);
    }

    #[test]
    fn pruning_waits_when_another_macs_documents_cannot_be_read() {
        let (mut a, mut b, dirs) = two_macs(("aa", "zz"));
        let shared = dirs[2].clone();
        let name = a.add_image("n1", PNG_A, 100);
        a.sync_notes(1_000);
        b.sync_notes(2_000);
        a.notes[0].text = "note".into();
        a.notes[0].modified = 3_000;
        age_file(&shared.join("devices").join("aa").join("attachments").join(&name));
        // B's document is corrupt (half uploaded): it might still link the image
        std::fs::write(shared.join("devices").join("zz").join("notes.json"), b"{ not json").unwrap();
        a.sync_notes(90 * 86_400 * 1000);
        assert!(a.uploaded(&shared, &name));
        cleanup_dirs(dirs);
    }

    #[test]
    fn a_file_of_another_mac_that_cannot_be_read_blocks_pruning_but_a_missing_one_does_not() {
        use std::os::unix::fs::PermissionsExt;
        for ids in ID_ORDERS {
            let (mut a, mut b, dirs) = two_macs(ids);
            let shared = dirs[2].clone();
            let name = a.add_image("n1", PNG_A, 100);
            a.sync_notes(1_000);
            b.sync_notes(2_000);
            a.notes[0].text = "note".into();
            a.notes[0].modified = 3_000;
            age_file(&shared.join("devices").join(&a.io.device).join("attachments").join(&name));
            let theirs = shared.join("devices").join(&b.io.device).join("notes.json");
            std::fs::set_permissions(&theirs, std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::read(&theirs).is_ok() {
                // running as a user that ignores permissions: nothing to test here
                std::fs::set_permissions(&theirs, std::fs::Permissions::from_mode(0o644)).unwrap();
                cleanup_dirs(dirs);
                return;
            }
            let week = 86_400 * 1000;
            let long_after = 90 * week;
            let o = a.sync_notes(long_after);
            assert_eq!(o.corrupt.len(), 1, "an unreadable document is reported {ids:?}");
            a.sync_notes(long_after + 20 * week);
            assert!(a.uploaded(&shared, &name), "never pruned while B's notes cannot be read {ids:?}");
            let root = a.store.root.clone();
            let none_linked = [Note { id: "x".into(), text: "t".into(), created: 0, modified: 0, pinned_at: None, deleted_at: None }];
            assert_eq!(gc_attachments(&root, &none_linked, Some(&shared), 200 * 86_400), 0);
            assert_eq!(gc_attachments(&root, &none_linked, Some(&shared), 300 * 86_400), 0, "{ids:?}");
            assert!(a.has_local(&name));
            // readable again: pruning resumes (two runs: the clock starts, then runs out)
            std::fs::set_permissions(&theirs, std::fs::Permissions::from_mode(0o644)).unwrap();
            b.sync_notes(long_after + 21 * week);
            a.sync_notes(long_after + 22 * week);
            a.sync_notes(long_after + 30 * week);
            assert!(!a.uploaded(&shared, &name), "{ids:?}");
            cleanup_dirs(dirs);
        }
    }

    #[test]
    fn nothing_is_copied_when_sync_is_off_and_oversized_files_are_never_uploaded() {
        let (mut a, _b, dirs) = two_macs(("aa", "zz"));
        let shared = dirs[2].clone();
        let name = a.add_image("n1", PNG_A, 100);
        a.io.enabled.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(sync_domain(&a.io, "notes", &to_items(&a.notes), &Tracker::default(), 1_000).is_err());
        assert!(!shared.join("devices").exists(), "no file was written");
        a.io.enabled.store(true, std::sync::atomic::Ordering::SeqCst);
        // a file over the cap (it cannot come from the editor) stays local
        let huge = "ffffffffffffffffffffffffffffffff.png";
        std::fs::File::create(a.store.root.join("attachments").join(huge)).unwrap().set_len(crate::attachments::MAX_BYTES + 1).unwrap();
        a.notes[0].text.push_str(&format!("\n\n![h](attachments/{huge})"));
        a.notes[0].modified = 2_000;
        a.sync_notes(3_000);
        assert!(a.uploaded(&shared, &name));
        assert!(!a.uploaded(&shared, huge));
        cleanup_dirs(dirs);
    }

    #[test]
    fn a_third_mac_that_joins_later_gets_the_image_from_the_mac_that_has_it() {
        for ids in ID_ORDERS {
            let (mut a, mut b, mut dirs) = two_macs(ids);
            let shared = dirs[2].clone();
            let name = a.add_image("n1", PNG_A, 100);
            a.sync_notes(1_000);
            b.sync_notes(2_000);
            let dc = tmp("c");
            let mut c = Mac::new(&dc, &shared);
            c.io.device = "mm".into();
            c.sync_notes(3_000);
            assert!(c.has_local(&name), "{ids:?}");
            assert!(!c.uploaded(&shared, &name) && !b.uploaded(&shared, &name));
            dirs.push(dc);
            cleanup_dirs(dirs);
        }
    }

    #[test]
    fn local_gc_keeps_what_local_or_other_macs_notes_link_and_does_nothing_when_it_cannot_be_sure() {
        let (mut a, mut b, dirs) = two_macs(("aa", "zz"));
        let shared = dirs[2].clone();
        let mine = a.add_image("n1", PNG_A, 100);
        let theirs = b.add_image("n2", PNG_B, 100);
        let orphan = crate::attachments::store(&a.store.root, &[0xff, 0xd8, 0xff, 0xe0, 7, 7], Some("jpg")).unwrap().name;
        a.sync_notes(1_000);
        b.sync_notes(2_000);
        a.sync_notes(3_000);
        let old = |m: &Mac, n: &str| age_file(&m.store.root.join("attachments").join(n));
        for n in [&mine, &theirs, &orphan] {
            old(&a, n);
        }
        let now = 90 * 86_400;
        let root = a.store.root.clone();
        // B's note is not in A's list (say it is being merged) but its published document links the image
        let only_mine: Vec<Note> = a.notes.iter().filter(|n| n.id == "n1").cloned().collect();
        let week = 8 * 86_400;
        assert_eq!(gc_attachments(&root, &only_mine, Some(&shared), now), 0, "first sight of an unlinked file only notes the time");
        assert!(a.has_local(&orphan));
        assert_eq!(gc_attachments(&root, &only_mine, Some(&shared), now + week), 1);
        assert!(a.has_local(&mine) && a.has_local(&theirs) && !a.has_local(&orphan));
        // without sync the image only B's document links is not protected: local notes decide
        old(&a, &theirs);
        assert_eq!(gc_attachments(&root, &only_mine, None, now + week), 0);
        assert_eq!(gc_attachments(&root, &only_mine, None, now + 2 * week), 1);
        assert!(!a.has_local(&theirs));
        // never with no notes, while a recovery is pending, or when another Mac's notes are unreadable
        old(&a, &mine);
        let now = now + 10 * week;
        assert_eq!(gc_attachments(&root, &[], None, now), 0);
        mark_recovery(&root, "notes");
        assert_eq!(gc_attachments(&root, &only_mine[..0], None, now), 0);
        clear_recovery(&root, "notes");
        std::fs::write(shared.join("devices").join("zz").join("notes.json"), b"{ not json").unwrap();
        let other: Vec<Note> =
            vec![Note { id: "x".into(), text: "no images".into(), created: 0, modified: 0, pinned_at: None, deleted_at: None }];
        assert_eq!(gc_attachments(&root, &other, Some(&shared), now), 0);
        assert!(a.has_local(&mine));
        assert_eq!(gc_attachments(&root, &other, None, now), 0);
        assert_eq!(gc_attachments(&root, &other, None, now + week), 1, "sync off: only local notes count");
        assert!(!a.has_local(&mine));
        cleanup_dirs(dirs);
    }

    #[test]
    fn clipboard_normalize_applies_retention_dedupes_and_keeps_pins() {
        let text = |id: &str, c: &str, at: i64, pinned: bool| ClipEntry {
            id: id.into(),
            kind: ClipKind::Text,
            content: c.into(),
            title: None,
            copied_at: at,
            pinned,
            source_app: None,
            times_copied: 1,
            width: 0,
            height: 0,
        };
        let list = vec![
            text("a", "same", 600, false),
            text("b", "same", 900, false),
            text("c", "old", 1, false),
            text("d", "oldpinned", 1, true),
            text("e", "tie", 800, false),
            text("f", "tie", 800, false),
        ];
        let out = clipboard_normalize(list.clone(), 1_000, Some(500));
        let ids: Vec<_> = out.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["b", "d", "f"]);
        let all = clipboard_normalize(list.clone(), 1_000, None);
        assert_eq!(all.len(), 4);
    }

    #[test]
    fn a_pin_survives_when_copies_of_the_same_entry_are_merged() {
        let mk = |id: &str, at: i64, pinned: bool| ClipEntry {
            id: id.into(),
            kind: ClipKind::Text,
            content: "same".into(),
            title: None,
            copied_at: at,
            pinned,
            source_app: None,
            times_copied: 1,
            width: 0,
            height: 0,
        };
        let out = clipboard_normalize(vec![mk("old", 10, true), mk("new", 20, false)], 40, Some(50));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id, "new");
        assert!(out[0].pinned, "pinned on any Mac stays pinned");
        // an old pinned copy is not lost to the retention either
        let out = clipboard_normalize(vec![mk("old", 1, true), mk("new", 90, false)], 1_000, Some(50));
        assert!(out.iter().all(|e| e.pinned) && out.len() == 1);
    }

    static DOWNLOADS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    static KILL_SWITCH: std::sync::Mutex<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>> = std::sync::Mutex::new(None);

    fn record_download(p: &Path) {
        DOWNLOADS.lock().unwrap().push(p.to_path_buf());
    }

    fn download_then_turn_sync_off(p: &Path) {
        record_download(p);
        if let Some(f) = KILL_SWITCH.lock().unwrap().as_ref() {
            f.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[test]
    fn icloud_placeholders_request_a_download_and_are_counted() {
        let (da, shared) = (tmp("a"), tmp("shared"));
        let mut a = Mac::new(&da, &shared);
        a.io.download = record_download;
        let other = shared.join("devices").join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join(".snippets.json.icloud"), b"placeholder").unwrap();
        let o = sync_domain(&a.io, "snippets", &[], &Tracker::default(), 1).unwrap();
        assert_eq!(o.downloading, 1);
        assert!(DOWNLOADS.lock().unwrap().iter().any(|p| p.ends_with("other/snippets.json")));
        // an image that is still a placeholder is requested too
        let other_images = other.join("clipboard-images");
        std::fs::create_dir_all(&other_images).unwrap();
        std::fs::write(other_images.join(".pic.png.icloud"), b"placeholder").unwrap();
        let entry = image_entry("c1", "pic.png", 5);
        let doc = DeviceDoc {
            device: "other".into(),
            items: [(
                "c1".to_string(),
                sync::Record {
                    modified: 9,
                    deleted: false,
                    value: Some(serde_json::to_value(&entry).unwrap()),
                    pristine: false,
                    adopted: false,
                },
            )]
            .into(),
            ..Default::default()
        };
        std::fs::write(other.join("clipboard.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
        let o = sync_domain(&a.io, "clipboard", &[], &Tracker::default(), 2).unwrap();
        assert_eq!(o.downloading, 1);
        assert!(DOWNLOADS.lock().unwrap().iter().any(|p| p.ends_with("other/clipboard-images/pic.png")));
        for d in [da, shared] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn a_run_does_not_write_once_sync_is_turned_off() {
        let (da, shared) = (tmp("a"), tmp("shared"));
        let mut a = Mac::new(&da, &shared);
        a.io.enabled.store(false, std::sync::atomic::Ordering::SeqCst);
        a.snippets = vec![snip("s1", "one")];
        assert!(sync_domain(&a.io, "snippets", &to_items(&a.snippets), &Tracker::default(), 1).is_err());
        assert!(!shared.join("devices").exists(), "nothing written while off");
        // turned off in the middle of a run (while a placeholder download is requested): no image copy
        a.io.enabled.store(true, std::sync::atomic::Ordering::SeqCst);
        a.io.download = download_then_turn_sync_off;
        *KILL_SWITCH.lock().unwrap() = Some(a.io.enabled.clone());
        let other = shared.join("devices").join("other");
        std::fs::create_dir_all(other.join("clipboard-images")).unwrap();
        std::fs::write(other.join("clipboard-images").join("pic.png"), b"PNG").unwrap();
        let other2 = shared.join("devices").join("other2");
        std::fs::create_dir_all(&other2).unwrap();
        std::fs::write(other2.join(".clipboard.json.icloud"), b"x").unwrap();
        let doc = DeviceDoc {
            device: "other".into(),
            items: [(
                "c1".to_string(),
                sync::Record {
                    modified: 9,
                    deleted: false,
                    value: Some(serde_json::to_value(image_entry("c1", "pic.png", 5)).unwrap()),
                    pristine: false,
                    adopted: false,
                },
            )]
            .into(),
            ..Default::default()
        };
        std::fs::write(other.join("clipboard.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
        // the run reads documents (placeholder download turns sync off), then must not copy the image
        let _ = sync_domain(&a.io, "clipboard", &[], &Tracker::default(), 2);
        // the switch was only pulled after the document write; the image copy is the next write
        assert!(!a.store.images_dir().join("pic.png").exists(), "no image copied after sync was turned off");
        *KILL_SWITCH.lock().unwrap() = None;
        for d in [da, shared] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn a_copied_data_folder_gets_a_new_device_id_and_a_known_one_stays() {
        let (one, two) = (tmp("mac1"), tmp("mac2"));
        let id = device_id_with(&one, Some("HW-1"));
        assert_eq!(device_id_with(&one, Some("HW-1")), id, "stable on the same Mac");
        // Migration Assistant / a restored backup: the folder and its id file arrive on another Mac
        std::fs::copy(one.join("sync-device-id"), {
            std::fs::create_dir_all(&two).unwrap();
            two.join("sync-device-id")
        })
        .unwrap();
        let moved = device_id_with(&two, Some("HW-2"));
        assert_ne!(moved, id);
        assert_eq!(device_id_with(&two, Some("HW-2")), moved);
        // ioreg unreadable: keep what is stored
        assert_eq!(device_id_with(&two, None), moved);
        // an id file from before the hardware binding is adopted, not replaced
        std::fs::write(one.join("sync-device-id"), "legacy-id\n").unwrap();
        assert_eq!(device_id_with(&one, Some("HW-1")), "legacy-id");
        assert_eq!(device_id_with(&one, Some("HW-1")), "legacy-id");
        for d in [one, two] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn an_id_file_that_cannot_be_written_gives_a_stable_fallback_not_a_new_id_per_run() {
        let dir = tmp("ro");
        let blocker = dir.join("file");
        std::fs::write(&blocker, b"x").unwrap();
        let data = blocker.join("data"); // a folder below a regular file: nothing can be created there
        let first = device_id_with(&data, Some("HW-1"));
        assert_eq!(device_id_with(&data, Some("HW-1")), first);
        assert_eq!(device_id_with(&data, None), device_id_with(&data, None));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn domain_names_map_to_files() {
        for d in DOMAINS {
            assert_eq!(domain_of_file(domain_file(d)), Some(d));
        }
        assert_eq!(domain_file("themes"), "themes.json");
        assert_eq!(domain_of_file("frecency.json"), None);
    }

    /// Owner decisions round 1 (sync review): logical clock, conflict copies, compact documents.
    mod owner_decisions {
        use super::*;

        fn note(id: &str, text: &str, modified: i64) -> Note {
            Note { id: id.into(), text: text.into(), created: modified, modified, pinned_at: None, deleted_at: None }
        }

        fn names(m: &Mac) -> Vec<String> {
            m.snippets.iter().map(|s| s.name.clone()).collect()
        }

        fn rename(m: &mut Mac, id: &str, name: &str) {
            m.snippets.iter_mut().find(|s| s.id == id).unwrap().name = name.into();
        }

        fn cleanup(dirs: &[&PathBuf]) {
            for d in dirs {
                let _ = std::fs::remove_dir_all(d);
            }
        }

        /// Both Macs hold s1 "one" (B's clock is `ahead` ms in front of A's).
        fn skewed(ahead: i64) -> (PathBuf, PathBuf, PathBuf, Mac, Mac) {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.snippets = vec![snip("s1", "one")];
            a.sync(1_000);
            b.sync(1_500);
            rename(&mut b, "s1", "B edit");
            b.sync(1_600 + ahead); // stamped with B's fast clock
            a.sync(2_000);
            assert_eq!(names(&a), ["B edit"], "A adopted B's edit");
            (da, db, shared, a, b)
        }

        #[test]
        fn an_edit_made_after_seeing_a_newer_stamp_still_wins_when_this_macs_clock_is_behind() {
            for ahead in [3_600_000, 4_102_444_800_000] {
                // one hour of skew, and an absurd stamp from the year 2100
                let (da, db, shared, mut a, mut b) = skewed(ahead);
                rename(&mut a, "s1", "A edit");
                a.sync(3_000); // A's clock says 3 s, B's edit is stamped far ahead
                b.sync(2_000 + ahead);
                a.sync(4_000);
                assert_eq!(names(&b), ["A edit"], "B receives A's later edit (ahead={ahead})");
                assert_eq!(names(&a), ["A edit"], "A keeps its edit (ahead={ahead})");
                cleanup(&[&da, &db, &shared]);
            }
        }

        #[test]
        fn a_deletion_made_after_seeing_a_newer_stamp_still_wins_when_this_macs_clock_is_behind() {
            let (da, db, shared, mut a, mut b) = skewed(3_600_000);
            a.snippets.clear();
            a.sync(3_000);
            b.sync(3_600_000 + 2_000);
            a.sync(4_000);
            assert!(b.snippets.is_empty(), "the deletion reaches B: {:?}", names(&b));
            assert!(a.snippets.is_empty(), "and the item does not come back on A: {:?}", names(&a));
            cleanup(&[&da, &db, &shared]);
        }

        fn two_notes_macs() -> (PathBuf, PathBuf, PathBuf, Mac, Mac) {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.notes = vec![note("n1", "Plan\nbase", 100)];
            a.sync_notes(1_000);
            b.sync_notes(1_500);
            assert_eq!(b.notes.len(), 1);
            (da, db, shared, a, b)
        }

        fn copies(m: &Mac) -> Vec<&Note> {
            m.notes.iter().filter(|n| n.id != "n1").collect()
        }

        #[test]
        fn two_edits_of_one_note_keep_the_older_text_as_a_conflict_copy_on_both_macs() {
            // the Mac that edited later (B) wins; A's text survives as a copy, once, on both Macs
            let (da, db, shared, mut a, mut b) = two_notes_macs();
            a.notes[0].text = "Plan\nA's edit".into();
            a.sync_notes(2_000);
            b.notes[0].text = "Plan\nB's edit".into();
            let o = b.sync_notes(3_000);
            assert_eq!(o.conflicts, 1, "one conflict reported for the toast");
            assert_eq!(b.notes.iter().find(|n| n.id == "n1").unwrap().text, "Plan\nB's edit");
            assert_eq!(copies(&b).len(), 1, "B keeps A's text as a copy: {:?}", b.notes);
            assert!(copies(&b)[0].text.starts_with("Plan (conflict copy from "), "{}", copies(&b)[0].text);
            assert!(copies(&b)[0].text.ends_with("\nA's edit"));
            let o = a.sync_notes(4_000);
            assert_eq!(o.conflicts, 0, "A is not told again");
            b.sync_notes(5_000);
            a.sync_notes(6_000);
            for m in [&a, &b] {
                assert_eq!(m.notes.len(), 2, "exactly one copy, no duplicates: {:?}", m.notes);
                assert_eq!(m.notes.iter().find(|n| n.id == "n1").unwrap().text, "Plan\nB's edit");
                assert_eq!(copies(m)[0].text, copies(&b)[0].text);
            }
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn the_losing_local_text_is_kept_as_a_copy_when_the_other_macs_edit_is_newer() {
            let (da, db, shared, mut a, mut b) = two_notes_macs();
            a.notes[0].text = "Plan\nA's edit".into();
            a.sync_notes(2_000);
            b.notes[0].text = "Plan\nB's edit".into();
            b.sync_notes(1_800); // B's clock is behind A's
            assert_eq!(b.notes.iter().find(|n| n.id == "n1").unwrap().text, "Plan\nA's edit");
            assert_eq!(copies(&b).len(), 1, "B's own text is kept: {:?}", b.notes);
            assert!(copies(&b)[0].text.ends_with("\nB's edit"));
            a.sync_notes(4_000);
            assert_eq!(a.notes.len(), 2);
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn an_edit_made_after_receiving_the_other_edit_is_not_a_conflict() {
            let (da, db, shared, mut a, mut b) = two_notes_macs();
            a.notes[0].text = "Plan\nA's edit".into();
            a.sync_notes(2_000);
            let o = b.sync_notes(2_500);
            assert_eq!(o.conflicts, 0);
            b.notes[0].text = "Plan\nB after A".into();
            let o = b.sync_notes(3_000);
            assert_eq!(o.conflicts, 0);
            a.sync_notes(4_000);
            assert_eq!((a.notes.len(), b.notes.len()), (1, 1), "no copy: {:?}", a.notes);
            assert_eq!(a.notes[0].text, "Plan\nB after A");
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn the_copy_names_the_mac_that_wrote_the_lost_text() {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.io.name = Some("Studio Mac".into());
            b.io.name = Some("Laptop".into());
            a.notes = vec![note("n1", "Plan\nbase", 100)];
            a.sync_notes(1_000);
            b.sync_notes(1_500);
            a.notes[0].text = "Plan\nA's edit".into();
            a.sync_notes(2_000);
            b.notes[0].text = "Plan\nB's edit".into();
            b.sync_notes(3_000);
            assert_eq!(copies(&b)[0].text, "Plan (conflict copy from Studio Mac)\nA's edit");
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn a_conflict_is_found_again_when_the_merge_could_not_be_applied() {
            // typing in the note keeps the app from applying the merge: the next run still sees it
            let (da, db, shared, mut a, mut b) = two_notes_macs();
            a.notes[0].text = "Plan\nA's edit".into();
            a.sync_notes(2_000);
            b.notes[0].text = "Plan\nB's edit".into();
            let d = &b.store.root;
            let o = sync_domain(&b.io, "notes", &to_items(&b.notes), &load_tracker(d, "notes"), 3_000).unwrap();
            assert_eq!(o.conflicts, 1);
            save_tracker(d, "notes", &o.tracker_published).unwrap(); // not applied
            let o = sync_domain(&b.io, "notes", &to_items(&b.notes), &load_tracker(d, "notes"), 4_000).unwrap();
            assert_eq!(o.conflicts, 1, "found again");
            let kept: Vec<_> = o.merged.unwrap().into_iter().filter(|(id, _)| id != "n1").collect();
            assert_eq!(kept.len(), 1);
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn editing_twice_while_the_other_mac_sleeps_is_not_a_conflict() {
            let (da, db, shared, mut a, b) = two_notes_macs();
            a.notes[0].text = "Plan\nfirst edit".into();
            a.sync_notes(2_000);
            a.notes[0].text = "Plan\nsecond edit".into();
            let o = a.sync_notes(3_000); // B's document still holds the base text
            assert_eq!(o.conflicts, 0, "no toast");
            a.sync_notes(4_000);
            assert_eq!(a.notes.len(), 1, "no conflict copy: {:?}", a.notes);
            assert_eq!(a.notes[0].text, "Plan\nsecond edit");
            let _ = b;
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn an_edit_that_icloud_delivers_late_is_still_a_conflict_when_the_other_mac_edited_twice() {
            let (da, db, shared, mut a, mut b) = two_notes_macs();
            a.notes[0].text = "Plan\nA's edit".into();
            a.sync_notes(1_500);
            // iCloud has not delivered A's document to B yet
            let doc = a.dir_file("notes");
            let held = doc.with_extension("held");
            std::fs::rename(&doc, &held).unwrap();
            b.notes[0].text = "Plan\nB edit 1".into();
            b.sync_notes(2_000);
            b.notes[0].text = "Plan\nB edit 2".into();
            std::fs::rename(&held, &doc).unwrap();
            let o = b.sync_notes(3_000);
            assert_eq!(o.conflicts, 1, "A's text must not be lost");
            assert_eq!(copies(&b).len(), 1, "{:?}", b.notes);
            assert!(copies(&b)[0].text.ends_with("\nA's edit"));
            assert_eq!(b.notes.iter().find(|n| n.id == "n1").unwrap().text, "Plan\nB edit 2");
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn trackers_without_a_base_compare_with_their_own_time_as_before() {
            let (da, db, shared, mut a, b) = two_notes_macs();
            let strip = |m: &Mac| {
                let mut t = load_tracker(&m.store.root, "notes");
                for i in t.items.values_mut() {
                    i.base = None;
                }
                save_tracker(&m.store.root, "notes", &t).unwrap();
            };
            strip(&a);
            a.notes[0].text = "Plan\nfirst edit".into();
            a.sync_notes(2_000);
            a.notes[0].text = "Plan\nsecond edit".into();
            let o = a.sync_notes(3_000);
            assert_eq!(o.conflicts, 0);
            assert_eq!(a.notes.len(), 1);
            let _ = b;
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn a_conflict_copy_of_trashed_text_stays_in_the_trash() {
            let (da, db, shared, mut a, mut b) = two_notes_macs();
            a.notes[0].text = "Plan\nA's trashed edit".into();
            a.notes[0].deleted_at = Some(1_900);
            a.sync_notes(2_000);
            b.notes[0].text = "Plan\nB's edit".into();
            b.sync_notes(3_000);
            assert_eq!(copies(&b).len(), 1, "{:?}", b.notes);
            assert!(copies(&b)[0].deleted_at.is_some(), "not a live note: {:?}", copies(&b)[0]);
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn a_document_that_is_only_in_the_cloud_is_requested_and_this_mac_writes_nothing() {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.snippets = vec![snip("s1", "one")];
            a.sync(1_000);
            b.snippets = vec![snip("s1", "one")];
            b.sync(1_500);
            let own = b.dir_file("snippets");
            let before = std::fs::read(&own).unwrap();
            DATALESS.lock().unwrap().push(own.clone());
            b.io.dataless = in_cloud_only;
            b.io.download = request;
            // the tracker was lost and the data holds nothing: running now would rebuild without the document
            std::fs::remove_file(b.store.root.join("sync-state").join("snippets.json")).unwrap();
            let o = sync_domain(&b.io, "snippets", &[], &load_tracker(&b.store.root, "snippets"), 2_000).unwrap();
            assert_eq!(o.downloading, 1);
            assert!(o.merged.is_none() && o.applied_doc.is_none());
            assert!(REQUESTED.lock().unwrap().contains(&own), "iCloud was asked for it");
            assert_eq!(std::fs::read(&own).unwrap(), before, "nothing written");
            DATALESS.lock().unwrap().retain(|p| p != &own);
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn a_same_size_rewrite_with_the_same_modification_time_is_read_again() {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.snippets = vec![snip("s1", "one")];
            a.sync(1_000);
            let first = b.io.read_docs("snippets");
            assert_eq!(first.docs[0].items["s1"].value.as_ref().unwrap()["text"], "text of one");
            let p = a.dir_file("snippets");
            let mtime = std::fs::metadata(&p).unwrap().modified().unwrap();
            let bytes = std::fs::read(&p).unwrap();
            let changed = String::from_utf8(bytes).unwrap().replace("text of one", "text of two");
            std::fs::write(&p, changed).unwrap();
            std::fs::OpenOptions::new().write(true).open(&p).unwrap().set_modified(mtime).unwrap();
            let again = b.io.read_docs("snippets");
            assert_eq!(again.docs[0].items["s1"].value.as_ref().unwrap()["text"], "text of two", "the rewrite was missed");
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn only_our_own_old_temp_files_are_removed() {
            let dir = tmp("temps");
            let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
            let mk = |name: &str, age: Option<std::time::SystemTime>| {
                let p = dir.join(name);
                std::fs::write(&p, b"x").unwrap();
                if let Some(t) = age {
                    std::fs::OpenOptions::new().write(true).open(&p).unwrap().set_modified(t).unwrap();
                }
                p
            };
            let hex = "0123456789abcdef0123456789abcdef";
            let stale = mk(&format!(".notes.json.{hex}.tmp"), Some(old));
            let fresh = mk(&format!(".snippets.json.{hex}.tmp"), None);
            let foreign = mk("keep.tmp", Some(old));
            let dotted = mk(".something.tmp", Some(old));
            let data = mk("notes.json", Some(old));
            cleanup_stale_temp_files(&[dir.as_path()], std::time::Duration::from_secs(600));
            assert!(!stale.exists(), "old temp of ours removed");
            assert!(fresh.exists() && foreign.exists() && dotted.exists() && data.exists());
            cleanup(&[&dir]);
        }

        #[test]
        fn marking_a_recovery_is_durable_and_leaves_no_temp_file() {
            let dir = tmp("marker");
            mark_recovery(&dir, "notes");
            assert!(needs_recovery(&dir, "notes"));
            let junk: Vec<_> = std::fs::read_dir(dir.join("sync-state")).unwrap().flatten().map(|e| e.file_name()).collect();
            assert_eq!(junk.len(), 1, "{junk:?}");
            cleanup(&[&dir]);
        }

        static DATALESS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
        static REQUESTED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

        fn in_cloud_only(p: &Path) -> bool {
            DATALESS.lock().unwrap().iter().any(|d| d == p)
        }

        fn request(p: &Path) {
            REQUESTED.lock().unwrap().push(p.to_path_buf());
        }

        #[test]
        fn a_document_that_is_only_in_the_cloud_is_requested_and_not_read() {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.snippets = vec![snip("s1", "one")];
            a.sync(1_000);
            let doc = a.dir_file("snippets");
            DATALESS.lock().unwrap().push(doc.clone());
            b.io.dataless = in_cloud_only;
            b.io.download = request;
            let d = &b.store.root;
            let o = sync_domain(&b.io, "snippets", &[], &load_tracker(d, "snippets"), 2_000).unwrap();
            assert_eq!(o.downloading, 1, "counted as downloading");
            assert!(REQUESTED.lock().unwrap().contains(&doc), "iCloud was asked for it");
            assert_eq!(b.io.doc_reads(), 0, "and the file was not read (a read would block until it arrives)");
            assert!(o.merged.as_ref().is_none_or(|m| m.iter().all(|(id, _)| id != "s1")));
            // once it is downloaded the next run merges it
            DATALESS.lock().unwrap().retain(|p| p != &doc);
            let o = sync_domain(&b.io, "snippets", &[], &o.tracker_published, 3_000).unwrap();
            assert_eq!(o.downloading, 0);
            assert!(o.merged.unwrap().iter().any(|(id, _)| id == "s1"));
            b.sync(4_000);
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn documents_are_written_compact_and_a_v060_document_still_merges() {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.snippets = vec![snip("s1", "one")];
            a.sync(1_000);
            let bytes = std::fs::read(a.dir_file("snippets")).unwrap();
            assert!(!bytes.contains(&b'\n'), "compact JSON: {}", String::from_utf8_lossy(&bytes));
            // a document as a v0.6.0 build wrote it (pretty printed, no newer fields)
            let old = r#"{
  "device": "zz",
  "items": {
    "s9": {"modified": 5000, "value": {"id": "s9", "name": "from 0.6.0", "text": "t", "keyword": "", "tags": []}},
    "s1": {"modified": 6000, "deleted": true}
  },
  "first_sync_at": 1
}"#;
            std::fs::create_dir_all(shared.join("devices").join("zz")).unwrap();
            std::fs::write(shared.join("devices").join("zz").join("snippets.json"), old).unwrap();
            a.sync(7_000);
            assert_eq!(names(&a), ["from 0.6.0"], "the old document is merged: s9 added, s1 deleted");
            // and an older build reads what this build writes: the v0.6.0 document type
            #[derive(serde::Deserialize)]
            #[allow(dead_code)]
            struct OldRecord {
                modified: i64,
                #[serde(default)]
                deleted: bool,
                #[serde(default)]
                value: Option<Value>,
                #[serde(default)]
                pristine: bool,
                #[serde(default)]
                adopted: bool,
            }
            #[derive(serde::Deserialize)]
            #[allow(dead_code)]
            struct OldDoc {
                device: String,
                items: std::collections::BTreeMap<String, OldRecord>,
                #[serde(default)]
                first_sync_at: Option<i64>,
            }
            let doc: OldDoc = serde_json::from_slice(&std::fs::read(a.dir_file("snippets")).unwrap()).unwrap();
            assert!(doc.items.contains_key("s9"));
            let _ = b;
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn an_unchanged_peer_document_is_not_read_again_and_a_changed_one_is() {
            let (da, db, shared) = (tmp("a"), tmp("b"), tmp("shared"));
            let (mut a, mut b) = (Mac::new(&da, &shared), Mac::new(&db, &shared));
            a.snippets = vec![snip("s1", "one")];
            a.sync(1_000);
            b.sync(2_000);
            let before = b.io.doc_reads();
            b.sync(3_000);
            b.sync(4_000);
            assert_eq!(b.io.doc_reads(), before, "the peer documents were not touched, so they are not read");
            rename(&mut a, "s1", "edited with a longer name");
            a.sync(5_000);
            b.sync(6_000);
            assert!(b.io.doc_reads() > before, "a changed document is read");
            assert_eq!(names(&b), ["edited with a longer name"]);
            cleanup(&[&da, &db, &shared]);
        }

        #[test]
        fn saving_survives_a_leftover_fixed_name_temp_and_leaves_no_temp_files() {
            let dir = tmp("atomic");
            let store = Store::new(&dir);
            // the old fixed temp names (`x.json.tmp`, `x.tmp`) are taken by something else
            std::fs::create_dir_all(dir.join("snippets.json.tmp")).unwrap();
            store.save("snippets.json", &vec![snip("s1", "one")]).expect("a unique temp name is used");
            std::fs::create_dir_all(dir.join("sync-state").join("notes.tmp")).unwrap();
            save_tracker(&dir, "notes", &Tracker::default()).expect("a unique temp name is used");
            let junk: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.ends_with(".tmp") && n != "snippets.json.tmp")
                .collect();
            assert!(junk.is_empty(), "{junk:?}");
            cleanup(&[&dir]);
        }
    }
}

#[cfg(test)]
#[path = "sync_own_tests.rs"]
mod own_tests;

#[cfg(test)]
#[path = "sync_ack_tests.rs"]
mod ack_tests;

#[cfg(test)]
#[path = "sync_collect_tests.rs"]
mod collect_tests;
