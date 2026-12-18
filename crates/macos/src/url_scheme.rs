//! The `ferrocast://` URL scheme: strict parser plus an Apple Event (`GURL`) handler.
//!
//! Any web page or app can fire these URLs, so a URL can only navigate: it never carries text to
//! insert, commands or file paths, and everything that is not exactly one of the known shapes is
//! rejected.

use std::cell::RefCell;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{NSAppleEventManager, NSObjectProtocol, NSString};

const SCHEME: &str = "ferrocast";
const HOST: &str = "notes";
const WIDGETS_HOST: &str = "widgets";
const MAX_ID_LEN: usize = 64;
/// Longest Notes URL looked at; anything longer cannot be a valid Notes route.
const MAX_URL_LEN: usize = 128;
/// Longest `ferrocast://widgets/install?url=...` URL looked at.
const MAX_WIDGET_ROUTE_LEN: usize = 4096;

/// Where a `ferrocast://` URL points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// `ferrocast://notes/<id>`: open that note.
    Note(String),
    /// `ferrocast://notes/new`: create a note and open it.
    NewNote,
    /// `ferrocast://notes`: toggle the Notes window.
    Notes,
    /// `ferrocast://widgets/install?url=<https zip url>`: install a widget package.
    WidgetInstall(String),
}

/// The Quicklink URL that opens the note `id`.
pub fn note_url(id: &str) -> String {
    format!("{SCHEME}://{HOST}/{id}")
}

