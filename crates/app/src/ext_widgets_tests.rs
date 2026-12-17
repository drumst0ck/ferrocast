//! T9: host-side lifecycle of Raycast extension widgets. Driven through the widget manager with an
//! injected fake spawner and fake clock, plus a small App integration and an optional real runtime
//! end-to-end test when Node >= 22 is available.

use super::*;
use crate::ext_widgets::{
    prefs_fingerprint, SidecarSpawner, SpawnRequest, WidgetErrorKind, WidgetEventOutcome, WidgetManager, WidgetProcess, WidgetSpawner,
    WidgetStatus,
};
use ferrocast_core::extensions::manifest::{self, Manifest};
use ferrocast_core::extensions::node::{self, NodeInfo};
use ferrocast_core::extensions::protocol::{HostMsg, Node, RuntimeMsg};
use ferrocast_core::extensions::sidecar::Event;
use ferrocast_core::extensions::storage;
use ferrocast_core::widgets::{WidgetRef, Widgets};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct TestDir(PathBuf);

impl TestDir {
    fn new(prefix: &str) -> Self {
        let p = std::env::temp_dir().join(format!("fc-extwidgets-{prefix}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        TestDir(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Default)]
struct FakeHub {
    launched: Arc<Mutex<Vec<SpawnRequest>>>,
    sent: Arc<Mutex<HashMap<u64, Vec<HostMsg>>>>,
    alive: Arc<Mutex<HashSet<u64>>>,
    fail: Arc<Mutex<Option<String>>>,
}

impl FakeHub {
    fn spawner(&self) -> Box<dyn WidgetSpawner> {
        Box::new(FakeSpawner { hub: self.clone() })
    }
    fn launches(&self) -> Vec<SpawnRequest> {
        self.launched.lock().unwrap().clone()
    }
    fn sent(&self, id: u64) -> Vec<HostMsg> {
        self.sent.lock().unwrap().get(&id).cloned().unwrap_or_default()
    }
    fn alive(&self, id: u64) -> bool {
        self.alive.lock().unwrap().contains(&id)
    }
    fn set_fail(&self, msg: Option<&str>) {
        *self.fail.lock().unwrap() = msg.map(str::to_string);
    }
}

struct FakeSpawner {
    hub: FakeHub,
}

struct FakeProcess {
    id: u64,
    hub: FakeHub,
}

impl WidgetSpawner for FakeSpawner {
    fn spawn(&mut self, req: SpawnRequest) -> Result<Box<dyn WidgetProcess>, String> {
        if let Some(e) = self.hub.fail.lock().unwrap().clone() {
            return Err(e);
        }
        let id = req.session_id;
        self.hub.launched.lock().unwrap().push(req);
        self.hub.sent.lock().unwrap().entry(id).or_default();
        self.hub.alive.lock().unwrap().insert(id);
        Ok(Box::new(FakeProcess { id, hub: self.hub.clone() }))
    }
}

impl WidgetProcess for FakeProcess {
    fn send(&mut self, msg: &HostMsg) -> Result<(), String> {
        if !self.hub.alive.lock().unwrap().contains(&self.id) {
            return Err("process is closed".into());
        }
        self.hub.sent.lock().unwrap().entry(self.id).or_default().push(msg.clone());
        Ok(())
    }
}

impl Drop for FakeProcess {
    fn drop(&mut self) {
        self.hub.alive.lock().unwrap().remove(&self.id);
    }
}

fn node_info() -> NodeInfo {
    NodeInfo { path: PathBuf::from("/nonexistent/node"), version: (22, 1, 0) }
}

fn write_manifest(dir: &Path, json_body: &str, files: &[(&str, &str)]) -> Manifest {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("package.json"), json_body).unwrap();
    for (name, body) in files {
        let p = dir.join(name);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(p, body).unwrap();
    }
    let mut m = manifest::parse_manifest(json_body).unwrap();
    m.dir = dir.to_path_buf();
    m
}

fn pkg(widget_extra: &str, widget_prefs: &str) -> String {
    format!(
        r#"{{"name":"ext","title":"Ext","author":"ann","commands":[{{"name":"cmd","title":"Cmd","mode":"view"}}],
        "widgets":[{{"name":"board","title":"Board","description":"Board card","icon":"icon.png"{widget_extra},
        "preferences":[{widget_prefs}]}}]}}"#
    )
}

const BOARD_PREF: &str = r#"{"name":"token","type":"password","title":"API token","required":true}"#;

fn node_wire(t: &str, title: &str) -> Node {
    let mut p = Map::new();
    p.insert("isLoading".into(), json!(false));
    p.insert("title".into(), json!(title));
    Node { t: t.into(), p, c: vec![] }
}

fn card(title: &str) -> Node {
    node_wire("Widget.Status", title)
}

fn manager_for(root: &Path, manifests: Vec<Manifest>, hub: &FakeHub) -> WidgetManager {
    let mut m = WidgetManager::default();
    m.set_spawner(hub.spawner());
    m.configure(root, manifests, Some(node_info()));
    m
}

fn reference(ext: &str, widget: &str) -> WidgetRef {
    WidgetRef::extension(ext, widget).expect("safe widget ref")
}

fn save_pref(root: &Path, ext: &str, key: &str, value: Value) {
    let mut m = storage::load_preferences(root, ext);
    m.insert(key.into(), value);
    storage::save_preferences(root, ext, &m).unwrap();
}

fn widget_event(m: &mut WidgetManager, session: u64, title: &str, now: Instant) -> WidgetEventOutcome {
    m.handle_event(session, Event::Msg(RuntimeMsg::Widget { widget: "board".into(), tree: card(title) }), now)
}

struct Fixture {
    root: TestDir,
    ext: TestDir,
    hub: FakeHub,
    reference: WidgetRef,
}

impl Fixture {
    fn new(prefix: &str, widget_extra: &str, widget_prefs: &str, extra: &[(&str, &str)]) -> Self {
        let root = TestDir::new(&format!("{prefix}-data"));
        let ext = TestDir::new(&format!("{prefix}-ext"));
        let mut files: Vec<(&str, &str)> = vec![("board.js", "// widget fixture\n")];
        files.extend_from_slice(extra);
        write_manifest(ext.path(), &pkg(widget_extra, widget_prefs), &files);
        Fixture { root, ext, hub: FakeHub::default(), reference: reference("ext", "board") }
    }
    fn manifest_with(&self, extra: &str, prefs: &str) -> Manifest {
        let mut m = manifest::parse_manifest(&pkg(extra, prefs)).unwrap();
        m.dir = self.ext.path().to_path_buf();
        m
    }
    fn manager(&self, m: Manifest) -> WidgetManager {
        manager_for(self.root.path(), vec![m], &self.hub)
    }
}

fn launch_fields(req: &SpawnRequest) -> (&str, Option<&str>, &str, &str, &Map<String, Value>, &str, &str) {
    match &req.launch {
        HostMsg::Launch { mode, widget, command, title, preferences, environment, .. } => (
            mode.as_str(),
            widget.as_deref(),
            command.as_str(),
            title.as_str(),
            preferences,
            environment.launch_type.as_str(),
            environment.command_name.as_str(),
        ),
        other => panic!("expected launch, got {other:?}"),
    }
}

#[test]
fn missing_extension_widget_entry_and_setup_required_states_do_not_spawn() {
    let root = TestDir::new("missing-data");
    let hub = FakeHub::default();
    let r = reference("absent", "board");
    let mut m = WidgetManager::default();
    m.set_spawner(hub.spawner());
    m.configure(root.path(), vec![], Some(node_info()));
    m.tick(Instant::now(), true, std::slice::from_ref(&r));
    let st = m.state_for(&r).expect("selected entry exists");
    assert_eq!(st.status, WidgetStatus::Error(WidgetErrorKind::MissingExtension));
    assert!(hub.launches().is_empty());

    // extension present, widget absent
    let r = reference("ext", "board");
    let ext = TestDir::new("missing-widget");
    let manifest =
        write_manifest(ext.path(), r#"{"name":"ext","title":"Ext","widgets":[{"name":"other","title":"Other"}]}"#, &[("other.js", "//")]);
    let mut m = manager_for(root.path(), vec![manifest.clone()], &hub);
    m.tick(Instant::now(), true, std::slice::from_ref(&r));
    assert_eq!(m.state_for(&r).unwrap().status, WidgetStatus::Error(WidgetErrorKind::MissingWidget));
    assert!(hub.launches().is_empty());

    // entry file missing
    let manifest = write_manifest(ext.path(), &pkg("", ""), &[]);
    let mut m = manager_for(root.path(), vec![manifest.clone()], &hub);
    m.tick(Instant::now(), true, std::slice::from_ref(&r));
    assert_eq!(m.state_for(&r).unwrap().status, WidgetStatus::Error(WidgetErrorKind::MissingEntry));

    // required preference missing: no spawn, SetupRequired names the title
    let manifest = write_manifest(ext.path(), &pkg("", BOARD_PREF), &[("board.js", "//")]);
    let mut m = manager_for(root.path(), vec![manifest], &hub);
    m.tick(Instant::now(), true, std::slice::from_ref(&r));
    let st = m.state_for(&r).unwrap();
    assert_eq!(st.status, WidgetStatus::Error(WidgetErrorKind::SetupRequired(vec!["API token".into()])));
    assert_eq!(st.missing_prefs, vec!["API token".to_string()]);
    assert!(hub.launches().is_empty());
}

#[test]
fn visible_launch_sends_widget_launch_and_first_card_is_cached_live_then_updated() {
    let f = Fixture::new("visible", "", BOARD_PREF, &[]);
    let manifest = f.manifest_with("", BOARD_PREF);
    save_pref(f.root.path(), "ext", "token", json!("secret"));
    let mut m = f.manager(manifest);
    let t0 = Instant::now();
    m.tick(t0, true, std::slice::from_ref(&f.reference));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Loading);
    assert_eq!(st.title, "Board");
    assert_eq!(st.extension_title, "Ext");
    assert_eq!(st.icon.as_deref(), Some("icon.png"));
    let session = st.session.expect("session id");
    let launches = f.hub.launches();
    assert_eq!(launches.len(), 1);
    let req = &launches[0];
    assert!(req.runtime.is_file(), "runtime written through the shared writer");
    assert_eq!(req.extension, "ext");
    assert_eq!(req.widget, "board");
    let (mode, widget, command, title, prefs, launch_type, command_name) = launch_fields(req);
    assert_eq!(mode, "widget");
    assert_eq!(widget, Some("board"));
    assert_eq!(command, "board");
    assert_eq!(title, "Board");
    assert_eq!(prefs["token"], json!("secret"));
    assert_eq!(launch_type, "background");
    assert_eq!(command_name, "board");
    assert_eq!(req.key, f.reference.key());
    assert!(f.hub.alive(session));

    // first complete card: saved to cache, becomes live, process stays alive
    assert!(matches!(widget_event(&mut m, session, "v1", t0 + Duration::from_millis(100)), WidgetEventOutcome::None));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Ready);
    let live = st.card.as_ref().expect("card");
    assert_eq!(live.tree, card("v1"));
    assert!(live.live);
    assert_eq!(st.last_completed_at, Some(t0 + Duration::from_millis(100)));
    assert!(f.hub.alive(session), "visible widget keeps its process alive");
    let cache_path = ferrocast_core::storage::widget_card_path(f.root.path(), "ext", "board");
    let cached: Node = serde_json::from_slice(&std::fs::read(&cache_path).unwrap()).unwrap();
    assert_eq!(cached, card("v1"));

