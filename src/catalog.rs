use crate::config::{
    effective_plugin_config, load_config, read_plugin_default_yaml, save_catalogs_to_user_config,
    CatalogSource,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_OFFICIAL_URL: &str =
    "https://raw.githubusercontent.com/Kabil777/kite_plugins/main/catalogue.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogDoc {
    #[serde(default = "default_schema")]
    pub schema: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub plugins: Vec<CatalogPluginEntry>,
}

fn default_schema() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogPluginEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_api_v2")]
    pub api_version: i32,
    #[serde(default)]
    pub glyph: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub archive_url: String,
    #[serde(default)]
    pub subpath: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub default_config_url: Option<String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub pip_requires: Vec<String>,
    #[serde(default)]
    pub packages: HashMap<String, Vec<String>>,
}

fn default_api_v2() -> i32 {
    2
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallMeta {
    pub id: String,
    pub source_name: String,
    pub version: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub archive_url: String,
    #[serde(default)]
    pub subpath: Option<String>,
    pub installed_at: u64,
}

#[derive(Debug, Clone)]
pub struct InstalledPlugin {
    pub id: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub is_symlink: bool,
    pub path: PathBuf,
    pub meta: Option<InstallMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginConfigField {
    pub key: String,
    #[serde(default)]
    pub label: String,
    #[serde(rename = "type", default = "default_field_type")]
    pub field_type: String,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub default: serde_json::Value,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub integer: bool,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub advanced: bool,
    #[serde(default)]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub help: Option<String>,
}

fn default_field_type() -> String {
    "text".to_string()
}

#[derive(Debug, Clone, Serialize)]
pub struct MarketplacePluginInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    pub glyph: String,
    pub requires: Vec<String>,
    pub source_name: String,
    pub catalog_target: Option<String>,
    pub installed: bool,
    pub is_symlink: bool,
    pub update_available: Option<String>,
    pub enabled: bool,
    pub plugin_dir: Option<PathBuf>,
    pub default_config: serde_json::Value,
    pub merged_config: serde_json::Value,
    pub has_overrides: bool,
    pub fields: Vec<PluginConfigField>,
}

#[derive(Debug, Clone)]
pub struct ResolvedCatalogEntry {
    pub source_name: String,
    pub source_url: String,
    pub entry: CatalogPluginEntry,
}

pub fn user_plugin_root() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("~/.config"))
        .join("kite/plugin")
}

pub fn managed_plugin_root() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("~/.local/share"))
        .join("kite/plugins")
}

pub fn catalog_cache_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        PathBuf::from(xdg).join("kite/catalogs")
    } else if let Some(home) = dirs::home_dir() {
        home.join(".cache/kite/catalogs")
    } else {
        PathBuf::from("/tmp/kite-catalogs")
    }
}

pub fn configured_sources() -> Vec<CatalogSource> {
    let cfg = load_config();
    if cfg.catalogs.is_empty() {
        vec![CatalogSource {
            name: "official".to_string(),
            url: DEFAULT_OFFICIAL_URL.to_string(),
            enabled: true,
        }]
    } else {
        cfg.catalogs
    }
}

fn validate_source_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Source name must use 1-64 alphanumeric, '-' or '_' characters".to_string());
    }
    Ok(())
}

fn validate_plugin_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Invalid plugin ID".to_string());
    }
    Ok(())
}

fn normalize_local_url(raw: &str) -> Option<PathBuf> {
    if let Some(p) = raw.strip_prefix("file://") {
        return Some(PathBuf::from(p));
    }
    if raw.starts_with('/') || raw.starts_with("./") || raw.starts_with("../") || raw.starts_with('~')
    {
        let p = if let Some(rest) = raw.strip_prefix("~/") {
            dirs::home_dir()?.join(rest)
        } else {
            PathBuf::from(raw)
        };
        return Some(p);
    }
    None
}

fn fetch_bytes(url_or_path: &str) -> Result<Vec<u8>, String> {
    if let Some(local) = normalize_local_url(url_or_path) {
        let target = if local.is_dir() {
            local.join("catalogue.json")
        } else {
            local
        };
        return fs::read(&target)
            .map_err(|e| format!("Failed to read {}: {}", target.display(), e));
    }

    if !(url_or_path.starts_with("https://") || url_or_path.starts_with("http://")) {
        return Err(format!(
            "Unsupported URL scheme (use https://, http://, file://, or local path): {}",
            url_or_path
        ));
    }

    let out = Command::new("curl")
        .args(["-fsSL", "--max-time", "20", "--connect-timeout", "5", url_or_path])
        .output()
        .map_err(|e| format!("Failed to run curl: {}", e))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("HTTP request failed for {}", url_or_path)
        } else {
            err
        });
    }
    Ok(out.stdout)
}

fn cache_path_for(source_name: &str) -> PathBuf {
    catalog_cache_dir().join(format!("{}.json", source_name))
}

pub fn refresh_source(src: &CatalogSource) -> Result<CatalogDoc, String> {
    let bytes = fetch_bytes(&src.url)?;
    let doc: CatalogDoc = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Invalid catalogue.json from '{}': {}", src.name, e))?;
    let cpath = cache_path_for(&src.name);
    if let Some(parent) = cpath.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&cpath, &bytes).map_err(|e| e.to_string())?;
    Ok(doc)
}

