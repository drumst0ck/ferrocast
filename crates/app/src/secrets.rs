//! Keychain secrets through `/usr/bin/security`, never through argv (`ps` shows argv).
//!
//! Writes go through `security -i`, which reads its commands from stdin. Reads use
//! `find-generic-password -w` (the secret comes back on stdout). The account is always `ferrocast`.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const SECURITY: &str = "/usr/bin/security";
const ACCOUNT: &str = "ferrocast";
/// `security -i` fails once a line passes about 4,050 bytes, and it still stores a truncated value
/// (measured on macOS: a 4,000 char value works, 4,050 stores 4,019 chars and exits 1). Stay well under.
const MAX_SCRIPT: usize = 3_900;

/// Result of one `security` run.
pub struct Run {
    pub ok: bool,
    pub stdout: Vec<u8>,
}

/// How `security` is spawned: argv and an optional stdin script. Injected so tests never touch the Keychain.
pub type Runner = fn(&[&str], Option<&str>) -> Option<Run>;

fn real_runner(args: &[&str], stdin: Option<&str>) -> Option<Run> {
    let mut child = Command::new(SECURITY)
        .args(args)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let Some(s) = stdin {
        // dropping the handle closes stdin, which ends `security -i`
        child.stdin.take()?.write_all(s.as_bytes()).ok()?;
    }
    let out = child.wait_with_output().ok()?;
    Some(Run { ok: out.status.success(), stdout: out.stdout })
}

/// Quote a value for the `security -i` line parser: double quotes, with `\` and `"` backslash-escaped.
/// Line breaks and NUL cannot be represented in a one-line command: `None` (refuse, never truncate).
fn quote(v: &str) -> Option<String> {
    if v.contains(['\n', '\r', '\0']) {
        return None;
    }
    let mut s = String::with_capacity(v.len() + 2);
    s.push('"');
    for c in v.chars() {
        if c == '\\' || c == '"' {
            s.push('\\');
        }
        s.push(c);
    }
    s.push('"');
    Some(s)
}

/// `security` prints a value that has control or non-ASCII bytes as bare hex; decode it back.
/// A plain ASCII value (which `security` prints verbatim) is never decoded unless it is valid hex that
/// decodes to UTF-8 with such characters (see risk note in the Log).
fn decode_output(raw: &[u8]) -> Option<String> {
    let s = String::from_utf8_lossy(raw);
    let s = s.strip_suffix('\n').unwrap_or(&s);
    if s.len() >= 2 && s.len().is_multiple_of(2) && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        let bytes: Option<Vec<u8>> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect();
        if let Some(Ok(d)) = bytes.map(String::from_utf8) {
            if d.chars().any(|c| c.is_control() || !c.is_ascii()) {
                return Some(d);
            }
        }
    }
    Some(s.to_string())
}

pub fn secret_get(service: &str) -> Option<String> {
    secret_get_with(real_runner, service)
}

/// Store `value` (empty deletes the item). `false` when refused or `security` failed.
pub fn secret_set(service: &str, value: &str) -> bool {
    secret_set_with(real_runner, service, value)
}

/// Is an item stored for `service`? Asks for its attributes only (no `-w`), so the secret is not
/// read and Keychain never shows its access prompt for a mere "is a key set" check.
pub fn secret_exists(service: &str) -> bool {
    secret_exists_with(real_runner, service)
}

pub fn secret_exists_with(run: Runner, service: &str) -> bool {
    run(&["find-generic-password", "-s", service], None).is_some_and(|r| r.ok)
}

pub fn secret_get_with(run: Runner, service: &str) -> Option<String> {
    let out = run(&["find-generic-password", "-s", service, "-w"], None)?;
    if !out.ok {
        return None;
    }
    decode_output(&out.stdout).filter(|v| !v.is_empty())
}

pub fn secret_set_with(run: Runner, service: &str, value: &str) -> bool {
    let (Some(svc), Some(acct)) = (quote(service), quote(ACCOUNT)) else { return false };
    let script = if value.is_empty() {
        format!("delete-generic-password -s {svc}\n")
    } else {
        let Some(v) = quote(value) else { return false };
        format!("add-generic-password -U -s {svc} -a {acct} -w {v}\n")
    };
    if script.len() > MAX_SCRIPT {
        return false;
    }
    run(&["-i"], Some(&script)).is_some_and(|r| r.ok)
}

