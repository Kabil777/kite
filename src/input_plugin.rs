use crate::commands::{discover_input_plugin, InputPluginSpec};
#[cfg(feature = "gtk-ui")]
use gtk4::gdk;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

const PYTHON_INPUT_RUNNER: &str = r#"
import importlib.util, json, sys
from pathlib import Path
import plugin_api  # noqa: F401 - loaded from PYTHONPATH resolved by host

pkg_dir = Path(sys.argv[1]).resolve()
plugin_id = sys.argv[2]

pkg_name = f"_kite_input_{plugin_id}"
spec = importlib.util.spec_from_file_location(
    pkg_name, pkg_dir / "__init__.py", submodule_search_locations=[str(pkg_dir)]
)
plugin = importlib.util.module_from_spec(spec)
sys.modules[pkg_name] = plugin
spec.loader.exec_module(plugin)

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    req = json.loads(line)
    rid = req.get("id")
    method = req.get("method")
    params = req.get("params") or {}
    if method == "shutdown":
        break
    try:
        if method == "initialize":
            fn = getattr(plugin, "initialize_input", None)
            res = fn(params.get("config") or {}) if callable(fn) else {}
        elif method == "input_key":
            res = plugin.handle_input_key(params)
        elif method == "stage_changed":
            fn = getattr(plugin, "set_stage", None)
            res = fn(params) if callable(fn) else {"handled": False}
        elif method == "toggle_mode":
            fn = getattr(plugin, "toggle_mode", None)
            res = fn(params) if callable(fn) else {"handled": False}
        elif method == "set_register":
            fn = getattr(plugin, "set_register", None)
            res = fn(params) if callable(fn) else {"ok": True}
        else:
            raise ValueError(f"Unknown method: {method}")
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "result": res}) + "\n")
    except Exception as exc:
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "error": {"code": -32000, "message": str(exc)}}) + "\n")
    sys.stdout.flush()
