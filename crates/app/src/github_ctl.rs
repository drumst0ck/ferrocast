//! GitHub authentication and async data controller for the native GitHub widgets.

use crate::secrets::GitHubTokenSource;
use ferrocast_core::github::{GitHubError, NotificationThread, Repository, SearchPage, Viewer};
use ferrocast_core::i18n::trf;
use std::time::{Duration, Instant};

/// How long fetched GitHub data is considered fresh before a tick refreshes it.
pub const GITHUB_TTL: Duration = Duration::from_secs(5 * 60);
/// How long to wait before retrying a source whose last request failed.
pub const GITHUB_ERROR_RETRY: Duration = Duration::from_secs(60);

/// One of the four GitHub data sources consumed by the GitHub widgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GitHubSourceKind {
    Viewer,
    PullRequests,
    Notifications,
    Repositories,
}

impl GitHubSourceKind {
    pub const ALL: [Self; 4] = [Self::Viewer, Self::PullRequests, Self::Notifications, Self::Repositories];

    #[allow(dead_code)]
    pub fn key(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::PullRequests => "pull_requests",
            Self::Notifications => "notifications",
            Self::Repositories => "repositories",
        }
    }
}

/// Per-source async state: request generation, loading flag, last error, cached data and last attempt.
#[derive(Clone, Debug)]
pub struct GitHubSourceState<T> {
    pub data: Option<T>,
    pub error: Option<GitHubError>,
    pub loading: bool,
    pub request: u64,
    pub last_attempt: Option<Instant>,
    /// Whether this source has been requested at least once; ticks refresh active sources only.
    pub active: bool,
    pub token_source: GitHubTokenSource,
}

impl<T> Default for GitHubSourceState<T> {
    fn default() -> Self {
        Self {
            data: None,
            error: None,
            loading: false,
            request: 0,
            last_attempt: None,
            active: false,
            token_source: GitHubTokenSource::None,
        }
    }
}

pub type GitHubViewerState = GitHubSourceState<Viewer>;
pub type GitHubPullRequestsState = GitHubSourceState<SearchPage>;
pub type GitHubNotificationsState = GitHubSourceState<Vec<NotificationThread>>;
pub type GitHubRepositoriesState = GitHubSourceState<Vec<Repository>>;

/// Runtime controller for the native GitHub widgets.
#[derive(Clone, Debug, Default)]
pub struct GitHubRuntime {
    pub viewer: GitHubViewerState,
    pub pull_requests: GitHubPullRequestsState,
    pub notifications: GitHubNotificationsState,
    pub repositories: GitHubRepositoriesState,
    pub token_source: GitHubTokenSource,
}

impl GitHubRuntime {
    pub fn ensure(&mut self, kind: GitHubSourceKind, now: Instant) -> Option<u64> {
        match kind {
            GitHubSourceKind::Viewer => start_source(&mut self.viewer, now, false),
            GitHubSourceKind::PullRequests => start_source(&mut self.pull_requests, now, false),
            GitHubSourceKind::Notifications => start_source(&mut self.notifications, now, false),
            GitHubSourceKind::Repositories => start_source(&mut self.repositories, now, false),
        }
    }

    pub fn refresh(&mut self, kind: GitHubSourceKind, now: Instant) -> Option<u64> {
        match kind {
            GitHubSourceKind::Viewer => start_source(&mut self.viewer, now, true),
            GitHubSourceKind::PullRequests => start_source(&mut self.pull_requests, now, true),
            GitHubSourceKind::Notifications => start_source(&mut self.notifications, now, true),
            GitHubSourceKind::Repositories => start_source(&mut self.repositories, now, true),
        }
    }

    #[allow(dead_code)]
    pub fn retry(&mut self, kind: GitHubSourceKind, now: Instant) -> Option<u64> {
        self.refresh(kind, now)
    }