    // live update replaces the card and the cache
    let t1 = t0 + Duration::from_secs(2);
    let _ = widget_event(&mut m, session, "v2", t1);
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.card.as_ref().unwrap().tree, card("v2"));
    assert!(st.card.as_ref().unwrap().live);
    let cached: Node = serde_json::from_slice(&std::fs::read(&cache_path).unwrap()).unwrap();
    assert_eq!(cached, card("v2"));
    assert_eq!(st.last_completed_at, Some(t1));
    assert!(f.hub.alive(session));
}

#[test]
fn hide_stops_live_session_keeps_cache_and_show_restarts_fresh() {
    let f = Fixture::new("hide", "", "", &[]);
    let mut m = f.manager(f.manifest_with("", ""));
    let t0 = Instant::now();
    m.tick(t0, true, std::slice::from_ref(&f.reference));
    let first = m.state_for(&f.reference).unwrap().session.unwrap();
    let _ = widget_event(&mut m, first, "cached", t0 + Duration::from_millis(50));

    m.tick(t0 + Duration::from_secs(1), false, std::slice::from_ref(&f.reference));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.session, None);
    assert!(!f.hub.alive(first), "hidden launcher kills the live process");
    let card_state = st.card.as_ref().expect("cached card retained");
    assert_eq!(card_state.tree, card("cached"));
    assert!(!card_state.live, "cached card is not live");
    assert!(m.dispatch_action_at(&f.reference.key(), "card:0", t0 + Duration::from_secs(2)).is_err());
    assert!(f.hub.sent(first).is_empty());

    // showing again starts a fresh process (new session id)
    m.tick(t0 + Duration::from_secs(3), true, std::slice::from_ref(&f.reference));
    let second = m.state_for(&f.reference).unwrap().session.expect("new session");
    assert_ne!(second, first);
    assert_eq!(f.hub.launches().len(), 2);
    assert_eq!(m.state_for(&f.reference).unwrap().status, WidgetStatus::Running);
    let _ = widget_event(&mut m, second, "fresh", t0 + Duration::from_secs(3));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Ready);
    assert!(st.card.as_ref().unwrap().live);
    assert_eq!(st.card.as_ref().unwrap().tree, card("fresh"));
}

