//! OpenAI-compatible chat completions (works with Ollama, LM Studio, OpenAI, OpenRouter…).

pub const DEFAULT_BASE_URL: &str = "http://localhost:11434/v1";
pub const DEFAULT_MODEL: &str = "llama3.2";
pub const DEFAULT_ANTHROPIC_MODEL: &str = "claude-sonnet-4-5";
pub const ANTHROPIC_URL: &str = "https://api.anthropic.com/v1/messages";
pub const ANTHROPIC_MODELS_URL: &str = "https://api.anthropic.com/v1/models";
pub const OPENCODE_GO_BASE_URL: &str = "https://opencode.ai/zen/go/v1";
pub const DEEPSEEK_BASE_URL: &str = "https://api.deepseek.com/v1";
pub const DEFAULT_DEEPSEEK_MODEL: &str = "deepseek-chat";
pub const SYSTEM_PROMPT: &str = "You are a concise assistant inside a keyboard launcher. Answer directly; prefer short answers.";

pub fn endpoint(base_url: &str) -> String {
    format!("{}/chat/completions", base_url.trim().trim_end_matches('/'))
}

pub fn build_request(model: &str, prompt: &str) -> String {
    serde_json::json!({
        "model": model,
        "stream": false,
        "messages": [
            {"role": "system", "content": SYSTEM_PROMPT},
            {"role": "user", "content": prompt},
        ],
    })
    .to_string()
}

/// Streaming request carrying earlier `(question, answer)` turns plus the new question.
pub fn build_chat_request(model: &str, history: &[(String, String)], question: &str) -> String {
    build_chat_request_with(SYSTEM_PROMPT, model, history, question)
}

/// `build_chat_request` with its own system prompt (translations use a translator prompt).
pub fn build_chat_request_with(system: &str, model: &str, history: &[(String, String)], question: &str) -> String {
    let mut messages = vec![serde_json::json!({"role": "system", "content": system})];
    for (q, a) in history {
        messages.push(serde_json::json!({"role": "user", "content": q}));
        messages.push(serde_json::json!({"role": "assistant", "content": a}));
    }
    messages.push(serde_json::json!({"role": "user", "content": question}));
    serde_json::json!({"model": model, "stream": true, "messages": messages}).to_string()
}

/// Anthropic Messages API request (streaming). The system prompt is a top-level field there.
pub fn build_anthropic_request(model: &str, history: &[(String, String)], question: &str) -> String {
    build_anthropic_request_with(SYSTEM_PROMPT, model, history, question)
}

/// `build_anthropic_request` with its own system prompt.
pub fn build_anthropic_request_with(system: &str, model: &str, history: &[(String, String)], question: &str) -> String {
    let mut messages = vec![];
    for (q, a) in history {
        messages.push(serde_json::json!({"role": "user", "content": q}));
        messages.push(serde_json::json!({"role": "assistant", "content": a}));
    }
    messages.push(serde_json::json!({"role": "user", "content": question}));
    serde_json::json!({"model": model, "max_tokens": 1024, "stream": true, "system": system, "messages": messages}).to_string()
}

/// curl config for the Anthropic API: key and version go in headers, body via stdin.
pub fn anthropic_curl_config(api_key: &str, body: &str) -> String {
    format!(
        "url = {}\nrequest = \"POST\"\nheader = \"Content-Type: application/json\"\nheader = \"anthropic-version: 2023-06-01\"\nheader = {}\ndata = {}\n",
        curl_config_quote(ANTHROPIC_URL),
        curl_config_quote(&format!("x-api-key: {api_key}")),
        curl_config_quote(body)
    )
}

