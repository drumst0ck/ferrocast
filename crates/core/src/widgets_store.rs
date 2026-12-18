//! Widget package installer: strict https URL validation, bounded download, safe ZIP validation
//! and atomic replacement inside the Ferrocast-owned widgets extensions directory.
//!
//! Nothing in a package is ever executed during install. Archives are inspected before extraction
//! (names, entry count, sizes, symlinks, local/central name agreement), extracted into a fresh
//! temp directory, verified again on disk, validated through the existing manifest parser, and
//! only then swapped into place with a backup so a failed install never destroys a working copy.

use crate::extensions::manifest;
use crate::storage;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Longest accepted install URL in characters/bytes.
pub const MAX_INSTALL_URL_LEN: usize = 2048;
/// Maximum archive/download size accepted.
pub const MAX_DOWNLOAD_BYTES: u64 = 10 * 1024 * 1024;
/// Maximum number of entries in a widget ZIP archive.
pub const MAX_ARCHIVE_ENTRIES: usize = 200;
/// Maximum total uncompressed bytes accepted from an archive.
pub const MAX_EXTRACTED_BYTES: u64 = 10 * 1024 * 1024;
/// Timeout passed to curl for a widget download.
pub const DOWNLOAD_TIMEOUT_SECS: u64 = 30;

/// What a successful widget package install produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallSummary {
    pub extension_name: String,
    pub title: String,
    pub widgets: Vec<String>,
}

/// Machine-readable install errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
    InvalidUrl,
    DownloadFailed(String),
    ResponseTooLarge,
    TooLarge,
    InvalidZip,
    UnsafeArchive(String),
    InvalidManifest(String),
    NoWidgets,
    MissingEntry(String),
    UnsafeName(String),
    AlreadyInstalled,
    Io(String),
}

impl InstallError {
    /// Concise localized user-facing message. Raw details (download stderr, URLs, paths) are never
    /// included so credentials or query tokens cannot leak into toasts or notifications.
    pub fn user_message(&self) -> String {
        use crate::i18n::{tr, trf};
        match self {
            InstallError::InvalidUrl => tr("Widget install failed: invalid link").into_owned(),
            InstallError::DownloadFailed(_) => tr("Widget install failed: download error").into_owned(),
            InstallError::ResponseTooLarge | InstallError::TooLarge => tr("Widget install failed: package is too large").into_owned(),
            InstallError::InvalidZip => tr("Widget install failed: invalid package").into_owned(),
            InstallError::UnsafeArchive(_) => tr("Widget install failed: unsafe package").into_owned(),
            InstallError::InvalidManifest(_) => tr("Widget install failed: invalid manifest").into_owned(),
            InstallError::NoWidgets => tr("Widget install failed: the package has no widgets").into_owned(),
            InstallError::MissingEntry(name) => trf("Widget install failed: widget entry {name} is missing", &[("name", name)]),
            InstallError::UnsafeName(_) => tr("Widget install failed: invalid extension or widget name").into_owned(),
            InstallError::AlreadyInstalled => {
                tr("Widget install failed: that extension is already installed. Remove it before installing from another source.")
                    .into_owned()
            }
            InstallError::Io(_) => tr("Widget install failed: could not save the extension").into_owned(),
        }
    }
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.user_message())
    }
}

impl std::error::Error for InstallError {}

/// Validate an install URL: strict `https://`, valid non-empty host, no credentials, no control
/// characters or whitespace, bounded length.
pub fn validate_install_url(url: &str) -> Result<(), InstallError> {
    if url.is_empty() || url.len() > MAX_INSTALL_URL_LEN {
        return Err(InstallError::InvalidUrl);
    }
    if url.chars().any(|c| c.is_control() || c.is_whitespace()) || url.contains('\\') {
        return Err(InstallError::InvalidUrl);
    }
    let rest = url.strip_prefix("https://").ok_or(InstallError::InvalidUrl)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.is_empty() || authority.contains('@') {
        return Err(InstallError::InvalidUrl);
    }
    let (host, port) = if authority.starts_with('[') {
        let Some(close) = authority.find(']') else { return Err(InstallError::InvalidUrl) };
        let inside = &authority[1..close];
        if inside.is_empty() || !inside.bytes().all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.') {
            return Err(InstallError::InvalidUrl);
        }
        let after = &authority[close + 1..];
        let port = if after.is_empty() { None } else { Some(after.strip_prefix(':').ok_or(InstallError::InvalidUrl)?) };
        (&authority[..=close], port)
    } else {
        let mut it = authority.split(':');
        let host = it.next().unwrap_or("");
        let port = it.next();
        if it.next().is_some() {
            return Err(InstallError::InvalidUrl);
        }
        (host, port)
    };
    if host.is_empty() {
        return Err(InstallError::InvalidUrl);
    }
    if let Some(port) = port {
        if port.is_empty() || port.len() > 5 || !port.bytes().all(|b| b.is_ascii_digit()) {
            return Err(InstallError::InvalidUrl);
        }
        let n: u16 = port.parse().map_err(|_| InstallError::InvalidUrl)?;
        if n == 0 {
            return Err(InstallError::InvalidUrl);
        }
    }
    if !host.starts_with('[') {
        if host.len() > 253 || host.starts_with('.') || host.ends_with('.') {
            return Err(InstallError::InvalidUrl);
        }
        for label in host.split('.') {
            if label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-') {
                return Err(InstallError::InvalidUrl);
            }
            if !label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return Err(InstallError::InvalidUrl);
            }
        }
    }
    Ok(())
}

/// Build the curl argument vector for `url` writing to stdout, rejecting non-https input.
pub fn curl_download_args(url: &str) -> Result<Vec<String>, InstallError> {
    validate_install_url(url)?;
    Ok(vec![
        "--fail".into(),
        "--silent".into(),
        "--show-error".into(),
        "--location".into(),
        "--proto".into(),
        "=https".into(),
        "--proto-redir".into(),
        "=https".into(),
        "--max-time".into(),
        DOWNLOAD_TIMEOUT_SECS.to_string(),
        "--max-filesize".into(),
        MAX_DOWNLOAD_BYTES.to_string(),
        url.to_string(),
    ])
}