    #[allow(dead_code)]
    pub fn ensure_viewer(&mut self, now: Instant) -> Option<u64> {
        self.ensure(GitHubSourceKind::Viewer, now)
    }

    #[allow(dead_code)]
    pub fn ensure_pull_requests(&mut self, now: Instant) -> Option<u64> {
        self.ensure(GitHubSourceKind::PullRequests, now)
    }

    #[allow(dead_code)]
    pub fn ensure_notifications(&mut self, now: Instant) -> Option<u64> {
        self.ensure(GitHubSourceKind::Notifications, now)
    }

    #[allow(dead_code)]
    pub fn ensure_repositories(&mut self, now: Instant) -> Option<u64> {
        self.ensure(GitHubSourceKind::Repositories, now)
    }

    pub fn tick(&mut self, now: Instant) -> Vec<(GitHubSourceKind, u64)> {
        let mut due = Vec::new();
        for kind in GitHubSourceKind::ALL {
            if self.is_active(kind) {
                if let Some(request) = self.ensure(kind, now) {
                    due.push((kind, request));
                }
            }
        }
        due
    }

    pub fn handle_viewer(&mut self, request: u64, token_source: GitHubTokenSource, result: Result<Viewer, GitHubError>) -> bool {
        let accepted = finish_source(&mut self.viewer, request, token_source, result);
        if accepted {
            self.token_source = token_source;
        }
        accepted
    }

    pub fn handle_pull_requests(&mut self, request: u64, token_source: GitHubTokenSource, result: Result<SearchPage, GitHubError>) -> bool {
        let accepted = finish_source(&mut self.pull_requests, request, token_source, result);
        if accepted {
            self.token_source = token_source;
        }
        accepted
    }

    pub fn handle_notifications(
        &mut self,
        request: u64,
        token_source: GitHubTokenSource,
        result: Result<Vec<NotificationThread>, GitHubError>,
    ) -> bool {
        let accepted = finish_source(&mut self.notifications, request, token_source, result);
        if accepted {
            self.token_source = token_source;
        }
        accepted
    }

    pub fn handle_repositories(
        &mut self,
        request: u64,
        token_source: GitHubTokenSource,
        result: Result<Vec<Repository>, GitHubError>,
    ) -> bool {
        let accepted = finish_source(&mut self.repositories, request, token_source, result);
        if accepted {
            self.token_source = token_source;
        }
        accepted
    }

    pub fn reset_on_token_change(&mut self) {
        reset_source(&mut self.viewer);
        reset_source(&mut self.pull_requests);
        reset_source(&mut self.notifications);
        reset_source(&mut self.repositories);
        self.token_source = GitHubTokenSource::None;
    }

    pub fn is_active(&self, kind: GitHubSourceKind) -> bool {
        match kind {
            GitHubSourceKind::Viewer => self.viewer.active,
            GitHubSourceKind::PullRequests => self.pull_requests.active,
            GitHubSourceKind::Notifications => self.notifications.active,
            GitHubSourceKind::Repositories => self.repositories.active,
        }
    }
}

fn is_due<T>(state: &GitHubSourceState<T>, now: Instant, force: bool) -> bool {
    if state.loading {
        return false;
    }
    if force {
        return true;
    }
    match (state.last_attempt, state.error.is_some()) {
        (None, _) => true,
        (Some(last), true) => now.saturating_duration_since(last) >= GITHUB_ERROR_RETRY,
        (Some(last), false) => now.saturating_duration_since(last) >= GITHUB_TTL,
    }
}

fn start_source<T>(state: &mut GitHubSourceState<T>, now: Instant, force: bool) -> Option<u64> {
    state.active = true;
    if !is_due(state, now, force) {
        return None;
    }
    state.request = state.request.wrapping_add(1);
    state.loading = true;
    state.error = None;
    state.last_attempt = Some(now);
    Some(state.request)
}