fn valid_id(id: &str) -> bool {
    (1..=MAX_ID_LEN).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Strict single-pass percent decoding; malformed escapes or invalid UTF-8 return `None`.
fn percent_decode_strict(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `ferrocast://widgets/install?url=<percent-encoded https url>`: exactly one `url` query
/// parameter, no extra parameters or fragment, bounded lengths, https-only decoded URL.
fn parse_widget_install(path: &str) -> Option<Route> {
    let query = path.strip_prefix("install?")?;
    if query.is_empty() || query.contains('&') || query.contains('#') {
        return None;
    }
    let (key, raw) = query.split_once('=')?;
    if key != "url" || raw.is_empty() {
        return None;
    }
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let decoded = percent_decode_strict(raw)?;
    if decoded.is_empty() || decoded.len() > ferrocast_core::widgets_store::MAX_INSTALL_URL_LEN {
        return None;
    }
    ferrocast_core::widgets_store::validate_install_url(&decoded).ok()?;
    Some(Route::WidgetInstall(decoded))
}

/// Parse a `ferrocast://` URL. Returns `None` for anything that is not exactly a known route.
pub fn parse(url: &str) -> Option<Route> {
    if url.len() > MAX_WIDGET_ROUTE_LEN {
        return None;
    }
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let (host, path) = match rest.split_once('/') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };
    if host.eq_ignore_ascii_case(HOST) {
        if url.len() > MAX_URL_LEN {
            return None;
        }
        return match path {
            None => Some(Route::Notes),
            // A trailing slash on the bare host is tolerated, nothing else after it.
            Some("") => Some(Route::Notes),
            Some(id) if id.eq_ignore_ascii_case("new") => Some(Route::NewNote),
            Some(id) if valid_id(id) => Some(Route::Note(id.to_string())),
            Some(_) => None,
        };
    }
    if host.eq_ignore_ascii_case(WIDGETS_HOST) {
        return parse_widget_install(path?);
    }
    None
}

type UrlCb = Rc<dyn Fn(Route)>;

/// Most routes kept while nobody listens yet (a cold launch delivers one, maybe two).
const MAX_BUFFERED: usize = 8;

/// What to do with a valid route that just arrived.
#[derive(Debug, PartialEq, Eq)]
enum Delivery {
    /// A callback is installed: call it now.
    Now(Route),
    /// No callback yet: kept for `Inbox::install`.
    Buffered,
    /// No callback and the buffer is full: this (newest) route is dropped.
    Dropped,
}

/// Pure buffering rules of the handler: routes that arrive before a callback is installed wait
/// (bounded, in order) and are handed out exactly once when the callback appears.
#[derive(Default)]
struct Inbox {
    pending: Vec<Route>,
    installed: bool,
}

impl Inbox {
    /// A valid route arrived (invalid URLs never get here: they are rejected by `parse`).
    fn receive(&mut self, route: Route) -> Delivery {
        if self.installed {
            Delivery::Now(route)
        } else if self.pending.len() < MAX_BUFFERED {
            self.pending.push(route);
            Delivery::Buffered
        } else {
            Delivery::Dropped
        }
    }

    /// A callback is now installed: returns the buffered routes in arrival order, once. Calling
    /// again (the callback is replaced) returns nothing, so old routes are never replayed.
    fn install(&mut self) -> Vec<Route> {
        self.installed = true;
        std::mem::take(&mut self.pending)
    }
}

thread_local! {
    static ON_URL: RefCell<Option<UrlCb>> = const { RefCell::new(None) };
    static INBOX: RefCell<Inbox> = const { RefCell::new(Inbox { pending: Vec::new(), installed: false }) };
    static HANDLER: RefCell<Option<Retained<UrlHandler>>> = const { RefCell::new(None) };
    static WARNED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

define_class!(
    /// Target of the `GURL` Apple Event.
    #[unsafe(super(objc2_foundation::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FerrocastUrlHandler"]
    struct UrlHandler;

    impl UrlHandler {
        #[unsafe(method(handleURLEvent:withReplyEvent:))]
        fn handle_url_event(&self, event: &AnyObject, _reply: Option<&AnyObject>) {
            dispatch(event_url(event).as_deref());
        }
    }

    unsafe impl NSObjectProtocol for UrlHandler {}
);

/// The direct-object string of a `GURL` event.
fn event_url(event: &AnyObject) -> Option<String> {
    // keyDirectObject = '----'
    const KEY_DIRECT_OBJECT: u32 = 0x2D2D_2D2D;
    let desc: Option<Retained<AnyObject>> = unsafe { msg_send![event, paramDescriptorForKeyword: KEY_DIRECT_OBJECT] };
    let s: Option<Retained<NSString>> = unsafe { msg_send![&*desc?, stringValue] };
    s.map(|s| s.to_string())
}

fn dispatch(url: Option<&str>) {
    match url.and_then(parse) {
        Some(route) => {
            let delivery = INBOX.with(|i| i.borrow_mut().receive(route));
            if let Delivery::Now(route) = delivery {
                let cb = ON_URL.with(|c| c.borrow().clone());
                if let Some(cb) = cb {
                    cb(route);
                }
            }
        }
        None => {
            if !WARNED.replace(true) {
                eprintln!("ferrocast: ignored an invalid ferrocast:// URL (further ones are ignored silently)");
            }
        }
    }
}

/// Register the Apple Event handler without a callback. Call it as early as possible on the main
/// thread (first thing in `main`): a URL that launches the app is delivered by AppKit while it
/// finishes launching, before any window code runs. Until `install` provides a callback, valid
/// routes are buffered (at most 8). Safe to call more than once.
pub fn init() {
    HANDLER.with(|h| {
        if h.borrow().is_some() {
            return;
        }
        let mtm = MainThreadMarker::new().expect("url_scheme::init must run on the main thread");
        let handler: Retained<UrlHandler> = unsafe { msg_send![mtm.alloc::<UrlHandler>(), init] };
        // kInternetEventClass = kAEGetURL = 'GURL'
        const GURL: u32 = 0x4755_524C;
        let manager = NSAppleEventManager::sharedAppleEventManager();
        // The typed binding needs the `objc2-core-services` feature of objc2-foundation, which this
        // crate does not enable, so send the message directly (AEEventClass / AEEventID are u32).
        unsafe {
            let _: () = msg_send![
                &*manager,
                setEventHandler: &*handler as &AnyObject,
                andSelector: sel!(handleURLEvent:withReplyEvent:),
                forEventClass: GURL,
                andEventID: GURL
            ];
        }
        *h.borrow_mut() = Some(handler);
    });
}

/// Register `on_url` for valid `ferrocast://` URLs; runs on the main thread. Calls `init` itself if
/// needed, then delivers (in order, exactly once) the routes buffered so far. Safe to call again:
/// the new closure replaces the previous one and old routes are not replayed.
pub fn install(on_url: Box<dyn Fn(Route)>) {
    init();
    let cb: UrlCb = Rc::from(on_url);
    ON_URL.with(|c| *c.borrow_mut() = Some(cb.clone()));
    let buffered = INBOX.with(|i| i.borrow_mut().install());
    for route in buffered {
        cb(route);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "3f2b8c1e-9d4a-4e7b-8a61-0c5d2f9e7b14";

    #[test]
    fn note_url_round_trips() {
        assert_eq!(note_url(ID), format!("ferrocast://notes/{ID}"));
        assert_eq!(parse(&note_url(ID)), Some(Route::Note(ID.to_string())));
    }

    #[test]
    fn parses_new_note() {
        assert_eq!(parse("ferrocast://notes/new"), Some(Route::NewNote));
    }

    #[test]
    fn parses_notes_toggle() {
        assert_eq!(parse("ferrocast://notes"), Some(Route::Notes));
        assert_eq!(parse("ferrocast://notes/"), Some(Route::Notes));
    }

    #[test]
    fn scheme_and_host_are_case_insensitive() {
        assert_eq!(parse("FerroCast://NOTES/abc"), Some(Route::Note("abc".into())));
        assert_eq!(parse("FERROCAST://Notes"), Some(Route::Notes));
    }

    #[test]
    fn id_keeps_its_case() {
        assert_eq!(parse("ferrocast://notes/AbC-1"), Some(Route::Note("AbC-1".into())));
    }

    #[test]
    fn id_length_is_one_to_sixty_four() {
        let max = "a".repeat(64);
        assert_eq!(parse(&format!("ferrocast://notes/{max}")), Some(Route::Note(max)));
        assert_eq!(parse(&format!("ferrocast://notes/{}", "a".repeat(65))), None);
        assert_eq!(parse("ferrocast://notes/a"), Some(Route::Note("a".into())));
    }

    #[test]
    fn rejects_empty_id_segment() {
        assert_eq!(parse("ferrocast://notes//"), None);
        assert_eq!(parse("ferrocast://notes//abc"), None);
    }

    #[test]
    fn rejects_path_traversal() {
        assert_eq!(parse("ferrocast://notes/../x"), None);
        assert_eq!(parse("ferrocast://notes/.."), None);
        assert_eq!(parse("ferrocast://notes/.hidden"), None);
    }

    #[test]
    fn rejects_extra_segments() {
        assert_eq!(parse("ferrocast://notes/abc/def"), None);
        assert_eq!(parse("ferrocast://notes/abc/"), None);
        assert_eq!(parse("ferrocast://notes/new/x"), None);
    }

    #[test]
    fn rejects_query_and_fragment() {
        assert_eq!(parse("ferrocast://notes/abc?text=hi"), None);
        assert_eq!(parse("ferrocast://notes/abc#frag"), None);
        assert_eq!(parse("ferrocast://notes?x=1"), None);
        assert_eq!(parse("ferrocast://notes#x"), None);
        assert_eq!(parse("ferrocast://notes/new?x=1"), None);
    }

    #[test]
    fn rejects_other_hosts() {
        assert_eq!(parse("ferrocast://evil/abc"), None);
        assert_eq!(parse("ferrocast://notes.evil.com/abc"), None);
        assert_eq!(parse("ferrocast://user@notes/abc"), None);
        assert_eq!(parse("ferrocast://notes:80/abc"), None);
        assert_eq!(parse("ferrocast:///abc"), None);
    }

    #[test]
    fn rejects_other_schemes() {
        assert_eq!(parse("https://notes/abc"), None);
        assert_eq!(parse("ferrocast2://notes/abc"), None);
        assert_eq!(parse("file:///etc/passwd"), None);
        assert_eq!(parse("notes/abc"), None);
        assert_eq!(parse("ferrocast:notes/abc"), None);
    }

    #[test]
    fn rejects_percent_encoding() {
        assert_eq!(parse("ferrocast://notes/%2e%2e"), None);
        assert_eq!(parse("ferrocast://notes/a%20b"), None);
        assert_eq!(parse("ferrocast://notes/%6Eew"), None);
    }

    #[test]
    fn rejects_other_characters_and_whitespace() {
        assert_eq!(parse("ferrocast://notes/a_b"), None);
        assert_eq!(parse("ferrocast://notes/a b"), None);
        assert_eq!(parse("ferrocast://notes/abc\n"), None);
        assert_eq!(parse("ferrocast://notes/é"), None);
        assert_eq!(parse(" ferrocast://notes/abc"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn rejects_very_long_input() {
        assert_eq!(parse(&format!("ferrocast://notes/{}", "a".repeat(10_000))), None);
    }

    fn id(n: usize) -> Route {
        Route::Note(format!("n{n}"))
    }

    #[test]
    fn inbox_buffers_until_installed_then_flushes_in_order() {
        let mut i = Inbox::default();
        assert_eq!(i.receive(Route::NewNote), Delivery::Buffered);
        assert_eq!(i.receive(id(1)), Delivery::Buffered);
        assert_eq!(i.install(), vec![Route::NewNote, id(1)]);
    }

    #[test]
    fn inbox_flushes_only_once() {
        let mut i = Inbox::default();
        i.receive(Route::Notes);
        assert_eq!(i.install(), vec![Route::Notes]);
        assert!(i.install().is_empty());
    }

    #[test]
    fn inbox_is_bounded_and_drops_the_newest() {
        let mut i = Inbox::default();
        for n in 0..MAX_BUFFERED {
            assert_eq!(i.receive(id(n)), Delivery::Buffered);
        }
        assert_eq!(i.receive(id(99)), Delivery::Dropped);
        assert_eq!(i.install(), (0..MAX_BUFFERED).map(id).collect::<Vec<_>>());
    }

    #[test]
    fn inbox_delivers_directly_once_installed() {
        let mut i = Inbox::default();
        i.install();
        assert_eq!(i.receive(Route::NewNote), Delivery::Now(Route::NewNote));
        assert!(i.install().is_empty());
    }

    #[test]
    fn replacing_the_callback_does_not_replay_old_routes() {
        let mut i = Inbox::default();
        i.receive(id(1));
        assert_eq!(i.install().len(), 1);
        i.receive(id(2));
        assert!(i.install().is_empty());
    }

    #[test]
    fn invalid_urls_are_never_buffered() {
        // `dispatch` only feeds the inbox with parsed routes, so an invalid URL never reaches it.
        let mut i = Inbox::default();
        for url in ["ferrocast://evil/x", "ferrocast://notes/../x", "https://notes/a", ""] {
            if let Some(r) = parse(url) {
                i.receive(r);
            }
        }
        assert!(i.install().is_empty());
    }
    // ---- Widget install deep link (T12, S4)

    const ZIP_URL: &str = "https://ferrocast.app/widgets/hacker-news.zip";
    const ZIP_URL_ENCODED: &str = "https%3A%2F%2Fferrocast.app%2Fwidgets%2Fhacker-news.zip";

    #[test]
    fn parses_widget_install_urls_including_the_web_repository_package() {
        assert_eq!(parse(&format!("ferrocast://widgets/install?url={ZIP_URL_ENCODED}")), Some(Route::WidgetInstall(ZIP_URL.to_string())));
        assert_eq!(
            parse("ferrocast://widgets/install?url=https%3A%2F%2Fexample.com%3A8443%2Fpkg.zip%3Ftoken%3Da%26v%3D2"),
            Some(Route::WidgetInstall("https://example.com:8443/pkg.zip?token=a&v=2".to_string()))
        );
        // host and scheme keep their existing case-insensitivity
        assert_eq!(parse(&format!("FERROCAST://Widgets/install?url={ZIP_URL_ENCODED}")), Some(Route::WidgetInstall(ZIP_URL.to_string())));
        // path stays exact
        assert_eq!(parse(&format!("ferrocast://widgets/Install?url={ZIP_URL_ENCODED}")), None);
    }

    #[test]
    fn widget_install_rejects_non_https_decoded_urls() {
        for bad in [
            "http%3A%2F%2Fexample.com%2Fa.zip",
            "file%3A%2F%2F%2Fetc%2Fpasswd",
            "ftp%3A%2F%2Fexample.com%2Fa.zip",
            "data%3Atext%2Fplain%2Chi",
            "javascript%3Aalert(1)",
            "https%3A%2F%2F",
            "https%3A%2F%2F%2Fa.zip",
            "https%3A%2F%2Fuser%3Apass%40example.com%2Fa.zip",
            "https%3A%2F%2Fuser%40example.com%2Fa.zip",
            "https%3A%2F%2Fexample.com%2Fa%20b.zip",
            "https%3A%2F%2Fexample.com%2Fa%0A.zip",
            "https%3A%2F%2Fexample.com%5Ca.zip",
            "https%3A%2F%2F-bad.example%2Fa.zip",
        ] {
            let url = format!("ferrocast://widgets/install?url={bad}");
            assert_eq!(parse(&url), None, "{bad}");
        }
    }

    #[test]
    fn widget_install_rejects_malformed_route_shapes() {
        for bad in [
            "ferrocast://widgets/install",
            "ferrocast://widgets/install?",
            "ferrocast://widgets/install?url=",
            "ferrocast://widgets/install?url",
            "ferrocast://widgets/install?foo=https%3A%2F%2Fexample.com%2Fa.zip",
            "ferrocast://widgets/install?url=https%3A%2F%2Fexample.com%2Fa.zip&x=1",
            "ferrocast://widgets/install?url=https%3A%2F%2Fexample.com%2Fa.zip&url=https%3A%2F%2Fexample.com%2Fb.zip",
            "ferrocast://widgets/install?url=https%3A%2F%2Fexample.com%2Fa.zip#frag",
            "ferrocast://widgets/install/extra?url=https%3A%2F%2Fexample.com%2Fa.zip",
            "ferrocast://widgets?url=https%3A%2F%2Fexample.com%2Fa.zip",
            "ferrocast://widgets/",
            "ferrocast://widgets/other?url=https%3A%2F%2Fexample.com%2Fa.zip",
            "ferrocast://widgets/install?url=%",
            "ferrocast://widgets/install?url=%2",
            "ferrocast://widgets/install?url=%GG",
            "ferrocast://widgets/install?url=https%3A%2F%2Fexample.com%2Fa%ZZ.zip",
            "ferrocast://widgets/install?url=https%3A%2F%2Fexample.com%2Fa.zip\n",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn widget_install_enforces_length_bounds() {
        let host_path = "https://example.com/";
        let fit = 2048 - host_path.len();
        let max_url = format!("{host_path}{}", "a".repeat(fit));
        assert_eq!(max_url.len(), 2048);
        let route = format!("ferrocast://widgets/install?url={}", encode_for_test(&max_url));
        assert!(route.len() <= 4096, "{}", route.len());
        assert_eq!(parse(&route), Some(Route::WidgetInstall(max_url.clone())));

        let too_long_url = format!("{host_path}{}", "a".repeat(fit + 1));
        let route = format!("ferrocast://widgets/install?url={}", encode_for_test(&too_long_url));
        assert_eq!(parse(&route), None, "url over 2048");

        // a valid URL but total route > 4096: pad with percent-encoded harmless bytes in the path
        // (decoded URL stays under 2048, route exceeds the route cap)
        let mut encoded = String::new();
        for b in b"https://example.com/" {
            encoded.push_str(&format!("%{b:02X}"));
        }
        while encoded.len() < 4096 {
            encoded.push_str("%41");
        }
        let huge_route = format!("ferrocast://widgets/install?url={encoded}");
        assert!(huge_route.len() > 4096);
        assert_eq!(parse(&huge_route), None, "route over 4096");
    }

    #[test]
    fn notes_routes_are_preserved_alongside_widget_install() {
        assert_eq!(parse(&note_url(ID)), Some(Route::Note(ID.to_string())));
        assert_eq!(parse("ferrocast://notes/new"), Some(Route::NewNote));
        assert_eq!(parse("ferrocast://notes"), Some(Route::Notes));
        assert_eq!(parse("ferrocast://notes/"), Some(Route::Notes));
        assert_eq!(parse("ferrocast://notes/abc?text=hi"), None);
        assert_eq!(parse("ferrocast://notes/abc#frag"), None);
        assert_eq!(parse(&format!("ferrocast://notes/{}", "a".repeat(129))), None);
    }

    fn encode_for_test(s: &str) -> String {
        s.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    }
}