#[test]
fn timeout_kills_session_sets_error_and_retains_cached_card() {
    let f = Fixture::new("timeout", "", "", &[]);
    let cache = ferrocast_core::storage::widget_card_path(f.root.path(), "ext", "board");
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    std::fs::write(&cache, serde_json::to_vec(&card("old")).unwrap()).unwrap();
    let mut m = f.manager(f.manifest_with("", ""));
    let t0 = Instant::now();
    m.tick(t0, true, std::slice::from_ref(&f.reference));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Running, "cached card shown while refreshing");
    assert!(!st.card.as_ref().unwrap().live);
    let session = st.session.unwrap();

    // 30 seconds without a first complete card
    m.tick(t0 + Duration::from_secs(31), true, std::slice::from_ref(&f.reference));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Error(WidgetErrorKind::Timeout));
    assert_eq!(st.session, None);
    assert!(!f.hub.alive(session));
    assert_eq!(st.card.as_ref().unwrap().tree, card("old"));
    assert!(!st.card.as_ref().unwrap().live);

    // backoff: no immediate hammering, retry() clears it
    m.tick(t0 + Duration::from_secs(32), true, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 1);
    m.retry(&f.reference.key());
    m.tick(t0 + Duration::from_secs(33), true, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 2);
}

#[test]
fn widget_error_and_exit_set_error_and_keep_the_cached_card() {
    let f = Fixture::new("errors", "", "", &[]);
    let mut m = f.manager(f.manifest_with("", ""));
    let t0 = Instant::now();
    m.tick(t0, true, std::slice::from_ref(&f.reference));
    let s = m.state_for(&f.reference).unwrap().session.unwrap();
    let _ = widget_event(&mut m, s, "kept", t0 + Duration::from_millis(10));

    let ev = m.handle_event(
        s,
        Event::Msg(RuntimeMsg::WidgetError { widget: "board".into(), message: "boom".into() }),
        t0 + Duration::from_secs(1),
    );
    assert!(matches!(ev, WidgetEventOutcome::None));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Error(WidgetErrorKind::Runtime("boom".into())));
    assert_eq!(st.session, None);
    assert!(!f.hub.alive(s));
    assert_eq!(st.card.as_ref().unwrap().tree, card("kept"));
    assert!(!st.card.as_ref().unwrap().live);
    // the fatal `exit` that follows widgetError is harmless
    let _ = m.handle_event(s, Event::Msg(RuntimeMsg::Exit), t0 + Duration::from_secs(1));
    assert_eq!(m.state_for(&f.reference).unwrap().status, WidgetStatus::Error(WidgetErrorKind::Runtime("boom".into())));

    // a fresh run that exits sets Closed and keeps the old card
    m.retry(&f.reference.key());
    m.tick(t0 + Duration::from_secs(2), true, std::slice::from_ref(&f.reference));
    let s2 = m.state_for(&f.reference).unwrap().session.unwrap();
    let _ = m.handle_event(s2, Event::Msg(RuntimeMsg::Exit), t0 + Duration::from_secs(3));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Error(WidgetErrorKind::Closed));
    assert_eq!(st.card.as_ref().unwrap().tree, card("kept"));
    assert!(!st.card.as_ref().unwrap().live);
}

