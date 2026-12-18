//! Host-side lifecycle of Raycast-compatible extension widgets (T9).
//!
//! One [`WidgetManager`] per app keeps the selected extension widget states and supervises their
//! sidecar sessions. Visible widgets run one fresh process that stays alive for live card updates
//! and action callbacks; hidden widgets refresh through one-shot background runs on their manifest
//! interval. Complete cards are cached under `<data_root>/extensions/widget-cards/<extension>/<widget>.json`
//! and shown non-live until a fresh first card arrives.

use ferrocast_core::extensions::manifest::{Manifest, WidgetSpec};
use ferrocast_core::extensions::node::NodeInfo;
use ferrocast_core::extensions::protocol::{Environment, HostMsg, Node, RuntimeMsg};
use ferrocast_core::extensions::sidecar::{Event, Sidecar};
use ferrocast_core::extensions::storage;
use ferrocast_core::widgets::WidgetRef;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::services::{Bus, Msg};

/// First complete card limit for visible and background runs.
pub(crate) const FIRST_CARD_TIMEOUT: Duration = Duration::from_secs(30);
/// Action callback response limit.
pub(crate) const ACTION_TIMEOUT: Duration = Duration::from_secs(30);
/// Session ids are above any realistic command session counter, so `Msg::Ext` routing never collides.
pub(crate) const WIDGET_SESSION_BASE: u64 = 1 << 62;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WidgetSessionKind {
    Visible,
    Background,
}

