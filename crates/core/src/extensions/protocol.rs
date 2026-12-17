//! Line-delimited JSON between the app (host) and the Node sidecar (runtime): one JSON object per
//! line on stdin / stdout. stderr is free text and goes to the log.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A node of the render tree the runtime sends: an element (`t` = component name such as
/// `List.Item`), or a text node (`t` = `#text`, `p.text`). Function props never travel; the runtime
/// keeps them and the host refers to them by the string `_id` the runtime put in `p`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct Node {
    pub t: String,
    #[serde(default)]
    pub p: Map<String, Value>,
    #[serde(default)]
    pub c: Vec<Node>,
}

/// App -> runtime.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum HostMsg {
    /// Start a command: load `entry` (the extension's compiled bundle) and render it.
    #[serde(rename_all = "camelCase")]
    Launch {
        entry: String,
        extension: String,
        command: String,
        title: String,
        /// `view` or `no-view`.
        mode: String,
        arguments: Map<String, Value>,
        preferences: Map<String, Value>,
        environment: Environment,
        /// `launchContext` of a `launchCommand` call (`props.launchContext`). Absent when there is none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        launch_context: Option<Value>,
        /// `fallbackText` of a `launchCommand` call (`props.fallbackText`). Absent when there is none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fallback_text: Option<String>,
        /// Widget name when `mode` is `"widget"`; absent for commands (their JSON stays unchanged).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        widget: Option<String>,
    },
    /// The search bar text changed.
    Search { text: String },
    /// The selected list item changed (`None`: nothing selected).
    Selection { id: Option<String> },
    /// The user triggered the action whose `_id` is `id`. A form's `SubmitForm` carries the values of
    /// its fields (by field id).
    Action {
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        values: Option<Map<String, Value>>,
    },
    /// The user changed a form field (`id` is its id prop) or picked another dropdown option (`id` is
    /// the dropdown's `_id`); the runtime calls its `onChange`.
    Field { id: String, value: Value },
    /// The user went back one screen.
    Pop,
    /// Answer to a runtime `Call`.
    Result { id: u64, value: Value, error: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub extension_name: String,
    pub command_name: String,
    pub support_path: String,
    pub assets_path: String,
    pub is_development: bool,
    pub raycast_version: String,
    pub launch_type: String,
}

/// Runtime -> app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RuntimeMsg {
    /// The tree of the screen at navigation `depth` (1 = the command's first screen).
    Render {
        depth: usize,
        tree: Node,
    },
    /// The runtime popped a screen: `depth` screens remain. A `Render` never removes a screen.
    Pop {
        depth: usize,
    },
    Toast {
        #[serde(default)]
        style: String,
        #[serde(default)]
        title: String,
        #[serde(default)]
        message: String,
        /// The runtime wrote the title itself (not the extension): the host translates it.
        #[serde(default, rename = "ownTitle")]
        own_title: bool,
    },
    Hud {
        title: String,
        /// The runtime wrote the title itself (not the extension): the host translates it.
        #[serde(default, rename = "ownTitle")]
        own_title: bool,
    },
    /// A request the runtime waits on: answer with `HostMsg::Result` carrying the same id.
    Call {
        id: u64,
        method: String,
        #[serde(default)]
        params: Value,
    },
    /// Close the main window / leave the extension (no more output follows `Exit`).
    PopToRoot,
    CloseMainWindow,
    /// A complete widget card (only after the top-level template rendered `isLoading: false`).
    Widget {
        widget: String,
        tree: Node,
    },
    /// A fatal widget error; the runtime follows it with `Exit`.
    WidgetError {
        widget: String,
        message: String,
    },
    Exit,
}

/// One JSON line (no trailing newline) for the runtime's stdin.
pub fn encode_host(m: &HostMsg) -> String {
    serde_json::to_string(m).unwrap_or_else(|_| "{}".into())
}