pub fn refresh_sources(filter_name: Option<&str>) -> Result<Vec<(String, usize)>, String> {
    let sources = configured_sources();
    let mut summary = Vec::new();
    let mut found = false;
    for src in sources {
        if let Some(target) = filter_name {
            if src.name != target {
                continue;
            }
        } else if !src.enabled {
            continue;
        }
        found = true;
        match refresh_source(&src) {
            Ok(doc) => summary.push((src.name, doc.plugins.len())),
            Err(err) => {
                if filter_name.is_some() {
                    return Err(err);
                }
                eprintln!("Warning: skipped source '{}': {}", src.name, err);
            }
        }
    }
    if let Some(target) = filter_name {
        if !found {
            return Err(format!("Catalog source '{}' not found", target));
        }
    }
    Ok(summary)
}

pub fn add_source(name: &str, url: &str) -> Result<usize, String> {
    validate_source_name(name)?;
    let mut sources = configured_sources();
    let new_src = CatalogSource {
        name: name.to_string(),
        url: url.to_string(),
        enabled: true,
    };
    let doc = refresh_source(&new_src)?;
    if let Some(existing) = sources.iter_mut().find(|s| s.name == name) {
        existing.url = url.to_string();
        existing.enabled = true;
    } else {
        sources.push(new_src);
    }
    save_catalogs_to_user_config(&sources)?;
    Ok(doc.plugins.len())
}

pub fn remove_source(name: &str) -> Result<(), String> {
    let mut sources = configured_sources();
    let before = sources.len();
    sources.retain(|s| s.name != name);
    if sources.len() == before {
        return Err(format!("Catalog source '{}' not found", name));
    }
    save_catalogs_to_user_config(&sources)?;
    let cpath = cache_path_for(name);
    if cpath.exists() {
        let _ = fs::remove_file(cpath);
    }
    Ok(())
}

pub fn load_cached_catalog(src: &CatalogSource) -> Result<CatalogDoc, String> {
    let cpath = cache_path_for(&src.name);
    if cpath.exists() {
        if let Ok(bytes) = fs::read(&cpath) {
            if let Ok(doc) = serde_json::from_slice::<CatalogDoc>(&bytes) {
                return Ok(doc);
            }
        }
    }
    refresh_source(src)
}

pub fn query_catalog_cached_only() -> Vec<ResolvedCatalogEntry> {
    let mut out = Vec::new();
    for src in configured_sources() {
        if !src.enabled {
            continue;
        }
        let cpath = cache_path_for(&src.name);
        if let Ok(bytes) = fs::read(&cpath) {
            if let Ok(doc) = serde_json::from_slice::<CatalogDoc>(&bytes) {
                for entry in doc.plugins {
                    out.push(ResolvedCatalogEntry {
                        source_name: src.name.clone(),
                        source_url: src.url.clone(),
                        entry,
                    });
                }
                continue;
            }
        }
        // Zero-network local file fallback if source is on disk
        if let Some(local) = normalize_local_url(&src.url) {
            let target = if local.is_dir() {
                local.join("catalogue.json")
            } else {
                local
            };
            if let Ok(bytes) = fs::read(&target) {
                if let Ok(doc) = serde_json::from_slice::<CatalogDoc>(&bytes) {
                    for entry in doc.plugins {
                        out.push(ResolvedCatalogEntry {
                            source_name: src.name.clone(),
                            source_url: src.url.clone(),
                            entry,
                        });
                    }
                }
            }
        }
    }
    out
}

pub fn load_plugin_config_schema(
    plugin_dir: &Path,
    default_config: &serde_json::Value,
) -> Vec<PluginConfigField> {
    let mut fields: Vec<PluginConfigField> = Vec::new();
    let mut seen_keys = HashSet::new();

    if let Ok(raw) = fs::read_to_string(plugin_dir.join("plugin.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(arr) = val.get("configuration").and_then(|v| v.as_array()) {
                for item in arr {
                    if let Ok(mut f) = serde_json::from_value::<PluginConfigField>(item.clone()) {
                        if f.label.is_empty() {
                            f.label = f.key.replace('_', " ");
                        }
                        seen_keys.insert(f.key.clone());
                        fields.push(f);
                    }
                }
            }
        }
    }

    if let Some(obj) = default_config.as_object() {
        for (k, v) in obj {
            if seen_keys.contains(k) {
                continue;
            }
            let ftype = if v.is_boolean() {
                "boolean"
            } else if v.is_number() {
                "number"
            } else if v.is_array() {
                "directory_list"
            } else {
                "text"
            };
            fields.push(PluginConfigField {
                key: k.clone(),
                label: k.replace('_', " "),
                field_type: ftype.to_string(),
                optional: v.is_null(),
                default: v.clone(),
                options: Vec::new(),
                integer: v.as_i64().is_some(),
                min: None,
                max: None,
                step: None,
                group: Some("General".to_string()),
                advanced: false,
                placeholder: None,
                help: None,
            });
        }
    }

    fields
}