/// Keychain service of the GitHub personal access token.
pub const GITHUB_SERVICE: &str = "ferrocast-github";

/// Where a resolved GitHub token came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GitHubTokenSource {
    #[default]
    None,
    Keychain,
    Cli,
}

/// Result of one external command run (the `gh` CLI seam).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmdOutput {
    pub ok: bool,
    pub stdout: Vec<u8>,
}

/// How the `gh` CLI is spawned: its argv; injected so tests never run the real command.
pub type CmdRunner = fn(&[&str]) -> Option<CmdOutput>;

/// Usual Homebrew and MacPorts locations checked after PATH when the GUI app cannot see them.
const GH_EXTRA_DIRS: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

/// Where to look for `gh`, in priority order: every PATH entry, then the usual extra directories.
/// Duplicates are removed.
fn gh_candidates(path_env: Option<&OsStr>, extra_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(p) = path_env {
        out.extend(std::env::split_paths(p).filter(|d| !d.as_os_str().is_empty()).map(|d| d.join("gh")));
    }
    out.extend(extra_dirs.iter().map(|d| d.join("gh")));
    let mut seen = HashSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out
}

fn find_gh_with(path_env: Option<&OsStr>, extra_dirs: &[PathBuf], exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    gh_candidates(path_env, extra_dirs).into_iter().find(|p| exists(p))
}

#[cfg(not(test))]
fn find_gh() -> Option<PathBuf> {
    let path_env = std::env::var_os("PATH");
    let extras: Vec<PathBuf> = GH_EXTRA_DIRS.iter().map(PathBuf::from).collect();
    find_gh_with(path_env.as_deref(), &extras, Path::is_file)
}