"#;

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct InputCapabilities {
    #[serde(default)]
    pub fast_passthrough_insert: bool,
    #[serde(default)]
    pub escape_chord: String,
    #[serde(default = "default_true")]
    pub show_indicator: bool,
    #[serde(default = "default_true")]
    pub clipboard_sync: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct InputBadge {
    pub label: String,
    #[serde(default)]
    pub style: String,
    #[serde(default)]
    pub tooltip: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct InputKeyResponse {
    #[serde(default)]
    pub handled: bool,
    #[serde(default)]
    pub passthrough: bool,
    #[serde(default = "default_insert")]
    pub mode: String,
    #[serde(default)]
    pub cursor_style: Option<String>,
    #[serde(default)]
    pub badge: Option<InputBadge>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub cursor: Option<i32>,
    #[serde(default)]
    pub selection: Option<Vec<i32>>,
    #[serde(default)]
    pub suppress_change: Option<bool>,
    #[serde(default)]
    pub actions: Vec<Value>,
}

fn default_insert() -> String {
    "insert".to_string()
}

pub struct InputPluginClient {
    pub plugin_id: String,
    pub caps: InputCapabilities,
    pub current_mode: String,
    process: Child,
    stdin: ChildStdin,
    reader: BufReader<ChildStdout>,
    req_id: u64,
}

impl InputPluginClient {
    pub fn spawn_if_enabled(cfg: Option<&crate::config::KiteConfig>) -> Option<Self> {
        let spec = discover_input_plugin(cfg)?;
        Self::spawn_from_spec(&spec).ok()
    }

    pub fn spawn_from_spec(spec: &InputPluginSpec) -> Result<Self, String> {
        let mut cmd = if let Some(argv) = &spec.command {
            let mut c = Command::new(&argv[0]);
            if argv.len() > 1 {
                c.args(&argv[1..]);
            }
            if let Ok(pythonpath) = crate::commands::pythonpath_with_plugin_api(Some(&spec.package_dir)) {
                c.env("PYTHONPATH", pythonpath);
            }
            c
        } else {
            let venv_python = Path::new("/home/kabil/.local/share/kite/.venv/bin/python3");
            let python_bin = if venv_python.exists() {
                venv_python
            } else {
                Path::new("python3")
            };
            let pythonpath = crate::commands::pythonpath_with_plugin_api(Some(&spec.package_dir))?;
            let mut c = Command::new(python_bin);
            c.env("PYTHONPATH", pythonpath);
            c.args([
                "-u",
                "-c",
                PYTHON_INPUT_RUNNER,
                &spec.package_dir.to_string_lossy(),
                &spec.id,
            ]);
            c
        };

        let mut child = cmd
            .current_dir(&spec.package_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("Failed to spawn input plugin {}: {}", spec.id, e))?;

        let stdin = child.stdin.take().ok_or("Missing input plugin stdin")?;
        let stdout = child.stdout.take().ok_or("Missing input plugin stdout")?;

        let mut client = Self {
            plugin_id: spec.id.clone(),
            caps: InputCapabilities::default(),
            current_mode: "insert".to_string(),
            process: child,
            stdin,
            reader: BufReader::new(stdout),
            req_id: 0,
        };

        let init_val = client.call_method(
            "initialize",
            json!({
                "api_version": 2,
                "plugin_id": spec.id,
                "config": spec.config,
            }),
        )?;
        client.caps = serde_json::from_value(init_val).unwrap_or_default();
        Ok(client)
    }

    fn call_method(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.req_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": self.req_id,
            "method": method,
            "params": params,
        });
        let mut raw = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        raw.push('\n');
        self.stdin
            .write_all(raw.as_bytes())
            .map_err(|e| format!("Input plugin write failed: {}", e))?;
        self.stdin
            .flush()
            .map_err(|e| format!("Input plugin flush failed: {}", e))?;

        let mut line = String::new();
        self.reader
            .read_line(&mut line)
            .map_err(|e| format!("Input plugin read failed: {}", e))?;
        if line.trim().is_empty() {
            return Err("Empty input plugin response".to_string());
        }
        let resp: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if let Some(err) = resp.get("error") {
            return Err(format!("Input plugin error: {}", err));
        }
        Ok(resp.get("result").cloned().unwrap_or(json!({})))
    }

    pub fn should_fast_passthrough_named(
        &self,
        key_name: &str,
        key_char: Option<char>,
        ctrl: bool,
    ) -> bool {
        if self.current_mode != "insert" || !self.caps.fast_passthrough_insert {
            return false;
        }
        if key_name == "Escape" {
            return false;
        }
        if ctrl {
            if matches!(key_name, "bracketleft" | "[" | "w" | "W") {
                return false;
            }
            return true;
        }
        if !self.caps.escape_chord.is_empty() {
            if let Some(ch) = key_char {
                if self.caps.escape_chord.contains(ch) {
                    return false;
                }
            }
        }
        true
    }

    #[cfg(feature = "gtk-ui")]
    pub fn should_fast_passthrough(&self, key: gdk::Key, modifier: gdk::ModifierType) -> bool {
        if is_modifier_key(key) {
            return true;
        }
        let ctrl = modifier.contains(gdk::ModifierType::CONTROL_MASK);
        let name = if key == gdk::Key::Escape {
            "Escape".to_string()
        } else {
            key.name().map(|s| s.to_string()).unwrap_or_default()
        };
        self.should_fast_passthrough_named(&name, key.to_unicode(), ctrl)
    }

    pub fn send_input_key(&mut self, params: Value) -> Result<InputKeyResponse, String> {
        let val = self.call_method("input_key", params)?;
        let parsed: InputKeyResponse =
            serde_json::from_value(val).map_err(|e| format!("Invalid input_key response: {}", e))?;
        self.current_mode = parsed.mode.clone();
        Ok(parsed)
    }

    pub fn notify_stage(
        &mut self,
        stage_id: &str,
        is_grid: bool,
        text: &str,
        cursor: i32,
    ) -> Result<InputKeyResponse, String> {
        let val = self.call_method(
            "stage_changed",
            json!({
                "stage_id": stage_id,
                "is_grid": is_grid,
                "text": text,
                "cursor": cursor,
            }),
        )?;
        let parsed: InputKeyResponse =
            serde_json::from_value(val).map_err(|e| format!("Invalid stage response: {}", e))?;
        self.current_mode = parsed.mode.clone();
        Ok(parsed)
    }

    pub fn toggle_mode(
        &mut self,
        stage_id: &str,
        is_grid: bool,
        text: &str,
        cursor: i32,
    ) -> Result<InputKeyResponse, String> {
        let payload = json!({
            "stage_id": stage_id,
            "is_grid": is_grid,
            "text": text,
            "cursor": cursor,
        });
        let val = self.call_method("toggle_mode", payload)?;
        let parsed: InputKeyResponse =
            serde_json::from_value(val).map_err(|e| format!("Invalid toggle_mode response: {}", e))?;
        self.current_mode = parsed.mode.clone();
        Ok(parsed)
    }

    pub fn set_register(&mut self, reg: &str, value: &str) {
        let _ = self.call_method("set_register", json!({ "register": reg, "value": value }));
    }

    pub fn shutdown(&mut self) {
        let req = json!({ "jsonrpc": "2.0", "method": "shutdown" });
        if let Ok(mut s) = serde_json::to_string(&req) {
            s.push('\n');
            let _ = self.stdin.write_all(s.as_bytes());
            let _ = self.stdin.flush();
        }
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Drop for InputPluginClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(feature = "gtk-ui")]
pub fn is_modifier_key(key: gdk::Key) -> bool {
    matches!(
        key,
        gdk::Key::Shift_L
            | gdk::Key::Shift_R
            | gdk::Key::Control_L
            | gdk::Key::Control_R
            | gdk::Key::Alt_L
            | gdk::Key::Alt_R
            | gdk::Key::Meta_L
            | gdk::Key::Meta_R
            | gdk::Key::Super_L
            | gdk::Key::Super_R
            | gdk::Key::Hyper_L
            | gdk::Key::Hyper_R
            | gdk::Key::Caps_Lock
            | gdk::Key::Num_Lock
            | gdk::Key::Scroll_Lock
            | gdk::Key::ISO_Level3_Shift
            | gdk::Key::ISO_Level5_Shift
            | gdk::Key::Mode_switch
    )
}

#[cfg(feature = "gtk-ui")]
pub fn gdk_key_to_name(key: gdk::Key, modifier: gdk::ModifierType) -> (String, Vec<&'static str>) {
    if is_modifier_key(key) {
        return (String::new(), Vec::new());
    }
    let mut mods = Vec::new();
    let ctrl = modifier.contains(gdk::ModifierType::CONTROL_MASK);
    let alt = modifier.contains(gdk::ModifierType::ALT_MASK);
    if ctrl {
        mods.push("ctrl");
    }
    if alt {
        mods.push("alt");
    }
    if modifier.contains(gdk::ModifierType::SHIFT_MASK) {
        mods.push("shift");
    }

    let name = match key {
        gdk::Key::Escape => "Escape".to_string(),
        gdk::Key::Return | gdk::Key::KP_Enter => "Return".to_string(),
        gdk::Key::BackSpace => "BackSpace".to_string(),
        gdk::Key::Tab => "Tab".to_string(),
        gdk::Key::ISO_Left_Tab => "ISO_Left_Tab".to_string(),
        gdk::Key::Up => "Up".to_string(),
        gdk::Key::Down => "Down".to_string(),
        gdk::Key::Left => "Left".to_string(),
        gdk::Key::Right => "Right".to_string(),
        _ if ctrl || alt => match key.name().as_deref() {
            Some("bracketleft") => "[".to_string(),
            Some(other) => other.to_string(),
            None => String::new(),
        },
        _ => match key.to_unicode() {
            Some(ch) if !ch.is_control() => ch.to_string(),
            _ => key.name().map(|s| s.to_string()).unwrap_or_default(),
        },
    };
    (name, mods)
}

#[cfg(test)]
mod tests {
    use super::{InputKeyResponse, InputPluginClient};
    use crate::commands::InputPluginSpec;

    #[test]
    fn test_parse_input_key_response() {
        let raw = serde_json::json!({
            "handled": true,
            "passthrough": false,
            "mode": "normal",
            "badge": { "label": "NORMAL", "style": "normal" },
            "text": "hello",
            "cursor": 2,
            "selection": [2, 3],
            "suppress_change": true,
            "actions": [{ "type": "move_selection", "delta": 1 }]
        });
        let resp: InputKeyResponse = serde_json::from_value(raw).unwrap();
        assert!(resp.handled);
        assert_eq!(resp.mode, "normal");
        assert_eq!(resp.badge.unwrap().label, "NORMAL");
        assert_eq!(resp.cursor, Some(2));
        assert_eq!(resp.selection, Some(vec![2, 3]));
        assert_eq!(resp.suppress_change, Some(true));
        assert_eq!(resp.actions.len(), 1);
    }

    #[test]
    fn test_spawn_generic_input_plugin_roundtrip() {
        let tmp_dir = std::env::temp_dir().join("kite-test-generic-input-plugin");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        std::fs::write(
            tmp_dir.join("plugin.json"),
            r#"{"id":"mock_input","name":"Mock Input","api_version":2,"role":"input","entry":"__init__.py"}"#,
        )
        .unwrap();
        std::fs::write(
            tmp_dir.join("__init__.py"),
            r#"
import plugin_api

_state = {"mode": "insert", "escape_chord": ""}

def initialize_input(config):
    _state["escape_chord"] = str(config.get("escape_chord", ""))
    return {"fast_passthrough_insert": True, "escape_chord": _state["escape_chord"]}

def set_stage(params):
    sid = params.get("stage_id", "root")
    text = str(params.get("text", ""))
    mode = "nav" if sid == "grid_stage" else "insert"
    _state["mode"] = mode
    return {
        "handled": True,
        "passthrough": False,
        "mode": mode,
        "cursor_style": "block" if mode == "nav" else "caret",
        "badge": {"label": "NAV" if mode == "nav" else "INS", "style": mode, "tooltip": f"Mock: {mode}"},
        "cursor": 0 if mode == "nav" else len(text),
        "actions": [],
    }

def toggle_mode(params):
    _state["mode"] = "insert" if _state["mode"] == "nav" else "nav"
    m = _state["mode"]
    return {
        "handled": True,
        "passthrough": False,
        "mode": m,
        "cursor_style": "block" if m == "nav" else "caret",
        "badge": {"label": "NAV" if m == "nav" else "INS", "style": m, "tooltip": f"Mock: {m}"},
        "cursor": 0,
        "actions": [],
    }

def handle_input_key(params):
    key = params.get("key", "")
    text = str(params.get("text", ""))
    if key == "Escape":
        _state["mode"] = "nav"
        return {
            "handled": True,
            "passthrough": False,
            "mode": "nav",
            "cursor_style": "block",
            "badge": {"label": "NAV", "style": "nav", "tooltip": "Mock: nav"},
            "cursor": max(0, len(text) - 1),
            "actions": [],
        }
    if _state["mode"] == "nav" and key == "v":
        _state["mode"] = "select"
        return {
            "handled": True,
            "passthrough": False,
            "mode": "select",
            "cursor_style": "selection",
            "badge": {"label": "SEL", "style": "select"},
            "cursor": 0,
            "selection": [0, min(len(text), 2)],
            "actions": [],
        }
    return {"handled": False, "passthrough": True, "mode": _state["mode"], "actions": []}
"#,
        )
        .unwrap();

        let spec = InputPluginSpec {
            id: "mock_input".to_string(),
            package_dir: tmp_dir.clone(),
            command: None,
            config: serde_json::json!({ "escape_chord": "jk" }),
        };
        let mut client = InputPluginClient::spawn_from_spec(&spec).expect("spawn mock input worker");
        assert!(client.caps.fast_passthrough_insert);
        assert_eq!(client.caps.escape_chord, "jk");

        let st = client.notify_stage("root", false, "hello", 5).unwrap();
        assert_eq!(st.mode, "insert");
        assert_eq!(st.cursor_style.as_deref(), Some("caret"));

        let grid_st = client.notify_stage("grid_stage", true, "", 0).unwrap();
        assert_eq!(grid_st.mode, "nav");
        assert_eq!(grid_st.cursor_style.as_deref(), Some("block"));
        assert_eq!(
            grid_st.badge.as_ref().and_then(|b| b.tooltip.as_deref()),
            Some("Mock: nav")
        );

        let toggled = client.toggle_mode("grid_stage", true, "abc", 1).unwrap();
        assert_eq!(toggled.mode, "insert");
        assert_eq!(toggled.cursor_style.as_deref(), Some("caret"));

        let esc = client
            .send_input_key(serde_json::json!({
                "key": "Escape",
                "modifiers": [],
                "text": "hello",
                "cursor": 5,
                "stage_id": "root",
                "is_grid": false,
            }))
            .unwrap();
        assert_eq!(esc.mode, "nav");
        assert_eq!(esc.cursor_style.as_deref(), Some("block"));
        assert_eq!(esc.cursor, Some(4));

        let sel = client
            .send_input_key(serde_json::json!({
                "key": "v",
                "modifiers": [],
                "text": "hello",
                "cursor": 0,
                "stage_id": "root",
                "is_grid": false,
            }))
            .unwrap();
        assert_eq!(sel.mode, "select");
        assert_eq!(sel.cursor_style.as_deref(), Some("selection"));
        assert_eq!(sel.selection, Some(vec![0, 2]));

        drop(client);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