pub fn load_marketplace_snapshot() -> Vec<MarketplacePluginInfo> {
    let cfg = load_config();
    let installed_list = list_installed_plugins();
    let cached_catalog = query_catalog_cached_only();

    let mut catalog_by_id = std::collections::HashMap::<String, ResolvedCatalogEntry>::new();
    for res in cached_catalog {
        catalog_by_id.entry(res.entry.id.clone()).or_insert(res);
    }

    let mut items = Vec::new();
    let mut seen = HashSet::new();

    for ins in installed_list {
        seen.insert(ins.id.clone());
        let def_entry = crate::config::load_plugin_default_config(&ins.path);
        let default_cfg = if def_entry.config.is_object() {
            def_entry.config
        } else {
            serde_json::json!({})
        };
        let (enabled, merged_cfg) = effective_plugin_config(&ins.id, &ins.path, Some(&cfg));
        let has_overrides = cfg
            .plugins
            .get(&ins.id)
            .and_then(|e| e.config.as_object())
            .is_some_and(|m| !m.is_empty());
        let fields = load_plugin_config_schema(&ins.path, &default_cfg);
        let cat = catalog_by_id.get(&ins.id);

        let update_available = if !ins.is_symlink {
            cat.and_then(|c| {
                if !c.entry.version.is_empty() && c.entry.version != ins.version {
                    Some(c.entry.version.clone())
                } else {
                    None
                }
            })
        } else {
            None
        };

        let manifest_val = fs::read_to_string(ins.path.join("plugin.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        let glyph = manifest_val
            .as_ref()
            .and_then(|v| v.get("glyph"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| cat.map(|c| c.entry.glyph.as_str()).filter(|s| !s.is_empty()))
            .unwrap_or("\u{f1b3}")
            .to_string();

        let source_name = if ins.is_symlink {
            "linked".to_string()
        } else if let Some(m) = &ins.meta {
            m.source_name.clone()
        } else {
            "local".to_string()
        };

        items.push(MarketplacePluginInfo {
            id: ins.id.clone(),
            name: ins.name,
            description: cat
                .map(|c| c.entry.description.clone())
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| format!("Installed plugin at {}", ins.path.display())),
            version: ins.version,
            author: cat.map(|c| c.entry.author.clone()).unwrap_or_default(),
            glyph,
            requires: cat.map(|c| c.entry.requires.clone()).unwrap_or_default(),
            source_name,
            catalog_target: cat.map(|c| format!("{}/{}", c.source_name, c.entry.id)),
            installed: true,
            is_symlink: ins.is_symlink,
            update_available,
            enabled,
            plugin_dir: Some(ins.path),
            default_config: default_cfg,
            merged_config: merged_cfg,
            has_overrides,
            fields,
        });
    }

    for (id, cat) in catalog_by_id {
        if !seen.insert(id.clone()) {
            continue;
        }
        items.push(MarketplacePluginInfo {
            id: cat.entry.id.clone(),
            name: cat.entry.name.clone(),
            description: cat.entry.description.clone(),
            version: cat.entry.version.clone(),
            author: cat.entry.author.clone(),
            glyph: if cat.entry.glyph.is_empty() {
                "\u{f1b3}".to_string()
            } else {
                cat.entry.glyph.clone()
            },
            requires: cat.entry.requires.clone(),
            source_name: cat.source_name.clone(),
            catalog_target: Some(format!("{}/{}", cat.source_name, cat.entry.id)),
            installed: false,
            is_symlink: false,
            update_available: None,
            enabled: false,
            plugin_dir: None,
            default_config: serde_json::json!({}),
            merged_config: serde_json::json!({}),
            has_overrides: false,
            fields: Vec::new(),
        });
    }

    items.sort_by(|a, b| {
        b.installed
            .cmp(&a.installed)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    items
}

pub fn query_catalog(
    query: Option<&str>,
    source_filter: Option<&str>,
) -> Result<Vec<ResolvedCatalogEntry>, String> {
    let q_low = query.unwrap_or("").trim().to_lowercase();
    let mut out = Vec::new();
    for src in configured_sources() {
        if !src.enabled && source_filter != Some(src.name.as_str()) {
            continue;
        }
        if let Some(sf) = source_filter {
            if src.name != sf {
                continue;
            }
        }
        let doc = match load_cached_catalog(&src) {
            Ok(d) => d,
            Err(err) => {
                if source_filter.is_some() {
                    return Err(err);
                }
                eprintln!("Warning: skipped source '{}': {}", src.name, err);
                continue;
            }
        };
        for entry in doc.plugins {
            if !q_low.is_empty()
                && !entry.id.to_lowercase().contains(&q_low)
                && !entry.name.to_lowercase().contains(&q_low)
                && !entry.description.to_lowercase().contains(&q_low)
            {
                continue;
            }
            out.push(ResolvedCatalogEntry {
                source_name: src.name.clone(),
                source_url: src.url.clone(),
                entry,
            });
        }
    }
    Ok(out)
}

pub fn find_catalog_entry(target: &str) -> Result<ResolvedCatalogEntry, String> {
    let (want_src, want_id) = match target.split_once('/') {
        Some((s, p)) => (Some(s), p),
        None => (None, target),
    };
    validate_plugin_id(want_id)?;
    let all = query_catalog(None, want_src)?;
    all.into_iter()
        .find(|r| r.entry.id == want_id)
        .ok_or_else(|| format!("Plugin '{}' not found in configured catalogs", target))
}

pub fn list_installed_plugins() -> Vec<InstalledPlugin> {
    let cfg = load_config();
    let mut list = Vec::new();
    let mut seen = HashSet::new();

    for root in [user_plugin_root(), managed_plugin_root()] {
        if !root.exists() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let manifest_path = path.join("plugin.json");
            if !manifest_path.is_file() {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&manifest_path) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            let id = val
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if id.is_empty() || !seen.insert(id.clone()) {
                continue;
            }
            let name = val
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&id)
                .to_string();
            let is_symlink = fs::symlink_metadata(&path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            let meta = fs::read_to_string(path.join(".install_meta.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<InstallMeta>(&s).ok());
            let version = val
                .get("version")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| meta.as_ref().map(|m| m.version.clone()))
                .unwrap_or_else(|| "local".to_string());
            let (enabled, _) = effective_plugin_config(&id, &path, Some(&cfg));

            list.push(InstalledPlugin {
                id,
                name,
                version,
                enabled,
                is_symlink,
                path,
                meta,
            });
        }
    }

    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

pub fn find_installed_plugin_dir(plugin_id: &str) -> Option<PathBuf> {
    for root in [user_plugin_root(), managed_plugin_root()] {
        let candidate = root.join(plugin_id);
        if candidate.join("plugin.json").is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn get_plugin_default_config_yaml(target: &str) -> Result<String, String> {
    let plugin_id = target.split('/').last().unwrap_or(target);
    if let Some(dir) = find_installed_plugin_dir(plugin_id) {
        if let Some(yaml) = read_plugin_default_yaml(&dir) {
            return Ok(yaml);
        }
    }

    if let Ok(resolved) = find_catalog_entry(target) {
        // Try local catalog source relative path first if source_url is local
        if let Some(local_src) = normalize_local_url(&resolved.source_url) {
            let base_dir = if local_src.is_file() {
                local_src.parent().unwrap_or(Path::new(".")).to_path_buf()
            } else {
                local_src
            };
            let rel = resolved
                .entry
                .subpath
                .as_deref()
                .unwrap_or(&resolved.entry.id);
            let cfg_file = base_dir.join(rel).join("config.yaml");
            if cfg_file.is_file() {
                return fs::read_to_string(&cfg_file)
                    .map_err(|e| format!("Failed to read {}: {}", cfg_file.display(), e));
            }
        }
        if let Some(cfg_url) = &resolved.entry.default_config_url {
            let bytes = fetch_bytes(cfg_url)?;
            return String::from_utf8(bytes)
                .map_err(|e| format!("Invalid UTF-8 in config.yaml: {}", e));
        }
    }

    Err(format!("Default config.yaml not found for '{}'", target))
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let out = Command::new("sha256sum")
        .arg(path)
        .output()
        .map_err(|e| format!("Failed to run sha256sum: {}", e))?;
    if !out.status.success() {
        return Err("sha256sum verification failed".to_string());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout
        .split_whitespace()
        .next()
        .map(|s| s.to_lowercase())
        .ok_or_else(|| "Unexpected sha256sum output".to_string())
}

fn check_archive_paths_safe(paths: &[String]) -> Result<(), String> {
    for p in paths {
        let trimmed = p.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('/')
            || trimmed.split('/').any(|seg| seg == "..")
            || trimmed.contains('\\')
        {
            return Err(format!("Unsafe archive entry path rejected: {}", trimmed));
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "__pycache__" || name_str == ".git" {
            continue;
        }
        let s_path = entry.path();
        let d_path = dst.join(&name);
        let meta = fs::symlink_metadata(&s_path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err(format!("Refusing symlink inside plugin package: {}", s_path.display()));
        }
        if meta.is_dir() {
            copy_dir_recursive(&s_path, &d_path)?;
        } else if meta.is_file() {
            fs::copy(&s_path, &d_path).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let perms = fs::metadata(&s_path).map_err(|e| e.to_string())?.permissions();
                fs::set_permissions(&d_path, fs::Permissions::from_mode(perms.mode()))
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

fn locate_extracted_package(extract_root: &Path, plugin_id: &str, subpath: Option<&str>) -> Option<PathBuf> {
    if let Some(sub) = subpath {
        let direct = extract_root.join(sub);
        if direct.join("plugin.json").is_file() {
            return Some(direct);
        }
        // GitHub branch zip wraps everything in `<repo>-<branch>/`
        if let Ok(entries) = fs::read_dir(extract_root) {
            for ent in entries.flatten() {
                if ent.path().is_dir() {
                    let nested = ent.path().join(sub);
                    if nested.join("plugin.json").is_file() {
                        return Some(nested);
                    }
                }
            }
        }
    }
    if extract_root.join("plugin.json").is_file() {
        return Some(extract_root.to_path_buf());
    }
    let named = extract_root.join(plugin_id);
    if named.join("plugin.json").is_file() {
        return Some(named);
    }
    if let Ok(entries) = fs::read_dir(extract_root) {
        let dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        if dirs.len() == 1 && dirs[0].join("plugin.json").is_file() {
            return Some(dirs[0].clone());
        }
    }
    None
}

pub fn install_plugin(target: &str) -> Result<InstallMeta, String> {
    let resolved = find_catalog_entry(target)?;
    let entry = &resolved.entry;

    // Protect manual source symlinks in ~/.config/kite/plugin/<id>
    let user_link = user_plugin_root().join(&entry.id);
    if let Ok(meta) = fs::symlink_metadata(&user_link) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "Plugin '{}' is currently linked at {}. Unlink it first before installing from catalog.",
                entry.id,
                user_link.display()
            ));
        }
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let tmp_root = std::env::temp_dir().join(format!("kite-install-{}-{}", entry.id, now));
    let _ = fs::remove_dir_all(&tmp_root);
    fs::create_dir_all(&tmp_root).map_err(|e| e.to_string())?;

    let res = (|| -> Result<InstallMeta, String> {
        let extract_dir = tmp_root.join("extract");
        fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;

        // Prefer local checkout path if archive_url or source_url is local and holds plugin.json
        let local_pkg = normalize_local_url(&entry.archive_url)
            .filter(|p| p.exists())
            .and_then(|base| {
                let rel = entry.subpath.as_deref().unwrap_or(&entry.id);
                let cand = if base.join("plugin.json").is_file() {
                    base
                } else {
                    base.join(rel)
                };
                cand.join("plugin.json").is_file().then_some(cand)
            })
            .or_else(|| {
                normalize_local_url(&resolved.source_url).and_then(|src_p| {
                    let base = if src_p.is_file() {
                        src_p.parent().unwrap_or(Path::new(".")).to_path_buf()
                    } else {
                        src_p
                    };
                    let rel = entry.subpath.as_deref().unwrap_or(&entry.id);
                    let cand = if base.join("plugin.json").is_file() {
                        base
                    } else {
                        base.join(rel)
                    };
                    cand.join("plugin.json").is_file().then_some(cand)
                })
            });

        let pkg_src = if let Some(dir) = local_pkg {
            dir
        } else {
            let archive_bytes = fetch_bytes(&entry.archive_url)?;
            let is_tar_gz = entry.archive_url.ends_with(".tar.gz") || entry.archive_url.ends_with(".tgz");
            let archive_path = tmp_root.join(if is_tar_gz { "pkg.tar.gz" } else { "pkg.zip" });
            fs::write(&archive_path, &archive_bytes).map_err(|e| e.to_string())?;

            if let Some(expected) = &entry.sha256 {
                if !expected.trim().is_empty() {
                    let actual = sha256_file(&archive_path)?;
                    if actual != expected.trim().to_lowercase() {
                        return Err(format!(
                            "SHA-256 mismatch for {}: expected {}, got {}",
                            entry.id, expected, actual
                        ));
                    }
                }
            }

            if is_tar_gz {
                let list_out = Command::new("tar")
                    .args(["-tzf"])
                    .arg(&archive_path)
                    .output()
                    .map_err(|e| format!("Failed to inspect tar archive: {}", e))?;
                if !list_out.status.success() {
                    return Err("Failed to read .tar.gz archive".to_string());
                }
                let paths: Vec<String> = String::from_utf8_lossy(&list_out.stdout)
                    .lines()
                    .map(|s| s.to_string())
                    .collect();
                check_archive_paths_safe(&paths)?;
                let ex_out = Command::new("tar")
                    .args(["-xzf"])
                    .arg(&archive_path)
                    .arg("-C")
                    .arg(&extract_dir)
                    .output()
                    .map_err(|e| format!("Failed to extract tar archive: {}", e))?;
                if !ex_out.status.success() {
                    return Err("Failed to extract .tar.gz archive".to_string());
                }
            } else {
                let list_out = Command::new("unzip")
                    .args(["-Z1"])
                    .arg(&archive_path)
                    .output()
                    .map_err(|e| format!("Failed to inspect zip archive: {}", e))?;
                if !list_out.status.success() {
                    return Err("Failed to read .zip archive".to_string());
                }
                let paths: Vec<String> = String::from_utf8_lossy(&list_out.stdout)
                    .lines()
                    .map(|s| s.to_string())
                    .collect();
                check_archive_paths_safe(&paths)?;
                let ex_out = Command::new("unzip")
                    .args(["-q", "-o"])
                    .arg(&archive_path)
                    .arg("-d")
                    .arg(&extract_dir)
                    .output()
                    .map_err(|e| format!("Failed to extract zip archive: {}", e))?;
                if !ex_out.status.success() {
                    return Err("Failed to extract .zip archive".to_string());
                }
            }

            locate_extracted_package(&extract_dir, &entry.id, entry.subpath.as_deref())
                .ok_or_else(|| format!("Archive for '{}' missing plugin.json", entry.id))?
        };

        // Verify manifest ID matches requested plugin
        let manifest_raw = fs::read_to_string(pkg_src.join("plugin.json"))
            .map_err(|e| format!("Missing plugin.json: {}", e))?;
        let manifest_val: serde_json::Value =
            serde_json::from_str(&manifest_raw).map_err(|e| e.to_string())?;
        if manifest_val.get("id").and_then(|v| v.as_str()) != Some(entry.id.as_str()) {
            return Err(format!("Manifest ID mismatch in package for '{}'", entry.id));
        }

        let managed_root = managed_plugin_root();
        fs::create_dir_all(&managed_root).map_err(|e| e.to_string())?;

        let stage_dir = managed_root.join(format!(".staging-{}-{}", entry.id, now));
        let _ = fs::remove_dir_all(&stage_dir);
        copy_dir_recursive(&pkg_src, &stage_dir)?;

        let meta = InstallMeta {
            id: entry.id.clone(),
            source_name: resolved.source_name.clone(),
            version: if entry.version.is_empty() {
                "0.1.0".to_string()
            } else {
                entry.version.clone()
            },
            sha256: entry.sha256.clone(),
            archive_url: entry.archive_url.clone(),
            subpath: entry.subpath.clone(),
            installed_at: now,
        };
        let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
        fs::write(stage_dir.join(".install_meta.json"), meta_json).map_err(|e| e.to_string())?;

        let final_dir = managed_root.join(&entry.id);
        let backup_dir = managed_root.join(format!(".backup-{}-{}", entry.id, now));
        if final_dir.exists() {
            fs::rename(&final_dir, &backup_dir).map_err(|e| e.to_string())?;
        }
        if let Err(e) = fs::rename(&stage_dir, &final_dir) {
            if backup_dir.exists() {
                let _ = fs::rename(&backup_dir, &final_dir);
            }
            return Err(format!("Failed to finalize plugin install: {}", e));
        }
        if backup_dir.exists() {
            let _ = fs::remove_dir_all(&backup_dir);
        }
        Ok(meta)
    })();

    let _ = fs::remove_dir_all(&tmp_root);
    res
}

pub fn update_plugins(target: Option<&str>) -> Result<Vec<InstallMeta>, String> {
    refresh_sources(None)?;
    let installed = list_installed_plugins();
    let mut updated = Vec::new();
    let mut found_target = false;

    for item in installed {
        if let Some(t) = target {
            if item.id != t {
                continue;
            }
            found_target = true;
        }
        let Some(meta) = item.meta else {
            if target.is_some() {
                return Err(format!(
                    "Plugin '{}' is locally linked/manual, not catalog-managed",
                    item.id
                ));
            }
            continue;
        };
        let lookup = format!("{}/{}", meta.source_name, meta.id);
        let resolved = find_catalog_entry(&lookup).or_else(|_| find_catalog_entry(&meta.id))?;
        if resolved.entry.version != meta.version || target.is_some() {
            let new_meta = install_plugin(&lookup).or_else(|_| install_plugin(&meta.id))?;
            updated.push(new_meta);
        }
    }

    if let Some(t) = target {
        if !found_target {
            return Err(format!("Plugin '{}' is not installed", t));
        }
    }
    Ok(updated)
}

pub fn uninstall_plugin(id: &str) -> Result<String, String> {
    validate_plugin_id(id)?;
    let managed = managed_plugin_root().join(id);
    if managed.exists() {
        let meta = fs::symlink_metadata(&managed).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            fs::remove_file(&managed).map_err(|e| e.to_string())?;
            return Ok(format!("Removed symlink {}", managed.display()));
        }
        fs::remove_dir_all(&managed).map_err(|e| e.to_string())?;
        return Ok(format!("Uninstalled '{}' from {}", id, managed.display()));
    }

    let user_link = user_plugin_root().join(id);
    if fs::symlink_metadata(&user_link).is_ok() {
        return Err(format!(
            "Plugin '{}' is a manual link at {}. Remove the symlink manually.",
            id,
            user_link.display()
        ));
    }
    Err(format!("Plugin '{}' is not installed", id))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistroFamily {
    Arch,
    Debian,
    Fedora,
    OpenSuse,
}

impl DistroFamily {
    pub fn key(self) -> &'static str {
        match self {
            DistroFamily::Arch => "arch",
            DistroFamily::Debian => "debian",
            DistroFamily::Fedora => "fedora",
            DistroFamily::OpenSuse => "opensuse",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DependencyReport {
    pub plugin_id: String,
    pub cli_requires: Vec<String>,
    pub missing_cli: Vec<String>,
    pub pip_requires: Vec<String>,
    pub missing_pip: Vec<String>,
    pub system_packages: HashMap<String, Vec<String>>,
}

impl DependencyReport {
    pub fn is_satisfied(&self) -> bool {
        self.missing_cli.is_empty() && self.missing_pip.is_empty()
    }

    pub fn missing_summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.missing_cli.is_empty() {
            parts.push(format!("CLI: {}", self.missing_cli.join(", ")));
        }
        if !self.missing_pip.is_empty() {
            parts.push(format!("Python: {}", self.missing_pip.join(", ")));
        }
        parts.join(" · ")
    }
}

fn is_valid_dep_token(tok: &str) -> bool {
    let t = tok.trim();
    !t.is_empty()
        && !t.starts_with('-')
        && t.len() <= 128
        && t.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.' | '+' | '@' | '=' | '<' | '>' | '[' | ']' | '~' | '!' | ',')
        })
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn command_exists_in_path(cmd: &str) -> bool {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return false;
    }
    let as_path = Path::new(trimmed);
    if as_path.is_absolute() || trimmed.contains('/') {
        return is_executable_file(as_path);
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        if is_executable_file(&dir.join(trimmed)) {
            return true;
        }
    }
    false
}

pub fn missing_cli_for_requires(requires: &[String]) -> Vec<String> {
    requires
        .iter()
        .filter(|cmd| !command_exists_in_path(cmd))
        .cloned()
        .collect()
}

pub fn kite_python_executable() -> String {
    if let Some(data_dir) = dirs::data_dir() {
        let venv_py = data_dir.join("kite/.venv/bin/python");
        if is_executable_file(&venv_py) {
            return venv_py.to_string_lossy().to_string();
        }
    }
    let fallback = Path::new("/home/kabil/.local/share/kite/.venv/bin/python");
    if is_executable_file(fallback) {
        fallback.to_string_lossy().to_string()
    } else {
        "python3".to_string()
    }
}

fn find_uv_executable() -> Option<String> {
    if command_exists_in_path("uv") {
        return Some("uv".to_string());
    }
    if let Some(home) = dirs::home_dir() {
        let cand = home.join(".local/bin/uv");
        if is_executable_file(&cand) {
            return Some(cand.to_string_lossy().to_string());
        }
    }
    None
}

pub fn parse_requirements_txt(path: &Path) -> Vec<String> {
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('-') {
            continue;
        }
        let clean: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if is_valid_dep_token(&clean) {
            out.push(clean);
        }
    }
    out
}

fn check_missing_python_packages(reqs: &[String]) -> Vec<String> {
    if reqs.is_empty() {
        return Vec::new();
    }
    let py = kite_python_executable();
    let script = r#"
import importlib.metadata, json, re, sys
installed = set()
for dist in importlib.metadata.distributions():
    name = (dist.metadata.get('Name') or '').lower()
    if name:
        installed.add(re.sub(r'[-_.]+', '-', name))
missing = []
for raw in sys.argv[1:]:
    base = re.split(r'[<>=!~;\[]', raw, 1)[0].strip().lower()
    norm = re.sub(r'[-_.]+', '-', base)
    if norm and norm not in installed:
        missing.append(raw)
print(json.dumps(missing))
"#;
    let Ok(out) = Command::new(&py)
        .arg("-c")
        .arg(script)
        .args(reqs)
        .output()
    else {
        return reqs.to_vec();
    };
    if !out.status.success() {
        return reqs.to_vec();
    }
    serde_json::from_slice::<Vec<String>>(&out.stdout).unwrap_or_else(|_| reqs.to_vec())
}

fn push_unique_valid(dest: &mut Vec<String>, items: impl IntoIterator<Item = String>) {
    for item in items {
        let t = item.trim().to_string();
        if is_valid_dep_token(&t) && !dest.contains(&t) {
            dest.push(t);
        }
    }
}

pub fn check_plugin_dependencies(target: &str) -> Result<DependencyReport, String> {
    let plugin_id = target.split('/').next_back().unwrap_or(target).to_string();
    validate_plugin_id(&plugin_id)?;

    let installed_dir = find_installed_plugin_dir(&plugin_id);
    let catalog_entry = find_catalog_entry(target)
        .or_else(|_| find_catalog_entry(&plugin_id))
        .ok();

    if installed_dir.is_none() && catalog_entry.is_none() {
        return Err(format!("Plugin '{}' not found locally or in catalogs", target));
    }

    let mut cli_requires = Vec::new();
    let mut pip_requires = Vec::new();
    let mut system_packages: HashMap<String, Vec<String>> = HashMap::new();

    if let Some(ref cat) = catalog_entry {
        push_unique_valid(&mut cli_requires, cat.entry.requires.clone());
        push_unique_valid(&mut pip_requires, cat.entry.pip_requires.clone());
        for (k, v) in &cat.entry.packages {
            let entry = system_packages.entry(k.to_lowercase()).or_default();
            push_unique_valid(entry, v.clone());
        }
    }

    if let Some(ref dir) = installed_dir {
        if let Ok(raw) = fs::read_to_string(dir.join("plugin.json")) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(arr) = val.get("requires").and_then(|v| v.as_array()) {
                    push_unique_valid(
                        &mut cli_requires,
                        arr.iter().filter_map(|v| v.as_str().map(str::to_string)),
                    );
                }
                if let Some(arr) = val.get("pip_requires").and_then(|v| v.as_array()) {
                    push_unique_valid(
                        &mut pip_requires,
                        arr.iter().filter_map(|v| v.as_str().map(str::to_string)),
                    );
                }
                if let Some(obj) = val.get("packages").and_then(|v| v.as_object()) {
                    for (k, v) in obj {
                        if let Some(arr) = v.as_array() {
                            let entry = system_packages.entry(k.to_lowercase()).or_default();
                            push_unique_valid(
                                entry,
                                arr.iter().filter_map(|x| x.as_str().map(str::to_string)),
                            );
                        }
                    }
                }
            }
        }
        let req_txt = dir.join("requirements.txt");
        if req_txt.is_file() {
            push_unique_valid(&mut pip_requires, parse_requirements_txt(&req_txt));
        }
    }

    let missing_cli = missing_cli_for_requires(&cli_requires);
    let missing_pip = check_missing_python_packages(&pip_requires);

    Ok(DependencyReport {
        plugin_id,
        cli_requires,
        missing_cli,
        pip_requires,
        missing_pip,
        system_packages,
    })
}

pub fn detect_distro_family() -> Option<DistroFamily> {
    if command_exists_in_path("pacman") {
        Some(DistroFamily::Arch)
    } else if command_exists_in_path("apt-get") {
        Some(DistroFamily::Debian)
    } else if command_exists_in_path("dnf") {
        Some(DistroFamily::Fedora)
    } else if command_exists_in_path("zypper") {
        Some(DistroFamily::OpenSuse)
    } else {
        None
    }
}

pub fn map_cli_to_package(cmd: &str, distro: DistroFamily) -> String {
    match (cmd, distro) {
        ("wl-copy" | "wl-paste", _) => "wl-clipboard",
        ("python3", DistroFamily::Arch) => "python",
        ("python3", _) => "python3",
        ("fc-list" | "fc-cache", _) => "fontconfig",
        ("sqlite3", DistroFamily::Arch | DistroFamily::Fedora) => "sqlite",
        ("notify-send", _) => "libnotify",
        ("xdg-open", _) => "xdg-utils",
        ("rg", _) => "ripgrep",
        ("fd", DistroFamily::Debian) => "fd-find",
        _ => cmd,
    }
    .to_string()
}

pub fn resolve_system_packages_for_missing(
    report: &DependencyReport,
    distro: DistroFamily,
) -> Vec<String> {
    let mut pkgs = Vec::new();
    for cmd in &report.missing_cli {
        let mapped = map_cli_to_package(cmd, distro);
        if is_valid_dep_token(&mapped) && !pkgs.contains(&mapped) {
            pkgs.push(mapped);
        }
    }
    if !report.missing_cli.is_empty() {
        if let Some(explicit) = report.system_packages.get(distro.key()) {
            push_unique_valid(&mut pkgs, explicit.clone());
        }
    }
    pkgs
}

fn pacman_repo_has_package(pkg: &str) -> bool {
    Command::new("pacman")
        .args(["-Si", pkg])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn run_interactive_cmd(program: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .map_err(|e| format!("Failed to run {}: {}", program, e))?;
    if !status.success() {
        return Err(format!(
            "'{} {}' exited with status {}",
            program,
            args.join(" "),
            status.code().unwrap_or(1)
        ));
    }
    Ok(())
}

/// Install missing dependencies interactively in CLI only.
/// System package installation uses the native package manager with `sudo`
/// inheriting the terminal so the user enters their password directly to `sudo`.
pub fn install_missing_dependencies_cli(
    report: &DependencyReport,
    auto_yes: bool,
) -> Result<(), String> {
    if report.is_satisfied() {
        return Ok(());
    }

    // 1. Python dependencies inside KITE's user-owned .venv (no sudo needed)
    if !report.missing_pip.is_empty() {
        let py = kite_python_executable();
        println!(
            "Installing Python dependencies into {}: {}",
            py,
            report.missing_pip.join(", ")
        );
        if let Some(uv) = find_uv_executable() {
            let mut args = vec!["pip", "install", "--python", &py];
            for pkg in &report.missing_pip {
                args.push(pkg.as_str());
            }
            run_interactive_cmd(&uv, &args)?;
        } else {
            let mut args = vec!["-m", "pip", "install"];
            for pkg in &report.missing_pip {
                args.push(pkg.as_str());
            }
            run_interactive_cmd(&py, &args)?;
        }
    }

    // 2. System CLI dependencies via distro package manager (CLI sudo password prompt)
    if !report.missing_cli.is_empty() {
        let distro = detect_distro_family().ok_or_else(|| {
            format!(
                "Could not detect a supported package manager (pacman, apt-get, dnf, zypper). Please install manually: {}",
                report.missing_cli.join(", ")
            )
        })?;
        let pkgs = resolve_system_packages_for_missing(report, distro);
        if pkgs.is_empty() {
            return Ok(());
        }

        match distro {
            DistroFamily::Arch => {
                let mut repo_pkgs = Vec::new();
                let mut aur_pkgs = Vec::new();
                for p in &pkgs {
                    if pacman_repo_has_package(p) {
                        repo_pkgs.push(p.clone());
                    } else {
                        aur_pkgs.push(p.clone());
                    }
                }
                if !repo_pkgs.is_empty() {
                    let mut args = vec!["pacman", "-S", "--needed"];
                    if auto_yes {
                        args.push("--noconfirm");
                    }
                    for p in &repo_pkgs {
                        args.push(p.as_str());
                    }
                    println!("Running: sudo {}", args.join(" "));
                    run_interactive_cmd("sudo", &args)?;
                }
                if !aur_pkgs.is_empty() {
                    let aur_helper = if command_exists_in_path("yay") {
                        Some("yay")
                    } else if command_exists_in_path("paru") {
                        Some("paru")
                    } else {
                        None
                    };
                    if let Some(helper) = aur_helper {
                        let mut args = vec!["-S", "--needed"];
                        if auto_yes {
                            args.push("--noconfirm");
                        }
                        for p in &aur_pkgs {
                            args.push(p.as_str());
                        }
                        println!("Running: {} {}", helper, args.join(" "));
                        run_interactive_cmd(helper, &args)?;
                    } else {
                        return Err(format!(
                            "Package(s) not found in official pacman repos and no AUR helper (yay/paru) installed: {}",
                            aur_pkgs.join(", ")
                        ));
                    }
                }
            }
            DistroFamily::Debian => {
                let mut args = vec!["apt-get", "install"];
                if auto_yes {
                    args.push("-y");
                }
                for p in &pkgs {
                    args.push(p.as_str());
                }
                println!("Running: sudo {}", args.join(" "));
                run_interactive_cmd("sudo", &args)?;
            }
            DistroFamily::Fedora => {
                let mut args = vec!["dnf", "install"];
                if auto_yes {
                    args.push("-y");
                }
                for p in &pkgs {
                    args.push(p.as_str());
                }
                println!("Running: sudo {}", args.join(" "));
                run_interactive_cmd("sudo", &args)?;
            }
            DistroFamily::OpenSuse => {
                let mut args = vec!["zypper", "install"];
                if auto_yes {
                    args.push("-y");
                }
                for p in &pkgs {
                    args.push(p.as_str());
                }
                println!("Running: sudo {}", args.join(" "));
                run_interactive_cmd("sudo", &args)?;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_archive_path_safety() {
        assert!(check_archive_paths_safe(&["calculator/plugin.json".into()]).is_ok());
        assert!(check_archive_paths_safe(&["../etc/passwd".into()]).is_err());
        assert!(check_archive_paths_safe(&["/etc/passwd".into()]).is_err());
    }

    #[test]
    fn test_local_catalog_and_default_config_lookup() {
        let local_cat = PathBuf::from("/home/kabil/Projects/kite_plugins/catalogue.json");
        if !local_cat.is_file() {
            return;
        }
        let src = CatalogSource {
            name: "test-local".to_string(),
            url: local_cat.to_string_lossy().to_string(),
            enabled: true,
        };
        let bytes = fetch_bytes(&src.url).unwrap();
        let doc: CatalogDoc = serde_json::from_slice(&bytes).unwrap();
        assert!(doc.plugins.iter().any(|p| p.id == "calculator"));
        assert!(doc.plugins.iter().any(|p| p.id == "gopass"));
        assert!(doc.plugins.iter().any(|p| p.id == "hyprland-wallpapers"));

        let cfg = get_plugin_default_config_yaml("calculator").unwrap();
        assert!(cfg.contains("base_currency"));
    }

    #[test]
    fn test_dependency_helpers_and_safety() {
        assert!(command_exists_in_path("sh"));
        assert!(!command_exists_in_path("definitely_nonexistent_binary_xyz_123"));

        assert!(is_valid_dep_token("wl-clipboard"));
        assert!(is_valid_dep_token("pillow>=10.0"));
        assert!(!is_valid_dep_token("--noconfirm"));
        assert!(!is_valid_dep_token("foo; rm -rf /"));
        assert!(!is_valid_dep_token("foo$(whoami)"));

        assert_eq!(map_cli_to_package("wl-copy", DistroFamily::Arch), "wl-clipboard");
        assert_eq!(map_cli_to_package("python3", DistroFamily::Arch), "python");
        assert_eq!(map_cli_to_package("python3", DistroFamily::Debian), "python3");
        assert_eq!(map_cli_to_package("gopass", DistroFamily::Arch), "gopass");

        let tmp = std::env::temp_dir().join("kite-test-req.txt");
        let _ = fs::write(&tmp, "# comment\nrequests>=2.31 # inline\n-r other.txt\npillow\n");
        let parsed = parse_requirements_txt(&tmp);
        let _ = fs::remove_file(&tmp);
        assert_eq!(parsed, vec!["requests>=2.31".to_string(), "pillow".to_string()]);
    }
}
