//! Raycast extensions in the launcher: supervises the Node sidecar of the running command,
//! turns its render tree into launcher rows and actions, and answers its clipboard / storage / open
//! requests. Pure parts (manifests, protocol, view model, storage) live in `ferrocast_core::extensions`.

use super::*;
use ferrocast_core::extensions::hostcalls;
use ferrocast_core::extensions::manifest::{self, Manifest, Mode};
use ferrocast_core::extensions::node::{self, NodeInfo};
use ferrocast_core::extensions::protocol::{Environment, HostMsg, RuntimeMsg};
use ferrocast_core::extensions::sidecar::{Event, Sidecar};
use ferrocast_core::extensions::storage;
use ferrocast_core::extensions::view::{self, FormState, IconSpec, ListView, ViewModel};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A command that runs without a view is killed after this long; a view that never draws, after
/// `FIRST_RENDER_LIMIT`.
/// Background commands running at once.
const MAX_BACKGROUND: usize = 4;
const NO_VIEW_LIMIT: Duration = Duration::from_secs(60);
const FIRST_RENDER_LIMIT: Duration = Duration::from_secs(30);

// Test seams: what a build without a pasteboard or Notification Center would have shown.
#[cfg(test)]
thread_local! {
    static CONCEALED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static NOTIFIED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    static EXT_OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Replace the clipboard with a secret that clipboard managers must not record.
fn write_clipboard_concealed(text: &str) {
    #[cfg(test)]
    CONCEALED.with(|o| o.borrow_mut().push(text.to_string()));
    #[cfg(not(test))]
    clipboard::write_text_concealed(text);
}

/// A notification with an extension's own text (the launcher window is hidden).
fn notify_ext(text: &str) {
    #[cfg(test)]
    NOTIFIED.with(|o| o.borrow_mut().push(text.to_string()));
    services::notify_verbatim("Ferrocast", text);
}

#[cfg(test)]
pub(crate) fn take_concealed() -> Vec<String> {
    CONCEALED.with(|o| std::mem::take(&mut *o.borrow_mut()))
}

#[cfg(test)]
pub(crate) fn take_notified() -> Vec<String> {
    NOTIFIED.with(|o| std::mem::take(&mut *o.borrow_mut()))
}

#[cfg(test)]
pub(crate) fn take_ext_opened() -> Vec<String> {
    EXT_OPENED.with(|o| std::mem::take(&mut *o.borrow_mut()))
}

struct Session {
    sc: Sidecar,
    id: u64,
    ext: String,
    title: String,
    mode: Mode,
    assets: PathBuf,
    got_render: bool,
    /// Start of the time limit's clock; a no-view command relaunched by itself keeps the original.
    origin: Instant,
    /// Set when the session ends: the `osascript` children of its host calls are killed.
    cancel: Arc<AtomicBool>,
}

/// Why a launch did not happen (`NO_NODE` also sends the user to Settings).
const NO_NODE: &str = "Node.js 22 or newer is needed: install it or download it in Settings → Integrations";

// The `launchCommand:` errors the runtime and host return to the extension stay English on
// purpose: like Raycast's, they are for the extension's developer, not shown to the user.

/// What a `launchCommand` request adds to a plain launch.
#[derive(Debug, Default)]
pub(crate) struct LaunchExtras {
    /// `LaunchType.Background`: the command runs on its own, without a screen.
    pub background: bool,
    /// `launchContext` (always an object).
    pub context: Option<Value>,
    pub fallback_text: Option<String>,
}

/// The `type`, `context` and `fallbackText` of a `launchCommand` request. Anything but the two
/// Raycast launch types, or a context that is not an object, is refused.
pub(crate) fn launch_extras(params: &Value) -> Result<LaunchExtras, String> {
    let background = match params.get("type") {
        None | Some(Value::Null) => false,
        Some(Value::String(t)) if t == "userInitiated" => false,
        Some(Value::String(t)) if t == "background" => true,
        Some(t) => return Err(format!("launchCommand: invalid type {t}, use LaunchType.UserInitiated or LaunchType.Background")),
    };
    let context = match params.get("context") {
        None | Some(Value::Null) => None,
        Some(c @ Value::Object(_)) => Some(c.clone()),
        Some(_) => return Err("launchCommand: context must be an object".into()),
    };
    let fallback_text = match params.get("fallbackText") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => Some(t.clone()),
        Some(_) => return Err("launchCommand: fallbackText must be a string".into()),
    };
    Ok(LaunchExtras { background, context, fallback_text })
}

/// The text of [`NO_NODE`] in the interface language (what `ext_launch_with` returns).
fn no_node() -> String {
    tr(NO_NODE).into_owned()
}

impl ExtState {
    /// A discovery scan finished.
    pub(crate) fn node_found(&mut self, n: Option<NodeInfo>) {
        self.scanning = false;
        if n.is_some() {
            self.node = n;
        }
    }

    /// The download finished (`None`: it failed).
    pub(crate) fn download_finished(&mut self, n: Option<NodeInfo>) {
        self.downloading = false;
        if n.is_some() {
            self.node = n;
        }
    }

    /// Should the Settings section look for Node again (one that was installed since)?
    pub(crate) fn should_rescan(&self, now: Instant) -> bool {
        self.node.is_none()
            && !self.downloading
            && !self.scanning
            && self.last_scan.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(5))
    }

    pub(crate) fn begin_scan(&mut self, now: Instant) {
        self.scanning = true;
        self.last_scan = Some(now);
    }
}

/// Test hooks: a session around a process that does nothing, and a look at the private state.
#[cfg(test)]
impl ExtState {
    pub(crate) fn test_install_session(&mut self, id: u64, view: bool, age: Duration) {
        let sc = Sidecar::spawn(std::path::Path::new("/usr/bin/true"), std::path::Path::new("/nonexistent"), &std::env::temp_dir(), |_| {})
            .expect("spawn /usr/bin/true");
        self.sess = Some(Session {
            sc,
            id,
            ext: "e".into(),
            title: "E".into(),
            mode: if view { Mode::View } else { Mode::NoView },
            assets: PathBuf::new(),
            got_render: true,
            origin: Instant::now() - age,
            cancel: Arc::new(AtomicBool::new(false)),
        });
    }
    pub(crate) fn test_set_list(&mut self, filtering: bool, items: &[(&str, &str)]) {
        let items = items
            .iter()
            .map(|(id, title)| view::ListItem {
                id: (*id).into(),
                title: (*title).into(),
                subtitle: String::new(),
                icon: IconSpec::Builtin("star".into()),
                accessories: vec![],
                keywords: vec![],
                actions: vec![],
                detail: None,
            })
            .collect();
        self.views = vec![ViewModel::List(ListView {
            filtering,
            sections: vec![view::ListSection { title: String::new(), items }],
            ..Default::default()
        })];
    }
    pub(crate) fn test_set_node(&mut self, n: Option<NodeInfo>) {
        self.node = n;
    }
    pub(crate) fn test_set_manifests(&mut self, m: Vec<Manifest>) {
        self.manifests = m;
        self.loaded = true;
    }
    pub(crate) fn test_set_base(&mut self, b: usize) {
        self.base = b;
    }
    pub(crate) fn test_view_count(&self) -> usize {
        self.views.len()
    }
    pub(crate) fn test_view_title(&self, depth: usize) -> Option<String> {
        match self.views.get(depth.checked_sub(1)?)? {
            ViewModel::List(l) => Some(l.title.clone()),
            _ => None,
        }
    }
    pub(crate) fn test_install_bg_session(&mut self, id: u64, age: Duration) {
        let main = self.sess.take();
        self.test_install_session(id, false, age);
        let s = self.sess.take().expect("installed");
        self.bg.push(s);
        self.sess = main;
    }
    pub(crate) fn test_has_bg(&self, id: u64) -> bool {
        self.bg.iter().any(|s| s.id == id)
    }
    pub(crate) fn test_has_session(&self) -> bool {
        self.sess.is_some()
    }
    pub(crate) fn test_pending(&self) -> hostcalls::Pending {
        self.pending.clone()
    }
    pub(crate) fn test_cancel_flag(&self) -> Option<Arc<AtomicBool>> {
        self.sess.as_ref().map(|s| s.cancel.clone())
    }
    pub(crate) fn test_set_nav_title(&mut self, t: &str) {
        if let Some(ViewModel::List(l)) = self.views.last_mut() {
            l.title = t.into();
        } else {
            self.views = vec![ViewModel::List(ListView { title: t.into(), ..Default::default() })];
        }
    }
    /// The extension renders the on-screen form again with `value` for field `id`.
    pub(crate) fn test_render_echo(&mut self, id: &str, value: Value) {
        if let Some(ViewModel::Form(f)) = self.views.last_mut() {
            f.fields.iter_mut().filter(|x| x.id == id).for_each(|x| x.initial = value.clone());
            let f = f.clone();
            self.form.sync(&f);
        }
    }
    /// A form on screen with fields `(id, on_change, controlled)`.
    pub(crate) fn test_set_form(&mut self, fields: Vec<(&str, bool, bool)>) {
        use view::{FieldKind, FormField, FormView};
        let fields = fields
            .into_iter()
            .map(|(id, on_change, controlled)| FormField {
                id: id.into(),
                kind: FieldKind::Text,
                title: id.into(),
                placeholder: String::new(),
                info: String::new(),
                error: String::new(),
                options: vec![],
                initial: Value::String(String::new()),
                controlled,
                on_change,
                text: String::new(),
            })
            .collect();
        self.views = vec![ViewModel::Form(FormView { fields, ..Default::default() })];
    }
}