/// One `text/event-stream` line from the Anthropic Messages API.
pub fn parse_anthropic_sse_line(line: &str) -> Sse {
    let line = line.trim();
    let Some(data) = line.strip_prefix("data:") else {
        return Sse::Ignore;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(data.trim()) else {
        return Sse::Ignore;
    };
    match v.get("type").and_then(|t| t.as_str()) {
        Some("content_block_delta") => match v.pointer("/delta/text").and_then(|t| t.as_str()) {
            Some(t) if !t.is_empty() => Sse::Delta(t.to_string()),
            _ => Sse::Ignore,
        },
        Some("message_stop") => Sse::Done,
        Some("error") => Sse::Error(v.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("unknown error").to_string()),
        _ => Sse::Ignore,
    }
}

/// One line of `claude -p --output-format stream-json --include-partial-messages`.
/// Claude Code's error, with how to sign in again when its sign-in expired or is missing.
fn claude_code_error_text(e: &str) -> String {
    let l = e.to_lowercase();
    let auth = ["failed to authenticate", "oauth", "not logged in", "/login", "authentication_error", "invalid api key"];
    if auth.iter().any(|k| l.contains(k)) {
        crate::i18n::trf("Sign in to Claude Code again: run `claude` in Terminal and type /login. ({e})", &[("e", e)])
    } else {
        e.to_string()
    }
}

pub fn parse_claude_code_line(line: &str) -> Sse {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) else {
        return Sse::Ignore;
    };
    match v.get("type").and_then(|t| t.as_str()) {
        Some("stream_event") => match v.pointer("/event/type").and_then(|t| t.as_str()) {
            Some("content_block_delta") => match v.pointer("/event/delta/text").and_then(|t| t.as_str()) {
                Some(t) if !t.is_empty() => Sse::Delta(t.to_string()),
                _ => Sse::Ignore,
            },
            _ => Sse::Ignore,
        },
        Some("result") => {
            if v.get("is_error").and_then(|b| b.as_bool()).unwrap_or(false) {
                Sse::Error(claude_code_error_text(v.get("result").and_then(|r| r.as_str()).unwrap_or("Claude Code reported an error")))
            } else {
                Sse::Done
            }
        }
        _ => Sse::Ignore,
    }
}

/// The conversation as one prompt for a tool that only takes a single message.
pub fn transcript_prompt(history: &[(String, String)], question: &str) -> String {
    if history.is_empty() {
        return question.to_string();
    }
    let mut out = String::from("Earlier in this conversation:\n");
    for (q, a) in history {
        out.push_str(&format!("\nUser: {q}\nAssistant: {a}\n"));
    }
    out.push_str(&format!("\nNow the user asks: {question}"));
    out
}

#[derive(Debug, PartialEq)]
pub enum Sse {
    Delta(String),
    Done,
    Error(String),
    /// Keep-alives, role-only chunks, blank lines…
    Ignore,
}

/// Interpret one line of a `text/event-stream` chat completion.
pub fn parse_sse_line(line: &str) -> Sse {
    let line = line.trim();
    let Some(data) = line.strip_prefix("data:") else {
        return Sse::Ignore;
    };
    let data = data.trim();
    if data == "[DONE]" {
        return Sse::Done;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(data) else {
        return Sse::Ignore;
    };
    if let Some(err) = v.get("error") {
        return Sse::Error(err.get("message").and_then(|m| m.as_str()).or_else(|| err.as_str()).unwrap_or("unknown error").to_string());
    }
    match v.pointer("/choices/0/delta/content").and_then(|c| c.as_str()) {
        Some(t) if !t.is_empty() => Sse::Delta(t.to_string()),
        _ => Sse::Ignore,
    }
}

/// Extract the assistant text, or a readable provider error.
pub fn parse_response(body: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(body).map_err(|_| {
        let snippet: String = body.chars().take(160).collect();
        crate::i18n::trf("Unexpected response from the AI server: {snippet}", &[("snippet", &snippet)])
    })?;
    if let Some(err) = v.get("error") {
        let msg = err.get("message").and_then(|m| m.as_str()).or_else(|| err.as_str()).unwrap_or("unknown error");
        return Err(msg.to_string());
    }
    v.pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "The AI server returned an empty answer".to_string())
}

/// Escape a value for a double-quoted curl config (`-K`) string.
pub fn curl_config_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub const OPENCODE_USER_AGENT_HEADER: &str = "user-agent";
pub const OPENCODE_SESSION_HEADER: &str = "x-opencode-session";
pub const OPENCODE_DEFAULT_SESSION: &str = "ferrocast-session";
pub const OPENCODE_SESSION_MAX_LEN: usize = 128;

/// Ferrocast's own non-generic user agent for OpenCode Go requests.
pub fn opencode_user_agent() -> String {
    format!("ferrocast/{}", env!("CARGO_PKG_VERSION"))
}