/// Injectable download seam used by [`install_from_url_with`].
pub trait Downloader: Send + Sync {
    fn download(&self, url: &str, output: &Path) -> Result<(), InstallError>;
}

/// Production downloader using `/usr/bin/curl` with https-only redirects, timeout and size cap.
#[derive(Debug, Clone, Copy, Default)]
pub struct CurlDownloader;

enum Capped {
    TooLarge,
    Io(std::io::Error),
}

/// Copy `r` to `w` with a hard byte cap, returning `TooLarge` before writing past `limit`.
fn copy_capped(r: &mut impl std::io::Read, w: &mut impl std::io::Write, limit: u64) -> Result<(), Capped> {
    let mut buf = [0u8; 8192];
    let mut total = 0u64;
    loop {
        let n = r.read(&mut buf).map_err(Capped::Io)?;
        if n == 0 {
            return Ok(());
        }
        total = total.checked_add(n as u64).ok_or(Capped::TooLarge)?;
        if total > limit {
            return Err(Capped::TooLarge);
        }
        w.write_all(&buf[..n]).map_err(Capped::Io)?;
    }
}

impl Downloader for CurlDownloader {
    fn download(&self, url: &str, output: &Path) -> Result<(), InstallError> {
        let args = curl_download_args(url)?;
        let mut child = std::process::Command::new("/usr/bin/curl")
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| InstallError::DownloadFailed(format!("curl could not start: {e}")))?;
        let mut file = fs::File::create(output).map_err(io_err)?;
        let copied = match child.stdout.take() {
            Some(mut stdout) => copy_capped(&mut stdout, &mut file, MAX_DOWNLOAD_BYTES),
            None => Err(Capped::Io(std::io::Error::other("no stdout"))),
        };
        let result = match copied {
            Ok(()) => child.wait().map_err(|e| InstallError::DownloadFailed(format!("curl wait failed: {e}"))).and_then(|st| {
                if st.success() {
                    Ok(())
                } else {
                    let code = st.code().unwrap_or(-1);
                    Err(if code == 63 {
                        InstallError::ResponseTooLarge
                    } else if code == 28 {
                        InstallError::DownloadFailed("timed out".into())
                    } else {
                        InstallError::DownloadFailed(format!("curl exit {code}"))
                    })
                }
            }),
            Err(Capped::TooLarge) => Err(InstallError::ResponseTooLarge),
            Err(Capped::Io(e)) => Err(InstallError::Io(e.to_string())),
        };
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(output);
        }
        result
    }
}

/// Install a widget package from an https ZIP URL into `<data_root>/widgets/<manifest.name>`.
pub fn install_from_url(url: &str, data_root: &Path) -> Result<InstallSummary, InstallError> {
    install_from_url_with(&CurlDownloader, url, data_root)
}

/// Install using an injectable downloader (tests use local fixtures; no network).
pub fn install_from_url_with(downloader: &dyn Downloader, url: &str, data_root: &Path) -> Result<InstallSummary, InstallError> {
    validate_install_url(url)?;
    let temp_root = make_temp_dir(&std::env::temp_dir())?;
    let _guard = DirGuard(temp_root.clone());
    let archive = temp_root.join("package.zip");
    downloader.download(url, &archive)?;
    let meta = fs::metadata(&archive).map_err(io_err)?;
    if meta.len() > MAX_DOWNLOAD_BYTES {
        return Err(InstallError::ResponseTooLarge);
    }
    let bytes = fs::read(&archive).map_err(io_err)?;
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err(InstallError::ResponseTooLarge);
    }
    install_archive(&bytes, data_root, &temp_root, Some(url))
}

/// Install a widget package from local ZIP bytes into `<data_root>/widgets/<manifest.name>`.
pub fn install_from_bytes(bytes: &[u8], data_root: &Path) -> Result<InstallSummary, InstallError> {
    install_from_bytes_in(bytes, data_root, &std::env::temp_dir(), None)
}

/// Install a widget package from a local ZIP file.
pub fn install_from_path(path: &Path, data_root: &Path) -> Result<InstallSummary, InstallError> {
    let meta = fs::metadata(path).map_err(io_err)?;
    if meta.len() > MAX_DOWNLOAD_BYTES {
        return Err(InstallError::ResponseTooLarge);
    }
    let bytes = fs::read(path).map_err(io_err)?;
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err(InstallError::ResponseTooLarge);
    }
    install_from_bytes(&bytes, data_root)
}

fn install_from_bytes_in(bytes: &[u8], data_root: &Path, temp_parent: &Path, source: Option<&str>) -> Result<InstallSummary, InstallError> {
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err(InstallError::ResponseTooLarge);
    }
    let temp_root = make_temp_dir(temp_parent)?;
    let _guard = DirGuard(temp_root.clone());
    install_archive(bytes, data_root, &temp_root, source)
}

fn io_err(e: std::io::Error) -> InstallError {
    InstallError::Io(e.to_string())
}

