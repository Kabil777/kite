use crate::config::KiteConfig;
use crate::model::ResultItem;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::Duration;

fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

fn null_default_icon<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?
        .filter(|s| !s.is_empty())
        .unwrap_or_else(default_icon))
}

fn null_default_kind<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?
        .filter(|s| !s.is_empty())
        .unwrap_or_else(default_kind))
}

fn null_default_status<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ok".to_string()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendResultDto {
    pub id: String,
    pub title: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub subtitle: String,
    #[serde(default = "default_icon", deserialize_with = "null_default_icon")]
    pub icon: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub glyph: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub keywords: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub expression: String,
    #[serde(default = "default_kind", deserialize_with = "null_default_kind")]
    pub kind: String,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default, deserialize_with = "null_as_default")]
    pub tag: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub push: bool,
    #[serde(default)]
    pub preview: Option<serde_json::Value>,
}

fn default_icon() -> String {
    "accessories-calculator".to_string()
}
fn default_kind() -> String {
    "copy".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginMenuActionDto {
    pub id: String,
    pub title: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub glyph: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub shortcut: String,
    pub action_type: String,
    #[serde(default)]
    pub action_value: serde_json::Value,
    #[serde(default, deserialize_with = "null_as_default")]
    pub push: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CatalogSurfaceDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_width: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_height: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_search: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_footer: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_style: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BackendQueryResult {
    pub items: Vec<ResultItem>,
    #[serde(default)]
    pub actions: Vec<PluginMenuActionDto>,
    #[serde(default)]
    pub filters: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<CatalogSurfaceDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendResponse {
    #[serde(default = "default_status_ok", deserialize_with = "null_default_status")]
    pub status: String,
    #[serde(rename = "type", default, deserialize_with = "null_as_default")]
    pub response_type: String,
    #[serde(default)]
    pub plugin_id: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub results: Vec<BackendResultDto>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub actions: Vec<PluginMenuActionDto>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub filters: Vec<String>,
    #[serde(default)]
    pub catalog: Option<CatalogSurfaceDto>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub nodes: Vec<serde_json::Value>,
    #[serde(default)]
    pub error: Option<String>,
}

fn default_status_ok() -> String {
    "ok".to_string()
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PluginEventOutcome {
    Ok,
    View {
        results: Vec<ResultItem>,
        error: Option<String>,
        toast: Option<String>,
        actions: Vec<PluginMenuActionDto>,
        filters: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        catalog: Option<CatalogSurfaceDto>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        nodes: Vec<serde_json::Value>,
    },
    Toast {
        title: String,
        body: String,
        is_error: bool,
    },
}

#[derive(Debug, Deserialize)]
struct CoreOutput {
    #[serde(default, deserialize_with = "null_as_default")]
    results: Vec<BackendResultDto>,
    #[serde(default)]
    error: Option<String>,
}

fn kite_python() -> String {
    let venv = Path::new("/home/kabil/.local/share/kite/.venv/bin/python");
    if venv.exists() {
        venv.to_string_lossy().to_string()
    } else {
        "python3".to_string()
    }
}

fn kite_root() -> &'static str {
    "/home/kabil/.local/share/kite"
}

fn kind_to_type_label(kind: &str, id: &str, tag: &str) -> String {
    if !tag.is_empty() {
        return tag.to_string();
    }
    if id.starts_with("web:") {
        return "Web Search".to_string();
    }
    match kind {
        "app" => "Application",
        "mode" | "plugin" => "Plugin",
        "web" => "Web Search",
        "copy" => "Copy",
        "clip" => "Clipboard",
        "directory" => "Folder",
        "focus" => "Window",
        "open" => "Open",
        "exec" => "Command",
        _ => "",
    }
    .to_string()
}

fn map_dto(r: BackendResultDto) -> ResultItem {
    let val_str = match &r.value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    };
    let type_label = kind_to_type_label(&r.kind, &r.id, &r.tag);
    ResultItem {
        id: r.id,
        title: r.title,
        subtitle: r.subtitle,
        icon: r.icon,
        glyph: r.glyph,
        keywords: r.keywords,
        expression: r.expression,
        type_label,
        action_type: r.kind,
        action_value: val_str,
        is_favorite: false,
        is_header: false,
        push: r.push,
        preview: r.preview,
    }
}

fn call_core_json(payload: &serde_json::Value) -> Result<CoreOutput, String> {
    let mut child = Command::new(kite_python())
        .args(["-m", "main.core"])
        .current_dir(kite_root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn kite core: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        let data = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
        stdin.write_all(&data).map_err(|e| e.to_string())?;
    }

    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if output.stdout.is_empty() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(if err.is_empty() {
            "Backend returned empty output".to_string()
        } else {
            err.trim().to_string()
        });
    }

    let parsed: CoreOutput = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Invalid backend JSON: {}", e))?;
    if let Some(err) = parsed.error {
        return Err(err);
    }
    Ok(parsed)
}

pub fn copy_text_clipboard(text: &str) {
    if let Ok(mut child) = Command::new("wl-copy")
        .args(["--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
        return;
    }

    if let Ok(mut child) = Command::new("xclip")
        .args(["-selection", "clipboard", "-in"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }
}

pub fn read_text_clipboard() -> Option<String> {
    if let Ok(out) = Command::new("wl-paste")
        .args(["--no-newline"])
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            return Some(String::from_utf8_lossy(&out.stdout).to_string());
        }
    }
    if let Ok(out) = Command::new("xclip")
        .args(["-selection", "clipboard", "-o"])
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            return Some(String::from_utf8_lossy(&out.stdout).to_string());
        }
    }
    None
}

pub fn is_backend_query_for_providers(
    providers: &[crate::commands::InlineProvider],
    q: &str,
) -> bool {
    is_backend_query(q) || !crate::commands::match_inline_providers(providers, q).is_empty()
}

pub fn is_backend_query(q: &str) -> bool {
    let t = q.trim();
    t.starts_with('?') || t.starts_with("plugin:")
}

pub fn resolve_howto_plugin_id(
    active_stage_pid: Option<&str>,
    selected: Option<&ResultItem>,
) -> Option<String> {
    let Some(pid) = active_stage_pid else {
        return selected
            .filter(|it| it.action_type == "plugin" && !it.action_value.is_empty())
            .map(|it| it.action_value.clone());
    };
    if let Some(detail_pid) = pid.strip_prefix("mp_detail:") {
        return (!detail_pid.is_empty()).then(|| detail_pid.to_string());
    }
    if pid == "marketplace" {
        return selected
            .filter(|it| it.action_type == "mp_plugin" && !it.action_value.is_empty())
            .map(|it| it.action_value.clone());
    }
    Some(pid.to_string())
}

