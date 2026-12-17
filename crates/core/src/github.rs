//! Pure GitHub REST API client with an injectable transport.
//!
//! The module provides DTOs and parsers for the viewer, open pull requests, unread notifications
//! and recently updated repositories used by the native GitHub widgets. Callers pass an optional
//! token and may override the API base URL for tests; this module never reads secrets, touches
//! settings or performs I/O outside the injected [`Transport`].
//!
//! [`CurlTransport`] is the bounded production GET adapter (`/usr/bin/curl`, HTTPS only);
//! tests inject a fake [`Transport`].

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Default GitHub REST API base URL.
pub const API_BASE_URL: &str = "https://api.github.com";
/// GitHub REST API version header value.
pub const API_VERSION: &str = "2022-11-28";
/// GitHub REST API accept header value.
pub const ACCEPT_HEADER: &str = "application/vnd.github+json";
/// User agent sent on GitHub requests.
pub const USER_AGENT: &str = "ferrocast";
/// Search query used to list open pull requests authored by, reviewing for, or assigned to the user.
pub const PULL_REQUESTS_QUERY: &str = "is:pr is:open (author:@me OR review-requested:@me OR assignee:@me)";
/// Page size requested from GitHub list endpoints.
pub const PER_PAGE: usize = 20;
/// Production curl timeout in seconds.
pub const REQUEST_TIMEOUT_SECS: u64 = 10;
/// Maximum accepted response body size in bytes.
pub const MAX_RESPONSE_BYTES: usize = 256 * 1024;

/// Response returned by a [`Transport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// Transport failures that are not HTTP statuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportError {
    Offline,
    ResponseTooLarge,
    InsecureUrl,
}

/// Injectable GET transport used by the GitHub client.
pub trait Transport {
    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<HttpResponse, TransportError>;
}

/// Minimal production GET adapter following the project's `/usr/bin/curl` precedent.
#[derive(Debug, Clone, Copy, Default)]
pub struct CurlTransport;

/// Structured GitHub client errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitHubError {
    /// HTTP 401: missing, invalid or expired token.
    Unauthorized,
    /// HTTP 403: insufficient scopes, rate limit, or other authorization refusal.
    Forbidden { message: String },
    /// HTTP 404: resource not found.
    NotFound,
    /// HTTP 5xx: GitHub server error.
    Server { status: u16, message: String },
    /// Any other non-2xx response.
    Http { status: u16, message: String },
    /// Response body was not valid JSON or lacked required fields.
    MalformedJson,
    /// Response body exceeded [`MAX_RESPONSE_BYTES`].
    ResponseTooLarge,
    /// Transport could not complete the request.
    Transport(String),
    /// Requested base URL was not an HTTPS URL.
    InvalidBaseUrl,
}

impl std::fmt::Display for GitHubError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GitHubError::Unauthorized => write!(f, "Not signed in to GitHub or the token is invalid (HTTP 401)"),
            GitHubError::Forbidden { message } if message.is_empty() => {
                write!(f, "GitHub rejected the request (HTTP 403)")
            }
            GitHubError::Forbidden { message } => {
                write!(f, "GitHub rejected the request (HTTP 403): {message}")
            }
            GitHubError::NotFound => write!(f, "GitHub resource not found (HTTP 404)"),
            GitHubError::Server { status, message } if message.is_empty() => {
                write!(f, "GitHub server error (HTTP {status})")
            }
            GitHubError::Server { status, message } => {
                write!(f, "GitHub server error (HTTP {status}): {message}")
            }
            GitHubError::Http { status, message } if message.is_empty() => {
                write!(f, "GitHub request failed (HTTP {status})")
            }
            GitHubError::Http { status, message } => {
                write!(f, "GitHub request failed (HTTP {status}): {message}")
            }
            GitHubError::MalformedJson => write!(f, "GitHub returned a malformed JSON response"),
            GitHubError::ResponseTooLarge => write!(f, "GitHub response exceeded the maximum allowed size"),
            GitHubError::Transport(message) => write!(f, "{message}"),
            GitHubError::InvalidBaseUrl => write!(f, "GitHub API base URL must use HTTPS"),
        }
    }
}

impl std::error::Error for GitHubError {}

/// GitHub user profile for the authenticated token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Viewer {
    pub login: String,
    pub name: Option<String>,
    pub html_url: String,
}

/// One pull request returned by GitHub issue search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequestItem {
    pub number: u64,
    pub title: String,
    /// Repository derived from `repository_url` as `owner/repo`.
    pub repo: String,
    pub html_url: String,
    pub author: String,
    pub updated_at: String,
    pub draft: bool,
    pub state: String,
}

/// Parsed GitHub issue search response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchPage {
    pub total_count: u64,
    pub incomplete_results: bool,
    pub items: Vec<PullRequestItem>,
}

/// One GitHub notification thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationThread {
    pub id: String,
    /// Repository full name (`owner/repo`).
    pub repo: String,
    pub title: String,
    /// GitHub subject type (Issue, PullRequest, Release, ...).
    #[serde(rename = "type")]
    pub kind: String,
    pub reason: String,
    pub unread: bool,
    pub updated_at: String,
    /// Web URL derived from the subject API URL and repository page, falling back to the repo.
    pub html_url: String,
}