/// Machine-readable widget error state for the UI to localize.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WidgetErrorKind {
    MissingExtension,
    MissingWidget,
    MissingEntry,
    SetupRequired(Vec<String>),
    Timeout,
    Runtime(String),
    Spawn(String),
    Closed,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WidgetStatus {
    /// A run is pending or in flight and no complete card is available yet.
    Loading,
    /// A complete card is available and no refresh is in flight (`card.live` says whether it is live).
    Ready,
    /// A run is in flight while a previous/cached card is still shown.
    Running,
    Error(WidgetErrorKind),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WidgetCard {
    pub tree: Node,
    /// True only while the card came from the currently live visible process.
    pub live: bool,
}

/// Exposed per-widget state for the launcher UI (T10).
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(crate) struct WidgetState {
    pub reference: WidgetRef,
    pub key: String,
    pub extension: String,
    pub extension_title: String,
    pub widget: String,
    pub title: String,
    pub description: String,
    pub icon: Option<String>,
    pub interval_secs: Option<u64>,
    pub status: WidgetStatus,
    pub card: Option<WidgetCard>,
    pub last_attempt_at: Option<Instant>,
    pub last_completed_at: Option<Instant>,
    pub prefs_fingerprint: Option<String>,
    pub session: Option<u64>,
    pub pending_action_at: Option<Instant>,
    pub missing_prefs: Vec<String>,
    /// True when the extension exists but is switched off or Raycast extensions are off.
    pub disabled: bool,
    /// Whether the widget manifest/extension declares editable preferences.
    pub has_preferences: bool,
    retry_at: Option<Instant>,
    needs_refresh: bool,
}

impl WidgetState {
    /// Loading placeholder used before the first lifecycle tick creates the managed entry.
    pub(crate) fn placeholder(reference: WidgetRef, disabled: bool) -> Self {
        let (extension, widget) = match &reference {
            WidgetRef::Extension { extension, widget } => (extension.clone(), widget.clone()),
            WidgetRef::Native(_) => (String::new(), String::new()),
        };
        WidgetState {
            key: reference.key(),
            reference,
            extension: extension.clone(),
            extension_title: extension,
            widget: widget.clone(),
            title: widget,
            description: String::new(),
            icon: None,
            interval_secs: None,
            status: WidgetStatus::Loading,
            card: None,
            last_attempt_at: None,
            last_completed_at: None,
            prefs_fingerprint: None,
            session: None,
            pending_action_at: None,
            missing_prefs: Vec::new(),
            disabled,
            has_preferences: false,
            retry_at: None,
            needs_refresh: false,
        }
    }
}

#[allow(dead_code)]
impl WidgetState {
    /// Whether actions may be dispatched (a visible live process and live card).
    pub(crate) fn is_actionable(&self) -> bool {
        self.session.is_some() && self.card.as_ref().is_some_and(|c| c.live)
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(crate) struct SpawnRequest {
    pub session_id: u64,
    pub key: String,
    pub extension: String,
    pub widget: String,
    pub node: PathBuf,
    pub runtime: PathBuf,
    pub cwd: PathBuf,
    pub launch: HostMsg,
}

pub(crate) trait WidgetProcess: Send {
    fn send(&mut self, msg: &HostMsg) -> Result<(), String>;
}

pub(crate) trait WidgetSpawner: Send {
    fn spawn(&mut self, req: SpawnRequest) -> Result<Box<dyn WidgetProcess>, String>;
}

struct NoSpawner;

impl WidgetSpawner for NoSpawner {
    fn spawn(&mut self, _req: SpawnRequest) -> Result<Box<dyn WidgetProcess>, String> {
        Err("no widget runtime configured".into())
    }
}

struct SidecarProcess {
    sc: Sidecar,
}

impl WidgetProcess for SidecarProcess {
    fn send(&mut self, msg: &HostMsg) -> Result<(), String> {
        self.sc.send(msg).map_err(|e| e.to_string())
    }
}

/// Real spawner using the shared Node sidecar/runtime plumbing.
pub(crate) struct SidecarSpawner {
    bus: Bus,
}

impl SidecarSpawner {
    pub(crate) fn new(bus: Bus) -> Self {
        SidecarSpawner { bus }
    }
}

impl WidgetSpawner for SidecarSpawner {
    fn spawn(&mut self, req: SpawnRequest) -> Result<Box<dyn WidgetProcess>, String> {
        let bus = self.bus.clone();
        let id = req.session_id;
        let mut sc = Sidecar::spawn(&req.node, &req.runtime, &req.cwd, move |e| bus.send(Msg::Ext(id, e))).map_err(|e| e.to_string())?;
        sc.send(&req.launch).map_err(|e| e.to_string())?;
        Ok(Box::new(SidecarProcess { sc }))
    }
}

struct WidgetSession {
    key: String,
    kind: WidgetSessionKind,
    started_at: Instant,
    got_card: bool,
    process: Box<dyn WidgetProcess>,
    cancel: Arc<AtomicBool>,
}

/// Event that the App must handle outside the manager (logging/UI/host calls).
pub(crate) enum WidgetEventOutcome {
    None,
    Log(String),
    Toast { style: String, title: String, message: String, own_title: bool },
    Hud { title: String, own_title: bool },
    Call { session: u64, ext: String, call: u64, method: String, params: Value },
}

pub(crate) struct WidgetManager {
    entries: HashMap<String, WidgetState>,
    sessions: HashMap<u64, WidgetSession>,
    selected_order: Vec<String>,
    manifests: Vec<Manifest>,
    node: Option<NodeInfo>,
    data_root: PathBuf,
    spawner: Box<dyn WidgetSpawner>,
    next_session: u64,
}

impl Default for WidgetManager {
    fn default() -> Self {
        WidgetManager {
            entries: HashMap::new(),
            sessions: HashMap::new(),
            selected_order: Vec::new(),
            manifests: Vec::new(),
            node: None,
            data_root: PathBuf::new(),
            spawner: Box::new(NoSpawner),
            next_session: 0,
        }
    }
}

/// Deterministic fingerprint of the merged preference map (keys sorted, JSON-encoded values).
pub(crate) fn prefs_fingerprint(values: &Map<String, Value>) -> String {
    let mut keys: Vec<&String> = values.keys().collect();
    keys.sort();
    let mut out = String::new();
    for k in keys {
        out.push_str(&serde_json::to_string(k).unwrap_or_default());
        out.push(':');
        out.push_str(&serde_json::to_string(&values[k]).unwrap_or_default());
        out.push(';');
    }
    out
}

fn retry_delay(interval_secs: Option<u64>) -> Duration {
    Duration::from_secs(interval_secs.unwrap_or(60).max(60))
}

impl WidgetManager {
    pub(crate) fn set_spawner(&mut self, spawner: Box<dyn WidgetSpawner>) {
        self.spawner = spawner;
    }

    pub(crate) fn configure(&mut self, data_root: &Path, manifests: Vec<Manifest>, node: Option<NodeInfo>) {
        self.data_root = data_root.to_path_buf();
        self.manifests = manifests;
        self.node = node;
    }

    #[allow(dead_code)]
    pub(crate) fn state(&self, key: &str) -> Option<&WidgetState> {
        self.entries.get(key)
    }

    #[allow(dead_code)]
    pub(crate) fn state_for(&self, reference: &WidgetRef) -> Option<&WidgetState> {
        self.entries.get(&reference.key())
    }

    pub(crate) fn ordered_states(&self) -> Vec<&WidgetState> {
        self.selected_order.iter().filter_map(|k| self.entries.get(k)).collect()
    }

    pub(crate) fn has_session(&self, id: u64) -> bool {
        self.sessions.contains_key(&id)
    }

    pub(crate) fn session_kind(&self, id: u64) -> Option<WidgetSessionKind> {
        self.sessions.get(&id).map(|s| s.kind)
    }

    pub(crate) fn cancel_flag(&self, id: u64) -> Option<Arc<AtomicBool>> {
        self.sessions.get(&id).map(|s| s.cancel.clone())
    }

    // ------------------------------------------------------------ cache

    fn cache_path(&self, extension: &str, widget: &str) -> Option<PathBuf> {
        (!self.data_root.as_os_str().is_empty()).then(|| ferrocast_core::storage::widget_card_path(&self.data_root, extension, widget))
    }

    fn load_cache(&self, extension: &str, widget: &str) -> Option<Node> {
        let path = self.cache_path(extension, widget)?;
        let bytes = std::fs::read(path).ok()?;
        serde_json::from_slice::<Node>(&bytes).ok()
    }

    fn save_cache(&self, extension: &str, widget: &str, tree: &Node) {
        let Some(path) = self.cache_path(extension, widget) else { return };
        let Ok(bytes) = serde_json::to_vec(tree) else { return };
        let _ = ferrocast_core::storage::write_durable(&path, &bytes);
    }

    #[allow(dead_code)]
    fn clear_cache_file(&self, extension: &str, widget: &str) {
        if let Some(path) = self.cache_path(extension, widget) {
            let _ = std::fs::remove_file(path);
        }
    }

    // ------------------------------------------------------------ sessions

    fn detach_session(&mut self, id: u64) -> Option<WidgetSession> {
        let sess = self.sessions.remove(&id)?;
        sess.cancel.store(true, Ordering::SeqCst);
        if let Some(e) = self.entries.get_mut(&sess.key) {
            if e.session == Some(id) {
                e.session = None;
            }
            if let Some(c) = &mut e.card {
                c.live = false;
            }
        }
        Some(sess)
    }

    fn stop_session_plain(&mut self, id: u64) {
        let Some(sess) = self.detach_session(id) else { return };
        let key = sess.key.clone();
        drop(sess);
        if let Some(e) = self.entries.get_mut(&key) {
            if !matches!(e.status, WidgetStatus::Error(_)) {
                e.status = if e.card.is_some() { WidgetStatus::Ready } else { WidgetStatus::Loading };
            }
        }
    }

    fn fail_session(&mut self, id: u64, kind: WidgetErrorKind, now: Instant) {
        let Some(sess) = self.detach_session(id) else { return };
        let key = sess.key.clone();
        drop(sess);
        if let Some(e) = self.entries.get_mut(&key) {
            if let Some(c) = &mut e.card {
                c.live = false;
            }
            e.status = WidgetStatus::Error(kind);
            e.pending_action_at = None;
            e.session = None;
            e.retry_at = Some(now + retry_delay(e.interval_secs));
        }
    }

    fn stop_key_sessions(&mut self, key: &str) {
        let ids: Vec<u64> = self.sessions.iter().filter(|(_, s)| s.key == key).map(|(id, _)| *id).collect();
        for id in ids {
            let _ = self.detach_session(id);
        }
    }

    /// Stop every visible live session (launcher hidden), keeping cards as cached/non-live.
    pub(crate) fn stop_visible_sessions(&mut self) {
        let ids: Vec<u64> = self.sessions.iter().filter(|(_, s)| s.kind == WidgetSessionKind::Visible).map(|(id, _)| *id).collect();
        for id in ids {
            self.stop_session_plain(id);
        }
    }

    /// Stop every session (app quit or extensions toggled off).
    pub(crate) fn stop_all(&mut self) {
        let ids: Vec<u64> = self.sessions.keys().copied().collect();
        for id in ids {
            self.stop_session_plain(id);
        }
    }

    fn session_id_for_key(&self, key: &str) -> Option<u64> {
        self.entries.get(key).and_then(|e| e.session).filter(|id| self.sessions.get(id).is_some_and(|s| s.key == key))
    }

    // ------------------------------------------------------------ tick

    pub(crate) fn tick(&mut self, now: Instant, visible: bool, selected: &[WidgetRef]) {
        // Only extension widget refs are managed here; native widgets keep their existing path.
        let mut order = Vec::new();
        let mut refs: HashMap<String, WidgetRef> = HashMap::new();
        for reference in selected {
            if reference.is_native() || reference.extension_parts().is_none() {
                continue;
            }
            let key = reference.key();
            if refs.insert(key.clone(), reference.clone()).is_none() {
                order.push(key);
            }
        }
        self.selected_order = order.clone();
        let selected_set: HashSet<&str> = order.iter().map(String::as_str).collect();

        // Removed widgets stop their sessions and leave the manager (their disk cache is kept).
        let removed: Vec<String> = self.entries.keys().filter(|k| !selected_set.contains(k.as_str())).cloned().collect();
        for key in removed {
            self.stop_key_sessions(&key);
            self.entries.remove(&key);
        }
        let orphan_sessions: Vec<u64> =
            self.sessions.iter().filter(|(_, s)| !selected_set.contains(s.key.as_str())).map(|(id, _)| *id).collect();
        for id in orphan_sessions {
            let _ = self.detach_session(id);
        }

        // Global timeouts for first complete card and action callbacks.
        let mut timed_out = Vec::new();
        let mut action_timed_out = Vec::new();
        for (id, s) in &self.sessions {
            if !s.got_card && now.saturating_duration_since(s.started_at) >= FIRST_CARD_TIMEOUT {
                timed_out.push(*id);
            }
        }
        for e in self.entries.values() {
            if let (Some(t), Some(id)) = (e.pending_action_at, e.session) {
                if now.saturating_duration_since(t) >= ACTION_TIMEOUT {
                    action_timed_out.push(id);
                }
            }
        }
        for id in timed_out {
            self.fail_session(id, WidgetErrorKind::Timeout, now);
        }
        for id in action_timed_out {
            self.fail_session(id, WidgetErrorKind::Runtime("action_timeout".into()), now);
        }

        for key in order {
            let Some(reference) = refs.remove(&key) else { continue };
            let Some((ext_name, widget_name)) = reference.extension_parts() else { continue };
            let ext_name = ext_name.to_string();
            let widget_name = widget_name.to_string();
            if !self.entries.contains_key(&key) {
                let card = self.load_cache(&ext_name, &widget_name);
                let status = if card.is_some() { WidgetStatus::Ready } else { WidgetStatus::Loading };
                self.entries.insert(
                    key.clone(),
                    WidgetState {
                        reference: reference.clone(),
                        key: key.clone(),
                        extension: ext_name.clone(),
                        extension_title: ext_name.clone(),
                        widget: widget_name.clone(),
                        title: widget_name.clone(),
                        description: String::new(),
                        icon: None,
                        interval_secs: None,
                        status,
                        card: card.map(|tree| WidgetCard { tree, live: false }),
                        last_attempt_at: None,
                        last_completed_at: None,
                        prefs_fingerprint: None,
                        session: None,
                        pending_action_at: None,
                        missing_prefs: Vec::new(),
                        disabled: false,
                        has_preferences: false,
                        retry_at: None,
                        needs_refresh: false,
                    },
                );
            }

            let manifest = self.manifests.iter().find(|m| m.name == ext_name).cloned();
            let Some(manifest) = manifest else {
                self.stop_key_sessions(&key);
                if let Some(e) = self.entries.get_mut(&key) {
                    if let Some(c) = &mut e.card {
                        c.live = false;
                    }
                    e.title = widget_name.clone();
                    e.extension_title = ext_name.clone();
                    e.status = WidgetStatus::Error(WidgetErrorKind::MissingExtension);
                    e.missing_prefs.clear();
                    e.pending_action_at = None;
                    e.retry_at = None;
                    e.session = None;
                }
                continue;
            };
            let spec = manifest.widgets.iter().find(|w| w.name == widget_name).cloned();
            let Some(spec) = spec else {
                self.stop_key_sessions(&key);
                if let Some(e) = self.entries.get_mut(&key) {
                    if let Some(c) = &mut e.card {
                        c.live = false;
                    }
                    e.extension_title = manifest.title.clone();
                    e.title = widget_name.clone();
                    e.status = WidgetStatus::Error(WidgetErrorKind::MissingWidget);
                    e.missing_prefs.clear();
                    e.pending_action_at = None;
                    e.retry_at = None;
                    e.session = None;
                }
                continue;
            };

            // Metadata (title, icon, interval) follows the current manifest.
            if let Some(e) = self.entries.get_mut(&key) {
                e.extension_title = manifest.title.clone();
                e.title = spec.title.clone();
                e.description = spec.description.clone();
                e.icon = spec.icon.clone();
                e.interval_secs = spec.interval_secs;
                e.has_preferences = !manifest.widget_preferences(&spec).is_empty();
            }

            let saved =
                if self.data_root.as_os_str().is_empty() { Map::new() } else { storage::load_preferences(&self.data_root, &manifest.name) };
            let merged = manifest.widget_preference_values(&spec, &saved);
            let fp = prefs_fingerprint(&merged);
            let missing = manifest.widget_missing_required(&spec, &saved);

            // Preferences changed: stop the live process, clear transient errors and reload.
            let prev_fp = self.entries.get(&key).and_then(|e| e.prefs_fingerprint.clone());
            let prefs_changed = prev_fp.as_deref().is_some_and(|p| p != fp.as_str());
            if prefs_changed {
                self.stop_key_sessions(&key);
                if let Some(e) = self.entries.get_mut(&key) {
                    e.prefs_fingerprint = Some(fp.clone());
                    e.last_attempt_at = None;
                    e.retry_at = None;
                    e.pending_action_at = None;
                    e.needs_refresh = true;
                    if let Some(c) = &mut e.card {
                        c.live = false;
                    }
                    e.status = if e.card.is_some() { WidgetStatus::Running } else { WidgetStatus::Loading };
                }
            } else if prev_fp.is_none() {
                if let Some(e) = self.entries.get_mut(&key) {
                    e.prefs_fingerprint = Some(fp.clone());
                }
            }

            let entry_path = match manifest.widget_entry(&spec) {
                Ok(p) if p.is_file() => p,
                _ => {
                    self.stop_key_sessions(&key);
                    if let Some(e) = self.entries.get_mut(&key) {
                        if let Some(c) = &mut e.card {
                            c.live = false;
                        }
                        e.status = WidgetStatus::Error(WidgetErrorKind::MissingEntry);
                        e.missing_prefs.clear();
                        e.pending_action_at = None;
                        e.retry_at = None;
                        e.session = None;
                    }
                    continue;
                }
            };

            if !missing.is_empty() {
                self.stop_key_sessions(&key);
                if let Some(e) = self.entries.get_mut(&key) {
                    if let Some(c) = &mut e.card {
                        c.live = false;
                    }
                    e.status = WidgetStatus::Error(WidgetErrorKind::SetupRequired(missing.clone()));
                    e.missing_prefs = missing;
                    e.pending_action_at = None;
                    e.retry_at = None;
                    e.session = None;
                }
                continue;
            }
            if let Some(e) = self.entries.get_mut(&key) {
                e.missing_prefs.clear();
                if matches!(
                    e.status,
                    WidgetStatus::Error(
                        WidgetErrorKind::MissingExtension
                            | WidgetErrorKind::MissingWidget
                            | WidgetErrorKind::MissingEntry
                            | WidgetErrorKind::SetupRequired(_)
                    )
                ) {
                    e.status = if e.card.is_some() { WidgetStatus::Ready } else { WidgetStatus::Loading };
                }
            }

            if visible {
                // A one-shot background run is superseded by the live visible process.
                if let Some(id) = self.session_id_for_key(&key) {
                    if self.session_kind(id) == Some(WidgetSessionKind::Background) {
                        self.stop_session_plain(id);
                    }
                }
                if self.session_id_for_key(&key).is_some() {
                    continue; // already running live: leave it alone
                }
                let blocked = self.entries.get(&key).is_some_and(|e| {
                    matches!(
                        e.status,
                        WidgetStatus::Error(
                            WidgetErrorKind::Timeout | WidgetErrorKind::Runtime(_) | WidgetErrorKind::Spawn(_) | WidgetErrorKind::Closed
                        )
                    ) && e.retry_at.is_some_and(|t| now < t)
                });
                if blocked {
                    continue;
                }
                self.start_session(&key, &manifest, &spec, entry_path, merged, WidgetSessionKind::Visible, now);
            } else {
                // Hidden: stop a live visible process; keep an in-flight background run.
                if let Some(id) = self.session_id_for_key(&key) {
                    match self.session_kind(id) {
                        Some(WidgetSessionKind::Visible) => self.stop_session_plain(id),
                        Some(WidgetSessionKind::Background) => continue,
                        None => {}
                    }
                }
                let needs_refresh = self.entries.get(&key).is_some_and(|e| e.needs_refresh);
                let due = if needs_refresh {
                    true
                } else {
                    let Some(secs) = spec.interval_secs else { continue };
                    let interval = Duration::from_secs(secs);
                    self.entries.get(&key).is_some_and(|e| match e.last_completed_at.or(e.last_attempt_at) {
                        None => true,
                        Some(t) => now.saturating_duration_since(t) >= interval,
                    })
                };
                let backoff_ok = self.entries.get(&key).is_some_and(|e| e.retry_at.is_none_or(|t| now >= t));
                if due && backoff_ok {
                    self.start_session(&key, &manifest, &spec, entry_path, merged, WidgetSessionKind::Background, now);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start_session(
        &mut self,
        key: &str,
        manifest: &Manifest,
        spec: &WidgetSpec,
        entry_path: PathBuf,
        prefs: Map<String, Value>,
        kind: WidgetSessionKind,
        now: Instant,
    ) {
        let Some(node) = self.node.clone() else {
            if let Some(e) = self.entries.get_mut(key) {
                if let Some(c) = &mut e.card {
                    c.live = false;
                }
                e.status = WidgetStatus::Error(WidgetErrorKind::Spawn("node_missing".into()));
                e.retry_at = None;
                e.pending_action_at = None;
                e.needs_refresh = false;
            }
            return;
        };
        let runtime = match ferrocast_core::extensions::write_runtime(&self.data_root) {
            Ok(p) => p,
            Err(err) => {
                if let Some(e) = self.entries.get_mut(key) {
                    if let Some(c) = &mut e.card {
                        c.live = false;
                    }
                    e.last_attempt_at = Some(now);
                    e.status = WidgetStatus::Error(WidgetErrorKind::Spawn(err.to_string()));
                    e.retry_at = Some(now + retry_delay(e.interval_secs));
                    e.needs_refresh = false;
                }
                return;
            }
        };
        let support = storage::support_dir(&self.data_root, &manifest.name);
        if let Err(err) = std::fs::create_dir_all(&support) {
            if let Some(e) = self.entries.get_mut(key) {
                e.last_attempt_at = Some(now);
                e.status = WidgetStatus::Error(WidgetErrorKind::Spawn(err.to_string()));
                e.retry_at = Some(now + retry_delay(e.interval_secs));
                e.needs_refresh = false;
            }
            return;
        }
        let assets = manifest.dir.join("assets");
        self.next_session = self.next_session.wrapping_add(1);
        let id = WIDGET_SESSION_BASE + self.next_session;
        let launch = HostMsg::Launch {
            entry: entry_path.to_string_lossy().into_owned(),
            extension: manifest.name.clone(),
            command: spec.name.clone(),
            title: spec.title.clone(),
            mode: "widget".into(),
            arguments: Map::new(),
            preferences: prefs,
            environment: Environment {
                extension_name: manifest.name.clone(),
                command_name: spec.name.clone(),
                support_path: support.to_string_lossy().into_owned(),
                assets_path: assets.to_string_lossy().into_owned(),
                is_development: false,
                raycast_version: "1.100.0".into(),
                launch_type: "background".into(),
            },
            launch_context: None,
            fallback_text: None,
            widget: Some(spec.name.clone()),
        };
        let req = SpawnRequest {
            session_id: id,
            key: key.to_string(),
            extension: manifest.name.clone(),
            widget: spec.name.clone(),
            node: node.path,
            runtime,
            cwd: support,
            launch,
        };
        if let Some(e) = self.entries.get_mut(key) {
            e.last_attempt_at = Some(now);
            e.pending_action_at = None;
            e.retry_at = None;
            e.needs_refresh = false;
            if let Some(c) = &mut e.card {
                c.live = false;
            }
            e.status = if e.card.is_some() { WidgetStatus::Running } else { WidgetStatus::Loading };
        }
        match self.spawner.spawn(req) {
            Ok(process) => {
                let cancel = Arc::new(AtomicBool::new(false));
                self.sessions.insert(id, WidgetSession { key: key.to_string(), kind, started_at: now, got_card: false, process, cancel });
                if let Some(e) = self.entries.get_mut(key) {
                    e.session = Some(id);
                }
            }
            Err(err) => {
                if let Some(e) = self.entries.get_mut(key) {
                    e.status = WidgetStatus::Error(WidgetErrorKind::Spawn(err));
                    e.retry_at = Some(now + retry_delay(e.interval_secs));
                    e.session = None;
                }
            }
        }
    }

    // ------------------------------------------------------------ runtime events

    pub(crate) fn handle_event(&mut self, session: u64, ev: Event, now: Instant) -> WidgetEventOutcome {
        let Some(key) = self.sessions.get(&session).map(|s| s.key.clone()) else {
            return WidgetEventOutcome::None;
        };
        match ev {
            Event::Stderr(line) => WidgetEventOutcome::Log(format!("{key}: {line}")),
            Event::BadLine(line) => WidgetEventOutcome::Log(format!("{key}: unexpected output: {line}")),
            Event::TooLong => {
                self.fail_session(session, WidgetErrorKind::Runtime("message_too_large".into()), now);
                WidgetEventOutcome::None
            }
            Event::Closed => {
                self.fail_session(session, WidgetErrorKind::Closed, now);
                WidgetEventOutcome::None
            }
            Event::Reply { call, result } => {
                let (value, error) = match result {
                    Ok(v) => (v, None),
                    Err(e) => (Value::Null, Some(e)),
                };
                let sent = self.sessions.get_mut(&session).map(|s| s.process.send(&HostMsg::Result { id: call, value, error }));
                if let Some(Err(e)) = sent {
                    self.fail_session(session, WidgetErrorKind::Runtime(format!("reply: {e}")), now);
                }
                WidgetEventOutcome::None
            }
            Event::Msg(msg) => match msg {
                RuntimeMsg::Widget { widget, tree } => {
                    let (expected, ext_widget) =
                        self.entries.get(&key).map(|e| (e.widget.clone(), (e.extension.clone(), e.widget.clone()))).unwrap_or_default();
                    if !widget.is_empty() && widget != expected {
                        self.fail_session(session, WidgetErrorKind::Runtime(format!("unexpected widget {widget}")), now);
                        return WidgetEventOutcome::None;
                    }
                    let is_bg = self.session_kind(session) == Some(WidgetSessionKind::Background);
                    self.save_cache(&ext_widget.0, &ext_widget.1, &tree);
                    if let Some(s) = self.sessions.get_mut(&session) {
                        s.got_card = true;
                    }
                    if let Some(e) = self.entries.get_mut(&key) {
                        e.last_completed_at = Some(now);
                        e.retry_at = None;
                        e.pending_action_at = None;
                        e.missing_prefs.clear();
                        e.card = Some(WidgetCard { tree, live: !is_bg });
                        e.status = WidgetStatus::Ready;
                    }
                    if is_bg {
                        // One-shot background run: detach and drop the process, keeping the card non-live.
                        if let Some(sess) = self.detach_session(session) {
                            let key = sess.key.clone();
                            drop(sess);
                            if let Some(e) = self.entries.get_mut(&key) {
                                e.session = None;
                                if let Some(c) = &mut e.card {
                                    c.live = false;
                                }
                                e.status = WidgetStatus::Ready;
                            }
                        }
                    }
                    WidgetEventOutcome::None
                }
                RuntimeMsg::WidgetError { widget: _, message } => {
                    self.fail_session(session, WidgetErrorKind::Runtime(message), now);
                    WidgetEventOutcome::None
                }
                RuntimeMsg::Call { id, method, params } => {
                    let ext = self.entries.get(&key).map(|e| e.extension.clone()).unwrap_or_default();
                    WidgetEventOutcome::Call { session, ext, call: id, method, params }
                }
                RuntimeMsg::Toast { style, title, message, own_title } => {
                    if let Some(e) = self.entries.get_mut(&key) {
                        e.pending_action_at = None;
                    }
                    WidgetEventOutcome::Toast { style, title, message, own_title }
                }
                RuntimeMsg::Hud { title, own_title } => {
                    if let Some(e) = self.entries.get_mut(&key) {
                        e.pending_action_at = None;
                    }
                    WidgetEventOutcome::Hud { title, own_title }
                }
                RuntimeMsg::Exit => {
                    self.fail_session(session, WidgetErrorKind::Closed, now);
                    WidgetEventOutcome::None
                }
                // Screens, navigation and window hiding belong to commands: ignored for widgets.
                RuntimeMsg::Render { .. } | RuntimeMsg::Pop { .. } | RuntimeMsg::PopToRoot | RuntimeMsg::CloseMainWindow => {
                    WidgetEventOutcome::None
                }
            },
        }
    }

    #[allow(dead_code)]
    pub(crate) fn answer(&mut self, session: u64, call: u64, result: Result<Value, String>) {
        self.answer_at(session, call, result, Instant::now());
    }

    pub(crate) fn answer_at(&mut self, session: u64, call: u64, result: Result<Value, String>, now: Instant) {
        let (value, error) = match result {
            Ok(v) => (v, None),
            Err(e) => (Value::Null, Some(e)),
        };
        let sent = self.sessions.get_mut(&session).map(|s| s.process.send(&HostMsg::Result { id: call, value, error }));
        if let Some(Err(e)) = sent {
            self.fail_session(session, WidgetErrorKind::Runtime(format!("reply: {e}")), now);
        }
    }

    /// Next time the host should tick again while hidden (interval refreshes and timeouts), as a
    /// delay from `now`. Returns `None` when nothing is scheduled.
    pub(crate) fn next_repaint_in(&self, now: Instant, visible: bool) -> Option<Duration> {
        let mut earliest: Option<Instant> = None;
        let mut consider = |t: Instant| {
            if earliest.is_none_or(|e| t < e) {
                earliest = Some(t);
            }
        };
        for s in self.sessions.values() {
            if !s.got_card {
                consider(s.started_at + FIRST_CARD_TIMEOUT);
            }
        }
        for e in self.entries.values() {
            if let (Some(t), Some(_)) = (e.pending_action_at, e.session) {
                consider(t + ACTION_TIMEOUT);
            }
            let unavailable = matches!(
                e.status,
                WidgetStatus::Error(
                    WidgetErrorKind::MissingExtension
                        | WidgetErrorKind::MissingWidget
                        | WidgetErrorKind::MissingEntry
                        | WidgetErrorKind::SetupRequired(_)
                )
            );
            if unavailable || matches!(&e.status, WidgetStatus::Error(WidgetErrorKind::Spawn(s)) if s == "node_missing") {
                continue;
            }
            if !visible {
                if let Some(secs) = e.interval_secs {
                    if e.session.is_none() {
                        let interval = Duration::from_secs(secs);
                        let due = if e.needs_refresh {
                            now
                        } else {
                            match e.last_completed_at.or(e.last_attempt_at) {
                                None => now,
                                Some(t) => t + interval,
                            }
                        };
                        let when = match e.retry_at {
                            Some(r) if r > due => r,
                            _ => due,
                        };
                        consider(if when > now { when } else { now + Duration::from_millis(100) });
                    }
                }
            } else if matches!(e.status, WidgetStatus::Error(_)) {
                if let Some(t) = e.retry_at {
                    consider(t);
                }
            }
        }
        earliest.map(|t| t.saturating_duration_since(now).max(Duration::from_millis(50)))
    }

    // ------------------------------------------------------------ actions / retry / dismiss

    #[allow(dead_code)]
    pub(crate) fn dispatch_action(&mut self, key: &str, action_id: &str) -> Result<(), String> {
        self.dispatch_action_at(key, action_id, Instant::now())
    }

    pub(crate) fn dispatch_action_at(&mut self, key: &str, action_id: &str, now: Instant) -> Result<(), String> {
        let Some(entry) = self.entries.get(key) else {
            return Err("unknown widget".into());
        };
        if !entry.card.as_ref().is_some_and(|c| c.live) {
            return Err("widget card is cached, not live".into());
        }
        let Some(session) = entry.session else {
            return Err("widget is not running".into());
        };
        if self.sessions.get(&session).map(|s| s.kind) != Some(WidgetSessionKind::Visible) {
            return Err("widget is not live".into());
        }
        if action_id.is_empty() {
            return Err("empty action id".into());
        }
        let sent = self.sessions.get_mut(&session).map(|s| s.process.send(&HostMsg::Action { id: action_id.to_string(), values: None }));
        match sent {
            Some(Ok(())) => {
                if let Some(e) = self.entries.get_mut(key) {
                    e.pending_action_at = Some(now);
                }
                Ok(())
            }
            Some(Err(e)) => {
                self.fail_session(session, WidgetErrorKind::Runtime(format!("action: {e}")), now);
                Err(e)
            }
            None => Err("widget is not running".into()),
        }
    }

    /// Clear transient errors/backoff and schedule a fresh load on the next tick (cached card kept).
    pub(crate) fn retry(&mut self, key: &str) {
        if let Some(e) = self.entries.get_mut(key) {
            if matches!(e.status, WidgetStatus::Error(_)) {
                e.status = if e.card.is_some() { WidgetStatus::Ready } else { WidgetStatus::Loading };
            }
            e.retry_at = None;
            e.last_attempt_at = None;
            e.pending_action_at = None;
            e.needs_refresh = true;
        }
    }

    /// Dismiss a transient error card, keeping the cached card/state.
    #[allow(dead_code)]
    pub(crate) fn dismiss(&mut self, key: &str) {
        if let Some(e) = self.entries.get_mut(key) {
            if matches!(e.status, WidgetStatus::Error(_)) {
                e.status = if e.card.is_some() { WidgetStatus::Ready } else { WidgetStatus::Loading };
            }
            e.retry_at = None;
        }
    }

    /// Clear the cached/in-memory card and its cache file (selection stays).
    #[allow(dead_code)]
    pub(crate) fn clear_cache(&mut self, key: &str) {
        let Some(e) = self.entries.get_mut(key) else { return };
        let ext = e.extension.clone();
        let widget = e.widget.clone();
        e.card = None;
        if matches!(e.status, WidgetStatus::Ready | WidgetStatus::Running) {
            e.status = WidgetStatus::Loading;
        }
        self.clear_cache_file(&ext, &widget);
    }

    /// Test seam: install a managed state directly (used by launcher rendering tests).
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn test_upsert_state(&mut self, state: WidgetState) {
        let key = state.key.clone();
        if !self.selected_order.contains(&key) {
            self.selected_order.push(key.clone());
        }
        self.entries.insert(key, state);
    }
}