pub fn run_core_action(kind: &str, value: &str) -> Result<(), String> {
    if kind == "clip" {
        let cfg = crate::config::load_config();
        if cfg.clipboard.backend.eq_ignore_ascii_case("cliphist") {
            return crate::native_plugins::copy_clip_entry(value);
        }
        return crate::clipboard::copy_item(value);
    }
    if kind == "focus" {
        match crate::native_plugins::focus_window_native(value) {
            Ok(()) => return Ok(()),
            Err(e) if e == "FALLBACK_PYTHON" => {}
            Err(e) => return Err(e),
        }
    }
    let req = serde_json::json!({
        "kind": kind,
        "value": value,
        "copy_command": "auto",
    });
    call_core_json(&req).map(|_| ())
}

#[derive(Debug, Clone)]
pub struct ClipPreview {
    pub content_type: String,
    pub preview_text: String,
    pub image_png: Option<Vec<u8>>,
    pub dimensions: Option<String>,
    pub size: usize,
}

pub fn query_clip_preview(clip_id: &str) -> Result<ClipPreview, String> {
    crate::native_plugins::query_clip_preview(clip_id)
}

fn query_web(subquery: &str, cfg: &KiteConfig) -> Result<Vec<ResultItem>, String> {
    let q = subquery.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }

    let script = r#"
import json, sys, urllib.request
from urllib.parse import urlencode
q = sys.argv[1]
limit = int(sys.argv[2])
out = [{
    'id': 'web:raw',
    'title': 'Search Google',
    'subtitle': q,
    'icon': 'web-browser',
    'kind': 'web',
    'value': q,
    'glyph': '\uf1a0',
}]
try:
    url = 'https://suggestqueries.google.com/complete/search?' + urlencode({'client': 'firefox', 'q': q})
    req = urllib.request.Request(url, headers={'User-Agent': 'Mozilla/5.0'})
    with urllib.request.urlopen(req, timeout=1.5) as r:
        data = json.loads(r.read().decode('utf-8'))
        vals = data[1] if isinstance(data, list) and len(data) > 1 and isinstance(data[1], list) else []
        for s in vals[:limit]:
            if isinstance(s, str) and s != q:
                out.append({
                    'id': 'web:suggestion:' + s,
                    'title': s,
                    'subtitle': 'Google suggestion',
                    'icon': 'system-search',
                    'kind': 'web',
                    'value': s,
                    'glyph': '\uf002',
                })
except Exception:
    pass
print(json.dumps(out))
"#;

    let output = Command::new(kite_python())
        .args(["-c", script, q, "8"])
        .current_dir(kite_root())
        .output()
        .map_err(|e| e.to_string())?;

    if output.status.success() && !output.stdout.is_empty() {
        if let Ok(dtos) = serde_json::from_slice::<Vec<BackendResultDto>>(&output.stdout) {
            return Ok(dtos.into_iter().map(map_dto).collect());
        }
    }

    let _ = cfg;
    Ok(crate::ranking::make_web_fallback_items(q, false))
}

fn plugin_dir_candidates(plugin_id: &str) -> Vec<std::path::PathBuf> {
    if plugin_id.is_empty()
        || plugin_id == "."
        || plugin_id.contains("..")
        || plugin_id.contains('/')
        || plugin_id.contains('\\')
    {
        return Vec::new();
    }
    let mut candidates = Vec::new();
    if let Some(cfg_dir) = dirs::config_dir() {
        candidates.push(cfg_dir.join("kite/plugin").join(plugin_id));
    }
    if let Some(data_dir) = dirs::data_dir() {
        candidates.push(data_dir.join("kite/plugins").join(plugin_id));
    }
    candidates
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkerProtocol {
    Ndjson,
    JsonRpc,
}

fn resolve_manifest_entrypoint(plugin_dir: &Path) -> Option<(Vec<String>, WorkerProtocol)> {
    let raw = std::fs::read_to_string(plugin_dir.join("plugin.json")).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let id = val
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| plugin_dir.file_name().and_then(|n| n.to_str()))
        .unwrap_or("plugin")
        .to_string();

    if let Some(v) = val.get("entrypoint").or_else(|| val.get("command")) {
        let proto = if val.get("entrypoint").is_some() {
            WorkerProtocol::Ndjson
        } else {
            WorkerProtocol::JsonRpc
        };
        let mut parts: Vec<String> = match v {
            serde_json::Value::String(s) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    return None;
                }
                vec![trimmed.to_string()]
            }
            serde_json::Value::Array(arr) => {
                let out: Vec<String> = arr
                    .iter()
                    .filter_map(|x| x.as_str().map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                if out.is_empty() {
                    return None;
                }
                out
            }
            _ => return None,
        };
        if parts[0] == "python3" || parts[0] == "python" {
            parts[0] = kite_python();
        } else if !parts[0].contains("..") {
            let candidate = plugin_dir.join(&parts[0]);
            if candidate.is_file() {
                parts[0] = candidate.to_string_lossy().to_string();
            }
        }
        return Some((parts, proto));
    }

    if let Some(raw_sdk) = val.get("sdk").and_then(|v| v.as_str()) {
        if let Ok(lang) = crate::sdk::normalize_lang(raw_sdk) {
            match lang {
                "go" | "rust" | "zig" => {
                    let local_bin = plugin_dir.join(&id);
                    let target = if local_bin.is_file() {
                        local_bin
                    } else {
                        crate::catalog::managed_bin_root().join(&id)
                    };
                    return Some((vec![target.to_string_lossy().to_string()], WorkerProtocol::Ndjson));
                }
                "python" => {
                    return Some((
                        vec![kite_python(), "-m".to_string(), "plugin_api".to_string()],
                        WorkerProtocol::Ndjson,
                    ));
                }
                _ => {}
            }
        }
    }

    if plugin_dir.join("__init__.py").is_file() {
        return Some((
            vec![kite_python(), "-m".to_string(), "plugin_api".to_string()],
            WorkerProtocol::Ndjson,
        ));
    }
    None
}

fn find_plugin_dir(plugin_id: &str) -> Option<std::path::PathBuf> {
    plugin_dir_candidates(plugin_id)
        .into_iter()
        .find(|p| p.join("plugin.json").is_file() && resolve_manifest_entrypoint(p).is_some())
}