#[test]
fn hidden_interval_runs_one_shot_background_refresh_with_no_duplicates_or_hammering() {
    let f = Fixture::new("interval", r#","interval":"10s""#, "", &[]);
    let mut m = f.manager(f.manifest_with(r#","interval":"10s""#, ""));
    let t0 = Instant::now();
    m.tick(t0, false, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 1, "hidden interval widget starts a background run");
    let first = m.state_for(&f.reference).unwrap().session.unwrap();
    assert_eq!(m.state_for(&f.reference).unwrap().status, WidgetStatus::Loading);
    m.tick(t0 + Duration::from_secs(1), false, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 1, "an in-flight background run is never duplicated");

    let t1 = t0 + Duration::from_secs(2);
    let _ = widget_event(&mut m, first, "bg", t1);
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Ready);
    assert_eq!(st.session, None, "background one-shot ends after the first complete card");
    assert!(!f.hub.alive(first));
    assert!(!st.card.as_ref().unwrap().live);
    assert_eq!(st.card.as_ref().unwrap().tree, card("bg"));
    let cache = ferrocast_core::storage::widget_card_path(f.root.path(), "ext", "board");
    let cached: Node = serde_json::from_slice(&std::fs::read(&cache).unwrap()).unwrap();
    assert_eq!(cached, card("bg"));

    // not due yet
    m.tick(t1 + Duration::from_secs(5), false, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 1);
    // due one interval after completion
    m.tick(t1 + Duration::from_secs(10), false, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 2);
    let second = m.state_for(&f.reference).unwrap().session.unwrap();
    // failing run backs off (>= interval, here 60s minimum)
    let t2 = t1 + Duration::from_secs(10);
    let _ = m.handle_event(second, Event::Msg(RuntimeMsg::WidgetError { widget: "board".into(), message: "nope".into() }), t2);
    assert_eq!(m.state_for(&f.reference).unwrap().status, WidgetStatus::Error(WidgetErrorKind::Runtime("nope".into())));
    m.tick(t2 + Duration::from_secs(11), false, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 2, "failing interval does not hammer");
    m.tick(t2 + Duration::from_secs(61), false, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 3);
}

#[test]
fn no_interval_widget_never_refreshes_in_the_background() {
    let f = Fixture::new("nointerval", "", "", &[]);
    let mut m = f.manager(f.manifest_with("", ""));
    let t0 = Instant::now();
    m.tick(t0, false, std::slice::from_ref(&f.reference));
    assert!(f.hub.launches().is_empty(), "no interval: hidden selection does not spawn");
    m.tick(t0 + Duration::from_secs(1), true, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 1);
    let s = m.state_for(&f.reference).unwrap().session.unwrap();
    let _ = widget_event(&mut m, s, "v1", t0 + Duration::from_secs(1));
    m.tick(t0 + Duration::from_secs(2), false, std::slice::from_ref(&f.reference));
    assert_eq!(m.state_for(&f.reference).unwrap().session, None);
    m.tick(t0 + Duration::from_secs(3600), false, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 1, "hidden no-interval widgets never run again");
}

#[test]
fn prefs_fingerprint_change_restarts_and_missing_required_shows_setup_required() {
    let f = Fixture::new("prefs", "", BOARD_PREF, &[]);
    let mut m = f.manager(f.manifest_with("", BOARD_PREF));
    save_pref(f.root.path(), "ext", "token", json!("one"));
    let t0 = Instant::now();
    m.tick(t0, true, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 1);
    let s1 = m.state_for(&f.reference).unwrap().session.unwrap();
    let fp1 = m.state_for(&f.reference).unwrap().prefs_fingerprint.clone().expect("fingerprint");
    let _ = widget_event(&mut m, s1, "old", t0 + Duration::from_millis(10));

    // unchanged prefs: no restart and no new spawn
    m.tick(t0 + Duration::from_secs(1), true, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 1);
    assert!(f.hub.alive(s1));

    // changed pref: stop live process, keep old card until the new first card, restart with new prefs
    save_pref(f.root.path(), "ext", "token", json!("two"));
    m.tick(t0 + Duration::from_secs(2), true, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 2);
    assert!(!f.hub.alive(s1));
    let st = m.state_for(&f.reference).unwrap();
    assert_ne!(st.prefs_fingerprint.as_deref(), Some(fp1.as_str()));
    assert_eq!(st.card.as_ref().unwrap().tree, card("old"));
    assert!(!st.card.as_ref().unwrap().live);
    let s2 = st.session.unwrap();
    let req = f.hub.launches()[1].clone();
    assert_eq!(launch_fields(&req).4["token"], json!("two"));

    // clearing a required pref sets SetupRequired without spawning more, keeping the old card
    save_pref(f.root.path(), "ext", "token", json!(""));
    m.tick(t0 + Duration::from_secs(3), true, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 2);
    assert!(!f.hub.alive(s2));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Error(WidgetErrorKind::SetupRequired(vec!["API token".into()])));
    assert_eq!(st.card.as_ref().unwrap().tree, card("old"));

    // setting it again clears setup/error and starts a fresh run
    save_pref(f.root.path(), "ext", "token", json!("three"));
    m.tick(t0 + Duration::from_secs(4), true, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 3);
    assert_eq!(m.state_for(&f.reference).unwrap().status, WidgetStatus::Running);
    assert_eq!(launch_fields(&f.hub.launches()[2]).4["token"], json!("three"));
}

#[test]
fn background_timeout_sets_error_and_dismiss_clear_cache_behave() {
    let f = Fixture::new("bgtimeout", r#","interval":"10s""#, "", &[]);
    let mut m = f.manager(f.manifest_with(r#","interval":"10s""#, ""));
    let t0 = Instant::now();
    m.tick(t0, false, std::slice::from_ref(&f.reference));
    let s = m.state_for(&f.reference).unwrap().session.unwrap();
    assert_eq!(m.session_kind(s), Some(crate::ext_widgets::WidgetSessionKind::Background));
    assert!(m.next_repaint_in(t0, false).is_some());
    m.tick(t0 + Duration::from_secs(31), false, std::slice::from_ref(&f.reference));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Error(WidgetErrorKind::Timeout));
    assert_eq!(st.session, None);
    assert!(!f.hub.alive(s));

    // dismiss clears the transient error (card-less -> Loading); clear_cache removes card/file
    let f2 = Fixture::new("dismiss", "", "", &[]);
    let mut m2 = f2.manager(f2.manifest_with("", ""));
    let t1 = Instant::now();
    m2.tick(t1, true, std::slice::from_ref(&f2.reference));
    let s2 = m2.state_for(&f2.reference).unwrap().session.unwrap();
    let _ = widget_event(&mut m2, s2, "shown", t1 + Duration::from_millis(10));
    let _ = m2.handle_event(
        s2,
        Event::Msg(RuntimeMsg::WidgetError { widget: "board".into(), message: "e".into() }),
        t1 + Duration::from_secs(1),
    );
    assert!(matches!(m2.state_for(&f2.reference).unwrap().status, WidgetStatus::Error(_)));
    m2.dismiss(&f2.reference.key());
    let st = m2.state_for(&f2.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Ready);
    assert_eq!(st.card.as_ref().unwrap().tree, card("shown"));
    let cache = ferrocast_core::storage::widget_card_path(f2.root.path(), "ext", "board");
    assert!(cache.is_file());
    m2.clear_cache(&f2.reference.key());
    assert!(m2.state_for(&f2.reference).unwrap().card.is_none());
    assert!(!cache.exists());
}

#[test]
fn selection_reorder_keeps_sessions_and_removal_stops_only_the_removed_widget() {
    let root = TestDir::new("reorder-data");
    let ext = TestDir::new("reorder-ext");
    let manifest = write_manifest(
        ext.path(),
        r#"{"name":"ext","title":"Ext","widgets":[{"name":"a","title":"A"},{"name":"b","title":"B"}]}"#,
        &[("a.js", "//"), ("b.js", "//")],
    );
    let hub = FakeHub::default();
    let mut m = manager_for(root.path(), vec![manifest], &hub);
    let a = reference("ext", "a");
    let b = reference("ext", "b");
    let t0 = Instant::now();
    m.tick(t0, true, &[a.clone(), b.clone()]);
    assert_eq!(hub.launches().len(), 2);
    let sa = m.state_for(&a).unwrap().session.unwrap();
    let sb = m.state_for(&b).unwrap().session.unwrap();

    // reorder: no restarts, new order exposed
    m.tick(t0 + Duration::from_secs(1), true, &[b.clone(), a.clone()]);
    assert_eq!(hub.launches().len(), 2);
    assert_eq!(m.state_for(&a).unwrap().session, Some(sa));
    assert_eq!(m.state_for(&b).unwrap().session, Some(sb));
    assert!(hub.alive(sa) && hub.alive(sb));
    let keys: Vec<String> = m.ordered_states().into_iter().map(|s| s.key.clone()).collect();
    assert_eq!(keys, vec![b.key(), a.key()]);

    // removing b stops only b; a stays live
    m.tick(t0 + Duration::from_secs(2), true, std::slice::from_ref(&a));
    assert!(m.state_for(&b).is_none());
    assert!(!hub.alive(sb));
    assert_eq!(m.state_for(&a).unwrap().session, Some(sa));
    assert!(hub.alive(sa));

    // removing a stops it too
    m.tick(t0 + Duration::from_secs(3), true, &[]);
    assert!(m.state_for(&a).is_none());
    assert!(!hub.alive(sa));
    assert!(m.ordered_states().is_empty());
}

#[test]
fn cached_card_loads_non_live_on_startup_corrupt_cache_is_ignored() {
    let f = Fixture::new("cache", "", "", &[]);
    let cache = ferrocast_core::storage::widget_card_path(f.root.path(), "ext", "board");
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    std::fs::write(&cache, serde_json::to_vec(&card("startup")).unwrap()).unwrap();
    let mut m = f.manager(f.manifest_with("", ""));
    let t0 = Instant::now();
    // not visible: only load the cache, do not spawn (no interval)
    m.tick(t0, false, std::slice::from_ref(&f.reference));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Ready);
    assert_eq!(st.card.as_ref().unwrap().tree, card("startup"));
    assert!(!st.card.as_ref().unwrap().live);
    assert!(f.hub.launches().is_empty());
    assert!(m.dispatch_action_at(&f.reference.key(), "card:0", t0).is_err(), "cached-only actions are refused");

    // corrupt cache is ignored without crashing
    std::fs::write(&cache, b"{ not valid json").unwrap();
    let mut m = manager_for(f.root.path(), vec![f.manifest_with("", "")], &f.hub);
    m.tick(t0, false, std::slice::from_ref(&f.reference));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Loading);
    assert!(st.card.is_none());
    assert!(f.hub.launches().is_empty());
    // and the next complete card overwrites the damaged file
    m.tick(t0 + Duration::from_secs(1), true, std::slice::from_ref(&f.reference));
    let s = m.state_for(&f.reference).unwrap().session.unwrap();
    let _ = widget_event(&mut m, s, "repaired", t0 + Duration::from_secs(2));
    let cached: Node = serde_json::from_slice(&std::fs::read(&cache).unwrap()).unwrap();
    assert_eq!(cached, card("repaired"));
}

#[test]
fn action_dispatch_sends_the_exact_action_id_to_the_live_process_and_times_out() {
    let f = Fixture::new("action", "", "", &[]);
    let mut m = f.manager(f.manifest_with("", ""));
    let t0 = Instant::now();
    assert!(m.dispatch_action_at(&f.reference.key(), "x", t0).is_err(), "no widget state");
    m.tick(t0, true, std::slice::from_ref(&f.reference));
    let s = m.state_for(&f.reference).unwrap().session.unwrap();
    assert!(m.dispatch_action_at(&f.reference.key(), "x", t0).is_err(), "no complete card yet");
    let _ = widget_event(&mut m, s, "ready", t0 + Duration::from_millis(10));
    let t1 = t0 + Duration::from_secs(1);
    m.dispatch_action_at(&f.reference.key(), "item:one:0", t1).unwrap();
    let sent = f.hub.sent(s);
    assert!(sent.iter().any(|m| matches!(m, HostMsg::Action { id, values: None } if id == "item:one:0")), "exact action id sent: {sent:?}");
    assert_eq!(m.state_for(&f.reference).unwrap().pending_action_at, Some(t1));
    // no response for 30s: stop and surface an error, retaining the card
    m.tick(t1 + Duration::from_secs(31), true, std::slice::from_ref(&f.reference));
    let st = m.state_for(&f.reference).unwrap();
    assert_eq!(st.status, WidgetStatus::Error(WidgetErrorKind::Runtime("action_timeout".into())));
    assert_eq!(st.session, None);
    assert!(!f.hub.alive(s));
    assert_eq!(st.card.as_ref().unwrap().tree, card("ready"));
    assert!(!st.card.as_ref().unwrap().live);
}

#[test]
fn spawn_failure_sets_spawn_error_and_recovers_when_node_is_available() {
    let f = Fixture::new("spawnfail", "", "", &[]);
    let mut m = WidgetManager::default();
    m.set_spawner(f.hub.spawner());
    // no node: spawn error without spawning
    m.configure(f.root.path(), vec![f.manifest_with("", "")], None);
    let t0 = Instant::now();
    m.tick(t0, true, std::slice::from_ref(&f.reference));
    assert_eq!(m.state_for(&f.reference).unwrap().status, WidgetStatus::Error(WidgetErrorKind::Spawn("node_missing".into())));
    assert!(f.hub.launches().is_empty());
    // node appears: retried as soon as possible without waiting for backoff
    m.configure(f.root.path(), vec![f.manifest_with("", "")], Some(node_info()));
    m.tick(t0 + Duration::from_secs(1), true, std::slice::from_ref(&f.reference));
    assert_eq!(f.hub.launches().len(), 1);

    // actual spawner error
    let f2 = Fixture::new("spawnfail2", "", "", &[]);
    f2.hub.set_fail(Some("cannot start node: oops"));
    let mut m2 = f2.manager(f2.manifest_with("", ""));
    m2.tick(t0, true, std::slice::from_ref(&f2.reference));
    assert_eq!(m2.state_for(&f2.reference).unwrap().status, WidgetStatus::Error(WidgetErrorKind::Spawn("cannot start node: oops".into())));
    f2.hub.set_fail(None);
    m2.tick(t0 + Duration::from_secs(1), true, std::slice::from_ref(&f2.reference));
    assert_eq!(f2.hub.launches().len(), 0, "spawn failure backs off");
    f2.hub.set_fail(None);
    m2.retry(&f2.reference.key());
    m2.tick(t0 + Duration::from_secs(2), true, std::slice::from_ref(&f2.reference));
    assert_eq!(f2.hub.launches().len(), 1);
}

// ---------------------------------------------------------------- App integration

fn test_app(root: &Path) -> App {
    let ctx = Context::default();
    let store = Store::new(root);
    let (tx, rx) = std::sync::mpsc::channel();
    let bus = Bus { tx, ctx: ctx.clone() };
    let settings = Settings::default();
    let shared = Arc::new(Shared {
        store: store.clone(),
        clipboard: Mutex::new(vec![]),
        snippets: RwLock::new(vec![]),
        settings: RwLock::new(settings.clone()),
        ignored_clipboard_count: Default::default(),
        visible: Default::default(),
        keywords: Default::default(),
        clip_dirty: Default::default(),
        clip_rev: Default::default(),
        clip_hold: Default::default(),
    });
    App {
        sync: SyncCtl::default(),
        chats: vec![],
        ai_chat: None,
        update_poller: None,
        ctx,
        shared,
        bus,
        rx,
        store: store.clone(),
        settings,
        snippets: vec![],
        quicklinks: vec![],
        notes: vec![],
        notes_ctl: crate::notes_ctl::NotesCtl::new(Box::new(crate::notes_ctl::fake::FakeFx::new().0)),
        widget_runtime: Default::default(),
        github: Default::default(),
        github_token: String::new(),
        frecency: Frecency::default(),
        update_available: None,
        update_installing: false,
        update_attempt_at: None,
        pending_exit: None,
        apps: vec![],
        trashed: Default::default(),
        apps_at: Instant::now(),
        scripts: vec![],
        base: vec![],
        ext: Default::default(),
        hotkeys: None,
        tiling: None,
        tiling_paused: false,
        now_playing: ferrocast_core::nowplaying::Ctl::new(),
        np_poller: None,
        np_tick_at: None,
        quick_window: None,
        tiling_hotkey_issues: vec![],
        tray_layout: 1,
        layout_seen: 1,
        tiling_hotkeys: false,
        capture: crate::capture_ctl::CaptureState::with(std::path::PathBuf::new(), crate::capture_ctl::Availability::Available),
        selection: Default::default(),
        finder: services::FinderEnterState::default(),
        _tray: None,
        record: Default::default(),
        tray_rec_shown: false,
        rt: Default::default(),
        editor: None,
        notes_tray: None,
        icons: IconCache::new(store.images_dir()),
        stack: vec![View::Root],
        query: String::new(),
        prev_query: String::new(),
        selected: 0,
        scroll_to_sel: false,
        panel: None,
        toast: None,
        toast_user: false,
        settings_undo: None,
        entry_undo: None,
        pending_saves: Default::default(),
        prev_pid: None,
        visible: true,
        had_focus: false,
        onboarding: false,
        shown_at: Instant::now(),
        hidden_at: Instant::now(),
        cur_height: ui::HEIGHT,
        win: Default::default(),
        files: (String::new(), vec![]),
        files_req: String::new(),
        query_changed_at: Instant::now(),
        win_cache: vec![],
        proc_cache: vec![],
        timers: vec![],
        calc_history: vec![],
        recent_emoji: vec![],
        shelf: vec![],
        app_icon: None,
        wide_font: false,
        show_t: None,
        nav_at: Instant::now(),
        claude: None,
        ai_cancel: None,
        wheel_text: None,
        ai_models: Default::default(),
        tools: Default::default(),
        runs: HashMap::new(),
        next_run: 1,
        inline: HashMap::new(),
        focus_first: false,
        dark: true,
        custom_themes: vec![],
        started: true,
        act_item: None,
        scratch: String::new(),
        key_scratch: String::new(),
        notion: Default::default(),
        nv: Default::default(),
        ov: Default::default(),
        na: Default::default(),
        oc: Default::default(),
        obsidian: Default::default(),
        rates: Default::default(),
        rates_checked_at: Instant::now(),
        sec_cache: None,
        sec_dirty: true,
        tour: tour::Tour::new(),
        intro: None,
        fx: Effects::real(),
        translate_run: 0,
        translated_run: None,
        translating_effect: None,
        translate_started: Instant::now(),
        apple_fallback_told: false,
        apple_langs: Default::default(),
        web_pending: None,
    }
}

struct AppFixture {
    _root: TestDir,
    _ext: TestDir,
    app: App,
    hub: FakeHub,
    reference: WidgetRef,
}

impl AppFixture {
    fn new(prefix: &str) -> Self {
        let root = TestDir::new(&format!("{prefix}-app-data"));
        let ext = TestDir::new(&format!("{prefix}-app-ext"));
        let manifest =
            write_manifest(ext.path(), &pkg("", BOARD_PREF), &[("board.js", "// widget fixture\n"), ("cmd.js", "// command fixture\n")]);
        let mut app = test_app(root.path());
        app.ext.test_set_manifests(vec![manifest]);
        app.ext.test_set_node(Some(node_info()));
        app.settings.run_raycast_extensions = true;
        app.settings.compact_mode = true;
        let reference = reference("ext", "board");
        app.settings.launcher_widgets = Widgets::new([reference.clone()]);
        let hub = FakeHub::default();
        app.ext.widgets.set_spawner(hub.spawner());
        // Required pref so the widget is launchable.
        save_pref(root.path(), "ext", "token", json!("t"));
        AppFixture { _root: root, _ext: ext, app, hub, reference }
    }

    fn start_visible(&mut self, now: Instant) -> u64 {
        self.app.ext_widgets_tick(now);
        let st = self.app.ext_widget_state(&self.reference).expect("state");
        let session = st.session.expect("session");
        self.app.ext_widget_event_at(
            session,
            Event::Msg(RuntimeMsg::Widget { widget: "board".into(), tree: card("card-v1") }),
            now + Duration::from_millis(10),
        );
        session
    }
}

#[test]
fn widget_close_main_window_pop_and_hud_do_not_hide_or_change_the_launcher() {
    let mut f = AppFixture::new("ignore");
    let t0 = Instant::now();
    let session = f.start_visible(t0);
    f.app.visible = true;
    f.app.stack = vec![View::Root];
    for msg in [
        RuntimeMsg::CloseMainWindow,
        RuntimeMsg::PopToRoot,
        RuntimeMsg::Pop { depth: 1 },
        RuntimeMsg::Hud { title: "Copied to Clipboard".into(), own_title: true },
    ] {
        f.app.ext_widget_event_at(session, Event::Msg(msg), t0 + Duration::from_millis(20));
        assert!(f.app.visible, "a widget action never hides the launcher");
        assert!(matches!(f.app.stack.as_slice(), [View::Root]), "a widget action never changes the view stack");
    }
    assert!(f.hub.alive(session), "widget session stays live");
    assert_eq!(f.app.ext_widget_state(&f.reference).unwrap().status, WidgetStatus::Ready);
}

#[test]
fn widget_host_calls_route_through_existing_bridge_and_reply_to_the_widget_process() {
    let mut f = AppFixture::new("hostcalls");
    let t0 = Instant::now();
    let session = f.start_visible(t0);
    notion_io::take_copied();
    ext_glue::take_ext_opened();
    // clipboard.copy
    f.app.ext_widget_event_at(
        session,
        Event::Msg(RuntimeMsg::Call { id: 7, method: "clipboard.copy".into(), params: json!({"text":"from widget"}) }),
        t0 + Duration::from_millis(20),
    );
    assert_eq!(notion_io::take_copied(), vec!["from widget".to_string()]);
    assert!(f.hub.sent(session).iter().any(|m| matches!(m, HostMsg::Result { id: 7, value: Value::Null, error: None })));
    // open
    f.app.ext_widget_event_at(
        session,
        Event::Msg(RuntimeMsg::Call { id: 8, method: "open".into(), params: json!({"target":"https://example.test/path"}) }),
        t0 + Duration::from_millis(30),
    );
    assert_eq!(ext_glue::take_ext_opened(), vec!["https://example.test/path".to_string()]);
    assert!(f.hub.sent(session).iter().any(|m| matches!(m, HostMsg::Result { id: 8, value: Value::Null, error: None })));
    // launchCommand reaches the existing launch path (not blocked as background) and reports its error
    f.app.ext_widget_event_at(
        session,
        Event::Msg(RuntimeMsg::Call { id: 9, method: "launchCommand".into(), params: json!({"name":"cmd"}) }),
        t0 + Duration::from_millis(40),
    );
    let res = f.hub.sent(session).into_iter().find(|m| matches!(m, HostMsg::Result { id: 9, .. })).expect("reply for launchCommand");
    match res {
        HostMsg::Result { id: 9, error: Some(e), .. } => {
            assert!(e.starts_with("launchCommand:"), "{e}");
            assert!(!e.contains("background command can only"), "widget actions are not background commands: {e}");
        }
        other => panic!("wrong reply: {other:?}"),
    }
}

#[test]
fn widget_tick_via_app_reads_selection_and_visibility_and_stops_on_removal() {
    let root = TestDir::new("app-tick-data");
    let ext = TestDir::new("app-tick-ext");
    let hub = FakeHub::default();
    let manifest = write_manifest(ext.path(), &pkg("", ""), &[("board.js", "//")]);
    let mut app = test_app(root.path());
    app.ext.test_set_manifests(vec![manifest]);
    app.ext.test_set_node(Some(node_info()));
    app.settings.run_raycast_extensions = true;
    app.settings.compact_mode = true;
    let reference = reference("ext", "board");
    app.settings.launcher_widgets = Widgets::new([reference.clone()]);
    app.ext.widgets.set_spawner(hub.spawner());
    let t0 = Instant::now();
    // not the compact home: hidden, no interval -> no spawn
    app.query = "typing".into();
    app.ext_widgets_tick(t0);
    assert!(hub.launches().is_empty());
    // back on compact home: spawns
    app.query.clear();
    app.ext_widgets_tick(t0);
    assert_eq!(hub.launches().len(), 1);
    let session = app.ext_widget_state(&reference).unwrap().session.unwrap();
    app.ext_widget_event_at(
        session,
        Event::Msg(RuntimeMsg::Widget { widget: "board".into(), tree: card("v1") }),
        t0 + Duration::from_millis(10),
    );
    // detail open hides cards -> session stopped
    app.widget_runtime.detail = Some(ferrocast_core::widgets::Widget::Notes);
    app.ext_widgets_tick(t0 + Duration::from_secs(1));
    assert_eq!(app.ext_widget_state(&reference).unwrap().session, None);
    assert!(!hub.alive(session));
    app.widget_runtime.detail = None;
    // removing the selection stops and removes the entry
    app.settings.launcher_widgets = Widgets::empty();
    app.ext_widgets_tick(t0 + Duration::from_secs(2));
    assert!(app.ext_widget_state(&reference).is_none());
    // dropping the App kills any remaining session
    drop(app);
}

#[test]
fn widget_prefs_fingerprint_is_independent_of_key_order() {
    let mut a = Map::new();
    a.insert("token".into(), json!("x"));
    a.insert("host".into(), json!("h"));
    let mut b = Map::new();
    b.insert("host".into(), json!("h"));
    b.insert("token".into(), json!("x"));
    assert_eq!(prefs_fingerprint(&a), prefs_fingerprint(&b));
    b.insert("host".into(), json!("other"));
    assert_ne!(prefs_fingerprint(&a), prefs_fingerprint(&b));
}

#[test]
fn real_runtime_widget_end_to_end_when_node_is_available() {
    let Some(node) = node::find_node(&std::env::temp_dir()) else {
        eprintln!("skipped: no Node >= 22 found");
        return;
    };
    let root = TestDir::new("e2e-data");
    let ext = TestDir::new("e2e-ext");
    let marker = ext.path().join("clicked.txt");
    let js = format!(
        r#"const api = require('@raycast/api');
const React = require('react');
module.exports = function () {{
  return React.createElement(api.Widget.Status, {{ isLoading: false, title: 'E2E Card' }},
    React.createElement(api.ActionPanel, null,
      React.createElement(api.Action, {{ title: 'Ping', onAction: function () {{
        require('fs').writeFileSync({marker:?}, 'pong');
      }} }})));
}};
"#,
        marker = marker.to_string_lossy().replace('\\', "\\\\").replace('\'', "\\'")
    );
    let manifest =
        write_manifest(ext.path(), r#"{"name":"e2e","title":"E2E","widgets":[{"name":"demo","title":"Demo"}]}"#, &[("demo.js", &js)]);
    let mut app = test_app(root.path());
    app.ext.widgets.set_spawner(Box::new(SidecarSpawner::new(app.bus.clone())));
    app.ext.test_set_manifests(vec![manifest]);
    app.ext.test_set_node(Some(node));
    app.settings.run_raycast_extensions = true;
    app.settings.compact_mode = true;
    let reference = reference("e2e", "demo");
    app.settings.launcher_widgets = Widgets::new([reference.clone()]);
    let t0 = Instant::now();
    app.ext_widgets_tick(t0);
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        app.drain();
        if let Some(st) = app.ext_widget_state(&reference) {
            if st.status == WidgetStatus::Ready || matches!(st.status, WidgetStatus::Error(_)) {
                break;
            }
        }
        if Instant::now() > deadline {
            panic!("timed out waiting for real runtime card: {:?}", app.ext_widget_state(&reference).map(|s| s.status.clone()));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let st = app.ext_widget_state(&reference).expect("state");
    assert_eq!(st.status, WidgetStatus::Ready, "runtime error: {:?}", st.status);
    assert!(st.card.as_ref().unwrap().live);
    assert_eq!(st.card.as_ref().unwrap().tree.t, "Widget.Status");
    let cache = ferrocast_core::storage::widget_card_path(root.path(), "e2e", "demo");
    let cached: Node = serde_json::from_slice(&std::fs::read(&cache).unwrap()).unwrap();
    assert_eq!(cached, st.card.as_ref().unwrap().tree);
    // dispatch the card action to the live process
    fn find_action(n: &Node) -> Option<String> {
        if n.t == "Action" {
            return n.p.get("_id").and_then(Value::as_str).map(str::to_string);
        }
        n.c.iter().find_map(find_action)
    }
    let action = find_action(&st.card.as_ref().unwrap().tree).expect("Action in card");
    assert!(st.session.is_some(), "live session");
    app.ext_widget_dispatch_action_at(&reference.key(), &action, Instant::now()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    while !marker.exists() && Instant::now() < deadline {
        app.drain();
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(std::fs::read_to_string(&marker).unwrap_or_default(), "pong", "widget action ran in the live process");
    app.ext_widget_stop_all();
    drop(app);
}