fn make_temp_dir(parent: &Path) -> Result<PathBuf, InstallError> {
    let p = parent.join(format!("ferrocast-widget-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir(&p).map_err(io_err)?;
    Ok(p)
}

struct DirGuard(PathBuf);

impl Drop for DirGuard {
    fn drop(&mut self) {
        remove_path(&self.0);
    }
}

fn remove_path(p: &Path) {
    if let Ok(meta) = fs::symlink_metadata(p) {
        if meta.is_dir() {
            let _ = fs::remove_dir_all(p);
        } else {
            let _ = fs::remove_file(p);
        }
    }
}

fn install_archive(bytes: &[u8], data_root: &Path, temp_root: &Path, source: Option<&str>) -> Result<InstallSummary, InstallError> {
    validate_zip(bytes)?;
    let archive = temp_root.join("package.zip");
    fs::write(&archive, bytes).map_err(io_err)?;
    let extract = temp_root.join("extract");
    fs::create_dir(&extract).map_err(io_err)?;
    let status = std::process::Command::new("/usr/bin/unzip")
        .arg("-q")
        .arg("-o")
        .arg(&archive)
        .arg("-d")
        .arg(&extract)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| InstallError::Io(format!("cannot run unzip: {e}")))?;
    if !status.success() {
        return Err(InstallError::InvalidZip);
    }
    verify_extracted_tree(&extract)?;
    let base = find_package_root(&extract)?;
    let mut manifest = {
        let json = fs::read_to_string(base.join("package.json")).map_err(|e| InstallError::InvalidManifest(e.to_string()))?;
        manifest::parse_manifest(&json).map_err(InstallError::InvalidManifest)?
    };
    if !crate::widgets::safe_widget_id(&manifest.name) {
        return Err(InstallError::UnsafeName(manifest.name));
    }
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(base.join("package.json")).map_err(|e| InstallError::InvalidManifest(e.to_string()))?)
            .map_err(|e| InstallError::InvalidManifest(e.to_string()))?;
    let raw_widgets = raw.get("widgets").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if raw_widgets.is_empty() {
        return Err(InstallError::NoWidgets);
    }
    for w in &raw_widgets {
        let Some(name) = w.get("name").and_then(|v| v.as_str()) else {
            return Err(InstallError::UnsafeName("widget without name".into()));
        };
        if !crate::widgets::safe_widget_id(name) {
            return Err(InstallError::UnsafeName(name.to_string()));
        }
    }
    if manifest.widgets.is_empty() {
        return Err(InstallError::NoWidgets);
    }
    manifest.dir = base.clone();
    for w in &manifest.widgets {
        if !crate::widgets::safe_widget_id(&w.name) {
            return Err(InstallError::UnsafeName(w.name.clone()));
        }
        let entry = manifest.widget_entry(w).map_err(InstallError::InvalidManifest)?;
        if !entry.is_file() {
            return Err(InstallError::MissingEntry(w.name.clone()));
        }
    }
    let summary = InstallSummary {
        extension_name: manifest.name.clone(),
        title: manifest.title.clone(),
        widgets: manifest.widgets.iter().map(|w| w.name.clone()).collect(),
    };
    install_validated(&base, data_root, &manifest.name, source)?;
    Ok(summary)
}

fn find_package_root(extract: &Path) -> Result<PathBuf, InstallError> {
    if extract.join("package.json").is_file() {
        return Ok(extract.to_path_buf());
    }
    let mut children: Vec<_> = fs::read_dir(extract).map_err(io_err)?.flatten().collect();
    if children.len() == 1 {
        let child = children.pop().expect("one child");
        let p = child.path();
        if p.is_dir() && p.join("package.json").is_file() {
            return Ok(p);
        }
    }
    Err(InstallError::InvalidManifest("package.json missing".into()))
}

fn verify_extracted_tree(extract: &Path) -> Result<(), InstallError> {
    let base = extract.canonicalize().map_err(io_err)?;
    let mut files = 0usize;
    let mut total = 0u64;
    let mut stack = vec![extract.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = fs::read_dir(&dir).map_err(io_err)?;
        for e in rd {
            let e = e.map_err(io_err)?;
            let ft = e.file_type().map_err(io_err)?;
            let path = e.path();
            if ft.is_symlink() {
                return Err(InstallError::UnsafeArchive("symlink extracted".into()));
            }
            if ft.is_dir() {
                let real = path.canonicalize().map_err(io_err)?;
                if !real.starts_with(&base) {
                    return Err(InstallError::UnsafeArchive("path escaped temp dir".into()));
                }
                stack.push(path);
            } else if ft.is_file() {
                let real = path.canonicalize().map_err(io_err)?;
                if !real.starts_with(&base) {
                    return Err(InstallError::UnsafeArchive("path escaped temp dir".into()));
                }
                files += 1;
                if files > MAX_ARCHIVE_ENTRIES {
                    return Err(InstallError::TooLarge);
                }
                let len = e.metadata().map_err(io_err)?.len();
                total = total.checked_add(len).ok_or(InstallError::TooLarge)?;
                if total > MAX_EXTRACTED_BYTES {
                    return Err(InstallError::TooLarge);
                }
            } else {
                return Err(InstallError::UnsafeArchive("special extracted file".into()));
            }
        }
    }
    Ok(())
}

fn source_binding_path(data_root: &Path, name: &str) -> PathBuf {
    data_root.join("extensions").join("widget-sources").join(format!("{name}.url"))
}

fn install_validated(base: &Path, data_root: &Path, name: &str, source: Option<&str>) -> Result<(), InstallError> {
    let parent = storage::widgets_extensions_dir(data_root);
    fs::create_dir_all(&parent).map_err(io_err)?;
    let binding = source_binding_path(data_root, name);
    if parent.join(name).exists() && source.is_none_or(|s| fs::read_to_string(&binding).ok().as_deref() != Some(s)) {
        return Err(InstallError::AlreadyInstalled);
    }
    let staging = parent.join(format!(".install-{}", uuid::Uuid::new_v4().simple()));
    let _staging_guard = DirGuard(staging.clone());
    copy_tree(base, &staging)?;
    let target = parent.join(name);
    let backup = parent.join(format!(".backup-{}", uuid::Uuid::new_v4().simple()));
    let _backup_guard = DirGuard(backup.clone());
    let had_existing = target.exists();
    if had_existing {
        fs::rename(&target, &backup).map_err(io_err)?;
    }
    if let Err(e) = fs::rename(&staging, &target) {
        if had_existing {
            let _ = fs::rename(&backup, &target);
        }
        return Err(io_err(e));
    }
    if had_existing {
        remove_path(&backup);
    }
    if let Some(src) = source {
        storage::write_durable(&binding, src.as_bytes()).map_err(|e| InstallError::Io(e.to_string()))?;
    }
    Ok(())
}