fn plugin_howto_path_in_dirs(dirs: &[std::path::PathBuf]) -> Option<std::path::PathBuf> {
    dirs.iter().find_map(|p| {
        let howto = p.join("HOWTO.md");
        (p.join("plugin.json").is_file() && howto.is_file()).then_some(howto)
    })
}

/// Resolve the strict `HOWTO.md` path for a plugin stage, if present.
pub fn plugin_howto_path(plugin_id: &str) -> Option<std::path::PathBuf> {
    let candidates = plugin_dir_candidates(plugin_id);
    plugin_howto_path_in_dirs(&candidates)
}

/// Load `HOWTO.md` markdown content for a plugin stage, if present.
pub fn load_plugin_howto(plugin_id: &str) -> Option<String> {
    let path = plugin_howto_path(plugin_id)?;
    std::fs::read_to_string(path).ok()
}

struct Api2Worker {
    plugin_id: String,
    plugin_dir: PathBuf,
    protocol: WorkerProtocol,
    rpc_seq: u64,
    child: Child,
    stdin: ChildStdin,
    stdout_rx: mpsc::Receiver<Result<String, String>>,
}

impl Drop for Api2Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn normalize_jsonrpc_action(
    plugin_id: &str,
    id: &str,
    act: Option<&serde_json::Value>,
) -> (String, serde_json::Value, bool) {
    let Some(a) = act.and_then(|v| v.as_object()) else {
        return ("noop".to_string(), serde_json::Value::String(String::new()), false);
    };
    let mut kind = a.get("type").and_then(|v| v.as_str()).unwrap_or("noop").to_string();
    let mut val = a.get("value").cloned().unwrap_or_else(|| serde_json::Value::String(String::new()));
    let push = a.get("push").and_then(|v| v.as_bool()).unwrap_or(false);
    if kind == "activate" {
        kind = "plugin_action".to_string();
        val = serde_json::json!({"result_id": id, "value": val});
    } else if kind == "clipboard" {
        kind = "clip".to_string();
    }
    let _ = plugin_id;
    (kind, val, push)
}

fn normalize_jsonrpc_view(plugin_id: &str, data: &serde_json::Value, is_event: bool) -> serde_json::Value {
    let mut rows = Vec::new();
    if let Some(arr) = data.get("results").and_then(|v| v.as_array()) {
        for r in arr.iter().take(240) {
            let raw_id = r.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let (kind, val, push) = normalize_jsonrpc_action(plugin_id, raw_id, r.get("action"));
            rows.push(serde_json::json!({
                "id": format!("plugin:{}:{}", plugin_id, raw_id),
                "title": r.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                "subtitle": r.get("subtitle").and_then(|v| v.as_str()).unwrap_or(""),
                "icon": r.get("icon").and_then(|v| v.as_str()).unwrap_or("application-x-executable"),
                "glyph": r.get("glyph").and_then(|v| v.as_str()).unwrap_or(""),
                "keywords": r.get("keywords").and_then(|v| v.as_str()).unwrap_or(""),
                "expression": "",
                "kind": kind,
                "value": val,
                "tag": r.get("tag").and_then(|v| v.as_str()).unwrap_or(""),
                "push": push,
                "preview": r.get("preview").cloned(),
            }));
        }
    }
    let mut actions = Vec::new();
    if let Some(arr) = data.get("actions").and_then(|v| v.as_array()) {
        for ma in arr {
            let maid = ma.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let (akind, aval, apush) = normalize_jsonrpc_action(plugin_id, maid, ma.get("action"));
            actions.push(serde_json::json!({
                "id": maid,
                "title": ma.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                "glyph": ma.get("glyph").and_then(|v| v.as_str()).unwrap_or(""),
                "shortcut": ma.get("shortcut").and_then(|v| v.as_str()).unwrap_or(""),
                "action_type": akind,
                "action_value": aval,
                "push": apush,
            }));
        }
    }
    let cat = data.get("catalog").cloned().unwrap_or(serde_json::Value::Null);
    let filters = cat
        .get("filters")
        .cloned()
        .unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
    let nodes = data
        .get("nodes")
        .cloned()
        .unwrap_or_else(|| serde_json::Value::Array(Vec::new()));
    let toast_text = data.get("toast").and_then(|t| {
        let title = t.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let msg = t.get("message").or_else(|| t.get("body")).and_then(|v| v.as_str()).unwrap_or("");
        if title.is_empty() && msg.is_empty() {
            None
        } else if msg.is_empty() {
            Some(title.to_string())
        } else {
            Some(format!("{}: {}", title, msg))
        }
    });
    let mut obj = serde_json::json!({
        "status": "ok",
        "results": rows,
        "nodes": nodes,
        "actions": actions,
        "filters": filters,
        "catalog": if cat.is_object() { cat } else { serde_json::Value::Null },
        "error": data.get("error").cloned().unwrap_or(serde_json::Value::Null),
        "toast": toast_text,
    });
    if is_event {
        obj["type"] = serde_json::Value::String("view".to_string());
    }
    obj
}