/// Sanitise an OpenCode Go session id: keep only safe header characters, cap its length and fall
/// back to a non-empty default when empty or invalid. CR/LF, quotes and control characters are
/// stripped so a value can never inject another curl config header line.
pub fn opencode_session_id(session: Option<&str>) -> String {
    let sanitized: String = session
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(OPENCODE_SESSION_MAX_LEN)
        .collect();
    if sanitized.is_empty() {
        OPENCODE_DEFAULT_SESSION.to_string()
    } else {
        sanitized
    }
}

/// Headers every OpenCode Go request must carry: own user agent and stable session id.
pub fn opencode_headers(session: Option<&str>) -> Vec<(&'static str, String)> {
    vec![(OPENCODE_USER_AGENT_HEADER, opencode_user_agent()), (OPENCODE_SESSION_HEADER, opencode_session_id(session))]
}

/// curl config read from stdin with extra headers; keeps the API key and prompt out of `ps`.
pub fn curl_config_with_headers(url: &str, api_key: Option<&str>, headers: &[(&str, &str)], body: &str) -> String {
    let mut cfg = format!("url = {}\nrequest = \"POST\"\nheader = \"Content-Type: application/json\"\n", curl_config_quote(url));
    for (name, value) in headers {
        let value = value.replace(['\r', '\n'], "");
        cfg.push_str(&format!("header = {}\n", curl_config_quote(&format!("{name}: {value}"))));
    }
    if let Some(k) = api_key.filter(|k| !k.is_empty()) {
        cfg.push_str(&format!("header = {}\n", curl_config_quote(&format!("Authorization: Bearer {k}"))));
    }
    cfg.push_str(&format!("data = {}\n", curl_config_quote(body)));
    cfg
}

/// curl config for an OpenCode Go chat request, carrying its required user-agent and session headers.
pub fn opencode_chat_curl_config(url: &str, api_key: Option<&str>, session: Option<&str>, body: &str) -> String {
    let headers = opencode_headers(session);
    let refs: Vec<(&str, &str)> = headers.iter().map(|(name, value)| (*name, value.as_str())).collect();
    curl_config_with_headers(url, api_key, &refs, body)
}