fn copy_tree(src: &Path, dst: &Path) -> Result<(), InstallError> {
    let meta = fs::symlink_metadata(src).map_err(io_err)?;
    if meta.file_type().is_symlink() {
        return Err(InstallError::UnsafeArchive("symlink in package".into()));
    }
    if meta.is_dir() {
        fs::create_dir_all(dst).map_err(io_err)?;
        for e in fs::read_dir(src).map_err(io_err)? {
            let e = e.map_err(io_err)?;
            copy_tree(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else if meta.is_file() {
        fs::copy(src, dst).map_err(io_err)?;
        Ok(())
    } else {
        Err(InstallError::UnsafeArchive("special file in package".into()))
    }
}

fn read_u16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn read_u32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn validate_entry_name(name: &str) -> Result<(), InstallError> {
    if name.is_empty() || name.len() > 1024 {
        return Err(InstallError::UnsafeArchive("invalid entry name".into()));
    }
    if name.starts_with('/') || name.contains('\\') {
        return Err(InstallError::UnsafeArchive(format!("unsafe entry {name}")));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(InstallError::UnsafeArchive("control character in entry name".into()));
    }
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    if trimmed.is_empty() {
        return Err(InstallError::UnsafeArchive("invalid entry name".into()));
    }
    for comp in trimmed.split('/') {
        if comp.is_empty() || comp == "." || comp == ".." || comp.len() > 255 {
            return Err(InstallError::UnsafeArchive(format!("unsafe entry {name}")));
        }
    }
    Ok(())
}

fn validate_zip(bytes: &[u8]) -> Result<(), InstallError> {
    if bytes.len() < 22 {
        return Err(InstallError::InvalidZip);
    }
    let min = bytes.len().saturating_sub(22 + 65535);
    let mut eocd = None;
    for pos in (min..=bytes.len() - 22).rev() {
        if read_u32(bytes, pos) == Some(0x0605_4b50) {
            let comment = read_u16(bytes, pos + 20).unwrap_or(1) as usize;
            if pos + 22 + comment == bytes.len() {
                eocd = Some(pos);
                break;
            }
        }
    }
    let pos = eocd.ok_or(InstallError::InvalidZip)?;
    let disk = read_u16(bytes, pos + 4).ok_or(InstallError::InvalidZip)?;
    let cd_disk = read_u16(bytes, pos + 6).ok_or(InstallError::InvalidZip)?;
    let entries_disk = read_u16(bytes, pos + 8).ok_or(InstallError::InvalidZip)?;
    let entries = read_u16(bytes, pos + 10).ok_or(InstallError::InvalidZip)?;
    let cd_size = read_u32(bytes, pos + 12).ok_or(InstallError::InvalidZip)?;
    let cd_offset = read_u32(bytes, pos + 16).ok_or(InstallError::InvalidZip)?;
    if disk != 0 || cd_disk != 0 || entries_disk != entries {
        return Err(InstallError::InvalidZip);
    }
    if entries == u16::MAX || cd_size == u32::MAX || cd_offset == u32::MAX {
        return Err(InstallError::InvalidZip);
    }
    if entries as usize > MAX_ARCHIVE_ENTRIES {
        return Err(InstallError::TooLarge);
    }
    let cd_start = cd_offset as usize;
    let cd_end = cd_start.checked_add(cd_size as usize).ok_or(InstallError::InvalidZip)?;
    if cd_end > pos || cd_end > bytes.len() {
        return Err(InstallError::InvalidZip);
    }
    let mut p = cd_start;
    let mut names = HashSet::new();
    let mut total_uncomp = 0u64;
    let mut total_comp = 0u64;
    for _ in 0..entries {
        if p.checked_add(46).is_none_or(|e| e > bytes.len()) || read_u32(bytes, p) != Some(0x0201_4b50) {
            return Err(InstallError::InvalidZip);
        }
        let flags = read_u16(bytes, p + 8).ok_or(InstallError::InvalidZip)?;
        let method = read_u16(bytes, p + 10).ok_or(InstallError::InvalidZip)?;
        let comp = read_u32(bytes, p + 20).ok_or(InstallError::InvalidZip)? as u64;
        let uncomp = read_u32(bytes, p + 24).ok_or(InstallError::InvalidZip)? as u64;
        let name_len = read_u16(bytes, p + 28).ok_or(InstallError::InvalidZip)? as usize;
        let extra_len = read_u16(bytes, p + 30).ok_or(InstallError::InvalidZip)? as usize;
        let comment_len = read_u16(bytes, p + 32).ok_or(InstallError::InvalidZip)? as usize;
        let ext_attr = read_u32(bytes, p + 38).ok_or(InstallError::InvalidZip)?;
        let local_off = read_u32(bytes, p + 42).ok_or(InstallError::InvalidZip)? as usize;
        let name_start = p + 46;
        let name_end = name_start.checked_add(name_len).ok_or(InstallError::InvalidZip)?;
        let rec_end = name_end.checked_add(extra_len).and_then(|x| x.checked_add(comment_len)).ok_or(InstallError::InvalidZip)?;
        if rec_end > bytes.len() {
            return Err(InstallError::InvalidZip);
        }
        if flags & 1 != 0 {
            return Err(InstallError::UnsafeArchive("encrypted entry".into()));
        }
        if method != 0 && method != 8 {
            return Err(InstallError::InvalidZip);
        }
        if comp > MAX_DOWNLOAD_BYTES || uncomp > MAX_EXTRACTED_BYTES {
            return Err(InstallError::TooLarge);
        }
        total_comp = total_comp.checked_add(comp).ok_or(InstallError::TooLarge)?;
        total_uncomp = total_uncomp.checked_add(uncomp).ok_or(InstallError::TooLarge)?;
        if total_comp > MAX_DOWNLOAD_BYTES || total_uncomp > MAX_EXTRACTED_BYTES {
            return Err(InstallError::TooLarge);
        }
        let name_bytes = &bytes[name_start..name_end];
        let name = std::str::from_utf8(name_bytes).map_err(|_| InstallError::UnsafeArchive("invalid entry name".into()))?;
        validate_entry_name(name)?;
        let mode = ext_attr >> 16;
        let ftype = mode & 0o170000;
        if ftype == 0o120000 {
            return Err(InstallError::UnsafeArchive(format!("symlink entry {name}")));
        }
        if ftype != 0 && ftype != 0o100000 && ftype != 0o040000 {
            return Err(InstallError::UnsafeArchive(format!("special entry {name}")));
        }
        if !names.insert(name.trim_end_matches('/').to_string()) {
            return Err(InstallError::InvalidZip);
        }
        if local_off.checked_add(30).is_none_or(|e| e > bytes.len()) || read_u32(bytes, local_off) != Some(0x0403_4b50) {
            return Err(InstallError::InvalidZip);
        }
        let l_name_len = read_u16(bytes, local_off + 26).ok_or(InstallError::InvalidZip)? as usize;
        let l_extra_len = read_u16(bytes, local_off + 28).ok_or(InstallError::InvalidZip)? as usize;
        let l_name_start = local_off + 30;
        let l_name_end = l_name_start.checked_add(l_name_len).ok_or(InstallError::InvalidZip)?;
        if l_name_end > bytes.len() || &bytes[l_name_start..l_name_end] != name_bytes {
            return Err(InstallError::UnsafeArchive("local and central names differ".into()));
        }
        let data_start = l_name_end.checked_add(l_extra_len).ok_or(InstallError::InvalidZip)?;
        if (data_start as u64).checked_add(comp).is_none_or(|e| e > bytes.len() as u64) {
            return Err(InstallError::InvalidZip);
        }
        p = rec_end;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    struct ZEntry<'a> {
        name: &'a str,
        data: &'a [u8],
        mode: u32,
        declared_uncompressed: Option<u32>,
    }

    fn zf<'a>(name: &'a str, data: &'a [u8]) -> ZEntry<'a> {
        ZEntry { name, data, mode: 0o100644, declared_uncompressed: None }
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { 0xedb8_8320 ^ (crc >> 1) } else { crc >> 1 };
            }
        }
        !crc
    }

    /// Build a stored-only ZIP with full control over names, modes and declared sizes.
    fn zip(entries: &[ZEntry<'_>]) -> Vec<u8> {
        let mut local = Vec::new();
        let mut central = Vec::new();
        let mut offset = 0u32;
        for e in entries {
            let name = e.name.as_bytes();
            let data = e.data;
            let crc = crc32(data);
            let usize_ = e.declared_uncompressed.unwrap_or(data.len() as u32);
            local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            local.extend_from_slice(&20u16.to_le_bytes());
            local.extend_from_slice(&0x0800u16.to_le_bytes());
            local.extend_from_slice(&0u16.to_le_bytes());
            local.extend_from_slice(&0u16.to_le_bytes());
            local.extend_from_slice(&0u16.to_le_bytes());
            local.extend_from_slice(&crc.to_le_bytes());
            local.extend_from_slice(&(data.len() as u32).to_le_bytes());
            local.extend_from_slice(&usize_.to_le_bytes());
            local.extend_from_slice(&(name.len() as u16).to_le_bytes());
            local.extend_from_slice(&0u16.to_le_bytes());
            local.extend_from_slice(name);
            local.extend_from_slice(data);

            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&0x031eu16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&usize_.to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&(e.mode << 16).to_le_bytes());
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name);
            offset += 30 + name.len() as u32 + data.len() as u32;
        }
        let mut out = local;
        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn manifest_json(name: &str, widgets: &[&str]) -> String {
        let list: Vec<String> = widgets.iter().map(|w| format!(r#"{{"name":"{w}","title":"{w}","description":"w"}}"#)).collect();
        format!(r#"{{"name":"{name}","title":"Test Widgets","description":"Fixture","widgets":[{}]}}"#, list.join(","))
    }

    fn root_pkg(name: &str, widgets: &[&str], files: &[(&str, &[u8])]) -> Vec<u8> {
        let manifest = manifest_json(name, widgets);
        let mut entries = vec![zf("package.json", manifest.as_bytes())];
        for (p, b) in files {
            entries.push(zf(p, b));
        }
        zip(&entries)
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fc-widgets-test-{tag}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn install_in(bytes: &[u8], data_root: &Path, temp_parent: &Path) -> Result<InstallSummary, InstallError> {
        install_from_bytes_in(bytes, data_root, temp_parent, None)
    }

    #[test]
    fn valid_urls_are_https_with_a_real_host() {
        for ok in [
            "https://ferrocast.app/widgets/hacker-news.zip",
            "https://cdn.example.com:8443/widgets/a.zip?token=signed&v=2",
            "https://example.com/a.zip",
        ] {
            assert_eq!(validate_install_url(ok), Ok(()), "{ok}");
        }
        for bad in [
            "",
            "http://ferrocast.app/widgets/a.zip",
            "file:///etc/passwd",
            "ftp://example.com/a.zip",
            "data:text/plain,hi",
            "javascript:alert(1)",
            "https://",
            "https:///a.zip",
            "https://user:pass@example.com/a.zip",
            "https://user@example.com/a.zip",
            "https://example.com/a b.zip",
            "https://example.com/a\n.zip",
            "https://example.com/a\x00.zip",
            "https://example.com\\a.zip",
            "https://-bad.example/a.zip",
            "https://bad..example/a.zip",
            "https://example.com:abc/a.zip",
            "https://example.com:99999/a.zip",
        ] {
            assert_eq!(validate_install_url(bad), Err(InstallError::InvalidUrl), "{bad:?}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_INSTALL_URL_LEN));
        assert_eq!(validate_install_url(&long), Err(InstallError::InvalidUrl));
    }

    #[test]
    fn download_builder_is_curl_hardened_and_rejects_non_https() {
        for bad in ["http://example.com/a.zip", "file:///tmp/a.zip", "https://user:pw@example.com/a.zip", "https://example.com/a b.zip"] {
            assert_eq!(curl_download_args(bad), Err(InstallError::InvalidUrl), "{bad:?}");
        }
        let args = curl_download_args("https://ferrocast.app/widgets/a.zip").unwrap();
        for pair in [
            ["--fail", "--fail"],
            ["--location", "--location"],
            ["--max-time", "--max-time"],
            ["--max-filesize", "--max-filesize"],
            ["--proto", "--proto"],
            ["=https", "=https"],
        ] {
            assert!(args.iter().any(|a| a == pair[0]), "missing {pair:?}: {args:?}");
        }
        assert!(args.windows(2).any(|w| w[0] == "--proto" && w[1] == "=https"), "{args:?}");
        assert!(args.windows(2).any(|w| w[0] == "--proto-redir" && w[1] == "=https"), "{args:?}");
        assert!(args.windows(2).any(|w| w[0] == "--max-time" && w[1] == DOWNLOAD_TIMEOUT_SECS.to_string()), "{args:?}");
        assert!(args.windows(2).any(|w| w[0] == "--max-filesize" && w[1] == MAX_DOWNLOAD_BYTES.to_string()), "{args:?}");
        assert_eq!(args.last().map(String::as_str), Some("https://ferrocast.app/widgets/a.zip"));
    }

    #[test]
    fn capped_copy_stops_before_writing_past_the_limit() {
        let mut out = Vec::new();
        assert!(copy_capped(&mut &b"abcd"[..], &mut out, 4).is_ok());
        assert_eq!(out.len(), 4);
        let mut out = Vec::new();
        assert!(matches!(copy_capped(&mut &b"abcde"[..], &mut out, 4), Err(Capped::TooLarge)));
        assert!(out.len() <= 4);
    }

    #[test]
    fn installs_root_and_single_folder_packages_and_dist_entries() {
        let temp_parent = temp_dir("tmp");
        let data_root = temp_dir("data");
        let bytes = root_pkg("my-widgets", &["board"], &[("board.js", b"console.log('x')"), ("icon.png", b"png")]);
        let s = install_in(&bytes, &data_root, &temp_parent).unwrap();
        assert_eq!(s, InstallSummary { extension_name: "my-widgets".into(), title: "Test Widgets".into(), widgets: vec!["board".into()] });
        let dir = storage::widgets_extensions_dir(&data_root).join("my-widgets");
        assert!(dir.join("package.json").is_file());
        assert!(dir.join("board.js").is_file());
        assert_eq!(fs::read_dir(&temp_parent).unwrap().count(), 0, "temp cleaned");

        // single top-level directory is stripped
        let json = manifest_json("foldered", &["chart"]);
        let bytes =
            zip(&[zf("foldered/package.json", json.as_bytes()), zf("foldered/dist/chart.js", b"x"), zf("foldered/icon.png", b"png")]);
        let s = install_in(&bytes, &data_root, &temp_parent).unwrap();
        assert_eq!(s.extension_name, "foldered");
        assert_eq!(s.widgets, vec!["chart"]);
        let dir = storage::widgets_extensions_dir(&data_root).join("foldered");
        assert!(dir.join("package.json").is_file());
        assert!(dir.join("dist").join("chart.js").is_file());

        fs::remove_dir_all(data_root).unwrap();
        fs::remove_dir_all(temp_parent).unwrap();
    }

    #[test]
    fn replaces_existing_copy_keeps_prefs_and_restores_on_failure() {
        let temp_parent = temp_dir("tmp");
        let data_root = temp_dir("data");
        let install = |bytes: &[u8], source: &str| install_from_bytes_in(bytes, &data_root, &temp_parent, Some(source));
        let src = "https://ferrocast.app/widgets/replace-me.zip";
        let v1 = root_pkg("replace-me", &["w"], &[("w.js", b"v1")]);
        install(&v1, src).unwrap();
        let widgets = storage::widgets_extensions_dir(&data_root);
        let target = widgets.join("replace-me");
        assert_eq!(fs::read(target.join("w.js")).unwrap(), b"v1");

        // stored preferences/localstorage under extensions/<name> survive a replace
        let prefs_dir = data_root.join("extensions").join("replace-me");
        fs::create_dir_all(&prefs_dir).unwrap();
        fs::write(prefs_dir.join("preferences.json"), br#"{"token":"keep"}"#).unwrap();
        fs::write(prefs_dir.join("localstorage.json"), br#"{"k":"v"}"#).unwrap();

        let v2 = root_pkg("replace-me", &["w"], &[("w.js", b"v2"), ("extra.txt", b"new")]);
        install(&v2, src).unwrap();
        assert_eq!(fs::read(target.join("w.js")).unwrap(), b"v2");
        assert!(target.join("extra.txt").is_file());
        assert_eq!(fs::read(prefs_dir.join("preferences.json")).unwrap(), br#"{"token":"keep"}"#);
        assert_eq!(fs::read(prefs_dir.join("localstorage.json")).unwrap(), br#"{"k":"v"}"#);

        // a different source URL is refused and leaves the original intact
        let attacker = root_pkg("replace-me", &["w"], &[("w.js", b"attacker")]);
        assert_eq!(install(&attacker, "https://evil.example/replace-me.zip"), Err(InstallError::AlreadyInstalled));
        assert_eq!(fs::read(target.join("w.js")).unwrap(), b"v2");

        // a failed replacement leaves the working copy untouched
        let bad = {
            let manifest = manifest_json("replace-me", &["w"]);
            zip(&[zf("package.json", manifest.as_bytes())]) // missing w.js
        };
        assert!(matches!(install(&bad, src), Err(InstallError::MissingEntry(_))));
        assert_eq!(fs::read(target.join("w.js")).unwrap(), b"v2");
        assert!(target.join("extra.txt").is_file());
        let leftovers: Vec<_> = fs::read_dir(&widgets)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with('.'))
            .collect();
        assert!(leftovers.is_empty(), "no staging/backup leftovers: {leftovers:?}");
        assert_eq!(fs::read_dir(&temp_parent).unwrap().count(), 0, "temp cleaned after failure");
        assert!(source_binding_path(&data_root, "replace-me").is_file());
        fs::remove_file(source_binding_path(&data_root, "replace-me")).unwrap();
        assert_eq!(install(&v2, src), Err(InstallError::AlreadyInstalled), "legacy/missing binding refuses replacement");

        fs::remove_dir_all(data_root).unwrap();
        fs::remove_dir_all(temp_parent).unwrap();
    }

    #[test]
    fn rejects_traversal_absolute_backslash_and_control_names() {
        let temp_parent = temp_dir("tmp");
        let data_root = temp_dir("data");
        let manifest = manifest_json("evil", &["w"]);
        let js = b"x";
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("traversal", zip(&[zf("package.json", manifest.as_bytes()), zf("w.js", js), zf("../evil.txt", b"x")])),
            ("nested traversal", zip(&[zf("package.json", manifest.as_bytes()), zf("w.js", js), zf("a/../../evil", b"x")])),
            ("absolute", zip(&[zf("package.json", manifest.as_bytes()), zf("w.js", js), zf("/etc/passwd", b"x")])),
            ("backslash", zip(&[zf("package.json", manifest.as_bytes()), zf("w.js", js), zf("a\\b.txt", b"x")])),
            ("control", zip(&[zf("package.json", manifest.as_bytes()), zf("w.js", js), zf("bad\nname", b"x")])),
            ("nul", zip(&[zf("package.json", manifest.as_bytes()), zf("w.js", js), zf("bad\0name", b"x")])),
            ("dot component", zip(&[zf("package.json", manifest.as_bytes()), zf("w.js", js), zf("a/./b", b"x")])),
        ];
        for (label, bytes) in cases {
            let r = install_in(&bytes, &data_root, &temp_parent);
            assert!(matches!(r, Err(InstallError::UnsafeArchive(_))), "{label}: {r:?}");
            assert!(!storage::widgets_extensions_dir(&data_root).join("evil").exists(), "{label}");
        }
        assert_eq!(fs::read_dir(&temp_parent).unwrap().count(), 0);
        fs::remove_dir_all(data_root).unwrap();
        fs::remove_dir_all(temp_parent).unwrap();
    }

    #[test]
    fn rejects_symlink_entries() {
        let temp_parent = temp_dir("tmp");
        let data_root = temp_dir("data");
        let manifest = manifest_json("linky", &["w"]);
        let bytes = zip(&[
            zf("package.json", manifest.as_bytes()),
            zf("w.js", b"x"),
            ZEntry { name: "evil.js", data: b"/etc/passwd", mode: 0o120777, declared_uncompressed: None },
        ]);
        assert!(matches!(install_in(&bytes, &data_root, &temp_parent), Err(InstallError::UnsafeArchive(_))));
        assert_eq!(fs::read_dir(&temp_parent).unwrap().count(), 0);
        fs::remove_dir_all(data_root).unwrap();
        fs::remove_dir_all(temp_parent).unwrap();
    }

    #[test]
    fn rejects_too_many_entries_and_oversized_uncompressed_bytes() {
        let temp_parent = temp_dir("tmp");
        let data_root = temp_dir("data");
        let mut entries: Vec<String> = Vec::new();
        for i in 0..=MAX_ARCHIVE_ENTRIES {
            entries.push(format!("f{i}.txt"));
        }
        let list: Vec<ZEntry<'_>> = entries.iter().map(|n| zf(n.as_str(), b"x")).collect();
        let many = zip(&list);
        assert!(matches!(install_in(&many, &data_root, &temp_parent), Err(InstallError::TooLarge)), "too many entries");

        let manifest = manifest_json("big", &["w"]);
        let big = zip(&[
            zf("package.json", manifest.as_bytes()),
            zf("w.js", b"x"),
            ZEntry { name: "huge.bin", data: b"x", mode: 0o100644, declared_uncompressed: Some(MAX_EXTRACTED_BYTES as u32 + 1) },
        ]);
        assert!(matches!(install_in(&big, &data_root, &temp_parent), Err(InstallError::TooLarge)), "oversized entry");

        let manifest = manifest_json("big2", &["w"]);
        let split = zip(&[
            zf("package.json", manifest.as_bytes()),
            zf("w.js", b"x"),
            ZEntry { name: "a.bin", data: b"x", mode: 0o100644, declared_uncompressed: Some(6 * 1024 * 1024) },
            ZEntry { name: "b.bin", data: b"x", mode: 0o100644, declared_uncompressed: Some(6 * 1024 * 1024) },
        ]);
        assert!(matches!(install_in(&split, &data_root, &temp_parent), Err(InstallError::TooLarge)), "oversized total");
        assert_eq!(fs::read_dir(&temp_parent).unwrap().count(), 0);
        fs::remove_dir_all(data_root).unwrap();
        fs::remove_dir_all(temp_parent).unwrap();
    }

    #[test]
    fn rejects_corrupt_zips_and_invalid_manifest_and_no_widgets() {
        let temp_parent = temp_dir("tmp");
        let data_root = temp_dir("data");
        assert_eq!(install_in(b"not a zip", &data_root, &temp_parent), Err(InstallError::InvalidZip));
        assert_eq!(install_in(b"", &data_root, &temp_parent), Err(InstallError::InvalidZip));

        let bad_json = zip(&[zf("package.json", b"{not json"), zf("w.js", b"x")]);
        assert!(matches!(install_in(&bad_json, &data_root, &temp_parent), Err(InstallError::InvalidManifest(_))));

        let no_pkg = zip(&[zf("w.js", b"x")]);
        assert!(matches!(install_in(&no_pkg, &data_root, &temp_parent), Err(InstallError::InvalidManifest(_))));

        let commands_only =
            zip(&[zf("package.json", br#"{"name":"cmd-only","title":"Cmd","commands":[{"name":"c","mode":"view"}]}"#), zf("c.js", b"x")]);
        assert_eq!(install_in(&commands_only, &data_root, &temp_parent), Err(InstallError::NoWidgets));

        let empty_widgets = zip(&[zf("package.json", br#"{"name":"empty","title":"E","widgets":[]}"#)]);
        assert_eq!(install_in(&empty_widgets, &data_root, &temp_parent), Err(InstallError::NoWidgets));
        assert_eq!(fs::read_dir(&temp_parent).unwrap().count(), 0);
        fs::remove_dir_all(data_root).unwrap();
        fs::remove_dir_all(temp_parent).unwrap();
    }

    #[test]
    fn rejects_missing_entry_and_unsafe_names() {
        let temp_parent = temp_dir("tmp");
        let data_root = temp_dir("data");
        let manifest = manifest_json("missing-entry", &["board"]);
        let bytes = zip(&[zf("package.json", manifest.as_bytes())]);
        assert_eq!(install_in(&bytes, &data_root, &temp_parent), Err(InstallError::MissingEntry("board".into())));

        let bad_ext = manifest_json("../escape", &["w"]);
        let bytes = zip(&[zf("package.json", bad_ext.as_bytes()), zf("w.js", b"x")]);
        assert!(matches!(install_in(&bytes, &data_root, &temp_parent), Err(InstallError::UnsafeName(_))));

        let bad_ext_slash = manifest_json("a/b", &["w"]);
        let bytes = zip(&[zf("package.json", bad_ext_slash.as_bytes()), zf("w.js", b"x")]);
        assert!(matches!(install_in(&bytes, &data_root, &temp_parent), Err(InstallError::UnsafeName(_))));

        let bad_widget = r#"{"name":"bad-widget","title":"B","widgets":[{"name":"../x"}]}"#;
        let bytes = zip(&[zf("package.json", bad_widget.as_bytes()), zf("x.js", b"x")]);
        assert!(matches!(install_in(&bytes, &data_root, &temp_parent), Err(InstallError::UnsafeName(_))));

        let uppercase_widget = r#"{"name":"upper","title":"U","widgets":[{"name":"Board"}]}"#;
        let bytes = zip(&[zf("package.json", uppercase_widget.as_bytes()), zf("Board.js", b"x")]);
        assert!(matches!(install_in(&bytes, &data_root, &temp_parent), Err(InstallError::UnsafeName(_))));

        let mixed = r#"{"name":"mixed","title":"M","widgets":[{"name":"good"},{"name":"../bad"}]}"#;
        let bytes = zip(&[zf("package.json", mixed.as_bytes()), zf("good.js", b"x")]);
        assert!(matches!(install_in(&bytes, &data_root, &temp_parent), Err(InstallError::UnsafeName(_))));

        assert_eq!(fs::read_dir(&temp_parent).unwrap().count(), 0);
        fs::remove_dir_all(data_root).unwrap();
        fs::remove_dir_all(temp_parent).unwrap();
    }

    #[test]
    fn url_install_uses_downloader_and_maps_failures() {
        struct Fake {
            bytes: Vec<u8>,
            calls: std::sync::Mutex<Vec<String>>,
            fail: bool,
        }
        impl Downloader for Fake {
            fn download(&self, url: &str, output: &Path) -> Result<(), InstallError> {
                self.calls.lock().unwrap().push(url.to_string());
                validate_install_url(url)?;
                if self.fail {
                    return Err(InstallError::DownloadFailed("boom".into()));
                }
                fs::write(output, &self.bytes).map_err(|e| InstallError::Io(e.to_string()))
            }
        }
        let data_root = temp_dir("data");
        let zip_bytes = root_pkg("dl-test", &["w"], &[("w.js", b"x")]);

        let d = Fake { bytes: zip_bytes, calls: std::sync::Mutex::new(vec![]), fail: false };
        let s = install_from_url_with(&d, "https://ferrocast.app/widgets/dl-test.zip", &data_root).unwrap();
        assert_eq!(s.extension_name, "dl-test");
        assert_eq!(d.calls.lock().unwrap().as_slice(), ["https://ferrocast.app/widgets/dl-test.zip"]);
        assert!(storage::widgets_extensions_dir(&data_root).join("dl-test").join("package.json").is_file());

        let d = Fake { bytes: vec![], calls: std::sync::Mutex::new(vec![]), fail: false };
        assert_eq!(install_from_url_with(&d, "http://ferrocast.app/widgets/a.zip", &data_root), Err(InstallError::InvalidUrl));
        assert!(d.calls.lock().unwrap().is_empty(), "invalid URL never reaches the downloader");

        let d = Fake { bytes: vec![], calls: std::sync::Mutex::new(vec![]), fail: true };
        assert_eq!(
            install_from_url_with(&d, "https://ferrocast.app/widgets/a.zip", &data_root),
            Err(InstallError::DownloadFailed("boom".into()))
        );

        let too_big = vec![0u8; MAX_DOWNLOAD_BYTES as usize + 1];
        let d = Fake { bytes: too_big, calls: std::sync::Mutex::new(vec![]), fail: false };
        assert_eq!(install_from_url_with(&d, "https://ferrocast.app/widgets/huge.zip", &data_root), Err(InstallError::ResponseTooLarge));
        assert!(!storage::widgets_extensions_dir(&data_root).join("huge").exists());

        fs::remove_dir_all(data_root).unwrap();
    }

    #[test]
    fn installs_the_shipped_web_repository_package() {
        let temp_parent = temp_dir("tmp");
        let data_root = temp_dir("data");
        let bytes = include_bytes!("../../../web/public/widgets/hacker-news.zip");
        let s = install_in(bytes, &data_root, &temp_parent).unwrap();
        assert_eq!(s.extension_name, "hacker-news");
        assert_eq!(s.widgets, vec!["top-stories"]);
        let dir = storage::widgets_extensions_dir(&data_root).join("hacker-news");
        assert!(dir.join("package.json").is_file());
        assert!(dir.join("top-stories.js").is_file());
        assert_eq!(fs::read_dir(&temp_parent).unwrap().count(), 0);
        fs::remove_dir_all(data_root).unwrap();
        fs::remove_dir_all(temp_parent).unwrap();
    }

    #[test]
    fn error_messages_are_localized_and_never_include_detail() {
        use crate::i18n::{with_language, Lang};
        let e = InstallError::DownloadFailed("https://secret.example/?token=abc123".into());
        let en = with_language(Lang::En, || e.user_message());
        assert_eq!(en, "Widget install failed: download error");
        assert!(!en.contains("secret") && !en.contains("token"));
        let es = with_language(Lang::Es, || e.user_message());
        assert_ne!(es, en, "Spanish translation exists");
        let missing = InstallError::MissingEntry("board".into());
        assert_eq!(
            with_language(Lang::En, || missing.user_message()),
            "Widget install failed: widget entry {name} is missing".replace("{name}", "board")
        );
    }
}