impl Api2Worker {
    fn spawn(plugin_id: &str, plugin_dir: &Path) -> Result<Self, String> {
        let (mut argv, protocol) = resolve_manifest_entrypoint(plugin_dir)
            .ok_or_else(|| format!("Plugin {} has no valid entrypoint", plugin_id))?;
        let managed_bin = crate::catalog::managed_bin_root();
        let needs_compile = (!Path::new(&argv[0]).is_file()
            && (argv[0].starts_with("./")
                || argv[0].contains('/')
                || Path::new(&argv[0]).starts_with(&managed_bin)))
            && !matches!(argv[0].as_str(), "sh" | "python" | "python3");
        if needs_compile {
            let target_path = if Path::new(&argv[0]).is_absolute() {
                PathBuf::from(&argv[0])
            } else {
                plugin_dir.join(&argv[0])
            };
            if !target_path.is_file() {
                if let Ok(raw) = std::fs::read_to_string(plugin_dir.join("plugin.json")) {
                    if let Ok(manifest_val) = serde_json::from_str::<serde_json::Value>(&raw) {
                        let out_dir = if target_path.starts_with(&managed_bin) {
                            Some(managed_bin.as_path())
                        } else {
                            None
                        };
                        if let Some(built) = crate::catalog::compile_plugin_in_staging(
                            plugin_dir,
                            out_dir,
                            plugin_id,
                            &manifest_val,
                            false,
                        )? {
                            argv[0] = built.to_string_lossy().to_string();
                        }
                    }
                }
            } else {
                argv[0] = target_path.to_string_lossy().to_string();
            }
        }
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..])
            .current_dir(plugin_dir)
            .env("KITE_PLUGIN_ID", plugin_id)
            .env("KITE_PLUGIN_DIR", plugin_dir)
            .env("KITE_SDK_DIR", crate::sdk::sdk_root_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        if let Ok(pythonpath) = crate::commands::pythonpath_with_plugin_api(Some(plugin_dir)) {
            cmd.env("PYTHONPATH", pythonpath);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn plugin worker {}: {}", plugin_id, e))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| format!("Plugin {} stdin unavailable", plugin_id))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| format!("Plugin {} stdout unavailable", plugin_id))?;

        let (tx, rx) = mpsc::channel::<Result<String, String>>();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) => {
                        let _ = tx.send(Err("Plugin worker closed stdout".to_string()));
                        break;
                    }
                    Ok(_) => {
                        if tx.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e.to_string()));
                        break;
                    }
                }
            }
        });

        let mut worker = Self {
            plugin_id: plugin_id.to_string(),
            plugin_dir: plugin_dir.to_path_buf(),
            protocol,
            rpc_seq: 1,
            child,
            stdin,
            stdout_rx: rx,
        };

        if worker.protocol == WorkerProtocol::JsonRpc {
            let init = serde_json::json!({
                "jsonrpc": "2.0",
                "id": worker.rpc_seq,
                "method": "initialize",
                "params": {
                    "api_version": 2,
                    "wire_version": 1,
                    "plugin_id": plugin_id,
                    "config": {}
                }
            });
            worker.rpc_seq += 1;
            let _ = worker.send_raw_line(&init, None)?;
        }
        Ok(worker)
    }

    fn kill_and_reap(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    fn send_raw_line(
        &mut self,
        req: &serde_json::Value,
        timeout: Option<Duration>,
    ) -> Result<String, String> {
        let mut payload = serde_json::to_string(req).map_err(|e| e.to_string())?;
        payload.push('\n');
        self.stdin
            .write_all(payload.as_bytes())
            .map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())?;

        match timeout {
            Some(dur) => match self.stdout_rx.recv_timeout(dur) {
                Ok(res) => res,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.kill_and_reap();
                    Err(format!("Plugin {} timed out", self.plugin_id))
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    Err("Plugin worker closed stdout".to_string())
                }
            },
            None => match self.stdout_rx.recv() {
                Ok(res) => res,
                Err(_) => Err("Plugin worker closed stdout".to_string()),
            },
        }
    }

    fn call_once(
        &mut self,
        req: &serde_json::Value,
        timeout: Option<Duration>,
    ) -> Result<String, String> {
        if self.protocol == WorkerProtocol::Ndjson {
            return self.send_raw_line(req, timeout);
        }

        let op = req.get("op").and_then(|v| v.as_str()).unwrap_or("search");
        let seq = self.rpc_seq;
        self.rpc_seq += 1;
        let is_event = op == "event";
        let rpc_req = if is_event {
            let rid = req.get("result_id").and_then(|v| v.as_str()).unwrap_or("");
            let ev_name = req
                .get("event")
                .and_then(|v| v.as_str())
                .unwrap_or(if rid == "catalog" { "filter" } else { "activate" });
            let mut payload = serde_json::json!({
                "value": req.get("value").cloned().unwrap_or(serde_json::Value::Null),
                "query": req.get("query").and_then(|v| v.as_str()).unwrap_or(""),
            });
            if let Some(inputs) = req.get("inputs") {
                payload["inputs"] = inputs.clone();
            }
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": seq,
                "method": "handle_event",
                "params": {
                    "event": {
                        "node_id": rid,
                        "name": ev_name,
                        "payload": payload,
                    },
                    "settings": req.get("settings").cloned().unwrap_or_else(|| serde_json::json!({})),
                }
            })
        } else {
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": seq,
                "method": "search",
                "params": {
                    "query": req.get("query").and_then(|v| v.as_str()).unwrap_or(""),
                    "settings": req.get("settings").cloned().unwrap_or_else(|| serde_json::json!({})),
                }
            })
        };

        let raw = self.send_raw_line(&rpc_req, timeout)?;
        let val: serde_json::Value =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid JSON-RPC output: {}", e))?;
        if let Some(err) = val.get("error") {
            let msg = err
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("Plugin JSON-RPC error");
            return Ok(serde_json::json!({"status": "error", "type": "toast", "title": "Plugin Error", "body": msg, "is_error": true, "error": msg}).to_string());
        }
        let result = val.get("result").cloned().unwrap_or_else(|| serde_json::json!({}));
        let rkind = result.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let data = result.get("data").cloned().unwrap_or(result.clone());
        let translated = match rkind {
            "toast" => {
                let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("Notice");
                let body = data.get("message").or_else(|| data.get("body")).and_then(|v| v.as_str()).unwrap_or("");
                let tone = data.get("tone").and_then(|v| v.as_str()).unwrap_or("info");
                serde_json::json!({
                    "type": "toast",
                    "title": title,
                    "body": body,
                    "is_error": tone == "error",
                })
            }
            "view" => normalize_jsonrpc_view(&self.plugin_id, &data, is_event),
            _ => serde_json::json!({"type": "ok"}),
        };
        Ok(translated.to_string())
    }
}

type WorkerSlot = Arc<Mutex<Option<Api2Worker>>>;

fn api2_workers() -> &'static Mutex<HashMap<String, WorkerSlot>> {
    static WORKERS: OnceLock<Mutex<HashMap<String, WorkerSlot>>> = OnceLock::new();
    WORKERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn call_api2_worker_with_timeout(
    plugin_id: &str,
    plugin_dir: &Path,
    req: &serde_json::Value,
    timeout: Option<Duration>,
) -> Result<String, String> {
    // Only lock the global worker map briefly to get/create this plugin's slot so
    // parallel inline fan-out can spawn and call distinct plugins concurrently.
    let worker_arc = {
        let mut map = api2_workers().lock().map_err(|_| "Worker lock poisoned".to_string())?;
        map.entry(plugin_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(None)))
            .clone()
    };

    let mut slot = worker_arc.lock().map_err(|_| "Plugin worker lock poisoned".to_string())?;
    let needs_spawn = match slot.as_mut() {
        Some(w) => w.plugin_dir != plugin_dir || w.child.try_wait().ok().flatten().is_some(),
        None => true,
    };
    if needs_spawn {
        *slot = Some(Api2Worker::spawn(plugin_id, plugin_dir)?);
    }

    let first_attempt = slot.as_mut().unwrap().call_once(req, timeout);
    match first_attempt {
        Ok(line) => Ok(line),
        Err(err) => {
            if timeout.is_some() {
                // On bounded inline calls, evict failed/timed-out worker immediately instead of blocking on retry.
                if let Some(mut old) = slot.take() {
                    old.kill_and_reap();
                }
                return Err(err);
            }
            if let Some(mut old) = slot.take() {
                old.kill_and_reap();
            }
            let mut respawned = Api2Worker::spawn(plugin_id, plugin_dir)?;
            let res = respawned.call_once(req, None);
            if res.is_ok() {
                *slot = Some(respawned);
            } else {
                respawned.kill_and_reap();
            }
            res
        }
    }
}