fn finish_source<T>(
    state: &mut GitHubSourceState<T>,
    request: u64,
    token_source: GitHubTokenSource,
    result: Result<T, GitHubError>,
) -> bool {
    if request != state.request || !state.loading {
        return false;
    }
    state.loading = false;
    state.token_source = token_source;
    match result {
        Ok(data) => {
            state.data = Some(data);
            state.error = None;
        }
        Err(error) => state.error = Some(error),
    }
    true
}

fn reset_source<T>(state: &mut GitHubSourceState<T>) {
    state.request = state.request.wrapping_add(1);
    state.loading = false;
    state.error = None;
    state.data = None;
    state.last_attempt = None;
    state.token_source = GitHubTokenSource::None;
}

/// Localized, actionable text for a GitHub error (suitable for cards and Settings feedback).
pub fn error_message(error: &GitHubError) -> String {
    match error {
        GitHubError::Unauthorized => {
            trf("Not signed in to GitHub or the token is invalid. Save a token in Settings → Integrations or run gh auth login.", &[])
        }
        GitHubError::Forbidden { message } => {
            let lower = message.to_lowercase();
            if lower.contains("rate limit") || lower.contains("secondary rate") {
                trf("GitHub rate limit reached. Try again in an hour.", &[])
            } else {
                trf("GitHub rejected the request. Check that your token has the repo and notifications scopes.", &[])
            }
        }
        GitHubError::NotFound => trf("GitHub resource not found.", &[]),
        GitHubError::Server { status, .. } => {
            trf("GitHub server error (HTTP {status}). Try again later.", &[("status", &status.to_string())])
        }
        GitHubError::Http { status, .. } => trf("GitHub request failed (HTTP {status}).", &[("status", &status.to_string())]),
        GitHubError::MalformedJson => trf("GitHub returned a malformed response.", &[]),
        GitHubError::ResponseTooLarge => trf("GitHub response was too large.", &[]),
        GitHubError::Transport(_) => trf("No connection to GitHub. Check your network and try again.", &[]),
        GitHubError::InvalidBaseUrl => trf("GitHub API base URL must use HTTPS.", &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrocast_core::github::{NotificationThread, PullRequestItem, Repository, SearchPage, Viewer};
    use ferrocast_core::i18n::{with_language, Lang};

    fn base() -> Instant {
        Instant::now()
    }

    fn at(base: Instant, secs: u64) -> Instant {
        base + Duration::from_secs(secs)
    }

    fn viewer(login: &str) -> Viewer {
        Viewer { login: login.to_string(), name: None, html_url: format!("https://github.com/{login}") }
    }

    fn page(title: &str) -> SearchPage {
        SearchPage {
            total_count: 1,
            incomplete_results: false,
            items: vec![PullRequestItem {
                number: 1,
                title: title.to_string(),
                repo: "owner/repo".to_string(),
                html_url: "https://github.com/owner/repo/pull/1".to_string(),
                author: "me".to_string(),
                updated_at: "2026-01-01T00:00:00Z".to_string(),
                draft: false,
                state: "open".to_string(),
            }],
        }
    }

    fn thread(id: &str) -> NotificationThread {
        NotificationThread {
            id: id.to_string(),
            repo: "owner/repo".to_string(),
            title: "Mention".to_string(),
            kind: "Issue".to_string(),
            reason: "mention".to_string(),
            unread: true,
            updated_at: "2026-01-01T00:00:00Z".to_string(),
            html_url: "https://github.com/owner/repo/issues/1".to_string(),
        }
    }

    fn repo(name: &str) -> Repository {
        Repository {
            full_name: name.to_string(),
            html_url: format!("https://github.com/{name}"),
            description: None,
            private: false,
            stargazers_count: 0,
            language: Some("Rust".to_string()),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
            open_issues_count: 0,
        }
    }

    #[test]
    fn github_viewer_loads_once_dedupes_and_ignores_stale_answers() {
        let mut rt = GitHubRuntime::default();
        let t0 = base();
        let req = rt.ensure_viewer(t0).expect("first ensure spawns a request");
        assert_eq!(req, 1);
        assert!(rt.viewer.loading);
        assert!(rt.viewer.active);
        assert_eq!(rt.ensure_viewer(t0), None, "no duplicate while in flight");
        assert!(!rt.handle_viewer(0, GitHubTokenSource::Keychain, Ok(viewer("stale"))), "old request ignored");
        assert!(rt.viewer.loading, "still waiting for the accepted request");
        assert!(rt.handle_viewer(req, GitHubTokenSource::Keychain, Ok(viewer("alice"))));
        assert!(!rt.viewer.loading);
        assert_eq!(rt.viewer.data.as_ref().map(|v| v.login.as_str()), Some("alice"));
        assert_eq!(rt.token_source, GitHubTokenSource::Keychain);
        assert_eq!(rt.ensure_viewer(at(t0, 60)), None, "fresh data inside TTL");
        assert_eq!(rt.ensure_viewer(at(t0, GITHUB_TTL.as_secs())), Some(2), "TTL refresh");
    }

    #[test]
    fn github_viewer_keeps_cached_data_on_error_and_retries_after_backoff() {
        let mut rt = GitHubRuntime::default();
        let t0 = base();
        let r1 = rt.ensure_viewer(t0).unwrap();
        assert!(rt.handle_viewer(r1, GitHubTokenSource::Keychain, Ok(viewer("alice"))));
        assert_eq!(rt.ensure_viewer(at(t0, GITHUB_TTL.as_secs())), Some(2));
        assert!(rt.handle_viewer(2, GitHubTokenSource::Keychain, Err(GitHubError::Unauthorized)));
        assert_eq!(rt.viewer.data.as_ref().map(|v| v.login.as_str()), Some("alice"), "cached data kept on error");
        assert_eq!(rt.viewer.error, Some(GitHubError::Unauthorized));
        assert!(!rt.viewer.loading);
        assert_eq!(rt.ensure_viewer(at(t0, GITHUB_TTL.as_secs() + 1)), None, "error backoff");
        assert_eq!(rt.ensure_viewer(at(t0, GITHUB_TTL.as_secs() + GITHUB_ERROR_RETRY.as_secs())), Some(3));
        assert!(rt.viewer.error.is_none(), "a retry clears the previous error while loading");
        assert!(rt.viewer.loading);
    }

    #[test]
    fn github_pull_requests_notifications_and_repositories_each_load_and_keep_stale_out() {
        let mut rt = GitHubRuntime::default();
        let t0 = base();
        let r = rt.ensure_pull_requests(t0).expect("pull requests request");
        assert!(!rt.handle_pull_requests(r.wrapping_sub(1), GitHubTokenSource::Keychain, Ok(page("stale"))));
        assert!(rt.handle_pull_requests(r, GitHubTokenSource::Keychain, Ok(page("Fix login"))));
        assert_eq!(rt.pull_requests.data.as_ref().unwrap().items[0].title, "Fix login");
        assert!(!rt.pull_requests.loading);

        let r = rt.ensure_notifications(t0).expect("notifications request");
        assert!(rt.handle_notifications(r, GitHubTokenSource::Keychain, Err(GitHubError::Forbidden { message: "missing scope".into() })));
        assert_eq!(rt.notifications.error, Some(GitHubError::Forbidden { message: "missing scope".into() }));
        assert!(rt.notifications.data.is_none());
        assert!(!rt.notifications.loading);

        let r = rt.ensure_repositories(t0).expect("repositories request");
        assert!(rt.handle_repositories(r, GitHubTokenSource::Cli, Ok(vec![repo("owner/repo")])));
        assert_eq!(rt.repositories.data.as_ref().unwrap()[0].full_name, "owner/repo");
        assert_eq!(rt.repositories.token_source, GitHubTokenSource::Cli);
        assert_eq!(rt.token_source, GitHubTokenSource::Cli, "last resolved token source is exposed");
    }

    #[test]
    fn github_notifications_and_repositories_round_trip_success_data() {
        let mut rt = GitHubRuntime::default();
        let t0 = base();
        let r = rt.ensure_notifications(t0).unwrap();
        assert!(rt.handle_notifications(r, GitHubTokenSource::Keychain, Ok(vec![thread("n1")])));
        assert_eq!(rt.notifications.data.as_ref().unwrap()[0].id, "n1");
        let r = rt.ensure_repositories(t0).unwrap();
        assert!(rt.handle_repositories(r, GitHubTokenSource::Keychain, Ok(vec![repo("a/b")])));
        assert_eq!(rt.repositories.data.as_ref().unwrap()[0].full_name, "a/b");
    }

    #[test]
    fn github_reset_on_token_change_invalidates_inflight_and_caches() {
        let mut rt = GitHubRuntime::default();
        let t0 = base();
        let r1 = rt.ensure_viewer(t0).unwrap();
        assert!(rt.handle_viewer(r1, GitHubTokenSource::Keychain, Ok(viewer("old"))));
        let r2 = rt.ensure_pull_requests(t0).unwrap();
        assert!(rt.pull_requests.loading);
        rt.reset_on_token_change();
        assert!(rt.viewer.data.is_none());
        assert!(rt.viewer.error.is_none());
        assert!(!rt.viewer.loading);
        assert!(rt.viewer.last_attempt.is_none());
        assert!(!rt.pull_requests.loading);
        assert_eq!(rt.token_source, GitHubTokenSource::None);
        assert!(!rt.handle_pull_requests(r2, GitHubTokenSource::Keychain, Ok(page("stale"))), "old answer ignored");
        assert_eq!(rt.ensure_viewer(t0), Some(r1 + 2), "active source can refetch immediately after reset");
    }

    #[test]
    fn github_tick_only_refreshes_active_sources_when_due() {
        let mut rt = GitHubRuntime::default();
        let t0 = base();
        assert!(rt.tick(t0).is_empty(), "nothing requested yet");
        let r = rt.ensure_viewer(t0).unwrap();
        assert!(rt.handle_viewer(r, GitHubTokenSource::Keychain, Ok(viewer("alice"))));
        assert!(rt.tick(at(t0, 30)).is_empty(), "not due yet");
        assert_eq!(rt.tick(at(t0, GITHUB_TTL.as_secs())), vec![(GitHubSourceKind::Viewer, 2)]);
        assert!(rt.tick(at(t0, GITHUB_TTL.as_secs())).is_empty(), "now in flight");
    }

    #[test]
    fn github_error_messages_are_actionable_and_localized() {
        let forbidden = GitHubError::Forbidden { message: "Resource not accessible by personal access token".into() };
        let msg = error_message(&forbidden);
        assert!(msg.contains("repo") && msg.contains("notifications"), "{msg}");
        assert!(msg.to_lowercase().contains("scope") || msg.to_lowercase().contains("permis"), "{msg}");
        let en = error_message(&GitHubError::Unauthorized);
        let es = with_language(Lang::Es, || error_message(&GitHubError::Unauthorized));
        assert_ne!(en, es, "error messages follow the interface language");
        assert!(es.contains("Ajustes → Integraciones"), "{es}");
        let de = with_language(Lang::De, || error_message(&GitHubError::Server { status: 503, message: "down".into() }));
        assert!(de.contains("503"), "{de}");
        assert_ne!(de, "GitHub server error (HTTP 503). Try again later.");
        for err in [
            GitHubError::NotFound,
            GitHubError::Http { status: 418, message: String::new() },
            GitHubError::MalformedJson,
            GitHubError::ResponseTooLarge,
            GitHubError::Transport("offline".into()),
            GitHubError::InvalidBaseUrl,
        ] {
            assert!(!error_message(&err).is_empty(), "{err:?}");
        }
    }
}