#[derive(Default)]
pub struct ExtState {
    manifests: Vec<Manifest>,
    loaded: bool,
    node: Option<NodeInfo>,
    node_checked: bool,
    scanning: bool,
    last_scan: Option<Instant>,
    pub(crate) downloading: bool,
    sess: Option<Session>,
    /// `LaunchType.Background` commands, each in a process of its own (never on the screen stack).
    bg: Vec<Session>,
    next_id: u64,
    /// One view model per navigation depth of the running command.
    views: Vec<ViewModel>,
    /// Index in `App::stack` of the first view of the running command.
    base: usize,
    sent_query: String,
    sent_sel: Option<String>,
    /// What the user typed into the form on screen.
    pub(crate) form: FormState,
    /// Dropdown option the user picked, by the dropdown's `_id`.
    dropdown_choice: std::collections::HashMap<String, String>,
    /// Host calls that a thread is still answering, across relaunches (never reset by a launch).
    pending: hostcalls::Pending,
    /// `launchCommand` requests of the last few seconds.
    launches: hostcalls::LaunchLimiter,
    /// In-memory LocalStorage of every extension that asked for it.
    local: storage::LocalStores,
    /// The preferences form of one extension while Settings → Integrations shows it.
    prefs: Option<PrefsEdit>,
    /// Host lifecycle of selected extension widgets (T9).
    pub(crate) widgets: crate::ext_widgets::WidgetManager,
    /// Widget package installer override (tests); `None` uses the production core downloader.
    pub(crate) widget_installer: Option<WidgetInstaller>,
    /// URL of the widget install running off the UI thread, if any (debounces duplicate links).
    pub(crate) widget_install_running: Option<String>,
}

/// Injectable widget package installer seam: production downloads with the core curl adapter.
pub(crate) type WidgetInstaller = std::sync::Arc<
    dyn Fn(&str, &std::path::Path) -> Result<ferrocast_core::widgets_store::InstallSummary, ferrocast_core::widgets_store::InstallError>
        + Send
        + Sync,
>;

/// What the user is editing in the preferences form of an extension.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PrefsEdit {
    pub ext: String,
    /// One value per preference name: a string, or a bool for a checkbox.
    pub values: serde_json::Map<String, Value>,
    /// Why the form was opened ("" when the user opened it).
    pub notice: String,
}

impl ExtState {
    /// Stop every background command (dropping a session stops its process group and reaps it).
    pub(crate) fn stop_background(&mut self) {
        for s in self.bg.drain(..) {
            s.cancel.store(true, Ordering::SeqCst);
        }
    }

    /// The running command with this session id, whether it is the user's or a background one.
    fn session_mut(&mut self, id: u64) -> Option<&mut Session> {
        self.sess.as_mut().filter(|s| s.id == id).or_else(|| self.bg.iter_mut().find(|s| s.id == id))
    }
    #[cfg(test)]
    pub(crate) fn prefs_edit(&self) -> Option<&PrefsEdit> {
        self.prefs.as_ref()
    }
    #[cfg(test)]
    pub(crate) fn prefs_edit_mut(&mut self) -> Option<&mut PrefsEdit> {
        self.prefs.as_mut()
    }
    pub(crate) fn take_prefs(&mut self) -> Option<PrefsEdit> {
        self.prefs.take()
    }
    pub(crate) fn put_prefs(&mut self, p: Option<PrefsEdit>) {
        self.prefs = p;
    }
    pub(crate) fn manifests(&self) -> &[Manifest] {
        &self.manifests
    }
}

/// How a runtime request is answered.
pub(crate) enum Reply {
    /// Right away.
    Now(Result<Value, String>),
    /// A background thread sends `Event::Reply` when it has the answer.
    Later,
    /// The request replaced the running command; nobody is waiting any more.
    Replaced,
}

/// Folder Raycast installs extensions into (debug and test builds only: `FERROCAST_RAYCAST_EXT_DIR`
/// overrides it; a release build always reads `~/.config/raycast/extensions`).
fn raycast_extensions_dir() -> Option<PathBuf> {
    #[cfg(any(debug_assertions, test))]
    if let Some(d) = std::env::var_os("FERROCAST_RAYCAST_EXT_DIR") {
        return Some(PathBuf::from(d));
    }
    dirs::home_dir().map(|h| h.join(".config/raycast/extensions"))
}

/// Manifests discovered from both the Ferrocast-owned widgets directory and the Raycast extensions
/// directory. Deduplication is by manifest `name`: if the same extension name exists in both
/// roots, the Ferrocast-owned copy wins. Toggles, saved preferences and LocalStorage are keyed by
/// manifest name, so they always address that preferred copy. A missing root contributes nothing;
/// the result is sorted by title (case-insensitive) then folder, matching single-root discovery.
fn scan_extension_manifests(raycast_dir: Option<&std::path::Path>, widgets_dir: &std::path::Path) -> Vec<Manifest> {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<Manifest> = manifest::discover(widgets_dir)
        .into_iter()
        .chain(raycast_dir.map(manifest::discover).unwrap_or_default())
        .filter(|m| seen.insert(m.name.clone()))
        .collect();
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()).then_with(|| a.dir.cmp(&b.dir)));
    out
}

pub(crate) fn map_shortcut(s: &view::Shortcut) -> Option<(Modifiers, Key)> {
    let mut m = Modifiers::NONE;
    for x in &s.modifiers {
        match x.as_str() {
            "cmd" => m.command = true,
            "shift" => m.shift = true,
            "opt" | "alt" => m.alt = true,
            "ctrl" => m.ctrl = true,
            _ => {}
        }
    }
    let name = match s.key.to_lowercase().as_str() {
        "return" | "enter" => "Enter".to_string(),
        "delete" | "backspace" => "Backspace".to_string(),
        "arrowdown" => "ArrowDown".into(),
        "arrowup" => "ArrowUp".into(),
        "arrowleft" => "ArrowLeft".into(),
        "arrowright" => "ArrowRight".into(),
        "escape" => "Escape".into(),
        "tab" => "Tab".into(),
        "space" => "Space".into(),
        k if k.chars().count() == 1 => k.to_uppercase(),
        _ => return None,
    };
    Key::from_name(&name).map(|k| (m, k))
}

fn builtin_glyph(name: &str) -> &'static str {
    match name {
        "Star" | "StarCircle" => "sf:star",
        "Clipboard" => "sf:doc.on.clipboard",
        "Document" | "BlankDocument" | "Text" => "sf:doc.text",
        "Link" => "sf:link",
        "Globe" | "Network" => "sf:globe",
        "Terminal" | "Code" => "sf:terminal",
        "Folder" => "sf:folder",
        "Image" | "Camera" => "sf:photo",
        "Calendar" | "Clock" => "sf:calendar",
        "Person" | "PersonCircle" => "sf:person",
        "Trash" | "Xmark" => "sf:trash",
        "Pencil" => "sf:pencil",
        "MagnifyingGlass" => "sf:magnifyingglass",
        "Checkmark" | "CheckCircle" => "sf:checkmark.circle",
        "ExclamationMark" | "Warning" => "sf:exclamationmark.triangle",
        "Bookmark" => "sf:bookmark",
        "Gear" | "Cog" => "sf:gearshape",
        _ => "sf:square.grid.2x2",
    }
}

/// The Settings sentence next to the toggle (security, S5): everything an extension can reach.
pub(crate) const EXT_DISCLOSURE: &str =
    "Extensions are programs written by other people. They run on this Mac with your permissions: they can read your files, use the network, see what you copy, read the text you have selected in other apps and see the list of apps you use. Turn this on only for extensions you installed and trust.";

const EXT_GLYPH_COLOR: [u8; 3] = [150, 110, 255];

impl App {
    // ------------------------------------------------------------ discovery (opt-in)

    /// Load the installed manifests once, only while the setting is on. Nothing is read otherwise.
    /// Settings → Integrations is showing and no Node is known: look again (a Node installed since).
    pub(crate) fn ext_rescan_node_if_needed(&mut self) {
        if !self.settings.run_raycast_extensions || !self.ext.should_rescan(Instant::now()) {
            return;
        }
        self.ext.node_checked = true;
        self.ext.begin_scan(Instant::now());
        let (dir, bus) = (self.store.root.clone(), self.bus.clone());
        std::thread::spawn(move || bus.send(Msg::ExtNodeFound(node::find_node(&dir))));
    }

    pub(crate) fn ext_ensure_loaded(&mut self) {
        if !self.settings.run_raycast_extensions || self.ext.loaded {
            return;
        }
        self.ext.loaded = true;
        let raycast = raycast_extensions_dir();
        let widgets = ferrocast_core::storage::widgets_extensions_dir(&self.store.root);
        self.ext.manifests = scan_extension_manifests(raycast.as_deref(), &widgets);
        if !self.ext.node_checked {
            self.ext_rescan_node_if_needed();
        }
    }

    /// The toggle changed.
    pub(crate) fn ext_settings_changed(&mut self) {
        self.ext_kill();
        self.ext.stop_background();
        self.ext.widgets.stop_all();
        self.ext.loaded = false;
        self.ext.manifests.clear();
        self.rebuild();
    }