fn call_api2_worker(
    plugin_id: &str,
    plugin_dir: &Path,
    req: &serde_json::Value,
) -> Result<String, String> {
    call_api2_worker_with_timeout(plugin_id, plugin_dir, req, None)
}

fn run_api2_inline_in_dir(
    provider: &crate::commands::InlineProvider,
    plugin_dir: &Path,
    query: &str,
    cfg: &KiteConfig,
    timeout: Duration,
) -> Option<Vec<ResultItem>> {
    let (enabled, settings_val) =
        crate::config::effective_plugin_config(&provider.plugin_id, plugin_dir, Some(cfg));
    if !enabled {
        return None;
    }

    let req = serde_json::json!({
        "op": "inline",
        "query": query,
        "settings": settings_val,
    });
    let mut line = call_api2_worker_with_timeout(&provider.plugin_id, plugin_dir, &req, Some(timeout)).ok()?;
    let mut resp: BackendResponse = serde_json::from_str(&line).ok()?;

    // Backwards compatibility for workers that only implement op="search".
    if resp.status == "error"
        && resp
            .error
            .as_deref()
            .is_some_and(|e| e.to_ascii_lowercase().contains("unknown op"))
    {
        let fallback_req = serde_json::json!({
            "op": "search",
            "query": query,
            "settings": settings_val,
        });
        line = call_api2_worker_with_timeout(
            &provider.plugin_id,
            plugin_dir,
            &fallback_req,
            Some(timeout),
        )
        .ok()?;
        resp = serde_json::from_str(&line).ok()?;
    }

    if resp.status == "error" || resp.results.is_empty() {
        return None;
    }

    let default_tag = if provider.plugin_name.is_empty() {
        provider.plugin_id.as_str()
    } else {
        provider.plugin_name.as_str()
    };
    let mut mapped: Vec<ResultItem> = resp
        .results
        .into_iter()
        .map(|dto| {
            let has_tag = !dto.tag.trim().is_empty();
            let mut item = map_dto(dto);
            if !has_tag {
                item.type_label = default_tag.to_string();
            }
            item
        })
        .collect();
    if mapped.len() > 24 {
        mapped.truncate(24);
    }
    Some(mapped)
}