/// curl config read from stdin: keeps the API key and prompt out of `ps`.
pub fn curl_config(url: &str, api_key: Option<&str>, body: &str) -> String {
    curl_config_with_headers(url, api_key, &[], body)
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_custom_system_prompt_replaces_only_the_system_text() {
        // the chat builders stay byte-identical; the _with variants only swap the system prompt
        let h = vec![("q".to_string(), "a".to_string())];
        assert_eq!(build_chat_request("m", &h, "x"), build_chat_request_with(SYSTEM_PROMPT, "m", &h, "x"));
        assert_eq!(build_anthropic_request("m", &h, "x"), build_anthropic_request_with(SYSTEM_PROMPT, "m", &h, "x"));
        let v: serde_json::Value = serde_json::from_str(&build_chat_request_with("SYS", "m", &h, "x")).unwrap();
        assert_eq!(v["messages"][0]["content"], "SYS");
        let v: serde_json::Value = serde_json::from_str(&build_anthropic_request_with("SYS", "m", &h, "x")).unwrap();
        assert_eq!(v["system"], "SYS");
    }
    use super::*;

    #[test]
    fn anthropic_stream_lines() {
        assert_eq!(
            parse_anthropic_sse_line(r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}"#),
            Sse::Delta("Hel".into())
        );
        assert_eq!(parse_anthropic_sse_line(r#"data: {"type":"message_stop"}"#), Sse::Done);
        assert_eq!(
            parse_anthropic_sse_line(r#"data: {"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#),
            Sse::Error("invalid x-api-key".into())
        );
        assert_eq!(parse_anthropic_sse_line("event: ping"), Sse::Ignore);
        let v: serde_json::Value = serde_json::from_str(&build_anthropic_request("m", &[("q".into(), "a".into())], "q2")).unwrap();
        assert_eq!(v["system"], SYSTEM_PROMPT);
        assert_eq!(v["messages"].as_array().unwrap().len(), 3);
        assert!(anthropic_curl_config("sk-x", "{}").contains("x-api-key: sk-x"));
    }

    #[test]
    fn claude_code_stream_lines() {
        assert_eq!(
            parse_claude_code_line(
                r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"hi there"}}}"#
            ),
            Sse::Delta("hi there".into())
        );
        assert_eq!(parse_claude_code_line(r#"{"type":"result","subtype":"success","is_error":false,"result":"hi there"}"#), Sse::Done);
        assert_eq!(
            parse_claude_code_line(r#"{"type":"result","is_error":true,"result":"Prompt is too long"}"#),
            Sse::Error("Prompt is too long".into())
        );
        assert_eq!(parse_claude_code_line(r#"{"type":"system","subtype":"init"}"#), Sse::Ignore);
        // an expired or missing sign-in tells the user how to sign in again, keeping Claude's own words
        for e in ["Failed to authenticate: OAuth session expired and could not be refreshed", "Not logged in · Please run /login"] {
            let line = serde_json::json!({"type": "result", "is_error": true, "result": e}).to_string();
            assert_eq!(
                parse_claude_code_line(&line),
                Sse::Error(format!("Sign in to Claude Code again: run `claude` in Terminal and type /login. ({e})"))
            );
        }
        assert!(transcript_prompt(&[("a".into(), "b".into())], "c").contains("User: a"));
        assert_eq!(transcript_prompt(&[], "c"), "c");
    }

    #[test]
    fn new_providers_use_fixed_openai_compatible_urls_and_builders() {
        assert_eq!(OPENCODE_GO_BASE_URL, "https://opencode.ai/zen/go/v1");
        assert_eq!(DEEPSEEK_BASE_URL, "https://api.deepseek.com/v1");
        assert_eq!(DEFAULT_DEEPSEEK_MODEL, "deepseek-chat");
        assert_eq!(endpoint(OPENCODE_GO_BASE_URL), "https://opencode.ai/zen/go/v1/chat/completions");
        assert_eq!(endpoint(DEEPSEEK_BASE_URL), "https://api.deepseek.com/v1/chat/completions");
        let h = vec![("q1".to_string(), "a1".to_string())];
        for (base, model) in [(OPENCODE_GO_BASE_URL, "oc-model"), (DEEPSEEK_BASE_URL, DEFAULT_DEEPSEEK_MODEL)] {
            let body = build_chat_request_with("SYS", model, &h, "q2");
            let v: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(v["model"], model);
            assert_eq!(v["messages"][0]["content"], "SYS");
            assert_eq!(v["messages"][0]["role"], "system");
            assert_eq!(v["messages"][3]["content"], "q2");
            let cfg = curl_config(&endpoint(base), Some("sk-own"), &body);
            assert!(cfg.contains(&format!("url = \"{}/chat/completions\"", base.trim_end_matches('/'))), "{cfg}");
            assert!(cfg.contains("Authorization: Bearer sk-own"), "{cfg}");
        }
    }

    #[test]
    fn opencode_go_chat_config_sends_user_agent_and_safe_session() {
        let url = endpoint(OPENCODE_GO_BASE_URL);
        let version = env!("CARGO_PKG_VERSION");
        let ua = opencode_user_agent();
        assert_eq!(ua, format!("ferrocast/{version}"));
        assert!(ua.is_ascii() && !ua.contains('\r') && !ua.contains('\n'));
        let cfg = opencode_chat_curl_config(&url, Some("sk-own"), Some("chat-123"), "{}");
        assert!(cfg.contains(&format!("header = \"user-agent: ferrocast/{version}\"")), "{cfg}");
        assert!(cfg.contains("header = \"x-opencode-session: chat-123\""), "{cfg}");
        let same = opencode_chat_curl_config(&url, Some("sk-own"), Some("chat-123"), "{}");
        assert_eq!(cfg, same, "the same session produces the same header across turns");
        let other = opencode_chat_curl_config(&url, Some("sk-own"), Some("chat-456"), "{}");
        assert!(other.contains("header = \"x-opencode-session: chat-456\""), "{other}");
        assert_ne!(cfg, other, "different sessions differ");
        let direct = curl_config(&endpoint(DEEPSEEK_BASE_URL), Some("sk-own"), "{}");
        assert!(!direct.to_lowercase().contains("user-agent") && !direct.contains("x-opencode-session"), "{direct}");
        let anthropic = anthropic_curl_config("sk-ant", "{}");
        assert!(!anthropic.to_lowercase().contains("user-agent") && !anthropic.contains("x-opencode-session"), "{anthropic}");
    }

    #[test]
    fn opencode_session_ids_are_sanitized_capped_and_never_empty() {
        for bad in ["", "   ", "\r\n", "abc\r\nheader = \"x-evil: 1\"\n", "abc\"\\\t\x00", "id with spaces and : colons"] {
            let id = opencode_session_id(Some(bad));
            assert!(!id.is_empty(), "fallback is non-empty for {bad:?}");
            assert!(id.len() <= OPENCODE_SESSION_MAX_LEN);
            assert!(id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')), "unsafe id {id:?} from {bad:?}");
            assert!(!id.contains('\r') && !id.contains('\n'), "no header line break: {id:?}");
            let cfg = opencode_chat_curl_config(&endpoint(OPENCODE_GO_BASE_URL), Some("sk-own"), Some(bad), "{}");
            let headers = cfg.lines().filter(|l| l.starts_with("header = ")).count();
            assert_eq!(headers, 4, "only Content-Type, user-agent, session and Authorization headers: {cfg}");
            assert!(!cfg.contains('\r'), "no raw CR in config: {cfg}");
            assert!(!cfg.contains("x-evil:"), "no injected header line: {cfg}");
            assert!(cfg.contains(&format!("header = \"x-opencode-session: {id}\"")), "{cfg}");
        }
        let long = "a".repeat(OPENCODE_SESSION_MAX_LEN + 50);
        assert_eq!(opencode_session_id(Some(&long)).len(), OPENCODE_SESSION_MAX_LEN, "sessions are capped");
        assert_eq!(opencode_session_id(None), OPENCODE_DEFAULT_SESSION);
        assert_eq!(opencode_session_id(Some("safe.chat-1_2")), "safe.chat-1_2", "safe ids are preserved");
    }

    #[test]
    fn endpoint_normalises_slashes() {
        assert_eq!(endpoint("http://localhost:11434/v1/"), "http://localhost:11434/v1/chat/completions");
        assert_eq!(endpoint(" https://api.openai.com/v1 "), "https://api.openai.com/v1/chat/completions");
    }

    #[test]
    fn request_is_valid_json_with_escaped_prompt() {
        let r = build_request("m", "say \"hi\"\nplease");
        let v: serde_json::Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["messages"][1]["content"], "say \"hi\"\nplease");
        assert_eq!(v["stream"], false);
    }

    #[test]
    fn parses_answer_and_errors() {
        assert_eq!(parse_response(r#"{"choices":[{"message":{"content":"  42 \n"}}]}"#).unwrap(), "42");
        assert_eq!(parse_response(r#"{"error":{"message":"model not found"}}"#).unwrap_err(), "model not found");
        assert!(parse_response("<html>502</html>").unwrap_err().contains("Unexpected response"));
        assert!(parse_response(r#"{"choices":[]}"#).is_err());
    }

    #[test]
    fn chat_request_keeps_history_in_order() {
        let h = vec![("q1".to_string(), "a1".to_string())];
        let v: serde_json::Value = serde_json::from_str(&build_chat_request("m", &h, "q2")).unwrap();
        let roles: Vec<_> = v["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap().to_string()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user"]);
        assert_eq!(v["messages"][3]["content"], "q2");
        assert_eq!(v["stream"], true);
    }

    #[test]
    fn sse_lines() {
        assert_eq!(parse_sse_line(r#"data: {"choices":[{"delta":{"content":"Hel"}}]}"#), Sse::Delta("Hel".into()));
        assert_eq!(parse_sse_line(r#"data: {"choices":[{"delta":{"role":"assistant"}}]}"#), Sse::Ignore);
        assert_eq!(parse_sse_line("data: [DONE]"), Sse::Done);
        assert_eq!(parse_sse_line(": keep-alive"), Sse::Ignore);
        assert_eq!(parse_sse_line(""), Sse::Ignore);
        assert_eq!(parse_sse_line(r#"data: {"error":{"message":"rate limited"}}"#), Sse::Error("rate limited".into()));
    }

    #[test]
    fn curl_config_round_trips_special_characters() {
        let body = build_request("m", "a \"b\" \\ c\nd");
        let cfg = curl_config("http://x/v1/chat/completions", Some("sk-secret"), &body);
        assert!(cfg.contains("Authorization: Bearer sk-secret"));
        assert!(!cfg.contains('\n') || cfg.lines().all(|l| !l.is_empty()), "no stray blank lines");
        // the data line must be a single line (newlines escaped) so curl reads it whole
        assert_eq!(cfg.lines().filter(|l| l.starts_with("data = ")).count(), 1);
        assert!(!curl_config("u", None, "{}").contains("Authorization"));
    }
}