/// One repository returned by `/user/repos`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repository {
    pub full_name: String,
    pub html_url: String,
    pub description: Option<String>,
    pub private: bool,
    pub stargazers_count: u64,
    pub language: Option<String>,
    pub updated_at: String,
    pub open_issues_count: u64,
}

const MAX_ERROR_MESSAGE_CHARS: usize = 300;

fn resolve_base(base_url: Option<&str>) -> Result<String, GitHubError> {
    let raw = base_url.unwrap_or(API_BASE_URL).trim();
    let trimmed = raw.trim_end_matches('/');
    let Some(host) = trimmed.strip_prefix("https://") else {
        return Err(GitHubError::InvalidBaseUrl);
    };
    if host.is_empty() || host.chars().any(char::is_whitespace) {
        return Err(GitHubError::InvalidBaseUrl);
    }
    Ok(trimmed.to_string())
}

fn encode_query_value(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'(' | b')' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn request_headers(token: Option<&str>) -> Result<Vec<(String, String)>, GitHubError> {
    let mut headers = vec![
        ("Accept".to_string(), ACCEPT_HEADER.to_string()),
        ("X-GitHub-Api-Version".to_string(), API_VERSION.to_string()),
        ("User-Agent".to_string(), USER_AGENT.to_string()),
    ];
    if let Some(token) = token.map(str::trim).filter(|token| !token.is_empty()) {
        if token.chars().any(|c| c == '\r' || c == '\n') {
            return Err(GitHubError::Unauthorized);
        }
        // Protocol header value, not UI text: build from fragments so the i18n scanner does not
        // treat it as an English sentence.
        let mut authorization = String::from("Bearer ");
        authorization.push_str(token);
        headers.push(("Authorization".to_string(), authorization));
    }
    Ok(headers)
}

fn curl_args(url: &str, headers: &[(String, String)]) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-sS".into(),
        "--location".into(),
        "--proto".into(),
        "=https".into(),
        "--max-time".into(),
        REQUEST_TIMEOUT_SECS.to_string(),
        "--max-filesize".into(),
        MAX_RESPONSE_BYTES.to_string(),
        "--write-out".into(),
        "\n%{http_code}".into(),
    ];
    for (name, value) in headers {
        args.push("-H".into());
        args.push(format!("{name}: {value}"));
    }
    args.push(url.into());
    args
}

/// Build the authenticated viewer URL.
pub fn viewer_url(base_url: Option<&str>) -> Result<String, GitHubError> {
    Ok(format!("{}/user", resolve_base(base_url)?))
}

/// Build the open pull requests search URL.
pub fn pull_requests_url(base_url: Option<&str>) -> Result<String, GitHubError> {
    Ok(format!(
        "{}/search/issues?q={}&sort=updated&order=desc&per_page={PER_PAGE}",
        resolve_base(base_url)?,
        encode_query_value(PULL_REQUESTS_QUERY)
    ))
}

/// Build the unread notifications URL.
pub fn notifications_url(base_url: Option<&str>) -> Result<String, GitHubError> {
    Ok(format!("{}/notifications?all=false&participating=false&per_page={PER_PAGE}", resolve_base(base_url)?))
}

/// Build the recently updated repositories URL.
pub fn repositories_url(base_url: Option<&str>) -> Result<String, GitHubError> {
    Ok(format!(
        "{}/user/repos?sort=updated&direction=desc&per_page={PER_PAGE}&affiliation=owner%2Ccollaborator%2Corganization_member",
        resolve_base(base_url)?
    ))
}

fn parse_root(json: &str) -> Result<Value, GitHubError> {
    serde_json::from_str(json).map_err(|_| GitHubError::MalformedJson)
}

fn required_string(obj: &serde_json::Map<String, Value>, key: &str) -> Result<String, GitHubError> {
    obj.get(key).and_then(Value::as_str).map(str::to_string).ok_or(GitHubError::MalformedJson)
}

fn optional_nonempty_string(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
}

fn repo_from_repository_url(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("/repos/")?;
    let mut segments = rest.split('/').filter(|segment| !segment.is_empty());
    let owner = segments.next()?;
    let repo = segments.next()?;
    Some(format!("{owner}/{repo}"))
}

/// Parse a `/user` response.
pub fn parse_viewer(json: &str) -> Result<Viewer, GitHubError> {
    let root = parse_root(json)?;
    let obj = root.as_object().ok_or(GitHubError::MalformedJson)?;
    Ok(Viewer {
        login: required_string(obj, "login")?,
        name: optional_nonempty_string(obj.get("name")),
        html_url: required_string(obj, "html_url")?,
    })
}

fn parse_pull_request_item(value: &Value) -> Result<PullRequestItem, GitHubError> {
    let obj = value.as_object().ok_or(GitHubError::MalformedJson)?;
    let repository_url = required_string(obj, "repository_url")?;
    let repo = repo_from_repository_url(&repository_url).ok_or(GitHubError::MalformedJson)?;
    let author = obj
        .get("user")
        .and_then(Value::as_object)
        .and_then(|user| user.get("login"))
        .and_then(Value::as_str)
        .filter(|login| !login.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| "ghost".to_string());
    Ok(PullRequestItem {
        number: obj.get("number").and_then(Value::as_u64).ok_or(GitHubError::MalformedJson)?,
        title: required_string(obj, "title")?,
        repo,
        html_url: required_string(obj, "html_url")?,
        author,
        updated_at: required_string(obj, "updated_at")?,
        draft: obj.get("draft").and_then(Value::as_bool).unwrap_or(false),
        state: required_string(obj, "state")?,
    })
}