#[cfg(not(test))]
fn real_gh_runner(args: &[&str]) -> Option<CmdOutput> {
    let gh = find_gh()?;
    let out = Command::new(gh).args(&args[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).output().ok()?;
    Some(CmdOutput { ok: out.status.success(), stdout: out.stdout })
}

fn clean_github_token(raw: &str) -> Option<String> {
    let token = raw.trim();
    if token.is_empty() || token.contains(['\r', '\n', '\0']) {
        return None;
    }
    Some(token.to_string())
}

/// Stored GitHub token from the Keychain, trimmed; empty or whitespace-only counts as none.
pub fn github_stored_token_with(run: Runner) -> Option<String> {
    secret_get_with(run, GITHUB_SERVICE).and_then(|value| clean_github_token(&value))
}

/// Stored GitHub token from the real Keychain (test seam uses the thread-local fake).
pub fn github_stored_token() -> Option<String> {
    #[cfg(test)]
    {
        GITHUB_TEST.with(|s| s.borrow().stored.as_deref().and_then(clean_github_token))
    }
    #[cfg(not(test))]
    {
        github_stored_token_with(real_runner)
    }
}

/// Save or replace the GitHub token in the Keychain. Trims and rejects empty tokens.
pub fn github_save_token_with(run: Runner, raw: &str) -> bool {
    let Some(token) = clean_github_token(raw) else { return false };
    secret_set_with(run, GITHUB_SERVICE, &token)
}

/// Save or replace the GitHub token in the real Keychain (test seam uses the thread-local fake).
pub fn github_save_token(raw: &str) -> bool {
    let Some(token) = clean_github_token(raw) else { return false };
    #[cfg(test)]
    {
        GITHUB_TEST.with(|s| {
            let mut s = s.borrow_mut();
            if !s.save_ok {
                return false;
            }
            s.stored = Some(token);
            true
        })
    }
    #[cfg(not(test))]
    {
        github_save_token_with(real_runner, &token)
    }
}

/// Remove the stored GitHub token from the Keychain; missing item counts as already cleared.
pub fn github_clear_token_with(run: Runner) -> bool {
    match run(&["find-generic-password", "-s", GITHUB_SERVICE], None) {
        Some(r) if r.ok => secret_set_with(run, GITHUB_SERVICE, ""),
        Some(_) => true,
        None => false,
    }
}

/// Remove the stored GitHub token from the real Keychain (test seam uses the thread-local fake).
pub fn github_clear_token() -> bool {
    #[cfg(test)]
    {
        GITHUB_TEST.with(|s| {
            let mut s = s.borrow_mut();
            if !s.clear_ok {
                return false;
            }
            s.stored = None;
            true
        })
    }
    #[cfg(not(test))]
    {
        github_clear_token_with(real_runner)
    }
}

/// Token read from `gh auth token`, trimmed; failed/empty/multi-line output counts as none.
pub fn github_cli_token_with(run: CmdRunner) -> Option<String> {
    let out = run(&["gh", "auth", "token"])?;
    if !out.ok {
        return None;
    }
    clean_github_token(&String::from_utf8_lossy(&out.stdout))
}

/// Resolve the GitHub token: stored Keychain token first, then `gh auth token` fallback.
pub fn github_token_resolved_with(security: Runner, gh: CmdRunner) -> (Option<String>, GitHubTokenSource) {
    if let Some(token) = github_stored_token_with(security) {
        return (Some(token), GitHubTokenSource::Keychain);
    }
    match github_cli_token_with(gh) {
        Some(token) => (Some(token), GitHubTokenSource::Cli),
        None => (None, GitHubTokenSource::None),
    }
}

/// Resolve the GitHub token with the production seams (or the test fakes under `cfg(test)`).
pub fn github_token_resolved() -> (Option<String>, GitHubTokenSource) {
    #[cfg(test)]
    {
        let (stored, cli) = GITHUB_TEST.with(|s| {
            let s = s.borrow();
            (s.stored.as_deref().and_then(clean_github_token), s.cli.as_deref().and_then(clean_github_token))
        });
        if let Some(token) = stored {
            (Some(token), GitHubTokenSource::Keychain)
        } else if let Some(token) = cli {
            (Some(token), GitHubTokenSource::Cli)
        } else {
            (None, GitHubTokenSource::None)
        }
    }
    #[cfg(not(test))]
    {
        github_token_resolved_with(real_runner, real_gh_runner)
    }
}

/// Resolved GitHub token, if any.
#[allow(dead_code)]
pub fn github_token() -> Option<String> {
    github_token_resolved().0
}

#[cfg(test)]
#[derive(Clone, Debug)]
struct GitHubTestState {
    stored: Option<String>,
    cli: Option<String>,
    save_ok: bool,
    clear_ok: bool,
}

#[cfg(test)]
impl Default for GitHubTestState {
    fn default() -> Self {
        Self { stored: None, cli: None, save_ok: true, clear_ok: true }
    }
}

#[cfg(test)]
thread_local! {
    static GITHUB_TEST: std::cell::RefCell<GitHubTestState> = std::cell::RefCell::new(GitHubTestState::default());
}

#[cfg(test)]
pub fn reset_test_github() {
    GITHUB_TEST.with(|s| *s.borrow_mut() = GitHubTestState::default());
}

#[cfg(test)]
pub fn set_test_github_token(v: Option<&str>) {
    GITHUB_TEST.with(|s| s.borrow_mut().stored = v.map(str::to_string));
}

#[cfg(test)]
pub fn set_test_github_cli_token(v: Option<&str>) {
    GITHUB_TEST.with(|s| s.borrow_mut().cli = v.map(str::to_string));
}

#[cfg(test)]
pub fn set_test_github_save_ok(ok: bool) {
    GITHUB_TEST.with(|s| s.borrow_mut().save_ok = ok);
}

#[cfg(test)]
pub fn set_test_github_clear_ok(ok: bool) {
    GITHUB_TEST.with(|s| s.borrow_mut().clear_ok = ok);
}

#[cfg(test)]
pub fn test_github_token() -> Option<String> {
    GITHUB_TEST.with(|s| s.borrow().stored.clone())
}

#[cfg(test)]
pub fn test_github_cli_token() -> Option<String> {
    GITHUB_TEST.with(|s| s.borrow().cli.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static CALLS: RefCell<Vec<(Vec<String>, Option<String>)>> = const { RefCell::new(Vec::new()) };
        static REPLY: RefCell<Option<(bool, Vec<u8>)>> = const { RefCell::new(None) };
    }
    fn fake(args: &[&str], stdin: Option<&str>) -> Option<Run> {
        CALLS.with(|c| c.borrow_mut().push((args.iter().map(|s| s.to_string()).collect(), stdin.map(str::to_string))));
        REPLY.with(|r| r.borrow().clone()).map(|(ok, stdout)| Run { ok, stdout })
    }
    fn reset(reply: Option<(bool, Vec<u8>)>) {
        CALLS.with(|c| c.borrow_mut().clear());
        REPLY.with(|r| *r.borrow_mut() = reply);
    }
    fn calls() -> Vec<(Vec<String>, Option<String>)> {
        CALLS.with(|c| c.borrow().clone())
    }

    /// Mimics the `security -i` line parser for the subset we emit: words split on spaces, double-quoted
    /// words with backslash escapes.
    fn parse(line: &str) -> Vec<String> {
        let (mut words, mut cur, mut inq, mut has, mut esc) = (vec![], String::new(), false, false, false);
        for c in line.trim_end_matches('\n').chars() {
            if esc {
                cur.push(c);
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                inq = !inq;
                has = true;
            } else if c == ' ' && !inq {
                if has || !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
                has = false;
            } else {
                cur.push(c);
                has = true;
            }
        }
        if has || !cur.is_empty() {
            words.push(cur);
        }
        words
    }

    const AWKWARD: &[&str] = &[
        "plain",
        "has \"quotes\" inside",
        "back\\slash and \\\" mix",
        "ends with backslash\\",
        "  leading and trailing  ",
        "ñandú → 😀 日本語",
        "tab\tinside",
        "{\"access\":\"a\\\"b\",\"n\":1}",
        "-w -s x",
    ];

    #[test]
    fn secret_never_in_argv_and_script_round_trips() {
        for v in AWKWARD {
            reset(Some((true, vec![])));
            assert!(secret_set_with(fake, "svc-x", v), "{v:?}");
            let c = calls();
            assert_eq!(c.len(), 1);
            assert_eq!(c[0].0, vec!["-i".to_string()]);
            for a in &c[0].0 {
                assert!(!a.contains(v), "secret leaked into argv");
            }
            let w = parse(c[0].1.as_deref().unwrap());
            assert_eq!(w, vec!["add-generic-password", "-U", "-s", "svc-x", "-a", "ferrocast", "-w", v], "{v:?}");
            assert_eq!(c[0].1.as_deref().unwrap().matches('\n').count(), 1, "single line script");
        }
    }

    #[test]
    fn empty_value_deletes() {
        reset(Some((true, vec![])));
        assert!(secret_set_with(fake, "svc-x", ""));
        let c = calls();
        assert_eq!(c[0].0, vec!["-i".to_string()]);
        assert_eq!(parse(c[0].1.as_deref().unwrap()), vec!["delete-generic-password", "-s", "svc-x"]);
    }

    #[test]
    fn unrepresentable_value_is_refused_without_spawning() {
        for v in ["a\nb", "a\r\nb", "nul\0x", "\n"] {
            reset(Some((true, vec![])));
            assert!(!secret_set_with(fake, "svc-x", v), "{v:?}");
            assert!(calls().is_empty(), "nothing may be spawned for {v:?}");
        }
    }

    #[test]
    fn too_long_a_script_is_refused_not_truncated() {
        // `security -i` stores a truncated value (and reports failure) once a line passes ~4,050 bytes
        let long = "k".repeat(4000);
        reset(Some((true, vec![])));
        assert!(!secret_set_with(fake, "svc-x", &long));
        assert!(calls().is_empty(), "nothing may be spawned for an oversized value");
        let fits = "k".repeat(3000);
        reset(Some((true, vec![])));
        assert!(secret_set_with(fake, "svc-x", &fits));
        assert_eq!(calls().len(), 1);
    }

    #[test]
    fn failing_security_reports_false() {
        reset(Some((false, vec![])));
        assert!(!secret_set_with(fake, "svc-x", "k"));
        reset(None);
        assert!(!secret_set_with(fake, "svc-x", "k"));
    }

    #[test]
    fn get_reads_stdout_and_never_sends_a_script() {
        reset(Some((true, b"sk-abc\n".to_vec())));
        assert_eq!(secret_get_with(fake, "svc-x").as_deref(), Some("sk-abc"));
        let c = calls();
        assert_eq!(c[0].0, vec!["find-generic-password", "-s", "svc-x", "-w"]);
        assert!(c[0].1.is_none());
        reset(Some((true, b"  sp \n".to_vec())));
        assert_eq!(secret_get_with(fake, "svc-x").as_deref(), Some("  sp "));
        reset(Some((false, b"x".to_vec())));
        assert_eq!(secret_get_with(fake, "svc-x"), None);
        reset(Some((true, b"\n".to_vec())));
        assert_eq!(secret_get_with(fake, "svc-x"), None);
    }

    #[test]
    fn exists_never_asks_for_the_secret() {
        reset(Some((true, b"attributes".to_vec())));
        assert!(secret_exists_with(fake, "svc-x"));
        let c = calls();
        assert_eq!(c[0].0, vec!["find-generic-password", "-s", "svc-x"], "no -w: the value is not read");
        reset(Some((false, vec![])));
        assert!(!secret_exists_with(fake, "svc-x"));
        reset(None);
        assert!(!secret_exists_with(fake, "svc-x"));
    }

    #[test]
    fn get_decodes_hex_for_non_ascii_values_only() {
        // `security -w` prints "ñ→" as hex
        reset(Some((true, b"c3b1e28692\n".to_vec())));
        assert_eq!(secret_get_with(fake, "s").as_deref(), Some("ñ→"));
        // a hex-looking ASCII key stays as is (decodes to invalid UTF-8 / printable ASCII)
        reset(Some((true, b"deadbeef\n".to_vec())));
        assert_eq!(secret_get_with(fake, "s").as_deref(), Some("deadbeef"));
        reset(Some((true, b"41424344\n".to_vec())));
        assert_eq!(secret_get_with(fake, "s").as_deref(), Some("41424344"));
    }
    // ---- GitHub Keychain and token resolution

    thread_local! {
        static GH_KC: RefCell<Option<String>> = const { RefCell::new(None) };
        static GH_KC_CALLS: RefCell<Vec<(Vec<String>, Option<String>)>> = const { RefCell::new(Vec::new()) };
        static GH_KC_DOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        static GH_CLI_REPLY: RefCell<Option<(bool, Vec<u8>)>> = const { RefCell::new(None) };
        static GH_CLI_CALLS: RefCell<Vec<Vec<String>>> = const { RefCell::new(Vec::new()) };
    }

    fn gh_security_fake(args: &[&str], stdin: Option<&str>) -> Option<Run> {
        GH_KC_CALLS.with(|c| {
            c.borrow_mut().push((args.iter().map(|s| s.to_string()).collect(), stdin.map(str::to_string)));
        });
        if GH_KC_DOWN.with(|d| d.get()) {
            return None;
        }
        match args {
            ["find-generic-password", "-s", "ferrocast-github"] => {
                let present = GH_KC.with(|k| k.borrow().is_some());
                Some(Run { ok: present, stdout: b"attributes".to_vec() })
            }
            ["find-generic-password", "-s", "ferrocast-github", "-w"] => {
                let value = GH_KC.with(|k| k.borrow().clone());
                Some(match value {
                    Some(v) => Run { ok: true, stdout: format!("{v}\n").into_bytes() },
                    None => Run { ok: false, stdout: vec![] },
                })
            }
            ["-i"] => {
                let words = parse(stdin.unwrap_or(""));
                match words.first().map(String::as_str) {
                    Some("add-generic-password") => {
                        let ok =
                            words.windows(2).any(|w| w == ["-s", GITHUB_SERVICE]) && words.windows(2).any(|w| w == ["-a", "ferrocast"]);
                        let value = words.iter().position(|w| w == "-w").and_then(|i| words.get(i + 1)).cloned();
                        match (ok, value) {
                            (true, Some(v)) => {
                                GH_KC.with(|k| *k.borrow_mut() = Some(v));
                                Some(Run { ok: true, stdout: vec![] })
                            }
                            _ => Some(Run { ok: false, stdout: vec![] }),
                        }
                    }
                    Some("delete-generic-password") => {
                        let had = GH_KC.with(|k| k.borrow_mut().take().is_some());
                        Some(Run { ok: had, stdout: vec![] })
                    }
                    _ => Some(Run { ok: false, stdout: vec![] }),
                }
            }
            _ => Some(Run { ok: false, stdout: vec![] }),
        }
    }

    fn gh_cli_fake(args: &[&str]) -> Option<CmdOutput> {
        GH_CLI_CALLS.with(|c| c.borrow_mut().push(args.iter().map(|s| s.to_string()).collect()));
        GH_CLI_REPLY.with(|r| r.borrow().clone()).map(|(ok, stdout)| CmdOutput { ok, stdout })
    }

    fn reset_gh_fakes(stored: Option<&str>, cli: Option<(bool, &str)>, down: bool) {
        GH_KC.with(|k| *k.borrow_mut() = stored.map(str::to_string));
        GH_KC_CALLS.with(|c| c.borrow_mut().clear());
        GH_KC_DOWN.with(|d| d.set(down));
        GH_CLI_REPLY.with(|r| *r.borrow_mut() = cli.map(|(ok, s)| (ok, s.as_bytes().to_vec())));
        GH_CLI_CALLS.with(|c| c.borrow_mut().clear());
    }

    #[test]
    fn github_keychain_service_and_account_are_stable() {
        assert_eq!(GITHUB_SERVICE, "ferrocast-github");
        reset_gh_fakes(None, None, false);
        assert!(github_save_token_with(gh_security_fake, "  ghp_secret  "));
        let calls = GH_KC_CALLS.with(|c| c.borrow().clone());
        assert_eq!(calls.len(), 1);
        let script = calls[0].1.as_deref().unwrap();
        let words = parse(script);
        assert_eq!(words, vec!["add-generic-password", "-U", "-s", "ferrocast-github", "-a", "ferrocast", "-w", "ghp_secret"]);
        assert!(calls[0].0.iter().all(|a| !a.contains("ghp_secret")), "secret never in argv");
        assert_eq!(GH_KC.with(|k| k.borrow().clone()).as_deref(), Some("ghp_secret"));
    }

    #[test]
    fn github_save_trims_and_rejects_empty_without_spawning() {
        reset_gh_fakes(Some("ghp_old"), None, false);
        for raw in ["", "   ", "\t\n "] {
            assert!(!github_save_token_with(gh_security_fake, raw), "{raw:?}");
            assert!(GH_KC_CALLS.with(|c| c.borrow().is_empty()), "nothing spawned for empty token");
        }
        assert_eq!(github_stored_token_with(gh_security_fake).as_deref(), Some("ghp_old"));
    }

    #[test]
    fn github_clear_deletes_stored_token_and_treats_missing_as_clear() {
        reset_gh_fakes(Some("ghp_secret"), None, false);
        assert_eq!(github_stored_token_with(gh_security_fake).as_deref(), Some("ghp_secret"));
        assert!(github_clear_token_with(gh_security_fake));
        assert_eq!(GH_KC.with(|k| k.borrow().clone()), None);
        GH_KC_CALLS.with(|c| c.borrow_mut().clear());
        assert!(github_clear_token_with(gh_security_fake), "clearing an absent token is not an error");
        assert!(GH_KC_CALLS.with(|c| c.borrow().iter().all(|(args, _)| args != &vec!["-i".to_string()])));
        GH_KC_DOWN.with(|d| d.set(true));
        assert!(!github_clear_token_with(gh_security_fake), "security failure is reported");
    }

    #[test]
    fn github_stored_token_treats_empty_or_whitespace_as_none() {
        reset_gh_fakes(Some("   \n "), None, false);
        assert_eq!(github_stored_token_with(gh_security_fake), None);
        reset_gh_fakes(Some("  ghp_trim  "), None, false);
        assert_eq!(github_stored_token_with(gh_security_fake).as_deref(), Some("ghp_trim"));
        reset_gh_fakes(None, None, true);
        assert_eq!(github_stored_token_with(gh_security_fake), None);
    }

    #[test]
    fn github_token_prefers_stored_over_cli_and_trims() {
        reset_gh_fakes(Some("  ghp_stored  "), Some((true, "ghp_cli\n")), false);
        let (token, source) = github_token_resolved_with(gh_security_fake, gh_cli_fake);
        assert_eq!(token.as_deref(), Some("ghp_stored"));
        assert_eq!(source, GitHubTokenSource::Keychain);
        assert!(GH_CLI_CALLS.with(|c| c.borrow().is_empty()), "gh is not called when Keychain has a token");
    }

    #[test]
    fn github_token_falls_back_to_cli_and_handles_empty_or_failed_commands() {
        reset_gh_fakes(None, Some((true, "  ghp_cli  \n")), false);
        let (token, source) = github_token_resolved_with(gh_security_fake, gh_cli_fake);
        assert_eq!(token.as_deref(), Some("ghp_cli"));
        assert_eq!(source, GitHubTokenSource::Cli);
        let calls = GH_CLI_CALLS.with(|c| c.borrow().clone());
        assert_eq!(calls, vec![vec!["gh".to_string(), "auth".to_string(), "token".to_string()]]);

        for cli in [None, Some((false, "ghp_bad")), Some((true, "")), Some((true, "  \n"))] {
            reset_gh_fakes(None, cli, false);
            let (token, source) = github_token_resolved_with(gh_security_fake, gh_cli_fake);
            assert_eq!(token, None, "cli {cli:?}");
            assert_eq!(source, GitHubTokenSource::None, "cli {cli:?}");
        }
        reset_gh_fakes(Some("   "), Some((true, "ghp_cli\n")), false);
        let (token, source) = github_token_resolved_with(gh_security_fake, gh_cli_fake);
        assert_eq!(token.as_deref(), Some("ghp_cli"), "whitespace stored token falls back to gh");
        assert_eq!(source, GitHubTokenSource::Cli);
        // a failed Keychain still falls back to gh
        reset_gh_fakes(None, Some((true, "ghp_fallback\n")), true);
        let (token, source) = github_token_resolved_with(gh_security_fake, gh_cli_fake);
        assert_eq!(token.as_deref(), Some("ghp_fallback"));
        assert_eq!(source, GitHubTokenSource::Cli);
    }

    #[test]
    fn github_cli_token_rejects_multiline_output() {
        reset_gh_fakes(None, Some((true, "ghp_one\nghp_two\n")), false);
        assert_eq!(github_cli_token_with(gh_cli_fake), None);
    }

    #[test]
    fn github_cli_finds_gh_in_path_then_extra_dirs() {
        let root = std::env::temp_dir().join(format!("fc-gh-lookup-{}", uuid::Uuid::new_v4()));
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        let usr_bin = root.join("usr-bin");
        let bin = root.join("bin");
        let brew = root.join("homebrew-bin");
        let local = root.join("local-bin");
        let port = root.join("macports-bin");
        for d in [&usr_bin, &bin, &brew, &local, &port] {
            std::fs::create_dir_all(d).unwrap();
        }
        let gui_path = format!("{}:{}", usr_bin.display(), bin.display());
        let gui_path = std::ffi::OsStr::new(&gui_path);
        let extras = vec![brew.clone(), local.clone(), port.clone()];
        let is_file = |p: &std::path::Path| p.is_file();

        assert_eq!(GH_EXTRA_DIRS, ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"]);

        // Not installed anywhere: no path is guessed.
        assert_eq!(find_gh_with(Some(gui_path), &extras, is_file), None);

        // Found only in an extra directory (Homebrew) despite the minimal GUI PATH.
        let brew_gh = brew.join("gh");
        std::fs::write(&brew_gh, b"#!/bin/sh\nexit 0\n").unwrap();
        assert_eq!(find_gh_with(Some(gui_path), &extras, is_file), Some(brew_gh.clone()));

        // A PATH entry wins over an extra directory.
        let path_gh = bin.join("gh");
        std::fs::write(&path_gh, b"#!/bin/sh\nexit 0\n").unwrap();
        assert_eq!(find_gh_with(Some(gui_path), &extras, is_file), Some(path_gh.clone()));

        // Candidate order follows PATH, then the extra directories, with duplicates removed.
        let dup_path = format!("{}:{}:{}", bin.display(), bin.display(), brew.display());
        assert_eq!(
            gh_candidates(Some(std::ffi::OsStr::new(&dup_path)), &[brew.clone(), bin.clone(), local.clone()]),
            vec![path_gh, brew_gh, local.join("gh")]
        );
    }

    #[test]
    fn github_test_seams_resolve_save_and_clear_without_touching_keychain() {
        reset_test_github();
        assert_eq!(github_token(), None);
        assert!(github_save_token("  ghp_one  "));
        assert_eq!(test_github_token().as_deref(), Some("ghp_one"));
        assert_eq!(github_token().as_deref(), Some("ghp_one"));
        assert_eq!(github_token_resolved(), (Some("ghp_one".to_string()), GitHubTokenSource::Keychain));
        set_test_github_cli_token(Some("ghp_cli"));
        assert_eq!(test_github_cli_token().as_deref(), Some("ghp_cli"));
        assert_eq!(github_token_resolved().0.as_deref(), Some("ghp_one"), "stored wins over CLI");
        assert!(github_clear_token());
        assert_eq!(test_github_token(), None);
        assert_eq!(github_token_resolved(), (Some("ghp_cli".to_string()), GitHubTokenSource::Cli));
        set_test_github_save_ok(false);
        assert!(!github_save_token("ghp_two"));
        set_test_github_clear_ok(false);
        assert!(!github_clear_token());
        reset_test_github();
        assert_eq!(github_token(), None);
    }
}
