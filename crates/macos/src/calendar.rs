//! Runs `ferrocast-calendar`, the Swift helper in the app bundle that reads EventKit for the
//! My Schedule and Next Event widgets (see `ferrocast_core::calendar` for the protocol).
//!
//! Blocking: status and event queries run a bounded child process, so call them off the UI thread.
//! Event queries may show the system permission prompt when access is not determined; status
//! queries never prompt.

use ferrocast_core::calendar::{self as proto, AccessStatus, CalendarError, CalendarEvents};
use std::path::{Path, PathBuf};

/// Name of the helper next to the app's executable.
pub const HELPER: &str = "ferrocast-calendar";

/// Longest a status or events query may take before the helper is killed. Allows the first
/// permission prompt to be answered without letting a hung helper block forever.
const TIMEOUT_SECS: u64 = 60;

/// The helper next to the running executable (`Contents/MacOS/ferrocast-calendar`).
pub fn helper_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join(HELPER))
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// Calendar access is available when the helper is present in the app bundle.
pub fn available() -> bool {
    helper_path().is_some_and(|path| is_executable(&path))
}

fn helper() -> Result<PathBuf, CalendarError> {
    helper_path().filter(|path| is_executable(path)).ok_or(CalendarError::Unavailable)
}

fn run_bounded(program: &Path, request: &str, secs: u64) -> Result<String, CalendarError> {
    crate::apple_translate::run_process(program, request, secs).map_err(CalendarError::Other)
}

fn run(program: &Path, request: &str) -> Result<String, CalendarError> {
    run_bounded(program, request, TIMEOUT_SECS)
}

/// Current EventKit authorization status without triggering a permission prompt.
pub fn status() -> Result<AccessStatus, CalendarError> {
    let out = run(&helper()?, &proto::status_request())?;
    proto::parse_status(&out)
}

/// Events for the next up-to-7 days. Requests calendar access only when EventKit reports
/// `notDetermined`.
pub fn events() -> Result<CalendarEvents, CalendarError> {
    let out = run(&helper()?, &proto::events_request())?;
    proto::parse_events(&out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    struct Scratch {
        dir: PathBuf,
    }

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("fc-calendar-{}-{:?}-{name}", std::process::id(), std::thread::current().id()));
            std::fs::create_dir_all(&dir).unwrap();
            Scratch { dir }
        }

        fn script(&self, body: &str) -> PathBuf {
            use std::os::unix::fs::PermissionsExt;
            let path = self.dir.join("helper.sh");
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn helper_path_is_beside_the_executable() {
        let path = helper_path().expect("test executable has a parent");
        assert_eq!(path.file_name().and_then(|n| n.to_str()), Some(HELPER));
        assert_eq!(path.parent(), std::env::current_exe().unwrap().parent());
    }

    #[test]
    fn runs_a_bounded_process_and_parses_status_without_prompting() {
        let scratch = Scratch::new("status");
        let p = scratch.script("cat >/dev/null; echo '{\"status\":\"not_determined\"}'");
        let out = run_bounded(&p, &proto::status_request(), 5).unwrap();
        assert_eq!(proto::parse_status(&out), Ok(AccessStatus::NotDetermined));
    }

    #[test]
    fn a_hung_helper_is_killed_and_a_missing_one_is_an_error() {
        let scratch = Scratch::new("hung");
        let p = scratch.script("sleep 30");
        let started = Instant::now();
        let error = run_bounded(&p, &proto::status_request(), 1).unwrap_err();
        assert!(matches!(error, CalendarError::Other(ref message) if message.contains("timed out")), "{error:?}");
        assert!(started.elapsed() < Duration::from_secs(5));
        let missing = scratch.dir.join("missing-helper");
        assert!(matches!(run(&missing, &proto::status_request()), Err(CalendarError::Other(_))));
    }
}