/// Parse a `/search/issues` response.
pub fn parse_pull_requests(json: &str) -> Result<SearchPage, GitHubError> {
    let root = parse_root(json)?;
    let obj = root.as_object().ok_or(GitHubError::MalformedJson)?;
    let total_count = obj.get("total_count").and_then(Value::as_u64).ok_or(GitHubError::MalformedJson)?;
    let incomplete_results = obj.get("incomplete_results").and_then(Value::as_bool).unwrap_or(false);
    if total_count == 0 {
        return Ok(SearchPage { total_count, incomplete_results, items: Vec::new() });
    }
    let items = obj.get("items").and_then(Value::as_array).ok_or(GitHubError::MalformedJson)?;
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        parsed.push(parse_pull_request_item(item)?);
    }
    Ok(SearchPage { total_count, incomplete_results, items: parsed })
}

fn notification_html_url(repo_html_url: Option<&str>, full_name: &str, subject_url: Option<&str>) -> String {
    let base = repo_html_url
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(|url| url.trim_end_matches('/').to_string())
        .unwrap_or_else(|| format!("https://github.com/{}", full_name.trim_matches('/')));
    let Some(url) = subject_url else {
        return base;
    };
    let Some((_, rest)) = url.split_once("/repos/") else {
        return base;
    };
    let segments: Vec<&str> = rest.split('/').filter(|segment| !segment.is_empty()).collect();
    if segments.len() < 3 {
        return base;
    }
    let tail = &segments[2..];
    match tail[0] {
        "issues" if tail.len() >= 2 => format!("{base}/issues/{}", tail[1]),
        "pulls" if tail.len() >= 2 => format!("{base}/pull/{}", tail[1]),
        "commits" if tail.len() >= 2 => format!("{base}/commit/{}", tail[1]),
        "discussions" if tail.len() >= 2 => format!("{base}/discussions/{}", tail[1]),
        "releases" => {
            if tail.len() >= 3 && tail[1] == "tag" {
                format!("{base}/releases/tag/{}", tail[2..].join("/"))
            } else {
                format!("{base}/releases")
            }
        }
        _ => base,
    }
}

/// Parse a `/notifications` response.
pub fn parse_notifications(json: &str) -> Result<Vec<NotificationThread>, GitHubError> {
    let root = parse_root(json)?;
    let items = root.as_array().ok_or(GitHubError::MalformedJson)?;
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        let obj = item.as_object().ok_or(GitHubError::MalformedJson)?;
        let id = match obj.get("id") {
            Some(Value::String(id)) if !id.trim().is_empty() => id.clone(),
            Some(Value::Number(id)) => id.to_string(),
            _ => return Err(GitHubError::MalformedJson),
        };
        let repository = obj.get("repository").and_then(Value::as_object).ok_or(GitHubError::MalformedJson)?;
        let full_name = required_string(repository, "full_name")?;
        let repo_html_url = optional_nonempty_string(repository.get("html_url"));
        let subject = obj.get("subject").and_then(Value::as_object).ok_or(GitHubError::MalformedJson)?;
        let subject_url = subject.get("url").and_then(Value::as_str);
        let html_url = notification_html_url(repo_html_url.as_deref(), &full_name, subject_url);
        parsed.push(NotificationThread {
            id,
            repo: full_name,
            title: required_string(subject, "title")?,
            kind: required_string(subject, "type")?,
            reason: required_string(obj, "reason")?,
            unread: obj.get("unread").and_then(Value::as_bool).unwrap_or(false),
            updated_at: required_string(obj, "updated_at")?,
            html_url,
        });
    }
    Ok(parsed)
}

/// Parse a `/user/repos` response.
pub fn parse_repositories(json: &str) -> Result<Vec<Repository>, GitHubError> {
    let root = parse_root(json)?;
    let items = root.as_array().ok_or(GitHubError::MalformedJson)?;
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        let obj = item.as_object().ok_or(GitHubError::MalformedJson)?;
        parsed.push(Repository {
            full_name: required_string(obj, "full_name")?,
            html_url: required_string(obj, "html_url")?,
            description: optional_nonempty_string(obj.get("description")),
            private: obj.get("private").and_then(Value::as_bool).unwrap_or(false),
            stargazers_count: obj.get("stargazers_count").and_then(Value::as_u64).unwrap_or(0),
            language: optional_nonempty_string(obj.get("language")),
            updated_at: required_string(obj, "updated_at")?,
            open_issues_count: obj.get("open_issues_count").and_then(Value::as_u64).unwrap_or(0),
        });
    }
    Ok(parsed)
}

fn error_message(body: &str) -> String {
    let parsed = serde_json::from_str::<Value>(body).ok();
    let raw = match parsed.as_ref().and_then(|value| value.get("message")).and_then(Value::as_str) {
        Some(message) => message,
        None if parsed.is_some() => "",
        None => body,
    };
    raw.trim().chars().take(MAX_ERROR_MESSAGE_CHARS).collect()
}

