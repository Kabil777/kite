use crate::config::KiteConfig;
use crate::model::ResultItem;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendResultDto {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default = "default_icon")]
    pub icon: String,
    #[serde(default)]
    pub glyph: String,
    #[serde(default)]
    pub keywords: String,
    #[serde(default)]
    pub expression: String,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub value: serde_json::Value,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub push: bool,
}

fn default_icon() -> String {
    "accessories-calculator".to_string()
}
fn default_kind() -> String {
    "copy".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendResponse {
    pub status: String,
    #[serde(rename = "type", default)]
    pub response_type: String,
    #[serde(default)]
    pub plugin_id: Option<String>,
    #[serde(default)]
    pub results: Vec<BackendResultDto>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PluginEventOutcome {
    Ok,
    View {
        results: Vec<ResultItem>,
        error: Option<String>,
        toast: Option<String>,
    },
    Toast {
        title: String,
        body: String,
        is_error: bool,
    },
}

#[derive(Debug, Deserialize)]
struct CoreOutput {
    #[serde(default)]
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
    let type_label = if r.id == "math" {
        "Calculator".to_string()
    } else {
        kind_to_type_label(&r.kind, &r.id, &r.tag)
    };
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

fn has_month_name(low: &str) -> bool {
    [
        "jan ", "january ", "feb ", "february ", "mar ", "march ", "apr ", "april ", "may ",
        "jun ", "june ", "jul ", "july ", "aug ", "august ", "sep ", "sept ", "september ",
        "oct ", "october ", "nov ", "november ", "dec ", "december ",
    ]
    .iter()
    .any(|m| low.contains(m))
}

pub fn is_backend_query(q: &str) -> bool {
    let t = q.trim();
    if t.is_empty() {
        return false;
    }
    if t.starts_with('=') || t.starts_with('?') || t.starts_with("plugin:") || t.starts_with('#') {
        return true;
    }
    let low = t.to_lowercase();
    if matches!(low.as_str(), "now" | "today" | "tomorrow" | "yesterday" | "time" | "pi" | "tau") {
        return true;
    }
    let has_digit = t.chars().any(|c| c.is_ascii_digit());
    let has_op = t.contains('+')
        || t.contains('*')
        || t.contains('/')
        || t.contains('^')
        || t.contains('%')
        || t.contains('×')
        || t.contains('÷')
        || t.contains('$')
        || t.contains('€')
        || t.contains('£')
        || t.contains('¥')
        || t.contains('₹')
        || t.contains('₿')
        || (t.contains('-') && has_digit);
    let has_math_fn = [
        "sin", "cos", "tan", "cot", "sec", "csc", "asin", "acos", "atan", "acot", "asec", "acsc",
        "sinh", "cosh", "tanh", "coth", "sech", "csch", "asinh", "acosh", "atanh",
        "sqrt", "cbrt", "log", "ln", "abs", "round", "floor", "ceil", "exp", "factorial",
        "gcd", "lcm", "min", "max", "sum", "solve", "integrate", "limit", "simplify", "factor", "expand",
    ]
    .iter()
    .any(|f| {
        low.starts_with(f)
            && matches!(
                low.as_bytes().get(f.len()),
                None | Some(b'(') | Some(b' ') | Some(b'0'..=b'9')
            )
    });
    let has_raycast_phrase = low.starts_with("time in ")
        || low.starts_with("now in ")
        || low.starts_with("time diff ")
        || low.starts_with("diff ")
        || low.starts_with("days until ")
        || low.starts_with("days since ")
        || low.starts_with("days between ")
        || low.starts_with("days left")
        || low.starts_with("workdays ")
        || low.starts_with("workhours ")
        || low.starts_with("transfer ")
        || low.starts_with("contrast ")
        || low.starts_with("lighten ")
        || low.starts_with("darken ")
        || low.starts_with("saturate ")
        || low.starts_with("desaturate ")
        || low.starts_with("invert ")
        || low.starts_with("complementary ")
        || low.starts_with("mix ")
        || low.starts_with("molar mass")
        || low.starts_with("molecular ")
        || low.starts_with("speed of light")
        || low.starts_with("speed of sound")
        || low.starts_with("standard gravity")
        || low.starts_with("gravity")
        || low.starts_with("planck constant")
        || low.starts_with("avogadro constant")
        || low.starts_with("boltzmann constant")
        || low.starts_with("gravitational constant")
        || low.starts_with("elementary charge")
        || low.contains(" as fraction")
        || low.contains(" as mixed")
        || low.contains(" as improper")
        || low.contains(" as rgb")
        || low.contains(" as hex")
        || low.contains(" as hsl")
        || low.contains(" as oklch")
        || low.contains(" as cmyk")
        || low.contains(" to base ")
        || low.contains(" in base ")
        || low.contains(" to hex")
        || low.contains(" in hex")
        || low.contains(" to binary")
        || low.contains(" in binary")
        || low.contains(" to octal")
        || low.contains(" in octal")
        || low.contains(" to timespan")
        || low.contains(" to hz")
        || low.contains(" to nearest ")
        || low.contains("square root")
        || low.contains("cube root")
        || low.contains("hue of ")
        || low.contains("saturation of ")
        || low.contains("lightness of ")
        || low.contains("luminance of ")
        || low.contains(" ago")
        || low.contains(" from now")
        || low.contains(" from today")
        || (low.starts_with("week ") && has_digit)
        || (low.contains(" in ") && low.contains(" weeks"))
        || ((low.contains("today") || low.contains("tomorrow") || low.contains("yesterday")
            || low.contains("monday") || low.contains("tuesday") || low.contains("wednesday")
            || low.contains("thursday") || low.contains("friday") || low.contains("saturday")
            || low.contains("sunday") || has_month_name(&low))
            && (low.contains('+') || low.contains('-')));
    let has_curr_prefix = ["usd", "eur", "gbp", "jpy", "inr", "cad", "aud", "chf", "btc", "eth", "sol"]
        .iter()
        .any(|c| low.contains(c) && has_digit);
    let has_math_kw = low.contains(" in ")
        || low.contains(" to ")
        || low.contains(" as ")
        || low.contains(" of ")
        || low.contains(" off ")
        || low.contains(" tip ")
        || low.contains(" discount")
        || low.contains(" split ")
        || low.contains(" between ")
        || low.contains(" plus ")
        || low.contains(" minus ")
        || low.contains(" times ")
        || low.contains(" divided ")
        || low.contains(" mod ")
        || low.contains(" power")
        || low.contains("percent");
    has_math_fn || has_raycast_phrase || has_curr_prefix || (has_digit && (has_op || has_math_kw))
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
        return crate::native_plugins::copy_clip_entry(value);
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

fn find_plugin_dir(plugin_id: &str) -> Option<std::path::PathBuf> {
    plugin_dir_candidates(plugin_id)
        .into_iter()
        .find(|p| p.join("plugin.json").is_file() && p.join("__init__.py").is_file())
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

fn run_python_plugin_script(
    plugin_id: &str,
    plugin_dir: &Path,
    script: &str,
    extra_args: &[&str],
) -> Result<Vec<u8>, String> {
    let pythonpath = crate::commands::pythonpath_with_plugin_api(Some(plugin_dir))?;
    let mut args = vec!["-c", script];
    args.extend_from_slice(extra_args);

    let output = Command::new(kite_python())
        .args(&args)
        .env("PYTHONPATH", pythonpath)
        .output()
        .map_err(|e| format!("Failed to run plugin {}: {}", plugin_id, e))?;

    if output.stdout.is_empty() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("Plugin {} returned empty response", plugin_id)
        } else {
            err
        });
    }
    Ok(output.stdout)
}

fn run_api2_plugin_search(
    plugin_id: &str,
    subquery: &str,
    cfg: &KiteConfig,
) -> Result<Vec<ResultItem>, String> {
    let plugin_dir = find_plugin_dir(plugin_id)
        .ok_or_else(|| format!("Plugin \"{}\" not found", plugin_id))?;

    let (enabled, settings_val) =
        crate::config::effective_plugin_config(plugin_id, &plugin_dir, Some(cfg));
    if !enabled {
        return Err(format!("Plugin \"{}\" is disabled", plugin_id));
    }
    let settings_json = serde_json::to_string(&settings_val).unwrap_or_else(|_| "{}".to_string());

    let runner = r#"
import importlib.util, json, pathlib, sys
import plugin_api as api

plugin_id, plugin_dir, subquery, settings_raw = sys.argv[1:5]
settings = json.loads(settings_raw)
host_cfg = {'plugins': {plugin_id: {'config': settings}}, plugin_id: settings}
host = api.HostServices(host_cfg, lambda: False, lambda name, args: None)

pkg = 'kite_plugin_' + ''.join(c if c.isalnum() else '_' for c in plugin_id)
spec = importlib.util.spec_from_file_location(pkg, str(pathlib.Path(plugin_dir) / '__init__.py'), submodule_search_locations=[plugin_dir])
mod = importlib.util.module_from_spec(spec)
sys.modules[pkg] = mod
spec.loader.exec_module(mod)

view = mod.search(subquery, host)
if getattr(view, 'error', ''):
    print(json.dumps({'status': 'error', 'error': view.error}))
    sys.exit(0)

rows = []
for item in getattr(view, 'results', ()):
    act = getattr(item, 'action', None)
    kind = getattr(act, 'type', 'noop') if act else 'noop'
    val = getattr(act, 'value', '') if act else ''
    push = bool(getattr(act, 'push', False)) if act else False
    rid = 'plugin:' + plugin_id + ':' + str(item.id)
    if kind == 'activate':
        kind = 'plugin_action'
        val = {'result_id': item.id, 'value': val}
    elif kind == 'clipboard':
        kind = 'clip'
    rows.append({
        'id': rid,
        'title': item.title,
        'subtitle': item.subtitle or '',
        'icon': item.icon or 'application-x-executable',
        'glyph': getattr(item, 'glyph', '') or '',
        'keywords': getattr(item, 'keywords', '') or '',
        'expression': item.keywords or '' if item.id == 'math' else '',
        'kind': kind,
        'value': val,
        'tag': getattr(item, 'tag', '') or '',
        'push': push,
    })
print(json.dumps({'status': 'ok', 'results': rows}, ensure_ascii=False))
"#;

    let plugin_dir_str = plugin_dir.to_string_lossy();
    let stdout = run_python_plugin_script(
        plugin_id,
        &plugin_dir,
        runner,
        &[plugin_id, &plugin_dir_str, subquery, &settings_json],
    )?;

    let resp: BackendResponse = serde_json::from_slice(&stdout)
        .map_err(|e| format!("Invalid plugin JSON: {}", e))?;
    if resp.status == "error" {
        return Err(resp.error.unwrap_or_else(|| "Plugin error".to_string()));
    }
    let mut mapped: Vec<ResultItem> = resp.results.into_iter().map(map_dto).collect();
    if mapped.len() > 240 {
        mapped.truncate(240);
    }
    Ok(mapped)
}

pub fn query_backend_with_dir(
    query: &str,
    cfg: &KiteConfig,
    files_dir: Option<&str>,
) -> Result<Vec<ResultItem>, String> {
    let clean = query.trim();
    if clean.is_empty() {
        return Ok(Vec::new());
    }

    // Handle core-backed modes: clipboard, emoji, windows, files, web, math/calculator + external plugins
    if let Some(rest) = clean.strip_prefix("plugin:") {
        let mut parts = rest.splitn(2, char::is_whitespace);
        let p_id = parts.next().unwrap_or("");
        let subq = parts.next().unwrap_or("").trim();

        match p_id {
            "clipboard" => {
                return crate::native_plugins::query_clipboard(subq);
            }
            "emoji" => {
                return Ok(crate::native_plugins::query_emoji(subq));
            }
            "windows" => {
                match crate::native_plugins::query_windows(subq) {
                    Ok(items) => return Ok(items),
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
                        return Ok(items);
                    }
                    Err(e) => return Err(e),
                }
            }
            "files" => {
                let dir = files_dir.unwrap_or("~");
                return crate::native_plugins::query_files(subq, dir);
            }
            "web" => {
                return query_web(subq, cfg);
            }
            "math" | "calculator" => {
                if subq.is_empty() {
                    return Ok(Vec::new());
                }
                return run_api2_plugin_search("calculator", subq, cfg);
            }
            other => {
                return run_api2_plugin_search(other, subq, cfg);
            }
        }
    }

    if let Some(web_q) = clean.strip_prefix('?') {
        return query_web(web_q, cfg);
    }

    // Root calculator & Raycast natural language queries via standalone calculator plugin
    run_api2_plugin_search("calculator", clean, cfg)
}

pub fn query_backend(query: &str, cfg: &KiteConfig) -> Option<Vec<ResultItem>> {
    match query_backend_with_dir(query, cfg, None) {
        Ok(v) if !v.is_empty() => Some(v),
        _ => None,
    }
}

/// Execute `handle_event` for an API-v2 external plugin directly (no main.headless needed).
pub fn run_plugin_event(
    plugin_id: &str,
    subquery: &str,
    result_id: &str,
    value: &serde_json::Value,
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
    let settings_json = serde_json::to_string(&settings_val).unwrap_or_else(|_| "{}".to_string());

    let value_json = serde_json::to_string(value).unwrap_or_else(|_| "null".to_string());

    let script = r#"
import importlib.util, json, pathlib, sys
import plugin_api as api

plugin_id, plugin_dir, subquery, result_id, val_raw, settings_raw = sys.argv[1:7]
settings = json.loads(settings_raw)
host_cfg = {'plugins': {plugin_id: {'config': settings}}, plugin_id: settings}
host = api.HostServices(host_cfg, lambda: False, lambda name, args: None)

pkg = 'kite_plugin_' + ''.join(c if c.isalnum() else '_' for c in plugin_id)
spec = importlib.util.spec_from_file_location(pkg, str(pathlib.Path(plugin_dir) / '__init__.py'), submodule_search_locations=[plugin_dir])
mod = importlib.util.module_from_spec(spec)
sys.modules[pkg] = mod
spec.loader.exec_module(mod)

try:
    mod.search(subquery, host)
except Exception:
    pass

handler = getattr(mod, 'handle_event', None)
if not callable(handler):
    print(json.dumps({'type': 'ok'}))
    sys.exit(0)

val = json.loads(val_raw)
res = handler(api.Event(result_id, 'activate', {'value': val, 'query': subquery}), host)

if isinstance(res, api.Toast):
    body = getattr(res, 'message', '') or getattr(res, 'body', '') or ''
    print(json.dumps({'type': 'toast', 'title': res.title, 'body': body, 'is_error': res.tone == 'error'}))
elif isinstance(res, api.View):
    rows = []
    for item in getattr(res, 'results', ()):
        act = getattr(item, 'action', None)
        kind = getattr(act, 'type', 'noop') if act else 'noop'
        rval = getattr(act, 'value', '') if act else ''
        if kind == 'activate':
            kind = 'plugin_action'
            rval = {'result_id': item.id, 'value': rval}
        rows.append({
            'id': 'plugin:' + plugin_id + ':' + str(item.id),
            'title': item.title,
            'subtitle': item.subtitle or '',
            'icon': item.icon or 'application-x-executable',
            'glyph': getattr(item, 'glyph', '') or '',
            'keywords': getattr(item, 'keywords', '') or '',
            'expression': '',
            'kind': kind,
            'value': rval,
            'tag': getattr(item, 'tag', '') or '',
            'push': bool(getattr(act, 'push', False)) if act else False,
        })
    toast_text = None
    t = getattr(res, 'toast', None)
    if t is not None:
        tbody = getattr(t, 'message', '') or getattr(t, 'body', '') or ''
        toast_text = f"{t.title}: {tbody}".strip(': ') if tbody else t.title
    print(json.dumps({'type': 'view', 'results': rows, 'error': getattr(res, 'error', '') or None, 'toast': toast_text}))
else:
    print(json.dumps({'type': 'ok'}))
"#;

    let plugin_dir_str = plugin_dir.to_string_lossy();
    let stdout = run_python_plugin_script(
        plugin_id,
        &plugin_dir,
        script,
        &[
            plugin_id,
            &plugin_dir_str,
            subquery,
            result_id,
            &value_json,
            &settings_json,
        ],
    )?;

    #[derive(Deserialize)]
    struct RawOutcome {
        #[serde(rename = "type")]
        kind: String,
        #[serde(default)]
        results: Vec<BackendResultDto>,
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        toast: Option<String>,
        #[serde(default)]
        title: String,
        #[serde(default)]
        body: String,
        #[serde(default)]
        is_error: bool,
    }

    let raw: RawOutcome = serde_json::from_slice(&stdout)
        .map_err(|e| format!("Invalid plugin event JSON: {}", e))?;

    match raw.kind.as_str() {
        "view" => Ok(PluginEventOutcome::View {
            results: raw.results.into_iter().map(map_dto).collect(),
            error: raw.error,
            toast: raw.toast,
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
    fn test_query_math() {
        let cfg = load_config();
        let res = query_backend("25 * 4", &cfg);
        assert!(res.is_some());
        let items = res.unwrap();
        assert!(!items.is_empty());
        assert_eq!(items[0].title, "100");

        for q in [
            "100 usd in gbp",
            "3.3 to nearest quarter",
            "5:00 min/km in km/h",
            "molar mass of C6H12O6",
            "time in tokyo",
        ] {
            let out = query_backend(q, &cfg);
            assert!(out.is_some(), "Expected result for Raycast query: {}", q);
        }
    }

    #[test]
    fn test_plugin_settings_snapshot() {
        let mut cfg = load_config();
        cfg.plugins.insert(
            "gopass".to_string(),
            crate::config::PluginEntry {
                enabled: Some(true),
                config: serde_json::json!({ "store": "work" }),
            },
        );
        let res = query_backend("plugin:gopass test", &cfg);
        let _ = res;
    }

    #[test]
    fn test_all_plugin_modes() {
        let cfg = load_config();
        for mode in ["clipboard", "emoji", "files", "windows", "calculator", "gopass", "hyprland-wallpapers"] {
            let res = query_backend_with_dir(&format!("plugin:{}", mode), &cfg, Some("~"));
            assert!(res.is_ok(), "plugin:{} failed: {:?}", mode, res);
            println!("plugin:{} -> {} items", mode, res.unwrap().len());
        }
        let cmds = crate::commands::get_all_commands(Some(&cfg));
        assert!(cmds.iter().any(|c| c.id == "cmd:clipboard" && c.action_type == "mode"));
        assert!(cmds.iter().any(|c| c.id == "plugin:calculator" && c.action_type == "plugin"));
        assert!(cmds.iter().any(|c| c.id == "plugin:gopass" && c.action_type == "plugin"));
        assert!(cmds.iter().any(|c| c.id == "plugin:hyprland-wallpapers" && c.action_type == "plugin"));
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
}