fn query_inline_providers_resolved<F>(
    providers: &[crate::commands::InlineProvider],
    query: &str,
    cfg: &KiteConfig,
    timeout: Duration,
    resolve_dir: F,
) -> Vec<ResultItem>
where
    F: Fn(&str) -> Option<PathBuf> + Sync,
{
    let matched = crate::commands::match_inline_providers(providers, query);
    if matched.is_empty() {
        return Vec::new();
    }

    let results_by_rank: Vec<Option<Vec<ResultItem>>> = std::thread::scope(|s| {
        let handles: Vec<_> = matched
            .iter()
            .map(|p| {
                let resolver = &resolve_dir;
                s.spawn(move || {
                    let dir = resolver(&p.plugin_id)?;
                    run_api2_inline_in_dir(p, &dir, query, cfg, timeout)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().ok().flatten())
            .collect()
    });

    // Single-winner inline policy: keep only the highest-priority non-empty response.
    results_by_rank
        .into_iter()
        .flatten()
        .find(|items| !items.is_empty())
        .unwrap_or_default()
}

pub fn query_inline_providers_with_timeout(
    providers: &[crate::commands::InlineProvider],
    query: &str,
    cfg: &KiteConfig,
    timeout: Duration,
) -> Vec<ResultItem> {
    query_inline_providers_resolved(providers, query, cfg, timeout, find_plugin_dir)
}

fn run_api2_plugin_search(
    plugin_id: &str,
    subquery: &str,
    cfg: &KiteConfig,
) -> Result<BackendQueryResult, String> {
    let plugin_dir = find_plugin_dir(plugin_id)
        .ok_or_else(|| format!("Plugin \"{}\" not found", plugin_id))?;

    let (enabled, settings_val) =
        crate::config::effective_plugin_config(plugin_id, &plugin_dir, Some(cfg));
    if !enabled {
        return Err(format!("Plugin \"{}\" is disabled", plugin_id));
    }

    let req = serde_json::json!({
        "op": "search",
        "query": subquery,
        "settings": settings_val,
    });
    let line = call_api2_worker(plugin_id, &plugin_dir, &req)?;

    let resp: BackendResponse = serde_json::from_str(&line)
        .map_err(|e| format!("Invalid plugin JSON: {}", e))?;
    if resp.status == "error" {
        return Err(resp.error.unwrap_or_else(|| "Plugin error".to_string()));
    }
    if let Some(err) = resp.error {
        if resp.results.is_empty() {
            return Err(err);
        }
    }
    let mut mapped: Vec<ResultItem> = resp.results.into_iter().map(map_dto).collect();
    if mapped.len() > 240 {
        mapped.truncate(240);
    }
    Ok(BackendQueryResult {
        items: mapped,
        actions: resp.actions,
        filters: resp.filters,
        catalog: resp.catalog,
        nodes: resp.nodes,
    })
}

pub fn query_backend_with_dir(
    query: &str,
    cfg: &KiteConfig,
    files_dir: Option<&str>,
) -> Result<Vec<ResultItem>, String> {
    query_backend_full_with_dir(query, cfg, files_dir).map(|r| r.items)
}

pub fn query_backend_full_with_dir(
    query: &str,
    cfg: &KiteConfig,
    files_dir: Option<&str>,
) -> Result<BackendQueryResult, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(BackendQueryResult::default());
    }

    // Handle core-backed modes: clipboard, emoji, windows, files, web, math/calculator + external plugins
    if let Some(rest) = clean.strip_prefix("plugin:") {
        let mut parts = rest.splitn(2, char::is_whitespace);
        let p_id = parts.next().unwrap_or("");
        let subq = parts.next().unwrap_or("").trim();

        match p_id {
            "clipboard" => {
                let items = if cfg.clipboard.backend.eq_ignore_ascii_case("cliphist") {
                    crate::native_plugins::query_clipboard(subq)?
                } else {
                    crate::clipboard::list_items(subq, &cfg.clipboard)?
                };
                return Ok(BackendQueryResult {
                    items,
                    ..Default::default()
                });
            }
            "emoji" => {
                return Ok(BackendQueryResult {
                    items: crate::native_plugins::query_emoji(subq),
                    catalog: Some(CatalogSurfaceDto {
                        layout: Some("emoji_grid".to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                });
            }
            "windows" => {
                match crate::native_plugins::query_windows(subq) {
                    Ok(items) => {
                        return Ok(BackendQueryResult {
                            items,
                            ..Default::default()
                        });
                    }
                    Err(e) if e == "FALLBACK_PYTHON" => {
                        let res = call_core_json(&serde_json::json!({
                            "kind": "windows",
                            "query": "",
                        }))?;
                        let q_low = subq.to_lowercase();
                        let items = res
                            .results
                            .into_iter()
                            .filter(|r| {
                                q_low.is_empty()
                                    || r.title.to_lowercase().contains(&q_low)
                                    || r.subtitle.to_lowercase().contains(&q_low)
                            })
                            .map(map_dto)
                            .collect();
                        return Ok(BackendQueryResult {
                            items,
                            ..Default::default()
                        });
                    }
                    Err(e) => return Err(e),
                }
            }
            "files" => {
                let dir = files_dir.unwrap_or("~");
                return Ok(BackendQueryResult {
                    items: crate::native_plugins::query_files(subq, dir)?,
                    ..Default::default()
                });
            }
            "web" => {
                return Ok(BackendQueryResult {
                    items: query_web(subq, cfg)?,
                    ..Default::default()
                });
            }
            other => {
                return run_api2_plugin_search(other, subq, cfg);
            }
        }
    }

    if let Some(web_q) = clean.strip_prefix('?') {
        return Ok(BackendQueryResult {
            items: query_web(web_q, cfg)?,
            ..Default::default()
        });
    }

    let providers = crate::commands::discover_inline_providers(Some(cfg));
    let timeout = Duration::from_millis(cfg.search.inline.timeout_ms.clamp(20, 5000));
    let items = query_inline_providers_with_timeout(&providers, clean, cfg, timeout);
    Ok(BackendQueryResult {
        items,
        ..Default::default()
    })
}

pub fn query_backend(query: &str, cfg: &KiteConfig) -> Option<Vec<ResultItem>> {
    match query_backend_with_dir(query, cfg, None) {
        Ok(v) if !v.is_empty() => Some(v),
        _ => None,
    }
}

/// Execute `handle_event` for an API-v2 external plugin via persistent worker.
pub fn run_plugin_event(
    plugin_id: &str,
    subquery: &str,
    result_id: &str,
    value: &serde_json::Value,
    cfg: &KiteConfig,
) -> Result<PluginEventOutcome, String> {
    run_plugin_event_full(plugin_id, subquery, result_id, None, value, None, cfg)
}

/// Execute `handle_event` for an API-v2 external plugin with optional explicit event name & form inputs.
pub fn run_plugin_event_full(
    plugin_id: &str,
    subquery: &str,
    result_id: &str,
    event_name: Option<&str>,
    value: &serde_json::Value,
    inputs: Option<&serde_json::Value>,
    cfg: &KiteConfig,
) -> Result<PluginEventOutcome, String> {
    let Some(plugin_dir) = find_plugin_dir(plugin_id) else {
        return Ok(PluginEventOutcome::Toast {
            title: "Plugin unavailable".to_string(),
            body: format!("Plugin \"{}\" not found", plugin_id),
            is_error: true,
        });
    };

    let (enabled, settings_val) =
        crate::config::effective_plugin_config(plugin_id, &plugin_dir, Some(cfg));
    if !enabled {
        return Ok(PluginEventOutcome::Toast {
            title: "Plugin disabled".to_string(),
            body: format!("Plugin \"{}\" is disabled in config", plugin_id),
            is_error: true,
        });
    }

    let mut req = serde_json::json!({
        "op": "event",
        "result_id": result_id,
        "value": value,
        "query": subquery,
        "settings": settings_val,
    });
    if let Some(ev) = event_name.filter(|s| !s.is_empty()) {
        req["event"] = serde_json::Value::String(ev.to_string());
    }
    if let Some(inp) = inputs {
        req["inputs"] = inp.clone();
    }
    let line = call_api2_worker(plugin_id, &plugin_dir, &req)?;

    #[derive(Deserialize)]
    struct RawOutcome {
        #[serde(rename = "type", default, deserialize_with = "null_as_default")]
        kind: String,
        #[serde(default, deserialize_with = "null_as_default")]
        results: Vec<BackendResultDto>,
        #[serde(default, deserialize_with = "null_as_default")]
        actions: Vec<PluginMenuActionDto>,
        #[serde(default, deserialize_with = "null_as_default")]
        filters: Vec<String>,
        #[serde(default)]
        catalog: Option<CatalogSurfaceDto>,
        #[serde(default, deserialize_with = "null_as_default")]
        nodes: Vec<serde_json::Value>,
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        toast: Option<String>,
        #[serde(default, deserialize_with = "null_as_default")]
        title: String,
        #[serde(default, deserialize_with = "null_as_default")]
        body: String,
        #[serde(default, deserialize_with = "null_as_default")]
        is_error: bool,
    }

    let raw: RawOutcome = serde_json::from_str(&line)
        .map_err(|e| format!("Invalid plugin event JSON: {}", e))?;

    match raw.kind.as_str() {
        "view" => Ok(PluginEventOutcome::View {
            results: raw.results.into_iter().map(map_dto).collect(),
            error: raw.error,
            toast: raw.toast,
            actions: raw.actions,
            filters: raw.filters,
            catalog: raw.catalog,
            nodes: raw.nodes,
        }),
        "toast" => Ok(PluginEventOutcome::Toast {
            title: raw.title,
            body: raw.body,
            is_error: raw.is_error,
        }),
        _ => Ok(PluginEventOutcome::Ok),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::load_config;

    #[test]
    fn test_plugin_settings_snapshot() {
        let mut cfg = load_config();
        cfg.plugins.insert(
            "gopass".to_string(),
            crate::config::PluginEntry {
                enabled: Some(true),
                prefix: None,
                shortcut: None,
                inline: None,
                inline_priority: None,
                config: serde_json::json!({ "store": "work" }),
            },
        );
        let res = query_backend("plugin:gopass test", &cfg);
        let _ = res;
    }

    #[test]
    fn test_all_plugin_modes() {
        let cfg = load_config();
        for mode in ["clipboard", "emoji", "files", "windows"] {
            let res = query_backend_with_dir(&format!("plugin:{}", mode), &cfg, Some("~"));
            assert!(res.is_ok(), "plugin:{} failed: {:?}", mode, res);
            println!("plugin:{} -> {} items", mode, res.unwrap().len());
        }
        let cmds = crate::commands::get_all_commands(Some(&cfg));
        assert!(cmds.iter().any(|c| c.id == "cmd:clipboard" && c.action_type == "mode"));
        assert!(!cmds.iter().any(|c| c.id == "cmd:math"));
    }

    #[test]
    fn test_strict_plugin_howto_lookup() {
        let tmp = std::env::temp_dir().join("kite-howto-lookup-test");
        let _ = std::fs::remove_dir_all(&tmp);
        let with_howto = tmp.join("with-howto");
        let readme_only = tmp.join("readme-only");
        std::fs::create_dir_all(&with_howto).unwrap();
        std::fs::create_dir_all(&readme_only).unwrap();

        std::fs::write(with_howto.join("plugin.json"), r#"{"id":"with-howto"}"#).unwrap();
        std::fs::write(with_howto.join("HOWTO.md"), "# Guide\n").unwrap();
        std::fs::write(readme_only.join("plugin.json"), r#"{"id":"readme-only"}"#).unwrap();
        std::fs::write(readme_only.join("README.md"), "# README\n").unwrap();

        assert_eq!(
            plugin_howto_path_in_dirs(&[with_howto.clone()]),
            Some(with_howto.join("HOWTO.md"))
        );
        // Strictly HOWTO.md — must not fall back to README.md
        assert_eq!(plugin_howto_path_in_dirs(&[readme_only]), None);
        // Built-in mode & invalid IDs must return None
        assert_eq!(plugin_howto_path("clipboard"), None);
        assert_eq!(plugin_howto_path("../etc"), None);
        assert_eq!(load_plugin_howto("../etc"), None);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_catalog_surface_and_polyglot_entrypoint() {
        let cfg = load_config();
        let emoji_res = query_backend_full_with_dir("plugin:emoji smile", &cfg, None).unwrap();
        assert_eq!(
            emoji_res.catalog.as_ref().and_then(|c| c.layout.as_deref()),
            Some("emoji_grid")
        );

        let tmp = std::env::temp_dir().join("kite-polyglot-entrypoint-test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(
            tmp.join("plugin.json"),
            r#"{"id":"poly-demo","name":"Poly Demo","entrypoint":["sh","plugin.sh"]}"#,
        )
        .unwrap();
        std::fs::write(
            tmp.join("plugin.sh"),
            r#"#!/usr/bin/env sh
while IFS= read -r line; do
  printf '%s\n' '{"status":"ok","catalog":{"layout":"strip","card_width":240,"card_height":220,"show_search":false,"selection_style":"fill"},"results":[{"id":"p1","title":"Demo Card","kind":"copy","value":"hello"}]}'
done
"#,
        )
        .unwrap();

        let ep = resolve_manifest_entrypoint(&tmp);
        assert_eq!(ep, Some((vec!["sh".to_string(), "plugin.sh".to_string()], WorkerProtocol::Ndjson)));

        let go_manifest_dir = std::env::temp_dir().join("kite-sdk-ep-go-test");
        let _ = std::fs::remove_dir_all(&go_manifest_dir);
        std::fs::create_dir_all(&go_manifest_dir).unwrap();
        std::fs::write(
            go_manifest_dir.join("plugin.json"),
            r#"{"id":"go-ep-demo","name":"Go EP","sdk":"go","api_version":2}"#,
        )
        .unwrap();
        let go_ep = resolve_manifest_entrypoint(&go_manifest_dir).unwrap();
        assert_eq!(
            go_ep.0,
            vec![crate::catalog::managed_bin_root().join("go-ep-demo").to_string_lossy().to_string()]
        );
        let _ = std::fs::remove_dir_all(&go_manifest_dir);

        let req = serde_json::json!({"op":"search","query":"","settings":{}});
        let raw = call_api2_worker("poly-demo-test", &tmp, &req).unwrap();
        let resp: BackendResponse = serde_json::from_str(&raw).unwrap();
        assert_eq!(resp.status, "ok");
        assert_eq!(resp.results.len(), 1);
        let cat = resp.catalog.expect("catalog surface should be present");
        assert_eq!(cat.layout.as_deref(), Some("strip"));
        assert_eq!(cat.card_width, Some(240));
        assert_eq!(cat.card_height, Some(220));
        assert_eq!(cat.show_search, Some(false));
        assert_eq!(cat.selection_style.as_deref(), Some("fill"));

        // Also test JSON-RPC "command" plugin (e.g. examples/node-tool style)
        let rpc_dir = std::env::temp_dir().join("kite-polyglot-jsonrpc-test");
        let _ = std::fs::remove_dir_all(&rpc_dir);
        std::fs::create_dir_all(&rpc_dir).unwrap();
        std::fs::write(
            rpc_dir.join("plugin.json"),
            r#"{"id":"rpc-demo","name":"RPC Demo","command":["python3","rpc.py"]}"#,
        )
        .unwrap();
        std::fs::write(
            rpc_dir.join("rpc.py"),
            r#"import json, sys
for line in sys.stdin:
    m = json.loads(line)
    meth = m.get('method')
    if meth == 'initialize':
        res = {'api_version': 2, 'wire_version': 1, 'plugin_id': 'rpc-demo'}
    elif meth == 'search':
        res = {'kind': 'view', 'data': {'results': [{'id': 'g1', 'title': 'Hi', 'action': {'type': 'activate', 'value': 'open'}, 'preview': {'type': 'markdown', 'id': 'p', 'props': {'text': '# Hi'}}}], 'catalog': {'layout': 'list_detail'}}}
    else:
        res = {'kind': 'view', 'data': {'nodes': [{'type': 'form', 'id': 'f1', 'props': {'title': 'Greet'}, 'children': [{'type': 'text_input', 'id': 'n', 'props': {'placeholder': 'Name'}}]}]}}
    sys.stdout.write(json.dumps({'jsonrpc': '2.0', 'id': m['id'], 'result': res}) + '\n')
    sys.stdout.flush()
"#,
        )
        .unwrap();

        let rpc_raw = call_api2_worker("rpc-demo-test", &rpc_dir, &serde_json::json!({"op": "search", "query": "", "settings": {}})).unwrap();
        let rpc_resp: BackendResponse = serde_json::from_str(&rpc_raw).unwrap();
        assert_eq!(rpc_resp.catalog.as_ref().and_then(|c| c.layout.as_deref()), Some("list_detail"));
        assert!(rpc_resp.results[0].preview.is_some());

        let ev_raw = call_api2_worker("rpc-demo-test", &rpc_dir, &serde_json::json!({"op": "event", "result_id": "g1", "event": "activate", "value": "open", "query": "", "settings": {}})).unwrap();
        let ev_val: serde_json::Value = serde_json::from_str(&ev_raw).unwrap();
        assert_eq!(ev_val["type"], "view");
        assert_eq!(ev_val["nodes"][0]["type"], "form");

        // Regression test: SDKs (e.g. Go nil slices) emitting null for array/string fields
        let null_payload = r#"{"status":"ok","results":[{"id":"r1","title":"OK","subtitle":null,"glyph":null,"kind":null,"tag":null}],"actions":null,"filters":null,"nodes":null,"error":null,"toast":null}"#;
        let parsed: BackendResponse = serde_json::from_str(null_payload).unwrap();
        assert_eq!(parsed.results.len(), 1);
        assert!(parsed.actions.is_empty());
        assert!(parsed.filters.is_empty());
        assert!(parsed.nodes.is_empty());

        let _ = std::fs::remove_dir_all(&rpc_dir);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_inline_concurrent_fanout_timeout_and_single_winner() {
        let base = std::env::temp_dir().join(format!("kite-inline-fanout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);

        let slow_dir = base.join("slow-calc");
        let fast_dir = base.join("fast-calc");
        let winner_dir = base.join("winner-calc");
        for d in [&slow_dir, &fast_dir, &winner_dir] {
            std::fs::create_dir_all(d).unwrap();
        }

        std::fs::write(
            slow_dir.join("plugin.json"),
            r#"{"id":"slow-calc","name":"Slow Calc","entrypoint":["python3","w.py"]}"#,
        )
        .unwrap();
        std::fs::write(
            slow_dir.join("w.py"),
            "import json, sys, time\nfor l in sys.stdin:\n    time.sleep(0.8)\n    print(json.dumps({'status':'ok','results':[{'id':'s1','title':'slow','kind':'copy','value':'slow'}]}), flush=True)\n",
        )
        .unwrap();

        std::fs::write(
            fast_dir.join("plugin.json"),
            r#"{"id":"fast-calc","name":"Fast Calc","entrypoint":["python3","w.py"]}"#,
        )
        .unwrap();
        std::fs::write(
            fast_dir.join("w.py"),
            "import json, sys\nfor l in sys.stdin:\n    q = json.loads(l).get('query', '')\n    print(json.dumps({'status':'ok','results':[{'id':'f1','title':'4','expression':q,'kind':'copy','value':'4'}]}), flush=True)\n",
        )
        .unwrap();

        std::fs::write(
            winner_dir.join("plugin.json"),
            r#"{"id":"winner-calc","name":"Winner Calc","entrypoint":["python3","w.py"]}"#,
        )
        .unwrap();
        std::fs::write(
            winner_dir.join("w.py"),
            "import json, sys\nfor l in sys.stdin:\n    q = json.loads(l).get('query', '')\n    res = [] if 'empty' in q else [{'id':'w1','title':'42','expression':q,'kind':'copy','value':'42'}]\n    print(json.dumps({'status':'ok','results':res}), flush=True)\n",
        )
        .unwrap();

        let triggers = crate::commands::InlineTriggers {
            contains_any: vec!["+".into(), "$".into()],
            ..Default::default()
        };
        let make_p = |id: &str, name: &str, prio: i32| crate::commands::InlineProvider {
            plugin_id: id.to_string(),
            plugin_name: name.to_string(),
            role: "stage".to_string(),
            priority: prio,
            priority_from_config: false,
            is_user_dir: false,
            min_chars: 2,
            debounce_ms: 40,
            triggers: triggers.clone(),
        };

        let resolver = |pid: &str| -> Option<PathBuf> {
            match pid {
                "slow-calc" => Some(slow_dir.clone()),
                "fast-calc" => Some(fast_dir.clone()),
                "winner-calc" => Some(winner_dir.clone()),
                _ => None,
            }
        };

        let cfg = load_config();
        // 1. Slow higher-priority worker times out cleanly at 120ms without blocking fast-calc
        let providers_timeout = vec![
            make_p("slow-calc", "Slow Calc", 200),
            make_p("fast-calc", "Fast Calc", 100),
        ];
        let t0 = std::time::Instant::now();
        let out1 = query_inline_providers_resolved(
            &providers_timeout,
            "2+2",
            &cfg,
            Duration::from_millis(120),
            resolver,
        );
        assert!(t0.elapsed() < Duration::from_millis(600));
        assert_eq!(out1.len(), 1);
        assert_eq!(out1[0].title, "4");
        assert_eq!(out1[0].type_label, "Fast Calc");

        // 2. Single-winner policy: winner-calc (150) wins exclusively over fast-calc (100)
        let providers_win = vec![
            make_p("winner-calc", "Winner Calc", 150),
            make_p("fast-calc", "Fast Calc", 100),
        ];
        let out2 = query_inline_providers_resolved(
            &providers_win,
            "2+2",
            &cfg,
            Duration::from_millis(400),
            resolver,
        );
        assert_eq!(out2.len(), 1);
        assert_eq!(out2[0].title, "42");

        // 3. Opt-out fallback: when winner-calc returns [], fast-calc serves cleanly
        let out3 = query_inline_providers_resolved(
            &providers_win,
            "empty+2",
            &cfg,
            Duration::from_millis(400),
            resolver,
        );
        assert_eq!(out3.len(), 1);
        assert_eq!(out3[0].title, "4");

        let _ = std::fs::remove_dir_all(&base);
    }
}