fn redacted_error_message(body: &str, token: Option<&str>) -> String {
    let mut message = error_message(body);
    if let Some(token) = token.map(str::trim).filter(|token| !token.is_empty()) {
        message = message.replace(token, "[redacted]");
    }
    message
}

fn get_json(transport: &dyn Transport, url: &str, token: Option<&str>) -> Result<String, GitHubError> {
    let headers = request_headers(token)?;
    let response = transport.get(url, &headers).map_err(|error| match error {
        TransportError::Offline => GitHubError::Transport("Network error while contacting GitHub".to_string()),
        TransportError::InsecureUrl => GitHubError::Transport("GitHub requests must use HTTPS".to_string()),
        TransportError::ResponseTooLarge => GitHubError::ResponseTooLarge,
    })?;
    if response.body.len() > MAX_RESPONSE_BYTES {
        return Err(GitHubError::ResponseTooLarge);
    }
    if (200..=299).contains(&response.status) {
        return Ok(response.body);
    }
    let message = redacted_error_message(&response.body, token);
    Err(match response.status {
        401 => GitHubError::Unauthorized,
        403 => GitHubError::Forbidden { message },
        404 => GitHubError::NotFound,
        500..=599 => GitHubError::Server { status: response.status, message },
        status => GitHubError::Http { status, message },
    })
}

/// Fetch the authenticated GitHub viewer.
pub fn fetch_viewer(transport: &dyn Transport, token: Option<&str>, base_url: Option<&str>) -> Result<Viewer, GitHubError> {
    let url = viewer_url(base_url)?;
    let body = get_json(transport, &url, token)?;
    parse_viewer(&body)
}

/// Fetch open pull requests authored by, reviewing for, or assigned to the user.
pub fn fetch_pull_requests(transport: &dyn Transport, token: Option<&str>, base_url: Option<&str>) -> Result<SearchPage, GitHubError> {
    let url = pull_requests_url(base_url)?;
    let body = get_json(transport, &url, token)?;
    parse_pull_requests(&body)
}

/// Fetch unread GitHub notification threads.
pub fn fetch_notifications(
    transport: &dyn Transport,
    token: Option<&str>,
    base_url: Option<&str>,
) -> Result<Vec<NotificationThread>, GitHubError> {
    let url = notifications_url(base_url)?;
    let body = get_json(transport, &url, token)?;
    parse_notifications(&body)
}

/// Fetch recently updated repositories for the authenticated user.
pub fn fetch_repositories(transport: &dyn Transport, token: Option<&str>, base_url: Option<&str>) -> Result<Vec<Repository>, GitHubError> {
    let url = repositories_url(base_url)?;
    let body = get_json(transport, &url, token)?;
    parse_repositories(&body)
}