    /// Start installing a widget package from a `ferrocast://widgets/install?url=` link. Validates
    /// the URL first, debounces while another install is running, then downloads and installs off
    /// the UI thread so the launcher stays responsive.
    pub(crate) fn widget_install_start(&mut self, url: String) {
        if let Err(e) = ferrocast_core::widgets_store::validate_install_url(&url) {
            self.widget_install_toast(e.user_message());
            return;
        }
        if let Some(running) = self.ext.widget_install_running.as_deref() {
            if running != url {
                self.widget_install_toast(tr("A widget install is already running; wait for it to finish first").into_owned());
            }
            return;
        }
        self.ext.widget_install_running = Some(url.clone());
        let installer = self.ext.widget_installer.clone().unwrap_or_else(|| {
            std::sync::Arc::new(|url: &str, root: &std::path::Path| ferrocast_core::widgets_store::install_from_url(url, root))
        });
        let root = self.store.root.clone();
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            let result = installer(&url, &root);
            bus.send(Msg::WidgetInstalled { url, result });
        });
    }

    /// Result of a background widget package install: rescan discovered extensions on success and
    /// report a localized toast; failures map machine errors to a concise localized message and
    /// never include raw URLs or credentials.
    pub(crate) fn widget_installed(
        &mut self,
        url: &str,
        result: Result<ferrocast_core::widgets_store::InstallSummary, ferrocast_core::widgets_store::InstallError>,
    ) {
        if self.ext.widget_install_running.as_deref() == Some(url) {
            self.ext.widget_install_running = None;
        }
        match result {
            Ok(summary) => {
                self.ext_log(&format!("installed widget extension {} ({})", summary.extension_name, summary.widgets.join(", ")));
                self.ext_settings_changed();
                self.ext_widgets_tick(Instant::now());
                let msg = trf("Installed {title}. Add it in Settings → Widgets.", &[("title", &summary.title)]);
                self.widget_install_toast(msg);
            }
            Err(e) => {
                self.ext_log("widget install failed");
                self.widget_install_toast(e.user_message());
            }
        }
    }

    /// Show an install result as a toast; when the launcher is hidden also raise a notification so
    /// the user sees the result without opening it.
    fn widget_install_toast(&mut self, msg: String) {
        if self.visible {
            self.toast(msg);
        } else {
            self.toast(msg.clone());
            services::notify("Ferrocast", &msg);
        }
    }

    /// Is this extension switched on (they all are until the user turns one off)?
    pub(crate) fn ext_enabled(&self, name: &str) -> bool {
        !self.settings.raycast_extensions_disabled.iter().any(|n| n == name)
    }

    /// Titles of the required preferences of a command that have no value yet.
    pub(crate) fn ext_missing_required(&self, ext: &str, cmd: &str) -> Vec<String> {
        let Some(m) = self.ext.manifests.iter().find(|m| m.name == ext) else { return vec![] };
        let Some(c) = m.commands.iter().find(|c| c.name == cmd) else { return vec![] };
        m.missing_required(c, &storage::load_preferences(&self.store.root, &m.name))
    }

    /// Show the preferences form of an extension in Settings → Integrations (`notice`: why, or "").
    pub(crate) fn ext_open_prefs(&mut self, ext: &str, notice: &str) {
        let Some(m) = self.ext.manifests.iter().find(|m| m.name == ext) else { return };
        let saved = storage::load_preferences(&self.store.root, &m.name);
        let values = m.settings_preferences().into_iter().map(|p| (p.name.clone(), p.form_value(&saved))).collect();
        self.ext.prefs = Some(PrefsEdit { ext: ext.to_string(), values, notice: notice.to_string() });
    }

    /// Write the form to `extensions/<name>/preferences.json` and close it, merging only the edited
    /// keys into the saved map so unrelated command and widget preferences survive. Only key names
    /// are logged, never values.
    pub(crate) fn ext_save_prefs(&mut self) {
        let Some(edit) = self.ext.prefs.take() else { return };
        let mut saved = storage::load_preferences(&self.store.root, &edit.ext);
        saved.extend(edit.values.clone());
        match storage::save_preferences(&self.store.root, &edit.ext, &saved) {
            Ok(()) => {
                let line = self.ext.manifests.iter().find(|m| m.name == edit.ext).map(|m| m.logged_keys(&saved)).unwrap_or_default();
                self.ext_log(&format!("preferences of {} saved (keys: {line})", edit.ext));
                self.toast("Preferences saved");
                self.ext_widgets_tick(Instant::now());
            }
            Err(e) => {
                self.toast(trf("Could not save the preferences: {e}", &[("e", &e.to_string())]));
                self.ext.prefs = Some(edit);
            }
        }
    }

    /// Save the widget-scoped preference form: load the extension's full saved map, apply only the
    /// edited keys and write the full map back, preserving shared extension/command keys and any
    /// preferences of other widgets. Triggers the T9 widget reload and logs only key names.
    pub(crate) fn ext_save_widget_prefs(&mut self, extension: &str, values: serde_json::Map<String, Value>) -> bool {
        let mut saved = storage::load_preferences(&self.store.root, extension);
        saved.extend(values);
        match storage::save_preferences(&self.store.root, extension, &saved) {
            Ok(()) => {
                let line = self.ext.manifests.iter().find(|m| m.name == extension).map(|m| m.logged_keys(&saved)).unwrap_or_default();
                self.ext_log(&format!("preferences of {} saved (keys: {line})", extension));
                self.toast("Preferences saved");
                self.ext_widgets_tick(Instant::now());
                true
            }
            Err(e) => {
                self.toast(trf("Could not save the preferences: {e}", &[("e", &e.to_string())]));
                false
            }
        }
    }

    /// Launcher rows for the commands of installed extensions.
    pub(crate) fn ext_command_items(&self) -> Vec<Item> {
        if !self.settings.run_raycast_extensions {
            return vec![];
        }
        self.ext
            .manifests
            .iter()
            .filter(|m| self.ext_enabled(&m.name))
            .flat_map(|m| {
                m.commands.iter().map(move |c| Item {
                    id: format!("ext:{}:{}", m.name, c.name),
                    title: c.title.clone(),
                    subtitle: m.title.clone(),
                    icon: Icon::Glyph("sf:puzzlepiece.extension", EXT_GLYPH_COLOR),
                    accessory: tr("Raycast Extension").into_owned(),
                    keywords: vec![m.title.clone(), m.name.clone()],
                    kind: Kind::ExtCommand { ext: m.name.clone(), cmd: c.name.clone() },
                })
            })
            .collect()
    }

    pub(crate) fn ext_node_status(&self) -> (String, bool) {
        if self.ext.downloading {
            return ("Downloading and checking Node.js…".into(), false);
        }
        match (&self.ext.node, self.ext.node_checked) {
            (Some(n), _) => (format!("Node.js {}.{}.{} · {}", n.version.0, n.version.1, n.version.2, n.path.display()), true),
            (None, true) => ("Node.js 22 or newer was not found on this Mac.".into(), false),
            (None, false) => ("Turn the setting on to look for Node.js.".into(), false),
        }
    }

    /// Settings button: fetch the official Node.js into the app's data folder. Never automatic.
    pub(crate) fn ext_download_node(&mut self) {
        if self.ext.downloading {
            return;
        }
        self.ext.downloading = true;
        let (dir, bus) = (self.store.root.clone(), self.bus.clone());
        std::thread::spawn(move || {
            let r = node::download_node(&dir).map(|p| node::probe(&p));
            bus.send(Msg::ExtNodeDownloaded(r.and_then(|n| n.ok_or_else(|| "the downloaded node does not run".to_string()))));
        });
    }

    // ------------------------------------------------------------ launching and supervising

    fn ext_log(&self, line: &str) {
        instance::log(&self.store.root, &format!("extension: {line}"));
    }

    pub(crate) fn ext_launch(&mut self, ext: &str, cmd: &str) {
        let missing = self.ext_missing_required(ext, cmd);
        if !missing.is_empty() {
            let title = self.ext.manifests.iter().find(|m| m.name == ext).map(|m| m.title.clone()).unwrap_or_default();
            self.ext_open_prefs(ext, &trf("{title} needs a value for: {names}", &[("title", &title), ("names", &missing.join(", "))]));
            self.notion_open_settings_tab();
            return;
        }
        if let Err(e) = self.ext_launch_with(ext, cmd, Default::default()) {
            if e == no_node() {
                self.notion_open_settings_tab();
            }
            self.toast(e);
        }
    }

    /// Start a command. Nothing of the running one (its screens, its process) is touched until every
    /// check has passed: a failed launch leaves it as it was and returns the reason.
    pub(crate) fn ext_launch_with(&mut self, ext: &str, cmd: &str, arguments: serde_json::Map<String, Value>) -> Result<(), String> {
        self.ext_launch_as(ext, cmd, arguments, LaunchExtras::default())
    }

    /// [`Self::ext_launch_with`] with what `launchCommand` adds. A `background` launch gets its own
    /// process next to the running command (see [`Self::ext_launch_background`]).
    pub(crate) fn ext_launch_as(
        &mut self,
        ext: &str,
        cmd: &str,
        arguments: serde_json::Map<String, Value>,
        extras: LaunchExtras,
    ) -> Result<(), String> {
        let background = extras.background;
        let m =
            self.ext.manifests.iter().find(|m| m.name == ext).cloned().ok_or_else(|| trf("unknown extension {ext}", &[("ext", ext)]))?;
        if !self.ext_enabled(&m.name) {
            return Err(trf("{title} is turned off in Settings → Integrations", &[("title", &m.title)]));
        }
        let c = m
            .commands
            .iter()
            .find(|c| c.name == cmd)
            .cloned()
            .ok_or_else(|| trf("{title} has no command {cmd}", &[("title", &m.title), ("cmd", cmd)]))?;
        if background && c.mode == Mode::View {
            return Err(trf("{title} has a view and cannot run in the background", &[("title", &c.title)]));
        }
        if background && self.ext.bg.len() >= MAX_BACKGROUND {
            return Err(tr("too many background commands are running, try again in a moment").into_owned());
        }
        let node = self.ext.node.clone().ok_or_else(no_node)?;
        let entry = m.entry(&c).map_err(|e| format!("{}: {e}", m.title))?;
        if !entry.is_file() {
            return Err(trf("{title} is not built: {cmd}.js is missing", &[("title", &m.title), ("cmd", &c.name)]));
        }
        let saved = storage::load_preferences(&self.store.root, &m.name);
        let missing = m.missing_required(&c, &saved);
        if !missing.is_empty() {
            return Err(trf(
                "Required preferences are not set ({names}): fill them in at Settings → Integrations",
                &[("names", &missing.join(", "))],
            ));
        }
        let runtime = ferrocast_core::extensions::write_runtime(&self.store.root)
            .map_err(|e| trf("Cannot write the extensions runtime: {e}", &[("e", &e.to_string())]))?;
        let view_mode = c.mode == Mode::View && !background;
        let prev = self.ext.sess.as_ref().map(|s| (s.mode == Mode::View, s.origin));
        let origin = if background { Instant::now() } else { hostcalls::carried_origin(prev, view_mode, Instant::now()) };
        let support = storage::support_dir(&self.store.root, &m.name);
        let _ = std::fs::create_dir_all(&support);
        let assets = m.dir.join("assets");
        // the new process starts before the running command is touched: when it cannot start, the
        // current command, its screens and its process stay exactly as they were
        // the id is used up even when the start fails, so a late Closed from a dropped sidecar can
        // never be mistaken for the next session's
        self.ext.next_id += 1;
        let id = self.ext.next_id;
        let bus = self.bus.clone();
        let sc = Sidecar::spawn(&node.path, &runtime, &support, move |e| bus.send(Msg::Ext(id, e)));
        let mut sc = match sc {
            Ok(sc) => sc,
            Err(e) => return Err(trf("Cannot start Node.js: {e}", &[("e", &e.to_string())])),
        };
        let launch = HostMsg::Launch {
            entry: entry.to_string_lossy().into_owned(),
            extension: m.name.clone(),
            command: c.name.clone(),
            title: c.title.clone(),
            mode: if view_mode { "view" } else { "no-view" }.into(),
            arguments,
            preferences: m.preference_values(&c, &saved),
            environment: Environment {
                extension_name: m.name.clone(),
                command_name: c.name.clone(),
                support_path: support.to_string_lossy().into_owned(),
                assets_path: assets.to_string_lossy().into_owned(),
                is_development: false,
                raycast_version: "1.100.0".into(),
                launch_type: if background { "background" } else { "userInitiated" }.into(),
            },
            launch_context: extras.context,
            fallback_text: extras.fallback_text,
            widget: None,
        };
        if let Err(e) = sc.send(&launch) {
            return Err(trf("Cannot talk to Node.js: {e}", &[("e", &e.to_string())]));
        }
        if background {
            return self.ext_launch_background(Session {
                sc,
                id,
                ext: m.name.clone(),
                title: c.title.clone(),
                mode: Mode::NoView,
                assets,
                got_render: false,
                origin,
                cancel: Arc::new(AtomicBool::new(false)),
            });
        }
        // every check passed: now the old command goes away and the new one takes over
        if self.ext.sess.is_some() {
            // a command started from inside another one replaces its screens
            self.stack.truncate(self.ext.base.max(1));
        }
        self.ext_kill();
        if view_mode && !self.visible {
            // started by another command while the launcher was hidden
            self.show();
        }
        if !view_mode {
            self.hide();
            self.reset_to_root();
        }
        self.ext_log(&format!("started {}/{} (session {id})", m.name, c.name));
        self.ext.sess = Some(Session {
            sc,
            id,
            ext: m.name.clone(),
            title: c.title.clone(),
            mode: if view_mode { Mode::View } else { Mode::NoView },
            assets,
            got_render: false,
            origin,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        self.ext.views.clear();
        self.ext.sent_query.clear();
        self.ext.sent_sel = None;
        self.ext.form = FormState::default();
        self.ext.dropdown_choice.clear();
        if view_mode {
            self.ext.base = self.stack.len();
            self.push(View::ExtList);
        }
        Ok(())
    }

    /// A `LaunchType.Background` command runs in a process of its own: it is not on the screen stack,
    /// it never hides the launcher or replaces the running command, and `ext_tick` stops it after
    /// [`NO_VIEW_LIMIT`]. Its HUD / toasts are still shown and its failures reported.
    fn ext_launch_background(&mut self, s: Session) -> Result<(), String> {
        self.ext_log(&format!("started {} in the background (session {})", s.ext, s.id));
        self.ext.bg.push(s);
        Ok(())
    }

    /// Forget a finished background command (its process dies with it, its host calls are cancelled).
    fn ext_bg_end(&mut self, id: u64) -> Option<Session> {
        let i = self.ext.bg.iter().position(|s| s.id == id)?;
        let s = self.ext.bg.remove(i);
        s.cancel.store(true, Ordering::SeqCst);
        Some(s)
    }

    /// What a background command says. It may show a HUD or toast and use host calls, but never
    /// touches the launcher: no window hiding, no screens.
    fn ext_bg_event(&mut self, id: u64, ev: Event) {
        let Some(name) = self.ext.bg.iter().find(|s| s.id == id).map(|s| s.ext.clone()) else { return };
        match ev {
            Event::Stderr(l) => self.ext_log(&format!("{name}: {l}")),
            Event::BadLine(l) => self.ext_log(&format!("{name}: unexpected output: {l}")),
            Event::TooLong => {
                self.ext_bg_end(id);
                self.toast(trf("{name} sent a message that was too large and was stopped", &[("name", &name)]));
            }
            Event::Closed => {
                // a finished command sent `Exit` first and is already gone: this one died
                self.ext_log(&format!("{name}: background process ended"));
                if let Some(s) = self.ext_bg_end(id) {
                    let text = trf("{title} stopped", &[("title", &s.title)]);
                    if self.visible {
                        self.toast(text);
                    } else {
                        notify_ext(&text);
                    }
                }
            }
            Event::Reply { call, result } => self.ext_answer(id, call, result),
            Event::Msg(m) => match m {
                RuntimeMsg::Toast { style, title, message, own_title } => {
                    let title = if own_title { tr(&title).into_owned() } else { title };
                    let sep = if title.is_empty() || message.is_empty() { "" } else { ": " };
                    let text = format!("{title}{sep}{message}");
                    let text = if style == "failure" { format!("⚠ {text}") } else { text };
                    if self.visible {
                        self.toast_verbatim(text);
                    } else if style != "animated" {
                        notify_ext(&text);
                    }
                }
                RuntimeMsg::Hud { title, own_title } => notify_ext(&if own_title { tr(&title).into_owned() } else { title }),
                RuntimeMsg::Call { id: call, method, params } => match self.ext_call(&name, id, call, &method, &params) {
                    Reply::Now(r) => self.ext_answer(id, call, r),
                    Reply::Later | Reply::Replaced => {}
                },
                RuntimeMsg::Exit => {
                    self.ext_bg_end(id);
                }
                // a screen, the window or the navigation belong to the user's command
                RuntimeMsg::Render { .. }
                | RuntimeMsg::Pop { .. }
                | RuntimeMsg::PopToRoot
                | RuntimeMsg::CloseMainWindow
                | RuntimeMsg::Widget { .. }
                | RuntimeMsg::WidgetError { .. } => {}
            },
        }
    }

    /// Stop the running command's process and forget its screens.
    pub(crate) fn ext_kill(&mut self) {
        if let Some(s) = self.ext.sess.take() {
            // the session's `osascript` children (alerts wait up to 300 s) are killed with it
            s.cancel.store(true, Ordering::SeqCst);
            self.ext_log(&format!("stopped {} (session {})", s.ext, s.id));
        }
        self.ext.views.clear();
    }

    /// Back to the root: a command with a view dies with its screens (a no-view command keeps going).
    pub(crate) fn ext_leave_root(&mut self) {
        if self.ext.sess.as_ref().is_some_and(|s| s.mode == Mode::View) {
            self.ext_kill();
        }
    }

    fn ext_top_depth(&self) -> Option<usize> {
        matches!(self.view(), View::ExtList | View::ExtDetail | View::ExtForm).then(|| self.stack.len().saturating_sub(self.ext.base))
    }

    /// Called by `pop()` before it leaves an extension screen.
    pub(crate) fn ext_before_pop(&mut self) {
        let Some(depth) = self.ext_top_depth() else { return };
        if depth > 1 {
            self.ext.views.truncate(depth - 1);
            self.ext.sent_query.clear();
            self.ext.sent_sel = None;
            if let Some(s) = self.ext.sess.as_mut() {
                let _ = s.sc.send(&HostMsg::Pop);
            }
        } else {
            self.ext_kill();
        }
    }

    /// Per-frame housekeeping: timeouts, and forwarding search text / selection to the runtime.
    pub(crate) fn ext_tick(&mut self) {
        let late: Vec<(u64, String)> =
            self.ext.bg.iter().filter(|s| s.origin.elapsed() > NO_VIEW_LIMIT).map(|s| (s.id, s.title.clone())).collect();
        for (id, title) in late {
            self.ext_bg_end(id);
            self.toast(trf("{title} did not finish in time and was stopped", &[("title", &title)]));
        }
        let Some(s) = self.ext.sess.as_mut() else { return };
        let age = s.origin.elapsed();
        let (view_mode, got) = (s.mode == Mode::View, s.got_render);
        if hostcalls::view_expired(view_mode, self.visible, self.hidden_at.elapsed()) {
            // hidden longer than the launcher keeps its screens (see `show`): nothing may keep running
            let title = s.title.clone();
            self.ext_log(&format!("{title}: hidden for over {} s, stopped", hostcalls::HIDDEN_VIEW_LIMIT.as_secs()));
            self.reset_to_root();
            return;
        }
        if (!view_mode && age > NO_VIEW_LIMIT) || (view_mode && !got && age > FIRST_RENDER_LIMIT) {
            let title = s.title.clone();
            self.ext_kill();
            self.toast(trf("{title} did not finish in time and was stopped", &[("title", &title)]));
            return;
        }
        if view_mode && self.ext_top_depth().is_none() {
            // its screens are gone (root reached some other way)
            self.ext_kill();
            return;
        }
        if !matches!(self.view(), View::ExtList) {
            return;
        }
        let q = self.query.clone();
        if q != self.ext.sent_query {
            self.ext.sent_query = q.clone();
            if let Some(s) = self.ext.sess.as_mut() {
                let _ = s.sc.send(&HostMsg::Search { text: q.clone() });
            }
        }
        let sel = self.ext_selected_id(q.trim());
        if sel != self.ext.sent_sel {
            self.ext.sent_sel = sel.clone();
            if let Some(s) = self.ext.sess.as_mut() {
                let _ = s.sc.send(&HostMsg::Selection { id: sel });
            }
        }
    }

    // ------------------------------------------------------------ runtime -> app

    pub(crate) fn ext_event(&mut self, id: u64, ev: Event) {
        if self.ext.widgets.has_session(id) {
            return self.ext_widget_event_at(id, ev, Instant::now());
        }
        if self.ext.bg.iter().any(|s| s.id == id) {
            return self.ext_bg_event(id, ev);
        }
        let Some(s) = self.ext.sess.as_ref().filter(|s| s.id == id) else { return };
        let name = s.ext.clone();
        match ev {
            Event::Stderr(l) => self.ext_log(&format!("{name}: {l}")),
            Event::BadLine(l) => self.ext_log(&format!("{name}: unexpected output: {l}")),
            Event::TooLong => {
                self.ext_log(&format!("{name}: stdout line over 16 MB, stopping the command"));
                self.ext_kill();
                self.toast(trf("{name} sent a message that was too large and was stopped", &[("name", &name)]));
            }
            Event::Closed => {
                self.ext_log(&format!("{name}: process ended"));
                self.ext_finished();
            }
            Event::Reply { call, result } => self.ext_answer(id, call, result),
            Event::Msg(m) => match m {
                RuntimeMsg::Render { depth, tree } => self.ext_render(depth, &tree),
                RuntimeMsg::Pop { depth } => self.ext_pop(depth),
                RuntimeMsg::Toast { style, title, message, own_title } => {
                    // a title the runtime wrote is ours to translate; the extension's own is shown as written
                    let title = if own_title { tr(&title).into_owned() } else { title };
                    let sep = if title.is_empty() || message.is_empty() { "" } else { ": " };
                    let text = format!("{title}{sep}{message}");
                    let text = if style == "failure" { format!("⚠ {text}") } else { text };
                    if self.visible {
                        self.toast_verbatim(text);
                    } else if style != "animated" {
                        // a progress toast ("Loading") is not worth a banner of its own
                        notify_ext(&text);
                    }
                }
                RuntimeMsg::Hud { title, own_title } => {
                    // the window hides at once, so an in-window toast would never be seen
                    notify_ext(&if own_title { tr(&title).into_owned() } else { title });
                    self.hide();
                    self.reset_to_root();
                }
                RuntimeMsg::Call { id: call, method, params } => match self.ext_call(&name, id, call, &method, &params) {
                    Reply::Now(r) => self.ext_answer(id, call, r),
                    Reply::Later | Reply::Replaced => {}
                },
                RuntimeMsg::PopToRoot | RuntimeMsg::CloseMainWindow => {
                    self.hide();
                    self.reset_to_root();
                }
                RuntimeMsg::Widget { .. } | RuntimeMsg::WidgetError { .. } => {}
                RuntimeMsg::Exit => self.ext_finished(),
            },
        }
    }

    fn ext_answer(&mut self, session: u64, call: u64, r: Result<Value, String>) {
        if let Some(s) = self.ext.session_mut(session) {
            let (value, error) = match r {
                Ok(v) => (v, None),
                Err(e) => (Value::Null, Some(e)),
            };
            let _ = s.sc.send(&HostMsg::Result { id: call, value, error });
        }
    }

    /// Run `f` off the UI thread and deliver its result as the answer to runtime call `call`.
    /// `f` gets the session's cancel flag (set when the session ends) to stop what it runs.
    fn ext_later(&mut self, session: u64, call: u64, f: impl FnOnce(&AtomicBool) -> Result<Value, String> + Send + 'static) -> Reply {
        let cancel = self
            .ext
            .sess
            .as_ref()
            .filter(|s| s.id == session)
            .map(|s| s.cancel.clone())
            .or_else(|| self.ext.bg.iter().find(|s| s.id == session).map(|s| s.cancel.clone()))
            .or_else(|| self.ext.widgets.cancel_flag(session));
        let Some(cancel) = cancel else {
            return Reply::Now(Err("the command is not running".into()));
        };
        let Some(slot) = self.ext.pending.acquire() else {
            return Reply::Now(Err("too many requests in flight, try again".into()));
        };
        let bus = self.bus.clone();
        std::thread::spawn(move || {
            let result = f(&cancel);
            // the slot is given back when the work is over, not when the answer is read
            drop(slot);
            bus.send(Msg::Ext(session, Event::Reply { call, result }));
        });
        Reply::Later
    }

    /// The process ended (it asked to, or it died).
    fn ext_finished(&mut self) {
        let Some(s) = self.ext.sess.take() else { return };
        if s.mode == Mode::View && self.ext_top_depth().is_some() {
            if !s.got_render {
                self.toast(trf("{title} stopped without showing anything", &[("title", &s.title)]));
                self.ext.views.clear();
                self.stack.truncate(self.ext.base.max(1));
                self.query.clear();
                self.selected = 0;
            } else {
                self.toast(trf("{title} stopped", &[("title", &s.title)]));
            }
        }
    }

    /// The runtime popped a screen and `depth` remain: the only message that removes one.
    fn ext_pop(&mut self, depth: usize) {
        if depth == 0 || depth >= self.ext.views.len() {
            return;
        }
        self.ext.views.truncate(depth);
        self.stack.truncate(self.ext.base + depth);
        self.query.clear();
        self.selected = 0;
        self.ext.sent_query.clear();
        self.ext.sent_sel = None;
        self.ext.form = FormState::default();
        self.sec_dirty = true;
    }

    /// A screen's tree: the next depth pushes a screen, an existing depth is updated in place
    /// (a lower screen may re-render while a screen above it is shown).
    fn ext_render(&mut self, depth: usize, tree: &ferrocast_core::extensions::protocol::Node) {
        if depth == 0 || depth > self.ext.views.len() + 1 {
            return;
        }
        let Some(s) = self.ext.sess.as_mut() else { return };
        s.got_render = true;
        let vm = view::build(tree);
        if depth < self.ext.views.len() {
            let kind = ext_view_for(Some(&vm));
            self.ext.views[depth - 1] = vm;
            if let Some(slot) = self.stack.get_mut(self.ext.base + depth - 1) {
                *slot = kind;
            }
            self.sec_dirty = true;
            return;
        }
        let changed_depth = depth != self.ext.views.len();
        self.ext.views.truncate(depth - 1);
        self.ext.views.push(vm);
        let want = self.ext.base + depth;
        while self.stack.len() < want {
            let v = ext_view_for(self.ext.views.get(self.stack.len() - self.ext.base));
            self.push(v);
        }
        let kind = ext_view_for(self.ext.views.last());
        if let Some(top) = self.stack.last_mut() {
            *top = kind;
        }
        if changed_depth {
            self.ext.sent_query.clear();
            self.ext.sent_sel = None;
            self.ext.form = FormState::default();
        }
        if let Some(ViewModel::Form(f)) = self.ext.views.last() {
            let f = f.clone();
            self.ext.form.sync(&f);
        }
        self.sec_dirty = true;
    }

    pub(crate) fn ext_call(&mut self, ext: &str, session: u64, call: u64, method: &str, params: &Value) -> Reply {
        let is_view = self.ext.sess.as_ref().is_some_and(|s| s.id == session && s.mode == Mode::View);
        if let Err(e) = hostcalls::call_allowed(method, is_view, self.visible) {
            return Reply::Now(Err(e));
        }
        match method {
            "apps.list" => Reply::Now(Ok(Value::Array(
                self.apps.iter().map(|a| hostcalls::application_json(&a.name, &a.path.to_string_lossy(), a.bundle_id.as_deref())).collect(),
            ))),
            "apps.frontmost" => {
                let pid = self.prev_pid;
                let app = running::running_apps().into_iter().find(|a| Some(a.pid) == pid).or_else(running::frontmost);
                Reply::Now(match app.and_then(|a| Some((a.name, a.path?, a.bundle_id))) {
                    Some((n, p, b)) => Ok(hostcalls::application_json(&n, &p, b.as_deref())),
                    None => Err("Unable to determine the frontmost application".into()),
                })
            }
            "apps.default" => {
                let path = params.get("path").and_then(Value::as_str).unwrap_or("").to_string();
                match hostcalls::default_app_script(&path) {
                    Err(e) => Reply::Now(Err(e)),
                    Ok(script) => self.ext_later(session, call, move |cancel| {
                        let out = ferrocast_macos::system::osascript_raw(&script, 5, Some(cancel))
                            .map_err(|_| "No default application for this file".to_string())?;
                        let app = out.trim().trim_end_matches('/').to_string();
                        let name = hostcalls::app_name_from_path(&app).ok_or("No default application for this file")?;
                        let bundle = std::process::Command::new("/usr/bin/mdls")
                            .args(["-name", "kMDItemCFBundleIdentifier", "-raw"])
                            .arg(&app)
                            .output()
                            .ok()
                            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                            .filter(|b| !b.is_empty() && b != "(null)");
                        Ok(hostcalls::application_json(&name, &app, bundle.as_deref()))
                    }),
                }
            }
            "selection.text" => match self.prev_pid {
                None => Reply::Now(Err("Unable to get selected text".into())),
                Some(pid) => self.ext_later(session, call, move |cancel| {
                    // verbatim: the selection keeps its leading / trailing whitespace
                    let out = ferrocast_macos::system::osascript_raw(&hostcalls::selection_script(pid), 3, Some(cancel))
                        .map_err(|_| "Unable to get selected text".to_string())?;
                    hostcalls::parse_selection(&out).map(Value::String)
                }),
            },
            m if m.starts_with("localStorage.") => match self.ext.local.call(&self.store.root, ext, m, params) {
                Err(e) => Reply::Now(Err(e)),
                Ok((v, persist)) => {
                    // memory is updated at once; one thread per extension writes the file (bursts coalesce)
                    if let Some(p) = persist {
                        let (root, name) = (self.store.root.clone(), ext.to_string());
                        p.spawn(move |e| instance::log(&root, &format!("extension: {name}: LocalStorage not saved: {e}")));
                    }
                    Reply::Now(Ok(v))
                }
            },
            "alert.confirm" if self.ext.bg.iter().any(|s| s.id == session) => {
                Reply::Now(Err("not available from a background command: it has no window to ask in".into()))
            }
            "alert.confirm" => match hostcalls::confirm_script(params) {
                Err(e) => Reply::Now(Err(e)),
                Ok((script, primary)) => self.ext_later(session, call, move |cancel| {
                    let r = ferrocast_macos::system::osascript_raw(&script, 300, Some(cancel)).map_err(|_| ());
                    Ok(Value::Bool(hostcalls::parse_confirm(r, &primary)))
                }),
            },
            "clipboard.paste" if self.ext.bg.iter().any(|s| s.id == session) => Reply::Now(self.ext_bg_paste(params)),
            "launchCommand" => {
                let owners: Vec<String> = self
                    .ext
                    .manifests
                    .iter()
                    .find(|m| m.name == ext)
                    .map(|m| m.owner_names().into_iter().map(str::to_string).collect())
                    .unwrap_or_default();
                let owners: Vec<&str> = owners.iter().map(String::as_str).collect();
                match hostcalls::parse_launch(params, ext, &owners) {
                    Err(e) => Reply::Now(Err(e)),
                    Ok((cmd, args)) => {
                        let extras = match launch_extras(params) {
                            Ok(x) => x,
                            Err(e) => return Reply::Now(Err(e)),
                        };
                        if !extras.background && self.ext.bg.iter().any(|s| s.id == session) {
                            return Reply::Now(Err(
                                "launchCommand: a background command can only start background commands (LaunchType.Background)".into(),
                            ));
                        }
                        let background = extras.background;
                        if !self.ext.manifests.iter().any(|m| m.name == ext && m.commands.iter().any(|c| c.name == cmd)) {
                            return Reply::Now(Err(format!("launchCommand: {ext} has no command {cmd}")));
                        }
                        if !self.ext.launches.allow(Instant::now()) {
                            return Reply::Now(Err("launchCommand: too many launches, try again in a few seconds".into()));
                        }
                        match self.ext_launch_as(ext, &cmd, args, extras) {
                            Ok(()) if background => Reply::Now(Ok(Value::Null)),
                            Ok(()) => Reply::Replaced,
                            Err(e) => Reply::Now(Err(format!("launchCommand: {e}"))),
                        }
                    }
                }
            }
            _ => Reply::Now(self.ext_call_simple(method, params)),
        }
    }

    /// `Clipboard.paste` from a background command: the user's screen is not touched (no hide, no
    /// reset to the root). With the launcher hidden the text goes to the frontmost app with ⌘V; with
    /// it visible the text is only copied, and the command is told it was not pasted.
    fn ext_bg_paste(&mut self, params: &Value) -> Result<Value, String> {
        let text = params.get("text").and_then(Value::as_str).unwrap_or("");
        let type_it = !self.visible;
        (self.fx.paste_background)(self, text, type_it);
        if type_it {
            Ok(Value::Null)
        } else {
            Err("not pasted: the launcher is open, the text was copied to the clipboard".into())
        }
    }

    fn ext_call_simple(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let text = || params.get("text").and_then(Value::as_str).unwrap_or("").to_string();
        match method {
            "clipboard.copy" => {
                if params.get("concealed").and_then(Value::as_bool) == Some(true) {
                    write_clipboard_concealed(&text());
                } else {
                    notion_io::write_clipboard(&text());
                }
                self.shared.mark_clipboard_write();
                Ok(Value::Null)
            }
            "clipboard.paste" => {
                self.paste_text(&text());
                Ok(Value::Null)
            }
            "clipboard.readText" => Ok(clipboard::read_text().map(Value::String).unwrap_or(Value::Null)),
            "clipboard.clear" => {
                clipboard::write_text("");
                self.shared.mark_clipboard_write();
                Ok(Value::Null)
            }
            "open" => {
                let target = params.get("target").and_then(Value::as_str).ok_or("open: no target")?;
                let with = params.get("application").and_then(Value::as_str);
                ferrocast_core::extensions::validate_open(target, with)?;
                #[cfg(test)]
                {
                    EXT_OPENED.with(|o| o.borrow_mut().push(target.to_string()));
                }
                #[cfg(not(test))]
                {
                    // /usr/bin/open can take a while: never on the UI thread
                    let (target, with) = (target.to_string(), with.map(str::to_string));
                    std::thread::spawn(move || {
                        let _ = apps::open(&target, with.as_deref());
                    });
                }
                Ok(Value::Null)
            }
            "showInFinder" => {
                let p = params.get("path").and_then(Value::as_str).ok_or("showInFinder: no path")?;
                ferrocast_core::extensions::validate_open(p, None)?;
                let p = PathBuf::from(p);
                std::thread::spawn(move || {
                    let _ = apps::reveal(&p);
                });
                Ok(Value::Null)
            }
            other => Err(format!("not supported in Ferrocast yet: {other}")),
        }
    }

    // ------------------------------------------------------------ app -> screen

    fn ext_current(&self) -> Option<&ViewModel> {
        let depth = self.ext_top_depth()?;
        self.ext.views.get(depth - 1)
    }

    fn ext_icon(&self, spec: &IconSpec) -> Icon {
        let assets = self.ext.sess.as_ref().map(|s| s.assets.clone());
        match spec {
            IconSpec::Builtin(n) => Icon::Glyph(builtin_glyph(n), EXT_GLYPH_COLOR),
            IconSpec::Emoji(e) => Icon::Emoji(e.clone()),
            IconSpec::Path(p) => {
                let path = PathBuf::from(p);
                let full = if path.is_absolute() { Some(path) } else { assets.map(|a| a.join(p)) };
                match full.filter(|f| f.exists()) {
                    Some(f) => Icon::App(f.to_string_lossy().into_owned()),
                    None => Icon::Glyph("sf:square.grid.2x2", EXT_GLYPH_COLOR),
                }
            }
            IconSpec::Url(_) => Icon::Glyph("sf:globe", EXT_GLYPH_COLOR),
            IconSpec::None => Icon::Glyph("sf:square.grid.2x2", [90, 90, 105]),
        }
    }

    fn ext_note_item(id: &str, text: &str) -> Item {
        Item {
            id: format!("ext-note:{id}"),
            title: text.to_string(),
            subtitle: String::new(),
            icon: Icon::Glyph("sf:info.circle", [90, 90, 105]),
            accessory: String::new(),
            keywords: vec![],
            kind: Kind::ExtItem(String::new()),
        }
    }

    /// The extension's id of the selected row: the same row `ext_sections(q)` puts at `selected`,
    /// found without building any `Item` (icons, strings). Note rows (loading, empty, unsupported)
    /// have no id.
    pub(crate) fn ext_selected_id(&self, q: &str) -> Option<String> {
        let Some(ViewModel::List(l)) = self.ext_current() else { return None };
        l.sections
            .iter()
            .flat_map(|s| s.items.iter())
            .filter(|i| !l.filtering || self.matches(q, &i.title, &format!("{} {}", i.subtitle, i.keywords.join(" "))).is_some())
            .nth(self.selected)
            .map(|i| i.id.clone())
            .filter(|id| !id.is_empty())
    }

    /// Rows of the running command's current list.
    pub(crate) fn ext_sections(&self, q: &str) -> Vec<Section> {
        let note = |id: &str, t: &str| vec![Section { title: String::new(), items: vec![Self::ext_note_item(id, t)] }];
        let Some(vm) = self.ext_current() else { return note("loading", "Starting the extension…") };
        let ViewModel::List(l) = vm else { return vec![] };
        let l: &ListView = l;
        let mut out: Vec<Section> = vec![];
        for s in &l.sections {
            let items: Vec<Item> = s
                .items
                .iter()
                .filter(|i| !l.filtering || self.matches(q, &i.title, &format!("{} {}", i.subtitle, i.keywords.join(" "))).is_some())
                .map(|i| Item {
                    id: format!("ext-item:{}", i.id),
                    title: i.title.clone(),
                    subtitle: i.subtitle.clone(),
                    icon: self.ext_icon(&i.icon),
                    accessory: i.accessories.join(" · "),
                    keywords: i.keywords.clone(),
                    kind: Kind::ExtItem(i.id.clone()),
                })
                .collect();
            if !items.is_empty() {
                out.push(Section { title: s.title.clone(), items });
            }
        }
        if out.is_empty() {
            out =
                if l.is_loading { note("loading", "Loading…") } else { note("empty", l.empty_title.as_deref().unwrap_or("No results")) };
        }
        if !l.unsupported.is_empty() {
            out.push(Section {
                title: "Not supported".into(),
                items: l
                    .unsupported
                    .iter()
                    .map(|u| Self::ext_note_item(u, &format!("{} ({})", view::unsupported_line(u), self.ext_running_title())))
                    .collect(),
            });
        }
        out
    }

    fn ext_to_actions(&self, v: &[view::ActionModel]) -> Vec<Action> {
        v.iter()
            .map(|a| {
                let mut x = Action::new(a.title.clone(), Act::ExtAction(a.id.clone())).verbatim();
                if let Some((m, k)) = a.shortcut.as_ref().and_then(map_shortcut) {
                    x = x.key(m, k);
                }
                if a.destructive {
                    x = x.danger();
                }
                x
            })
            .collect()
    }

    /// Actions of a list row (`item_id` is the extension's item id), then one per option of the
    /// list's dropdown (the launcher has no dropdown widget in the search bar: picking an option is an
    /// action, the current one is ticked).
    pub(crate) fn ext_actions(&self, item_id: &str) -> Vec<Action> {
        match self.ext_current() {
            Some(ViewModel::List(l)) => {
                let mut v = l
                    .sections
                    .iter()
                    .flat_map(|s| &s.items)
                    .find(|i| i.id == item_id)
                    .map(|i| self.ext_to_actions(&i.actions))
                    .unwrap_or_default();
                v.extend(self.ext_dropdown_actions(l));
                v
            }
            _ => vec![],
        }
    }

    fn ext_dropdown_actions(&self, l: &ListView) -> Vec<Action> {
        let Some(d) = l.dropdown.as_ref().filter(|d| d.on_change && d.options.len() > 1) else { return vec![] };
        let current = self.ext.dropdown_choice.get(&d.id).unwrap_or(&d.selected);
        let label = if d.tooltip.is_empty() { "Show".to_string() } else { d.tooltip.clone() };
        d.options
            .iter()
            .map(|o| {
                let tick = if &o.value == current { "✓ " } else { "" };
                Action::new(format!("{tick}{label}: {}", o.title), Act::ExtAction(view::dropdown_action_id(&d.id, &o.value))).verbatim()
            })
            .collect()
    }

    /// The side pane of a list row, when the extension gave it a `List.Item.Detail`.
    pub(crate) fn ext_item_detail(&self, item_id: &str) -> Option<view::ItemDetail> {
        match self.ext_current() {
            Some(ViewModel::List(l)) => l.sections.iter().flat_map(|s| &s.items).find(|i| i.id == item_id).and_then(|i| i.detail.clone()),
            _ => None,
        }
    }

    /// Actions of the current Detail or Form screen.
    pub(crate) fn ext_detail_actions(&self) -> Vec<Action> {
        match self.ext_current() {
            Some(ViewModel::Detail(d)) => self.ext_to_actions(&d.actions),
            Some(ViewModel::Form(f)) => self.ext_to_actions(&f.actions),
            _ => vec![],
        }
    }

    /// The form on screen.
    pub(crate) fn ext_form(&self) -> Option<view::FormView> {
        match self.ext_current() {
            Some(ViewModel::Form(f)) => Some(f.clone()),
            _ => None,
        }
    }

    /// A field of the on-screen form changed: remember it and tell the extension (it may be
    /// controlling the value, or listening to `onChange`).
    /// Returns whether the extension was told.
    pub(crate) fn ext_form_changed(&mut self, id: &str, value: Value) -> bool {
        let wants = self.ext_form().is_some_and(|f| f.wants_field(id));
        let sending = wants && self.ext.sess.is_some();
        self.ext.form.edit(id, value.clone(), sending);
        if !sending {
            return false;
        }
        match self.ext.sess.as_mut() {
            Some(s) => {
                let _ = s.sc.send(&HostMsg::Field { id: id.to_string(), value });
                true
            }
            None => false,
        }
    }

    /// Header text of an extension screen: the screen's `navigationTitle`, else the command's title.
    pub(crate) fn ext_header_title(&self) -> String {
        let nav = self.ext_current().map(|v| v.nav_title().to_string()).unwrap_or_default();
        if !nav.is_empty() {
            return nav;
        }
        self.ext.sess.as_ref().map(|s| s.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| "Raycast Extension".into())
    }

    /// Title of the current view for the header and footer.
    pub(crate) fn view_title(&self) -> String {
        match self.view() {
            View::ExtList | View::ExtDetail | View::ExtForm => self.ext_header_title(),
            v => tr(v.title()).into_owned(),
        }
    }

    /// Label of the Enter action of a row.
    pub(crate) fn ext_primary(&self, item_id: &str) -> String {
        self.ext_actions(item_id).first().map(|a| a.title.clone()).unwrap_or_else(|| tr("No actions").into_owned())
    }

    /// Tell the runtime the user triggered an action.
    pub(crate) fn ext_trigger(&mut self, id: String) {
        if let Some((dd, value)) = view::parse_dropdown_action(&id) {
            self.ext.dropdown_choice.insert(dd.to_string(), value.to_string());
            if let Some(s) = self.ext.sess.as_mut() {
                let _ = s.sc.send(&HostMsg::Field { id: dd.to_string(), value: Value::String(value.to_string()) });
            }
            self.sec_dirty = true;
            return;
        }
        let values = self.ext_form().map(|f| self.ext.form.values(&f));
        match self.ext.sess.as_mut() {
            Some(s) => {
                if let Err(e) = s.sc.send(&HostMsg::Action { id, values }) {
                    self.toast(trf("The extension is not running: {e}", &[("e", &e.to_string())]));
                }
            }
            None => self.toast("The extension is not running"),
        }
    }

    /// Title of the extension that is running ("" when none).
    fn ext_running_title(&self) -> String {
        let name = self.ext.sess.as_ref().map(|s| s.ext.as_str());
        self.ext.manifests.iter().find(|m| Some(m.name.as_str()) == name).map(|m| m.title.clone()).unwrap_or_default()
    }

    /// What the Detail screen shows: markdown (or a "not supported" line) and whether it is loading.
    pub(crate) fn ext_detail_content(&self) -> (String, bool) {
        match self.ext_current() {
            Some(ViewModel::Detail(d)) => (d.markdown.clone(), d.is_loading),
            Some(ViewModel::Unsupported(n)) => (view::unsupported_message(n, &self.ext_running_title()), false),
            Some(ViewModel::List(_)) | Some(ViewModel::Form(_)) => (String::new(), false),
            Some(ViewModel::Empty) | None => ("Starting the extension…".into(), true),
        }
    }

    /// First action of the Detail screen, for Enter; `⌘K` opens them all.
    pub(super) fn ext_detail_keys(&mut self, k: &Keys) -> bool {
        let form = matches!(self.view(), View::ExtForm);
        // in a form Enter belongs to the fields; ⌘↵ submits
        if !(k.enter || k.cmd_k || (form && k.cmd_enter)) {
            return false;
        }
        let actions = self.ext_detail_actions();
        if actions.is_empty() {
            return false;
        }
        let item = Self::ext_note_item("detail", "Extension");
        if k.cmd_k {
            self.panel = Some(ActionPanel { actions, query: String::new(), sel: 0, item });
        } else if let Act::ExtAction(id) = actions[0].kind.clone() {
            self.ext_trigger(id);
        }
        true
    }
}

impl App {
    /// Whether the launcher home widget row is visible (same conditions as `draw_home`).
    pub(crate) fn ext_widgets_home_visible(&self) -> bool {
        self.visible && self.compact_home() && self.widget_runtime.detail.is_none()
    }

    /// Per-frame widget lifecycle tick: reconcile selected extension widgets and their sessions.
    pub(crate) fn ext_widgets_tick(&mut self, now: Instant) {
        let manifests: Vec<Manifest> = if self.settings.run_raycast_extensions {
            self.ext.manifests.iter().filter(|m| self.ext_enabled(&m.name)).cloned().collect()
        } else {
            Vec::new()
        };
        let selected: Vec<ferrocast_core::widgets::WidgetRef> =
            self.settings.launcher_widgets.iter().filter(|w| !w.is_native()).cloned().collect();
        let data_root = self.store.root.clone();
        let node = self.ext.node.clone();
        self.ext.widgets.configure(&data_root, manifests, node);
        let visible = self.ext_widgets_home_visible();
        self.ext.widgets.tick(now, visible, &selected);
        if let Some(delay) = self.ext.widgets.next_repaint_in(now, visible) {
            self.ctx.request_repaint_after(delay);
        }
    }

    #[allow(dead_code)]
    pub(crate) fn ext_widget_state(&self, reference: &ferrocast_core::widgets::WidgetRef) -> Option<&crate::ext_widgets::WidgetState> {
        self.ext.widgets.state_for(reference)
    }

    #[allow(dead_code)]
    pub(crate) fn ext_widget_state_by_key(&self, key: &str) -> Option<&crate::ext_widgets::WidgetState> {
        self.ext.widgets.state(key)
    }

    /// Snapshot of selected extension widget states in selection order (for the launcher UI).
    #[allow(dead_code)]
    pub(crate) fn ext_widget_states(&self) -> Vec<crate::ext_widgets::WidgetState> {
        self.ext.widgets.ordered_states().into_iter().cloned().collect()
    }

    #[allow(dead_code)]
    pub(crate) fn ext_widget_event(&mut self, id: u64, ev: Event) {
        self.ext_widget_event_at(id, ev, Instant::now());
    }

    pub(crate) fn ext_widget_event_at(&mut self, id: u64, ev: Event, now: Instant) {
        use crate::ext_widgets::WidgetEventOutcome;
        let outcome = self.ext.widgets.handle_event(id, ev, now);
        match outcome {
            WidgetEventOutcome::None => {}
            WidgetEventOutcome::Log(line) => self.ext_log(&format!("widget {line}")),
            WidgetEventOutcome::Toast { style, title, message, own_title } => {
                let title = if own_title { tr(&title).into_owned() } else { title };
                let sep = if title.is_empty() || message.is_empty() { "" } else { ": " };
                let text = format!("{title}{sep}{message}");
                let text = if style == "failure" { format!("⚠ {text}") } else { text };
                if self.visible {
                    self.toast_verbatim(text);
                } else if style != "animated" {
                    notify_ext(&text);
                }
            }
            WidgetEventOutcome::Hud { title, own_title } => {
                let text = if own_title { tr(&title).into_owned() } else { title };
                if self.visible {
                    self.toast_verbatim(text);
                } else {
                    notify_ext(&text);
                }
            }
            WidgetEventOutcome::Call { session, ext, call, method, params } => match self.ext_call(&ext, session, call, &method, &params) {
                Reply::Now(r) => self.ext.widgets.answer_at(session, call, r, now),
                Reply::Later | Reply::Replaced => {}
            },
        }
    }

    #[allow(dead_code)]
    pub(crate) fn ext_widget_dispatch_action(&mut self, key: &str, action_id: &str) -> Result<(), String> {
        self.ext.widgets.dispatch_action(key, action_id)
    }

    #[cfg(test)]
    pub(crate) fn ext_widget_dispatch_action_at(&mut self, key: &str, action_id: &str, now: Instant) -> Result<(), String> {
        self.ext.widgets.dispatch_action_at(key, action_id, now)
    }

    #[allow(dead_code)]
    pub(crate) fn ext_widget_retry(&mut self, key: &str) {
        self.ext.widgets.retry(key);
    }

    #[allow(dead_code)]
    pub(crate) fn ext_widget_dismiss(&mut self, key: &str) {
        self.ext.widgets.dismiss(key);
    }

    #[allow(dead_code)]
    pub(crate) fn ext_widget_clear_cache(&mut self, key: &str) {
        self.ext.widgets.clear_cache(key);
    }

    #[allow(dead_code)]
    pub(crate) fn ext_widget_stop_all(&mut self) {
        self.ext.widgets.stop_all();
    }
}

fn ext_view_for(vm: Option<&ViewModel>) -> View {
    match vm {
        Some(ViewModel::Form(_)) => View::ExtForm,
        Some(ViewModel::Detail(_)) | Some(ViewModel::Unsupported(_)) => View::ExtDetail,
        _ => View::ExtList,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrocast_core::extensions::view::Shortcut;

    fn sc(mods: &[&str], key: &str) -> Shortcut {
        Shortcut { modifiers: mods.iter().map(|s| s.to_string()).collect(), key: key.into() }
    }

    #[test]
    fn shortcuts_map_to_egui() {
        let (m, k) = map_shortcut(&sc(&["cmd", "shift"], "c")).unwrap();
        assert!(m.command && m.shift && !m.alt && !m.ctrl);
        assert_eq!(k, Key::C);
        assert_eq!(map_shortcut(&sc(&["opt"], "return")).unwrap().1, Key::Enter);
        assert_eq!(map_shortcut(&sc(&["ctrl"], "arrowDown")).unwrap().1, Key::ArrowDown);
        assert_eq!(map_shortcut(&sc(&["cmd"], "delete")).unwrap().1, Key::Backspace);
        assert!(map_shortcut(&sc(&["cmd"], "nonsense-key")).is_none());
    }

    fn ni() -> NodeInfo {
        NodeInfo { path: PathBuf::from("/x/node"), version: (22, 1, 0) }
    }

    #[test]
    fn a_discovery_result_does_not_end_a_running_download() {
        let mut st = ExtState { downloading: true, ..Default::default() };
        st.node_found(None);
        assert!(st.downloading, "button must stay disabled while downloading");
        st.node_found(Some(ni()));
        assert!(st.downloading && st.node.is_some());
        st.download_finished(None);
        assert!(!st.downloading);
    }

    #[test]
    fn rescan_only_when_node_is_missing_idle_and_not_too_often() {
        let t0 = Instant::now();
        let mut st = ExtState::default();
        assert!(st.should_rescan(t0));
        st.begin_scan(t0);
        assert!(!st.should_rescan(t0 + Duration::from_secs(1)), "scan in flight");
        st.node_found(None);
        assert!(!st.should_rescan(t0 + Duration::from_secs(1)), "throttled");
        assert!(st.should_rescan(t0 + Duration::from_secs(6)));
        st.downloading = true;
        assert!(!st.should_rescan(t0 + Duration::from_secs(60)));
        st.downloading = false;
        st.node_found(Some(ni()));
        assert!(!st.should_rescan(t0 + Duration::from_secs(60)), "node already known");
    }

    #[test]
    fn view_kind_follows_the_root_component() {
        use ferrocast_core::extensions::view::DetailView;
        assert!(matches!(ext_view_for(Some(&ViewModel::Detail(DetailView::default()))), View::ExtDetail));
        assert!(matches!(ext_view_for(Some(&ViewModel::Unsupported("MenuBarExtra".into()))), View::ExtDetail));
        assert!(matches!(ext_view_for(Some(&ViewModel::Form(view::FormView::default()))), View::ExtForm));
        assert!(matches!(ext_view_for(Some(&ViewModel::List(ListView::default()))), View::ExtList));
        assert!(matches!(ext_view_for(None), View::ExtList));
    }

    fn write_ext(root: &std::path::Path, dir: &str, body: &str) {
        std::fs::create_dir_all(root.join(dir)).unwrap();
        std::fs::write(root.join(dir).join("package.json"), body).unwrap();
    }

    #[test]
    fn dual_root_discovery_prefers_ferrocast_widgets_and_dedupes_by_name() {
        let base = std::env::temp_dir().join(format!("fc-ext-dual-{}", uuid::Uuid::new_v4()));
        let raycast = base.join("raycast");
        let widgets = base.join("widgets");
        write_ext(&raycast, "same-uuid", r#"{"name":"same","title":"Raycast Copy","commands":[{"name":"r","mode":"view"}]}"#);
        write_ext(&raycast, "raycast-only", r#"{"name":"raycast-only","title":"Beta Raycast","commands":[{"name":"r","mode":"view"}]}"#);
        write_ext(&widgets, "same-uuid", r#"{"name":"same","title":"Widgets Copy","widgets":[{"name":"w"}]}"#);
        write_ext(&widgets, "widgets-only", r#"{"name":"widgets-only","title":"Alpha Widgets","widgets":[{"name":"w"}]}"#);
        let found = scan_extension_manifests(Some(&raycast), &widgets);
        assert_eq!(
            found.iter().map(|m| (m.name.as_str(), m.title.as_str())).collect::<Vec<_>>(),
            vec![("widgets-only", "Alpha Widgets"), ("raycast-only", "Beta Raycast"), ("same", "Widgets Copy")],
            "widgets root wins duplicate names, result sorted by title"
        );
        let same = found.iter().find(|m| m.name == "same").unwrap();
        assert_eq!(same.dir, widgets.join("same-uuid"), "the Ferrocast-owned copy is kept");
        assert!(!same.widgets.is_empty());
        // same input in another insertion order gives the same deterministic order
        let again = scan_extension_manifests(Some(&raycast), &widgets);
        assert_eq!(found, again);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn dual_root_discovery_tolerates_missing_or_empty_roots() {
        let base = std::env::temp_dir().join(format!("fc-ext-dual-missing-{}", uuid::Uuid::new_v4()));
        let missing_raycast = base.join("no-raycast");
        let missing_widgets = base.join("no-widgets");
        assert!(scan_extension_manifests(Some(&missing_raycast), &missing_widgets).is_empty());
        assert!(scan_extension_manifests(None, &missing_widgets).is_empty());
        let widgets = base.join("widgets");
        write_ext(&widgets, "w", r#"{"name":"w","title":"W","widgets":[{"name":"card"}]}"#);
        let only_widgets = scan_extension_manifests(None, &widgets);
        assert_eq!(only_widgets.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), vec!["w"]);
        let both = scan_extension_manifests(Some(&missing_raycast), &widgets);
        assert_eq!(both, only_widgets);
        let _ = std::fs::remove_dir_all(&base);
    }
}