/// Parse one stdout line of the runtime.
pub fn parse_runtime(line: &str) -> Result<RuntimeMsg, String> {
    serde_json::from_str(line.trim()).map_err(|e| format!("bad runtime message: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn host_messages_encode_as_single_tagged_lines() {
        let l = encode_host(&HostMsg::Search { text: "a\nb".into() });
        assert!(!l.contains('\n'));
        assert_eq!(serde_json::from_str::<Value>(&l).unwrap(), json!({"type":"search","text":"a\nb"}));
        let l = encode_host(&HostMsg::Selection { id: None });
        assert_eq!(serde_json::from_str::<Value>(&l).unwrap(), json!({"type":"selection","id":null}));
        let l = encode_host(&HostMsg::Action { id: "0.1".into(), values: None });
        assert_eq!(serde_json::from_str::<Value>(&l).unwrap(), json!({"type":"action","id":"0.1"}));
        assert_eq!(serde_json::from_str::<Value>(&encode_host(&HostMsg::Pop)).unwrap(), json!({"type":"pop"}));
        let mut vals = Map::new();
        vals.insert("name".into(), json!("Ann"));
        let l = encode_host(&HostMsg::Action { id: "0.1".into(), values: Some(vals) });
        assert_eq!(serde_json::from_str::<Value>(&l).unwrap(), json!({"type":"action","id":"0.1","values":{"name":"Ann"}}));
        let l = encode_host(&HostMsg::Field { id: "name".into(), value: json!(true) });
        assert_eq!(serde_json::from_str::<Value>(&l).unwrap(), json!({"type":"field","id":"name","value":true}));
        let l = encode_host(&HostMsg::Result { id: 7, value: json!("x"), error: None });
        assert_eq!(serde_json::from_str::<Value>(&l).unwrap(), json!({"type":"result","id":7,"value":"x","error":null}));
    }

    #[test]
    fn launch_uses_camel_case_fields() {
        let env = Environment {
            extension_name: "e".into(),
            command_name: "c".into(),
            support_path: "/s".into(),
            assets_path: "/a".into(),
            is_development: false,
            raycast_version: "1.0.0".into(),
            launch_type: "userInitiated".into(),
        };
        let l = encode_host(&HostMsg::Launch {
            entry: "/x/c.js".into(),
            extension: "e".into(),
            command: "c".into(),
            title: "C".into(),
            mode: "view".into(),
            arguments: Map::new(),
            preferences: Map::new(),
            environment: env,
            launch_context: None,
            fallback_text: None,
            widget: None,
        });
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["type"], "launch");
        assert_eq!(v["environment"]["supportPath"], "/s");
        assert_eq!(v["environment"]["isDevelopment"], false);
        assert!(v.get("launchContext").is_none() && v.get("fallbackText").is_none(), "absent fields are not sent");
    }

    fn launch_with(ctx: Option<Value>, fb: Option<&str>, ty: &str) -> HostMsg {
        HostMsg::Launch {
            entry: "/x/c.js".into(),
            extension: "e".into(),
            command: "c".into(),
            title: "C".into(),
            mode: "no-view".into(),
            arguments: Map::new(),
            preferences: Map::new(),
            environment: Environment {
                extension_name: "e".into(),
                command_name: "c".into(),
                support_path: "/s".into(),
                assets_path: "/a".into(),
                is_development: false,
                raycast_version: "1.0.0".into(),
                launch_type: ty.into(),
            },
            launch_context: ctx,
            fallback_text: fb.map(String::from),
            widget: None,
        }
    }

    #[test]
    fn launch_context_and_fallback_text_round_trip() {
        for m in [
            launch_with(Some(json!({"a":[1,{"b":null}]})), Some("fb"), "background"),
            launch_with(Some(json!({})), None, "userInitiated"),
            launch_with(None, Some(""), "userInitiated"),
            launch_with(None, None, "userInitiated"),
        ] {
            let back: HostMsg = serde_json::from_str(&encode_host(&m)).unwrap();
            assert_eq!(back, m);
        }
        let v: Value = serde_json::from_str(&encode_host(&launch_with(Some(json!({"k":1})), Some("t"), "background"))).unwrap();
        assert_eq!(v["launchContext"], json!({"k":1}));
        assert_eq!(v["fallbackText"], "t");
        assert_eq!(v["environment"]["launchType"], "background");
    }

    #[test]
    fn launch_without_the_new_fields_still_parses() {
        let old = r#"{"type":"launch","entry":"/x/c.js","extension":"e","command":"c","title":"C","mode":"view","arguments":{},"preferences":{},
            "environment":{"extensionName":"e","commandName":"c","supportPath":"/s","assetsPath":"/a","isDevelopment":false,"raycastVersion":"1.0.0","launchType":"userInitiated"}}"#;
        assert_eq!(serde_json::from_str::<HostMsg>(old).unwrap(), {
            let mut m = launch_with(None, None, "userInitiated");
            if let HostMsg::Launch { mode, .. } = &mut m {
                *mode = "view".into();
            }
            m
        });
    }

    #[test]
    fn parses_runtime_messages() {
        let m = parse_runtime(r##"{"type":"render","depth":2,"tree":{"t":"#root","c":[{"t":"List","p":{"isLoading":true}}]}}"##).unwrap();
        match m {
            RuntimeMsg::Render { depth, tree } => {
                assert_eq!(depth, 2);
                assert_eq!(tree.c[0].t, "List");
                assert_eq!(tree.c[0].p["isLoading"], json!(true));
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            parse_runtime(r#"{"type":"toast","style":"failure","title":"Oops"}"#).unwrap(),
            RuntimeMsg::Toast { style: "failure".into(), title: "Oops".into(), message: String::new(), own_title: false }
        );
        assert_eq!(
            parse_runtime(r#"{"type":"call","id":3,"method":"clipboard.copy","params":{"text":"hi"}}"#).unwrap(),
            RuntimeMsg::Call { id: 3, method: "clipboard.copy".into(), params: json!({"text":"hi"}) }
        );
        assert_eq!(
            parse_runtime(r#"{"type":"hud","title":"Copied to Clipboard","ownTitle":true}"#).unwrap(),
            RuntimeMsg::Hud { title: "Copied to Clipboard".into(), own_title: true }
        );
        assert_eq!(
            parse_runtime(r#"{"type":"hud","title":"Done"}"#).unwrap(),
            RuntimeMsg::Hud { title: "Done".into(), own_title: false },
            "an extension's HUD carries no flag"
        );
        assert_eq!(parse_runtime(r#"{"type":"exit"}"#).unwrap(), RuntimeMsg::Exit);
        assert_eq!(parse_runtime(r#"{"type":"pop","depth":1}"#).unwrap(), RuntimeMsg::Pop { depth: 1 });
    }

    #[test]
    fn garbage_and_unknown_lines_are_errors_not_panics() {
        assert!(parse_runtime("").is_err());
        assert!(parse_runtime("hello world").is_err());
        assert!(parse_runtime(r#"{"type":"nope"}"#).is_err());
    }

    #[test]
    fn widget_frames_parse_into_typed_runtime_messages_and_round_trip() {
        let raw = r#"{"type":"widget","widget":"board","tree":{"t":"Widget.Status","p":{"isLoading":false,"title":"Ok"},"c":[]}}"#;
        let msg = parse_runtime(raw).unwrap();
        let RuntimeMsg::Widget { widget, tree } = &msg else { panic!("expected Widget, got {msg:?}") };
        assert_eq!(widget, "board");
        assert_eq!(tree.t, "Widget.Status");
        assert_eq!(tree.p["isLoading"], json!(false));
        let round: RuntimeMsg = serde_json::from_str(&serde_json::to_string(&msg).unwrap()).unwrap();
        assert_eq!(round, msg);

        let raw = r#"{"type":"widgetError","widget":"board","message":"boom"}"#;
        let msg = parse_runtime(raw).unwrap();
        assert_eq!(msg, RuntimeMsg::WidgetError { widget: "board".into(), message: "boom".into() });
        let round: RuntimeMsg = serde_json::from_str(&serde_json::to_string(&msg).unwrap()).unwrap();
        assert_eq!(round, msg);
        // malformed widget frames surface an error instead of panicking
        assert!(parse_runtime(r#"{"type":"widget","widget":"board"}"#).is_err());
        assert!(parse_runtime(r#"{"type":"widgetError","widget":"board"}"#).is_err());
        assert!(parse_runtime(r#"{"type":"widget","tree":{"t":"x"}}"#).is_err());
    }

    #[test]
    fn widget_launch_serializes_mode_widget_and_widget_name_and_round_trips() {
        let raw = r#"{"type":"launch","entry":"/x/w.js","extension":"e","command":"board","widget":"board","title":"Board","mode":"widget","arguments":{},"preferences":{"token":"t"},"environment":{"extensionName":"e","commandName":"board","supportPath":"/s","assetsPath":"/a","isDevelopment":false,"raycastVersion":"1.100.0","launchType":"background"}}"#;
        let m: HostMsg = serde_json::from_str(raw).unwrap();
        let v: Value = serde_json::from_str(&encode_host(&m)).unwrap();
        assert_eq!(v["type"], "launch");
        assert_eq!(v["mode"], "widget");
        assert_eq!(v["widget"], "board");
        assert_eq!(v["command"], "board");
        assert_eq!(v["environment"]["launchType"], "background");
        assert_eq!(v["environment"]["commandName"], "board");
        assert_eq!(serde_json::from_str::<HostMsg>(&encode_host(&m)).unwrap(), m);

        // without the widget field the old view/no-view JSON shape is unchanged
        let legacy = launch_with(None, None, "userInitiated");
        let v: Value = serde_json::from_str(&encode_host(&legacy)).unwrap();
        assert_eq!(v["mode"], "no-view");
        assert!(v.get("widget").is_none(), "command launches never grow a widget field");
    }
}