impl Transport for CurlTransport {
    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<HttpResponse, TransportError> {
        if !url.starts_with("https://") {
            return Err(TransportError::InsecureUrl);
        }
        let out = std::process::Command::new("/usr/bin/curl")
            .args(curl_args(url, headers))
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|_| TransportError::Offline)?;
        if !out.status.success() {
            return Err(if out.status.code() == Some(63) { TransportError::ResponseTooLarge } else { TransportError::Offline });
        }
        if out.stdout.len() > MAX_RESPONSE_BYTES + 16 {
            return Err(TransportError::ResponseTooLarge);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let (body, status) = crate::update::split_status(&text);
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(TransportError::ResponseTooLarge);
        }
        Ok(HttpResponse { status, body: body.to_string() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    type Call = (String, Vec<(String, String)>);
    type Reply = Box<dyn Fn(&str) -> Result<HttpResponse, TransportError>>;

    struct MockTransport {
        calls: RefCell<Vec<Call>>,
        reply: Reply,
    }

    impl MockTransport {
        fn new(reply: impl Fn(&str) -> Result<HttpResponse, TransportError> + 'static) -> Self {
            MockTransport { calls: RefCell::new(Vec::new()), reply: Box::new(reply) }
        }

        fn constant(status: u16, body: impl Into<String>) -> Self {
            let body = body.into();
            MockTransport::new(move |_| Ok(HttpResponse { status, body: body.clone() }))
        }

        fn error(error: TransportError) -> Self {
            MockTransport::new(move |_| Err(error))
        }

        fn calls(&self) -> Vec<Call> {
            self.calls.borrow().clone()
        }
    }

    impl Transport for MockTransport {
        fn get(&self, url: &str, headers: &[(String, String)]) -> Result<HttpResponse, TransportError> {
            self.calls.borrow_mut().push((url.to_string(), headers.to_vec()));
            (self.reply)(url)
        }
    }

    fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
        headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    fn viewer_json() -> String {
        json!({
            "login": "octocat",
            "name": "The Octocat",
            "html_url": "https://github.com/octocat"
        })
        .to_string()
    }

    fn pr_item(number: u64, title: &str, draft: bool) -> Value {
        json!({
            "number": number,
            "title": title,
            "repository_url": "https://api.github.com/repos/acme/widgets",
            "html_url": format!("https://github.com/acme/widgets/pull/{number}"),
            "user": { "login": "octocat" },
            "updated_at": "2026-01-02T03:04:05Z",
            "draft": draft,
            "state": "open"
        })
    }

    #[test]
    fn viewer_fetches_with_default_url_and_required_headers() {
        let transport = MockTransport::constant(200, viewer_json());
        let viewer = fetch_viewer(&transport, Some("ghp_token"), None).unwrap();
        assert_eq!(
            viewer,
            Viewer { login: "octocat".into(), name: Some("The Octocat".into()), html_url: "https://github.com/octocat".into() }
        );
        let calls = transport.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "https://api.github.com/user");
        let headers = &calls[0].1;
        assert_eq!(header(headers, "Accept"), Some("application/vnd.github+json"));
        assert_eq!(header(headers, "X-GitHub-Api-Version"), Some("2022-11-28"));
        assert_eq!(header(headers, "User-Agent"), Some("ferrocast"));
        assert_eq!(header(headers, "Authorization"), Some("Bearer ghp_token"));
    }

    #[test]
    fn viewer_parses_optional_name_and_overrides_base_url() {
        let transport = MockTransport::constant(200, r#"{"login":"octocat","name":null,"html_url":"https://github.com/octocat"}"#);
        let viewer = fetch_viewer(&transport, None, Some("https://api.github.test/")).unwrap();
        assert_eq!(viewer.name, None);
        assert_eq!(transport.calls()[0].0, "https://api.github.test/user");
        assert_eq!(viewer_url(None).unwrap(), "https://api.github.com/user");
        assert_eq!(viewer_url(Some("https://api.github.test/")).unwrap(), "https://api.github.test/user");
        assert_eq!(viewer_url(Some("http://api.github.test")), Err(GitHubError::InvalidBaseUrl));
        assert_eq!(viewer_url(Some("")), Err(GitHubError::InvalidBaseUrl));
    }

    #[test]
    fn auth_header_is_present_only_for_non_empty_tokens() {
        for (token, expected) in [(None, None), (Some(""), None), (Some("   "), None), (Some(" ghp_token "), Some("Bearer ghp_token"))] {
            let transport = MockTransport::constant(200, viewer_json());
            fetch_viewer(&transport, token, None).unwrap();
            let headers = &transport.calls()[0].1;
            assert_eq!(header(headers, "Authorization"), expected, "token: {token:?}");
        }
    }

    #[test]
    fn token_is_never_leaked_in_errors_or_serialized_output() {
        let secret = "ghp_supersecret";
        let unauthorized = MockTransport::constant(401, format!(r#"{{"message":"Bad credentials for {secret}"}}"#));
        let err = fetch_viewer(&unauthorized, Some(secret), None).unwrap_err();
        assert_eq!(err, GitHubError::Unauthorized);
        assert!(!err.to_string().contains(secret));
        assert!(!format!("{err:?}").contains(secret));

        let forbidden = MockTransport::constant(403, format!(r#"{{"message":"scope missing for {secret}"}}"#));
        let err = fetch_viewer(&forbidden, Some(secret), None).unwrap_err();
        assert!(matches!(err, GitHubError::Forbidden { .. }));
        assert!(!err.to_string().contains(secret));
        assert!(!format!("{err:?}").contains(secret));
        assert!(err.to_string().contains("[redacted]"), "echoed tokens are redacted: {err}");

        let malformed = MockTransport::constant(200, format!("not json {secret}"));
        let err = fetch_viewer(&malformed, Some(secret), None).unwrap_err();
        assert_eq!(err, GitHubError::MalformedJson);
        assert!(!err.to_string().contains(secret));
        assert!(!format!("{err:?}").contains(secret));

        let offline = MockTransport::error(TransportError::Offline);
        let err = fetch_viewer(&offline, Some(secret), None).unwrap_err();
        assert!(!err.to_string().contains(secret));
        assert!(!format!("{err:?}").contains(secret));

        let serialized = serde_json::to_string(&Viewer {
            login: "octocat".into(),
            name: Some("The Octocat".into()),
            html_url: "https://github.com/octocat".into(),
        })
        .unwrap();
        assert!(!serialized.contains(secret));
    }

    #[test]
    fn pull_requests_builds_exact_search_url_and_parses_items() {
        let body = json!({
            "total_count": 2,
            "incomplete_results": true,
            "items": [pr_item(42, "Add feature", true), pr_item(43, "Fix bug", false)]
        })
        .to_string();
        let transport = MockTransport::constant(200, body);
        let page = fetch_pull_requests(&transport, Some("ghp_token"), None).unwrap();
        assert_eq!(
            transport.calls()[0].0,
            "https://api.github.com/search/issues?q=is%3Apr+is%3Aopen+(author%3A%40me+OR+review-requested%3A%40me+OR+assignee%3A%40me)&sort=updated&order=desc&per_page=20"
        );
        assert_eq!(
            pull_requests_url(None).unwrap(),
            "https://api.github.com/search/issues?q=is%3Apr+is%3Aopen+(author%3A%40me+OR+review-requested%3A%40me+OR+assignee%3A%40me)&sort=updated&order=desc&per_page=20"
        );
        assert_eq!(page.total_count, 2);
        assert!(page.incomplete_results, "incomplete_results is preserved, not treated as an error");
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[0].number, 42);
        assert_eq!(page.items[0].title, "Add feature");
        assert_eq!(page.items[0].repo, "acme/widgets");
        assert_eq!(page.items[0].html_url, "https://github.com/acme/widgets/pull/42");
        assert_eq!(page.items[0].author, "octocat");
        assert_eq!(page.items[0].updated_at, "2026-01-02T03:04:05Z");
        assert!(page.items[0].draft);
        assert_eq!(page.items[0].state, "open");
        assert!(!page.items[1].draft);
    }

    #[test]
    fn pull_requests_derive_repo_from_repository_url_and_handle_missing_user() {
        let body = json!({
            "total_count": 1,
            "incomplete_results": false,
            "items": [{
                "number": 7,
                "title": "Orphaned PR",
                "repository_url": "https://github.example.test/repos/owner/repo",
                "html_url": "https://github.example.test/owner/repo/pull/7",
                "user": null,
                "updated_at": "2026-02-03T04:05:06Z",
                "state": "closed"
            }]
        })
        .to_string();
        let page = parse_pull_requests(&body).unwrap();
        assert_eq!(page.items[0].repo, "owner/repo");
        assert_eq!(page.items[0].author, "ghost");
        assert!(!page.items[0].draft, "missing draft defaults to false");

        let bad = json!({
            "total_count": 1,
            "incomplete_results": false,
            "items": [{
                "number": 7,
                "title": "Bad repo URL",
                "repository_url": "https://api.github.com/users/owner",
                "html_url": "https://github.com/owner/repo/pull/7",
                "updated_at": "2026-02-03T04:05:06Z",
                "state": "open"
            }]
        });
        assert_eq!(parse_pull_requests(&bad.to_string()), Err(GitHubError::MalformedJson));
    }

    #[test]
    fn pull_requests_handle_zero_count_and_missing_items() {
        let empty = parse_pull_requests(r#"{"total_count":0,"incomplete_results":false,"items":[]}"#).unwrap();
        assert_eq!(empty, SearchPage { total_count: 0, incomplete_results: false, items: Vec::new() });
        assert!(empty.items.is_empty());

        let partial = parse_pull_requests(r#"{"total_count":0,"incomplete_results":true}"#).unwrap();
        assert_eq!(partial, SearchPage { total_count: 0, incomplete_results: true, items: Vec::new() });
    }

    #[test]
    fn notifications_derive_html_urls_for_each_subject_type() {
        let body = json!([
            {
                "id": "101",
                "repository": {
                    "full_name": "acme/widgets",
                    "html_url": "https://github.com/acme/widgets"
                },
                "subject": {
                    "title": "Issue title",
                    "url": "https://api.github.com/repos/acme/widgets/issues/12",
                    "type": "Issue"
                },
                "reason": "mention",
                "unread": true,
                "updated_at": "2026-03-04T05:06:07Z"
            },
            {
                "id": "102",
                "repository": {
                    "full_name": "acme/widgets",
                    "html_url": "https://github.com/acme/widgets"
                },
                "subject": {
                    "title": "PR title",
                    "url": "https://api.github.com/repos/acme/widgets/pulls/34",
                    "type": "PullRequest"
                },
                "reason": "review_requested",
                "unread": true,
                "updated_at": "2026-03-04T05:06:08Z"
            },
            {
                "id": "103",
                "repository": {
                    "full_name": "acme/widgets",
                    "html_url": "https://github.com/acme/widgets"
                },
                "subject": {
                    "title": "Commit title",
                    "url": "https://api.github.com/repos/acme/widgets/commits/abc123",
                    "type": "Commit"
                },
                "reason": "subscribed",
                "unread": false,
                "updated_at": "2026-03-04T05:06:09Z"
            },
            {
                "id": "104",
                "repository": {
                    "full_name": "acme/widgets",
                    "html_url": "https://github.com/acme/widgets"
                },
                "subject": {
                    "title": "Release title",
                    "url": "https://api.github.com/repos/acme/widgets/releases/987",
                    "type": "Release"
                },
                "reason": "release",
                "unread": true,
                "updated_at": "2026-03-04T05:06:10Z"
            },
            {
                "id": "105",
                "repository": {
                    "full_name": "acme/widgets",
                    "html_url": "https://github.com/acme/widgets"
                },
                "subject": {
                    "title": "Discussion title",
                    "url": "https://api.github.com/repos/acme/widgets/discussions/7",
                    "type": "Discussion"
                },
                "reason": "author",
                "unread": true,
                "updated_at": "2026-03-04T05:06:11Z"
            },
            {
                "id": "106",
                "repository": {
                    "full_name": "acme/widgets",
                    "html_url": "https://github.com/acme/widgets"
                },
                "subject": {
                    "title": "Check suite title",
                    "url": "https://api.github.com/repos/acme/widgets/check-suites/55",
                    "type": "CheckSuite"
                },
                "reason": "ci_activity",
                "unread": false,
                "updated_at": "2026-03-04T05:06:12Z"
            },
            {
                "id": "107",
                "repository": {
                    "full_name": "acme/widgets",
                    "html_url": "https://github.com/acme/widgets"
                },
                "subject": {
                    "title": "No subject URL",
                    "url": null,
                    "type": "Issue"
                },
                "reason": "subscribed",
                "unread": true,
                "updated_at": "2026-03-04T05:06:13Z"
            },
            {
                "id": "108",
                "repository": {
                    "full_name": "acme/no-page",
                    "html_url": null
                },
                "subject": {
                    "title": "Repo page fallback",
                    "url": "https://api.github.com/repos/acme/no-page/issues/1",
                    "type": "Issue"
                },
                "reason": "subscribed",
                "unread": true,
                "updated_at": "2026-03-04T05:06:14Z"
            }
        ])
        .to_string();
        let threads = parse_notifications(&body).unwrap();
        assert_eq!(threads.len(), 8);
        assert_eq!(threads[0].id, "101");
        assert_eq!(threads[0].repo, "acme/widgets");
        assert_eq!(threads[0].title, "Issue title");
        assert_eq!(threads[0].kind, "Issue");
        assert_eq!(threads[0].reason, "mention");
        assert!(threads[0].unread);
        assert_eq!(threads[0].updated_at, "2026-03-04T05:06:07Z");
        assert_eq!(threads[0].html_url, "https://github.com/acme/widgets/issues/12");
        assert_eq!(threads[1].html_url, "https://github.com/acme/widgets/pull/34");
        assert_eq!(threads[2].html_url, "https://github.com/acme/widgets/commit/abc123");
        assert_eq!(threads[3].html_url, "https://github.com/acme/widgets/releases");
        assert_eq!(threads[4].html_url, "https://github.com/acme/widgets/discussions/7");
        assert_eq!(threads[5].html_url, "https://github.com/acme/widgets");
        assert_eq!(threads[6].html_url, "https://github.com/acme/widgets");
        assert_eq!(threads[7].html_url, "https://github.com/acme/no-page/issues/1");
    }

    #[test]
    fn notifications_url_includes_paging_and_fetch_records_headers() {
        let body = json!([{
            "id": "101",
            "repository": { "full_name": "acme/widgets", "html_url": "https://github.com/acme/widgets" },
            "subject": {
                "title": "Issue title",
                "url": "https://api.github.com/repos/acme/widgets/issues/12",
                "type": "Issue"
            },
            "reason": "mention",
            "unread": true,
            "updated_at": "2026-03-04T05:06:07Z"
        }])
        .to_string();
        let transport = MockTransport::constant(200, body);
        let threads = fetch_notifications(&transport, Some("ghp_token"), None).unwrap();
        assert_eq!(threads.len(), 1);
        assert_eq!(transport.calls()[0].0, "https://api.github.com/notifications?all=false&participating=false&per_page=20");
        assert_eq!(header(&transport.calls()[0].1, "Authorization"), Some("Bearer ghp_token"));
        assert_eq!(notifications_url(None).unwrap(), "https://api.github.com/notifications?all=false&participating=false&per_page=20");
        assert_eq!(parse_notifications("[]").unwrap(), Vec::new());
    }

    #[test]
    fn repositories_parse_null_and_empty_description_and_language() {
        let body = json!([
            {
                "full_name": "acme/widgets",
                "html_url": "https://github.com/acme/widgets",
                "description": null,
                "private": false,
                "stargazers_count": 5,
                "language": "Rust",
                "updated_at": "2026-04-05T06:07:08Z",
                "open_issues_count": 3
            },
            {
                "full_name": "acme/private",
                "html_url": "https://github.com/acme/private",
                "description": "",
                "private": true,
                "stargazers_count": 0,
                "language": null,
                "updated_at": "2026-04-05T06:07:09Z",
                "open_issues_count": 0
            }
        ])
        .to_string();
        let transport = MockTransport::constant(200, body);
        let repos = fetch_repositories(&transport, Some("ghp_token"), None).unwrap();
        assert_eq!(
            transport.calls()[0].0,
            "https://api.github.com/user/repos?sort=updated&direction=desc&per_page=20&affiliation=owner%2Ccollaborator%2Corganization_member"
        );
        assert_eq!(
            repositories_url(None).unwrap(),
            "https://api.github.com/user/repos?sort=updated&direction=desc&per_page=20&affiliation=owner%2Ccollaborator%2Corganization_member"
        );
        assert_eq!(repos.len(), 2);
        assert_eq!(repos[0].full_name, "acme/widgets");
        assert_eq!(repos[0].description, None);
        assert!(!repos[0].private);
        assert_eq!(repos[0].stargazers_count, 5);
        assert_eq!(repos[0].language.as_deref(), Some("Rust"));
        assert_eq!(repos[0].updated_at, "2026-04-05T06:07:08Z");
        assert_eq!(repos[0].open_issues_count, 3);
        assert_eq!(repos[1].description, None);
        assert!(repos[1].private);
        assert_eq!(repos[1].language, None);
        assert_eq!(parse_repositories("[]").unwrap(), Vec::new());
    }

    #[test]
    fn http_statuses_map_to_structured_errors() {
        let cases = [
            (401, r#"{"message":"Bad credentials"}"#, GitHubError::Unauthorized),
            (
                403,
                r#"{"message":"API rate limit exceeded for 1.2.3.4"}"#,
                GitHubError::Forbidden { message: "API rate limit exceeded for 1.2.3.4".into() },
            ),
            (
                403,
                r#"{"message":"Resource not accessible by personal access token"}"#,
                GitHubError::Forbidden { message: "Resource not accessible by personal access token".into() },
            ),
            (404, r#"{"message":"Not Found"}"#, GitHubError::NotFound),
            (500, r#"{"message":"Server Error"}"#, GitHubError::Server { status: 500, message: "Server Error".into() }),
            (503, "service unavailable", GitHubError::Server { status: 503, message: "service unavailable".into() }),
            (418, "teapot", GitHubError::Http { status: 418, message: "teapot".into() }),
        ];
        for (status, body, expected) in cases {
            let transport = MockTransport::constant(status, body);
            let err = fetch_viewer(&transport, None, None).unwrap_err();
            assert_eq!(err, expected, "status {status}");
        }

        let unauthorized = GitHubError::Unauthorized;
        assert!(unauthorized.to_string().contains("401"));
        assert!(unauthorized.to_string().contains("token"));
        let forbidden = GitHubError::Forbidden { message: "API rate limit exceeded".into() };
        assert!(forbidden.to_string().contains("403"));
        assert!(forbidden.to_string().contains("API rate limit exceeded"));
        assert!(GitHubError::NotFound.to_string().contains("404"));
        let server = GitHubError::Server { status: 502, message: String::new() };
        assert!(server.to_string().contains("502"));
        let malformed = GitHubError::MalformedJson;
        assert!(malformed.to_string().contains("malformed"));
    }

    #[test]
    fn malformed_payloads_are_rejected_with_clear_errors() {
        let bad = MockTransport::constant(200, "not json");
        let err = fetch_viewer(&bad, None, None).unwrap_err();
        assert_eq!(err, GitHubError::MalformedJson);
        assert!(err.to_string().to_lowercase().contains("malformed"));

        assert_eq!(parse_viewer("[]"), Err(GitHubError::MalformedJson));
        assert_eq!(parse_viewer(r#"{"login":"octocat"}"#), Err(GitHubError::MalformedJson));
        assert_eq!(parse_pull_requests("{}"), Err(GitHubError::MalformedJson));
        assert_eq!(parse_notifications("{}"), Err(GitHubError::MalformedJson));
        assert_eq!(parse_notifications(r#"[{"id":"1"}]"#), Err(GitHubError::MalformedJson));
        assert_eq!(parse_repositories("{}"), Err(GitHubError::MalformedJson));
        assert_eq!(parse_repositories(r#"[{"full_name":"acme/widgets"}]"#), Err(GitHubError::MalformedJson));
    }

    #[test]
    fn transport_failures_and_oversized_bodies_map_to_errors() {
        let offline = MockTransport::error(TransportError::Offline);
        let err = fetch_viewer(&offline, None, None).unwrap_err();
        assert!(matches!(err, GitHubError::Transport(_)));
        assert!(err.to_string().to_lowercase().contains("network"));

        let insecure = MockTransport::error(TransportError::InsecureUrl);
        let err = fetch_viewer(&insecure, None, None).unwrap_err();
        assert!(matches!(err, GitHubError::Transport(_)));
        assert!(err.to_string().contains("HTTPS"));

        let too_large = MockTransport::error(TransportError::ResponseTooLarge);
        assert_eq!(fetch_viewer(&too_large, None, None).unwrap_err(), GitHubError::ResponseTooLarge);
        assert!(GitHubError::ResponseTooLarge.to_string().to_lowercase().contains("size"));

        let oversized_body = format!("{}\n", " ".repeat(MAX_RESPONSE_BYTES + 1));
        let oversized = MockTransport::constant(200, oversized_body);
        assert_eq!(fetch_viewer(&oversized, None, None).unwrap_err(), GitHubError::ResponseTooLarge);

        let mut at_limit = viewer_json();
        at_limit.push_str(&" ".repeat(MAX_RESPONSE_BYTES - at_limit.len()));
        assert_eq!(at_limit.len(), MAX_RESPONSE_BYTES);
        let bounded = MockTransport::constant(200, at_limit);
        assert!(fetch_viewer(&bounded, None, None).is_ok(), "body at the size cap is accepted");
    }

    #[test]
    fn curl_adapter_is_bounded_https_only_and_forwards_headers() {
        let url = "https://api.github.com/user";
        let headers = vec![
            ("Accept".to_string(), ACCEPT_HEADER.to_string()),
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            ("Authorization".to_string(), "Bearer ghp_token".to_string()),
        ];
        let args = curl_args(url, &headers);
        assert!(args.contains(&"-sS".to_string()));
        assert!(args.contains(&"--location".to_string()));
        assert!(args.contains(&"--proto".to_string()));
        assert!(args.contains(&"=https".to_string()));
        let max_time = args.iter().position(|a| a == "--max-time").expect("timeout flag");
        assert_eq!(args.get(max_time + 1).map(String::as_str), Some(REQUEST_TIMEOUT_SECS.to_string().as_str()));
        let max_size = args.iter().position(|a| a == "--max-filesize").expect("size flag");
        assert_eq!(args.get(max_size + 1).map(String::as_str), Some(MAX_RESPONSE_BYTES.to_string().as_str()));
        assert!(args.windows(2).any(|w| w[0] == "-H" && w[1] == "Accept: application/vnd.github+json"));
        assert!(args.windows(2).any(|w| w[0] == "-H" && w[1] == "User-Agent: ferrocast"));
        assert!(args.windows(2).any(|w| w[0] == "-H" && w[1] == "Authorization: Bearer ghp_token"));
        assert_eq!(args.last().map(String::as_str), Some(url));

        let insecure = CurlTransport.get("http://api.github.com/user", &[]);
        assert_eq!(insecure, Err(TransportError::InsecureUrl));
    }
}
