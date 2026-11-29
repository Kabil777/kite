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
    #[serde(default = "default_plugin_type")]
    pub plugin_type: String,
}

fn default_api_v2() -> i32 {
    2
}

fn default_plugin_type() -> String {
    "command".to_string()
}

pub fn plugin_type_from_manifest_json(val: &serde_json::Value) -> String {
    let explicit = val
        .get("plugin_type")
        .or_else(|| val.get("type"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase());
    let has_inline = val
        .get("inline")
        .and_then(|v| v.as_object())
        .is_some_and(|obj| {
            let enabled = obj.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true);
            let has_trigger = obj
                .get("triggers")
                .and_then(|t| t.as_object())
                .is_some_and(|t| {
                    ["starts_with", "contains_any", "keywords", "digit_with_any"]
                        .iter()
                        .any(|k| {
                            t.get(*k)
                                .and_then(|arr| arr.as_array())
                                .is_some_and(|a| a.iter().any(|x| x.as_str().is_some_and(|s| !s.is_empty())))
                        })
                });
            enabled && has_trigger
        });
    let explicit_inline = matches!(
        explicit.as_deref(),
        Some("command+inline" | "inline")
    );
    crate::commands::plugin_type_slug(has_inline || explicit_inline).to_string()
}

pub fn plugin_type_display(plugin_type: &str) -> &'static str {
    crate::commands::plugin_type_label(plugin_type.eq_ignore_ascii_case("command+inline") || plugin_type.eq_ignore_ascii_case("inline"))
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
    #[serde(default)]
    pub git_commit: Option<String>,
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
    pub plugin_type: String,
    pub plugin_type_label: String,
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

pub fn managed_bin_root() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("~/.local/share"))
        .join("kite/bin")
}

fn bin_root_for(managed_root: &Path) -> PathBuf {
    if managed_root == managed_plugin_root() {
        managed_bin_root()
    } else {
        managed_root.parent().unwrap_or(managed_root).join("bin")
    }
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

pub(crate) fn fetch_bytes(url_or_path: &str) -> Result<Vec<u8>, String> {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GitRepoSpec {
    pub(crate) repo_url: String,
    pub(crate) subpath: Option<String>,
}

impl GitRepoSpec {
    fn canonical_archive_url(&self) -> String {
        if self.repo_url.starts_with("git+") {
            self.repo_url.clone()
        } else {
            format!("git+{}", self.repo_url)
        }
    }
}

fn validate_relative_subpath(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim().trim_matches('/');
    if trimmed.is_empty() || trimmed == "." {
        return Ok(None);
    }
    let clean = trimmed.strip_prefix("./").unwrap_or(trimmed);
    if clean.starts_with('/') || clean.contains("..") || clean.contains('\\') || clean.contains('\0') {
        return Err(format!("Unsafe plugin subpath '{}'", raw));
    }
    Ok(Some(clean.to_string()))
}

fn split_subpath(raw: &str) -> (&str, Option<String>) {
    match raw.split_once('#') {
        Some((a, b)) => (a, validate_relative_subpath(b).ok().flatten()),
        None => (raw, None),
    }
}

fn parse_github_owner_repo(repo_url: &str) -> Option<(String, String)> {
    let clean = repo_url
        .trim()
        .strip_prefix("git+")
        .unwrap_or(repo_url.trim())
        .trim_end_matches('/')
        .strip_suffix(".git")
        .unwrap_or(repo_url.trim().trim_end_matches('/'));
    let rest = clean
        .strip_prefix("https://github.com/")
        .or_else(|| clean.strip_prefix("http://github.com/"))
        .or_else(|| clean.strip_prefix("git@github.com:"))?;
    let mut parts = rest.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if owner.is_empty() || repo.is_empty() || parts.next().is_some() {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

pub(crate) fn parse_direct_git_spec(raw: &str, allow_short_owner_repo: bool) -> Option<GitRepoSpec> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return None;
    }
    let (base, subpath) = split_subpath(trimmed);
    if let Some(rest) = base
        .strip_prefix("gh:")
        .or_else(|| base.strip_prefix("github:"))
    {
        let clean = rest.trim_matches('/').trim_end_matches(".git");
        let mut segs = clean.split('/');
        let owner = segs.next()?;
        let repo = segs.next()?;
        if owner.is_empty() || repo.is_empty() || segs.next().is_some() {
            return None;
        }
        return Some(GitRepoSpec {
            repo_url: format!("https://github.com/{}/{}", owner, repo),
            subpath,
        });
    }

    if let Some(rest) = base.strip_prefix("git+") {
        if rest.starts_with('-') || rest.is_empty() {
            return None;
        }
        return Some(GitRepoSpec {
            repo_url: rest.to_string(),
            subpath,
        });
    }

    if (base.starts_with("https://")
        || base.starts_with("http://")
        || base.starts_with("ssh://")
        || base.starts_with("git@")
        || base.starts_with("file://"))
        && (base.contains("github.com")
            || base.contains("gitlab.com")
            || base.contains("codeberg.org")
            || base.ends_with(".git")
            || base.starts_with("ssh://")
            || base.starts_with("git@")
            || Path::new(base.strip_prefix("file://").unwrap_or(base)).join(".git").exists()
            || Path::new(base.strip_prefix("file://").unwrap_or(base)).join("HEAD").is_file())
    {
        return Some(GitRepoSpec {
            repo_url: base.to_string(),
            subpath,
        });
    }

    if allow_short_owner_repo && !base.starts_with('.') && !base.starts_with('/') {
        let clean = base.trim_matches('/');
        if let Some((owner, repo)) = clean.split_once('/') {
            if !repo.contains('/') && !owner.is_empty() && !repo.is_empty() {
                let is_known_source = configured_sources().iter().any(|s| s.name == owner);
                if !is_known_source {
                    return Some(GitRepoSpec {
                        repo_url: format!("https://github.com/{}/{}", owner, repo),
                        subpath,
                    });
                }
            }
        }
    }
    None
}

pub(crate) fn clone_git_repo(
    repo_url: &str,
    subpath: Option<&str>,
    dest: &Path,
) -> Result<Option<String>, String> {
    let clean_url = repo_url.strip_prefix("git+").unwrap_or(repo_url);
    if clean_url.starts_with('-') {
        return Err("Invalid git repository URL".to_string());
    }

    let mut cloned = false;
    if let Some(sub) = subpath {
        let mut cmd = Command::new("git");
        cmd.env("GIT_TERMINAL_PROMPT", "0");
        cmd.args(["clone", "--depth", "1", "--filter=blob:none", "--sparse", "--"]);
        cmd.arg(clean_url).arg(dest);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let sc = Command::new("git")
                    .env("GIT_TERMINAL_PROMPT", "0")
                    .arg("-C")
                    .arg(dest)
                    .args(["sparse-checkout", "set", "--", sub])
                    .output();
                if sc.as_ref().is_ok_and(|o| o.status.success()) {
                    cloned = true;
                }
            }
        }
        if !cloned {
            let _ = fs::remove_dir_all(dest);
        }
    }

    if !cloned {
        let mut cmd = Command::new("git");
        cmd.env("GIT_TERMINAL_PROMPT", "0");
        cmd.args(["clone", "--depth", "1", "--"]);
        cmd.arg(clean_url).arg(dest);
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to run git clone: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "git clone failed for '{}': {}",
                clean_url,
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
    }

    let head = Command::new("git")
        .arg("-C")
        .arg(dest)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(head)
}

fn entry_from_manifest(
    id_hint: Option<&str>,
    val: &serde_json::Value,
    source_url: String,
    archive_url: String,
    subpath: Option<String>,
    default_config_url: Option<String>,
    tag_version: Option<&str>,
) -> Result<CatalogPluginEntry, String> {
    let id = val
        .get("id")
        .and_then(|v| v.as_str())
        .or(id_hint)
        .unwrap_or("")
        .trim()
        .to_string();
    validate_plugin_id(&id)?;
    let name = val
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(&id)
        .to_string();
    let description = val
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let manifest_ver = val
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let _ = tag_version;
    let version = manifest_ver.unwrap_or("0.1.0").to_string();
    let author = val
        .get("author")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let glyph = val
        .get("glyph")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let requires = val
        .get("requires")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let pip_requires = val
        .get("pip_requires")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let packages = val
        .get("packages")
        .and_then(|v| v.as_object())
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| {
                    v.as_array().map(|arr| {
                        (
                            k.clone(),
                            arr.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect(),
                        )
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(CatalogPluginEntry {
        id,
        name,
        description,
        version,
        author,
        api_version: val.get("api_version").and_then(|v| v.as_i64()).unwrap_or(2) as i32,
        glyph,
        source: source_url,
        archive_url,
        subpath,
        sha256: None,
        default_config_url,
        requires,
        pip_requires,
        packages,
        plugin_type: plugin_type_from_manifest_json(val),
    })
}

fn hydrate_git_spec(id_hint: Option<&str>, spec: &GitRepoSpec) -> Result<CatalogPluginEntry, String> {
    if let Some((owner, repo)) = parse_github_owner_repo(&spec.repo_url) {
        let sub = spec
            .subpath
            .as_deref()
            .map(|s| format!("{}/", s.trim_matches('/')))
            .unwrap_or_default();
        let raw_manifest = format!(
            "https://raw.githubusercontent.com/{}/{}/HEAD/{}plugin.json",
            owner, repo, sub
        );
        if let Ok(bytes) = fetch_bytes(&raw_manifest) {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                let raw_cfg = format!(
                    "https://raw.githubusercontent.com/{}/{}/HEAD/{}config.yaml",
                    owner, repo, sub
                );
                return entry_from_manifest(
                    id_hint,
                    &val,
                    spec.repo_url.clone(),
                    spec.canonical_archive_url(),
                    spec.subpath.clone(),
                    Some(raw_cfg),
                    None,
                );
            }
        }
    }
    // Fallback: shallow clone to read upstream plugin.json directly for non-GitHub hosts
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("kite-hydrate-{}-{}", std::process::id(), nanos));
    let _ = fs::remove_dir_all(&tmp);
    let clone_res = clone_git_repo(&spec.repo_url, spec.subpath.as_deref(), &tmp);
    let res = clone_res.and_then(|_| {
        let pkg_dir = match &spec.subpath {
            Some(s) => tmp.join(s),
            None => tmp.clone(),
        };
        let raw = fs::read_to_string(pkg_dir.join("plugin.json"))
            .map_err(|e| format!("Missing plugin.json in {}: {}", spec.repo_url, e))?;
        let val: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        entry_from_manifest(
            id_hint,
            &val,
            spec.repo_url.clone(),
            spec.canonical_archive_url(),
            spec.subpath.clone(),
            None,
            None,
        )
    });
    let _ = fs::remove_dir_all(&tmp);
    res
}

fn hydrate_pointer_entry(
    id_hint: Option<&str>,
    pointer: &str,
    catalog_url: &str,
) -> Result<CatalogPluginEntry, String> {
    if let Some(spec) = parse_direct_git_spec(pointer, true) {
        return hydrate_git_spec(id_hint, &spec);
    }

    // Relative pointer inside catalog source directory/URL (e.g. "./plugins/calculator" or ".")
    let rel_opt: Option<String> = if matches!(pointer.trim(), "." | "./") {
        None
    } else {
        Some(
            validate_relative_subpath(pointer)?
                .ok_or_else(|| format!("Invalid relative plugin pointer '{}'", pointer))?,
        )
    };

    if let Some(local_src) = normalize_local_url(catalog_url) {
        let base_dir = if local_src.is_file() {
            local_src.parent().unwrap_or(Path::new(".")).to_path_buf()
        } else {
            local_src
        };
        let pkg_dir = match &rel_opt {
            Some(rel) => base_dir.join(rel),
            None => base_dir.clone(),
        };
        let raw = fs::read_to_string(pkg_dir.join("plugin.json"))
            .map_err(|e| format!("Missing {}: {}", pkg_dir.join("plugin.json").display(), e))?;
        let val: serde_json::Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let base_str = base_dir.to_string_lossy().to_string();
        return entry_from_manifest(
            id_hint,
            &val,
            base_str.clone(),
            base_str,
            rel_opt,
            None,
            None,
        );
    }

    if let Some(tail) = catalog_url.strip_prefix("https://raw.githubusercontent.com/") {
        let segs: Vec<&str> = tail.split('/').collect();
        if segs.len() >= 4 {
            let owner = segs[0];
            let repo = segs[1];
            let branch = segs[2];
            let catalog_dir = if segs.len() > 4 {
                format!("{}/", segs[3..segs.len() - 1].join("/"))
            } else {
                String::new()
            };
            let full_sub_raw = match &rel_opt {
                Some(rel) => format!("{}{}", catalog_dir, rel),
                None => catalog_dir.trim_end_matches('/').to_string(),
            };
            let sub_slash = if full_sub_raw.is_empty() {
                String::new()
            } else {
                format!("{}/", full_sub_raw)
            };
            let sub_opt = (!full_sub_raw.is_empty()).then_some(full_sub_raw);
            let raw_manifest = format!(
                "https://raw.githubusercontent.com/{}/{}/{}/{}plugin.json",
                owner, repo, branch, sub_slash
            );
            let raw_cfg = format!(
                "https://raw.githubusercontent.com/{}/{}/{}/{}config.yaml",
                owner, repo, branch, sub_slash
            );
            let bytes = fetch_bytes(&raw_manifest)?;
            let val: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let spec = GitRepoSpec {
                repo_url: format!("https://github.com/{}/{}", owner, repo),
                subpath: sub_opt.clone(),
            };
            return entry_from_manifest(
                id_hint,
                &val,
                spec.repo_url.clone(),
                spec.canonical_archive_url(),
                sub_opt,
                Some(raw_cfg),
                None,
            );
        }
    }

    let base_url = catalog_url
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or(catalog_url);
    let prefix = match &rel_opt {
        Some(rel) => format!("{}/{}", base_url, rel),
        None => base_url.to_string(),
    };
    let manifest_url = format!("{}/plugin.json", prefix);
    let cfg_url = format!("{}/config.yaml", prefix);
    let bytes = fetch_bytes(&manifest_url)?;
    let val: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    entry_from_manifest(
        id_hint,
        &val,
        catalog_url.to_string(),
        manifest_url,
        rel_opt,
        Some(cfg_url),
        None,
    )
}

pub(crate) fn parse_catalog_doc(bytes: &[u8], source_url: &str) -> Result<CatalogDoc, String> {
    if let Ok(doc) = serde_json::from_slice::<CatalogDoc>(bytes) {
        return Ok(doc);
    }
    let root: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid JSON: {}", e))?;
    let schema = root.get("schema").and_then(|v| v.as_u64()).unwrap_or(2) as u32;
    let name = root
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut plugins = Vec::new();

    match root.get("plugins") {
        Some(serde_json::Value::Object(map)) => {
            for (id, ptr_val) in map {
                if let Some(ptr) = ptr_val.as_str() {
                    match hydrate_pointer_entry(Some(id), ptr, source_url) {
                        Ok(entry) => plugins.push(entry),
                        Err(err) => eprintln!("Warning: skipped plugin pointer '{}': {}", id, err),
                    }
                }
            }
        }
        Some(serde_json::Value::Array(arr)) => {
            for item in arr {
                if let Some(ptr) = item.as_str() {
                    if let Ok(entry) = hydrate_pointer_entry(None, ptr, source_url) {
                        plugins.push(entry);
                    }
                } else if let Some(ptr) = item
                    .get("git")
                    .or_else(|| item.get("repo"))
                    .and_then(|v| v.as_str())
                {
                    let id_hint = item.get("id").and_then(|v| v.as_str());
                    if let Ok(entry) = hydrate_pointer_entry(id_hint, ptr, source_url) {
                        plugins.push(entry);
                    }
                } else if let Ok(entry) = serde_json::from_value::<CatalogPluginEntry>(item.clone()) {
                    plugins.push(entry);
                }
            }
        }
        _ => return Err("Catalog missing 'plugins' object or array".to_string()),
    }

    plugins.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(CatalogDoc {
        schema,
        name,
        plugins,
    })
}

pub fn refresh_source(src: &CatalogSource) -> Result<CatalogDoc, String> {
    let bytes = fetch_bytes(&src.url)?;
    let doc = parse_catalog_doc(&bytes, &src.url)
        .map_err(|e| format!("Invalid catalogue.json from '{}': {}", src.name, e))?;
    let cpath = cache_path_for(&src.name);
    if let Some(parent) = cpath.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let cached_bytes = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
    fs::write(&cpath, cached_bytes).map_err(|e| e.to_string())?;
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
                if let Ok(doc) = parse_catalog_doc(&bytes, &src.url) {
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
            if let Some(local_ver) = ins
                .meta
                .as_ref()
                .filter(|m| m.source_name == "local")
                .and_then(|m| read_manifest_version(&PathBuf::from(&m.archive_url)))
            {
                is_version_newer(&local_ver, &ins.version).then_some(local_ver)
            } else {
                cat.and_then(|c| {
                    let cand = effective_catalog_entry_version(&c.entry);
                    if !cand.is_empty() && is_version_newer(&cand, &ins.version) {
                        Some(cand)
                    } else {
                        None
                    }
                })
            }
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

        let plugin_type = manifest_val
            .as_ref()
            .map(plugin_type_from_manifest_json)
            .or_else(|| cat.map(|c| c.entry.plugin_type.clone()))
            .unwrap_or_else(default_plugin_type);
        let plugin_type_label = plugin_type_display(&plugin_type).to_string();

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
            plugin_type,
            plugin_type_label,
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
        let plugin_type = if cat.entry.plugin_type.is_empty() {
            default_plugin_type()
        } else {
            cat.entry.plugin_type.clone()
        };
        let plugin_type_label = plugin_type_display(&plugin_type).to_string();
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
            plugin_type,
            plugin_type_label,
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
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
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
            let manifest_ver = val
                .get("version")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let meta_ver = meta
                .as_ref()
                .map(|m| m.version.trim().to_string())
                .filter(|s| !s.is_empty());
            let version = match (manifest_ver, meta_ver) {
                (Some(mv), Some(cv)) => newer_version_string(&mv, &cv),
                (Some(mv), None) => mv,
                (None, Some(cv)) => cv,
                (None, None) => "local".to_string(),
            };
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

pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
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

pub(crate) fn check_archive_paths_safe(paths: &[String]) -> Result<(), String> {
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

/// Reject symlinks, hardlinks, FIFOs, and device nodes from `tar -tvzf` / `unzip -Z` listings.
pub(crate) fn check_archive_modes_safe(listing: &str, is_zip: bool) -> Result<(), String> {
    for line in listing.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        if is_zip
            && (trimmed.starts_with("Archive:")
                || trimmed.starts_with("Zip file size:")
                || trimmed
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_digit())
                    .unwrap_or(false))
        {
            continue;
        }
        let token = trimmed.split_whitespace().next().unwrap_or("");
        if token.len() < 10 {
            continue;
        }
        let first = token.chars().next().unwrap();
        let allowed = if is_zip {
            matches!(first, '-' | 'd' | '?')
        } else {
            matches!(first, '-' | 'd')
        };
        if !allowed {
            return Err(format!("Unsafe non-regular archive entry rejected: {}", trimmed));
        }
    }
    Ok(())
}

pub(crate) fn copy_dir_recursive_excluding(
    src: &Path,
    dst: &Path,
    skip_names: &[&str],
) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "__pycache__"
            || name_str == ".git"
            || skip_names.iter().any(|s| *s == name_str.as_ref())
        {
            continue;
        }
        let s_path = entry.path();
        let d_path = dst.join(&name);
        let meta = fs::symlink_metadata(&s_path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err(format!("Refusing symlink inside plugin package: {}", s_path.display()));
        }
        if meta.is_dir() {
            copy_dir_recursive_excluding(&s_path, &d_path, skip_names)?;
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

fn parse_version_parts(raw: &str) -> (Vec<u64>, String) {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, suffix) = match trimmed.split_once('-') {
        Some((c, s)) => (c, s.to_string()),
        None => (trimmed, String::new()),
    };
    let nums = core
        .split('.')
        .map(|seg| seg.parse::<u64>().unwrap_or(0))
        .collect();
    (nums, suffix)
}

pub(crate) fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (pa, sa) = parse_version_parts(a);
    let (pb, sb) = parse_version_parts(b);
    let len = pa.len().max(pb.len());
    for i in 0..len {
        let va = *pa.get(i).unwrap_or(&0);
        let vb = *pb.get(i).unwrap_or(&0);
        if va != vb {
            return va.cmp(&vb);
        }
    }
    match (sa.is_empty(), sb.is_empty()) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ => sa.cmp(&sb),
    }
}

pub(crate) fn is_version_newer(candidate: &str, current: &str) -> bool {
    let c = candidate.trim();
    let cur = current.trim();
    if c.is_empty() {
        return false;
    }
    if cur.is_empty() || cur == "local" {
        return true;
    }
    compare_versions(c, cur).is_gt()
}

fn newer_version_string(a: &str, b: &str) -> String {
    if compare_versions(a, b).is_ge() {
        a.to_string()
    } else {
        b.to_string()
    }
}

fn read_manifest_version(dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(dir.join("plugin.json")).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    val.get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn effective_catalog_entry_version(entry: &CatalogPluginEntry) -> String {
    if let Some(local) = normalize_local_url(&entry.archive_url) {
        let pkg = if local.join("plugin.json").is_file() {
            Some(local)
        } else {
            entry
                .subpath
                .as_deref()
                .map(|s| local.join(s))
                .filter(|p| p.join("plugin.json").is_file())
        };
        if let Some(dir) = pkg {
            if let Some(mv) = read_manifest_version(&dir) {
                return if entry.version.is_empty() {
                    mv
                } else {
                    newer_version_string(&mv, &entry.version)
                };
            }
        }
    }
    entry.version.clone()
}

fn resolve_target_binary_rel(manifest: &serde_json::Value, plugin_id: &str) -> Result<String, String> {
    let raw_ep = manifest
        .get("entrypoint")
        .or_else(|| manifest.get("command"))
        .and_then(|v| match v {
            serde_json::Value::String(s) => Some(s.trim().to_string()),
            serde_json::Value::Array(arr) => arr
                .first()
                .and_then(|x| x.as_str())
                .map(|s| s.trim().to_string()),
            _ => None,
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("./{}", plugin_id));

    let clean = raw_ep.strip_prefix("./").unwrap_or(&raw_ep);
    if clean.is_empty()
        || clean.starts_with('/')
        || clean.contains("..")
        || clean.contains('\0')
    {
        return Err(format!("Unsafe entrypoint binary path '{}' in plugin.json", raw_ep));
    }
    Ok(clean.to_string())
}

fn detect_build_sdk(stage_dir: &Path, manifest: &serde_json::Value) -> Option<&'static str> {
    if let Some(raw_sdk) = manifest.get("sdk").and_then(|v| v.as_str()) {
        if let Ok(norm) = crate::sdk::normalize_lang(raw_sdk) {
            if matches!(norm, "go" | "rust" | "zig") {
                return Some(norm);
            }
            return None;
        }
    }
    if stage_dir.join("go.mod").is_file() {
        Some("go")
    } else if stage_dir.join("Cargo.toml").is_file() {
        Some("rust")
    } else if stage_dir.join("build.zig").is_file() {
        Some("zig")
    } else {
        None
    }
}

fn rewrite_relative_sdk_path_in_file(
    file_path: &Path,
    stage_dir: &Path,
    marker_key: &str,
    sdk_path: &Path,
    require_relative: bool,
) -> Result<(), String> {
    let Ok(content) = fs::read_to_string(file_path) else {
        return Ok(());
    };
    let sdk_str = sdk_path.to_string_lossy();
    let mut changed = false;
    let mut out = Vec::new();
    for line in content.lines() {
        if line.contains(marker_key) {
            if let Some(start_q) = line.find('"') {
                if let Some(rel_end) = line[start_q + 1..].find('"') {
                    let old_path = &line[start_q + 1..start_q + 1 + rel_end];
                    let resolved = Path::new(old_path);
                    let exists = if resolved.is_absolute() {
                        !require_relative && resolved.exists()
                    } else {
                        stage_dir.join(resolved).exists()
                    };
                    if !exists {
                        let new_line = format!(
                            "{}\"{}\"{}",
                            &line[..start_q],
                            sdk_str,
                            &line[start_q + 1 + rel_end + 1..]
                        );
                        out.push(new_line);
                        changed = true;
                        continue;
                    }
                }
            }
        }
        out.push(line.to_string());
    }
    if changed {
        fs::write(file_path, out.join("\n") + "\n").map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn extract_cargo_package_name(cargo_toml: &Path, fallback: &str) -> String {
    let Ok(content) = fs::read_to_string(cargo_toml) else {
        return fallback.to_string();
    };
    let mut in_package = false;
    for line in content.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_package = t == "[package]";
            continue;
        }
        if in_package && t.starts_with("name") {
            if let Some(s) = t.find('"') {
                if let Some(e) = t[s + 1..].find('"') {
                    let val = t[s + 1..s + 1 + e].trim();
                    if !val.is_empty() {
                        return val.to_string();
                    }
                }
            }
        }
    }
    fallback.to_string()
}

pub(crate) fn compile_plugin_in_staging(
    stage_dir: &Path,
    managed_bin_dir: Option<&Path>,
    plugin_id: &str,
    manifest: &serde_json::Value,
    force_rebuild: bool,
) -> Result<Option<PathBuf>, String> {
    let Some(lang) = detect_build_sdk(stage_dir, manifest) else {
        return Ok(None);
    };
    let has_explicit_ep = manifest.get("entrypoint").is_some() || manifest.get("command").is_some();
    let bin_path = if has_explicit_ep {
        let rel_bin = resolve_target_binary_rel(manifest, plugin_id)?;
        stage_dir.join(&rel_bin)
    } else if let Some(bin_dir) = managed_bin_dir {
        bin_dir.join(plugin_id)
    } else {
        stage_dir.join(plugin_id)
    };
    if !force_rebuild && is_executable_file(&bin_path) {
        return Ok(Some(bin_path));
    }
    if let Some(parent) = bin_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let sdk_path = crate::sdk::ensure_sdk_installed(lang)?;

    match lang {
        "go" => {
            if !command_exists_in_path("go") {
                return Err(format!(
                    "Go toolchain ('go') is required to compile '{}' from source",
                    plugin_id
                ));
            }
            let go_mod = stage_dir.join("go.mod");
            if go_mod.is_file() {
                if let Ok(mod_txt) = fs::read_to_string(&go_mod) {
                    let has_working_local_replace = mod_txt.lines().any(|line| {
                        let t = line.trim();
                        if let Some((_, rhs)) = t.split_once("=>") {
                            if t.contains("github.com/Kabil777/kite/sdk/go") {
                                let p = Path::new(rhs.trim());
                                return if p.is_absolute() {
                                    p.is_dir()
                                } else {
                                    stage_dir.join(p).is_dir()
                                };
                            }
                        }
                        false
                    });
                    if mod_txt.contains("github.com/Kabil777/kite/sdk/go") && !has_working_local_replace {
                        let edit_out = Command::new("go")
                            .args([
                                "mod",
                                "edit",
                                &format!(
                                    "-replace=github.com/Kabil777/kite/sdk/go={}",
                                    sdk_path.display()
                                ),
                            ])
                            .current_dir(stage_dir)
                            .output()
                            .map_err(|e| format!("Failed to update go.mod replace: {}", e))?;
                        if !edit_out.status.success() {
                            return Err(format!(
                                "go mod edit failed for '{}': {}",
                                plugin_id,
                                String::from_utf8_lossy(&edit_out.stderr).trim()
                            ));
                        }
                    }
                }
            }
            let build_out = Command::new("go")
                .args(["build", "-buildvcs=false", "-o"])
                .arg(&bin_path)
                .arg(".")
                .current_dir(stage_dir)
                .output()
                .map_err(|e| format!("Failed to run 'go build': {}", e))?;
            if !build_out.status.success() {
                return Err(format!(
                    "Failed to compile Go plugin '{}': {}",
                    plugin_id,
                    String::from_utf8_lossy(&build_out.stderr).trim()
                ));
            }
        }
        "rust" => {
            if !command_exists_in_path("cargo") {
                return Err(format!(
                    "Rust toolchain ('cargo') is required to compile '{}' from source",
                    plugin_id
                ));
            }
            let cargo_toml = stage_dir.join("Cargo.toml");
            rewrite_relative_sdk_path_in_file(&cargo_toml, stage_dir, "kite-plugin", &sdk_path, false)?;
            let build_out = Command::new("cargo")
                .args(["build", "--release", "--manifest-path"])
                .arg(&cargo_toml)
                .output()
                .map_err(|e| format!("Failed to run 'cargo build': {}", e))?;
            if !build_out.status.success() {
                return Err(format!(
                    "Failed to compile Rust plugin '{}': {}",
                    plugin_id,
                    String::from_utf8_lossy(&build_out.stderr).trim()
                ));
            }
            let pkg_name = extract_cargo_package_name(&cargo_toml, plugin_id);
            let built = stage_dir.join("target/release").join(&pkg_name);
            let fallback_built = stage_dir.join("target/release").join(plugin_id);
            let src_bin = if built.is_file() {
                built
            } else if fallback_built.is_file() {
                fallback_built
            } else {
                return Err(format!(
                    "Compiled Rust binary not found under target/release for '{}'",
                    plugin_id
                ));
            };
            if src_bin != bin_path {
                fs::copy(&src_bin, &bin_path).map_err(|e| e.to_string())?;
            }
            let _ = fs::remove_dir_all(stage_dir.join("target"));
        }
        "zig" => {
            if !command_exists_in_path("zig") {
                return Err(format!(
                    "Zig toolchain ('zig') is required to compile '{}' from source",
                    plugin_id
                ));
            }
            let zon = stage_dir.join("build.zig.zon");
            crate::sdk::ensure_zig_sdk_symlink(stage_dir, &sdk_path)?;
            rewrite_relative_sdk_path_in_file(&zon, stage_dir, ".path", Path::new(".kite-sdk"), true)?;
            let build_out = Command::new("zig")
                .args(["build", "-Doptimize=ReleaseSafe"])
                .current_dir(stage_dir)
                .output()
                .map_err(|e| format!("Failed to run 'zig build': {}", e))?;
            if !build_out.status.success() {
                return Err(format!(
                    "Failed to compile Zig plugin '{}': {}",
                    plugin_id,
                    String::from_utf8_lossy(&build_out.stderr).trim()
                ));
            }
            let out_bin_dir = stage_dir.join("zig-out/bin");
            let expected = out_bin_dir.join(plugin_id);
            let built_bin = if expected.is_file() {
                expected
            } else {
                fs::read_dir(&out_bin_dir)
                    .ok()
                    .and_then(|it| it.flatten().map(|e| e.path()).find(|p| p.is_file()))
                    .ok_or_else(|| {
                        format!(
                            "Compiled Zig binary not found under zig-out/bin for '{}'",
                            plugin_id
                        )
                    })?
            };
            if built_bin != bin_path {
                fs::copy(&built_bin, &bin_path).map_err(|e| e.to_string())?;
                let _ = fs::remove_dir_all(stage_dir.join("zig-out"));
            }
            if managed_bin_dir.is_some() {
                let _ = fs::remove_file(stage_dir.join(".kite-sdk"));
            }
            let _ = fs::remove_dir_all(stage_dir.join(".zig-cache"));
        }
        _ => return Ok(None),
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bin_path, fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    Ok(Some(bin_path))
}

fn check_user_symlink_guard(user_root: &Path, plugin_id: &str) -> Result<(), String> {
    let user_link = user_root.join(plugin_id);
    if let Ok(meta) = fs::symlink_metadata(&user_link) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "Plugin '{}' is currently linked at {}. Unlink it first before installing from catalog.",
                plugin_id,
                user_link.display()
            ));
        }
    }
    Ok(())
}

fn finalize_staged_install(
    managed_root: &Path,
    stage_dir: &Path,
    staged_bin: Option<PathBuf>,
    plugin_id: &str,
    now: u64,
) -> Result<(), String> {
    let final_dir = managed_root.join(plugin_id);
    let backup_dir = managed_root.join(format!(".backup-{}-{}", plugin_id, now));
    if final_dir.exists() {
        fs::rename(&final_dir, &backup_dir).map_err(|e| e.to_string())?;
    }
    if let Err(e) = fs::rename(stage_dir, &final_dir) {
        if backup_dir.exists() {
            let _ = fs::rename(&backup_dir, &final_dir);
        }
        return Err(format!("Failed to finalize plugin install: {}", e));
    }
    if backup_dir.exists() {
        let _ = fs::remove_dir_all(&backup_dir);
    }
    if let Some(src_bin) = staged_bin {
        if src_bin.is_file() && !src_bin.starts_with(&final_dir) && !src_bin.starts_with(stage_dir) {
            let bin_dir = bin_root_for(managed_root);
            fs::create_dir_all(&bin_dir).map_err(|e| e.to_string())?;
            let dest_bin = bin_dir.join(plugin_id);
            let _ = fs::remove_file(&dest_bin);
            if fs::rename(&src_bin, &dest_bin).is_err() {
                fs::copy(&src_bin, &dest_bin).map_err(|e| e.to_string())?;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&dest_bin, fs::Permissions::from_mode(0o755))
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

fn install_from_git_spec(
    managed_root: &Path,
    user_root: &Path,
    spec: &GitRepoSpec,
    source_name: &str,
    expected_id: Option<&str>,
    catalog_ver: Option<&str>,
    force_build: bool,
) -> Result<InstallMeta, String> {
    fs::create_dir_all(managed_root).map_err(|e| e.to_string())?;
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let now = elapsed.as_secs();
    let tmp_root = managed_root
        .join(".staging")
        .join(format!("git-{}-{}", std::process::id(), elapsed.as_nanos()));
    let _ = fs::remove_dir_all(&tmp_root);
    fs::create_dir_all(&tmp_root).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp_root, fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
    }

    let res = (|| -> Result<InstallMeta, String> {
        let git_dir = tmp_root.join("repo");
        let head_commit = clone_git_repo(&spec.repo_url, spec.subpath.as_deref(), &git_dir)?;

        let pkg_src = match &spec.subpath {
            Some(sub) => {
                let cand = git_dir.join(sub);
                if cand.join("plugin.json").is_file() {
                    cand
                } else {
                    return Err(format!(
                        "Subpath '{}' inside '{}' does not contain plugin.json",
                        sub, spec.repo_url
                    ));
                }
            }
            None => {
                if git_dir.join("plugin.json").is_file() {
                    git_dir
                } else if let Some(eid) = expected_id {
                    locate_extracted_package(&git_dir, eid, None)
                        .ok_or_else(|| format!("Repository '{}' missing plugin.json", spec.repo_url))?
                } else {
                    return Err(format!("Repository '{}' missing plugin.json at root", spec.repo_url));
                }
            }
        };

        let manifest_raw = fs::read_to_string(pkg_src.join("plugin.json"))
            .map_err(|e| format!("Missing plugin.json: {}", e))?;
        let manifest_val: serde_json::Value =
            serde_json::from_str(&manifest_raw).map_err(|e| e.to_string())?;
        let plugin_id = manifest_val
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        validate_plugin_id(&plugin_id)?;
        if let Some(eid) = expected_id {
            if plugin_id != eid {
                return Err(format!(
                    "Manifest ID '{}' mismatch (expected '{}')",
                    plugin_id, eid
                ));
            }
        }
        check_user_symlink_guard(user_root, &plugin_id)?;

        let stage_dir = tmp_root.join("stage");
        let _ = fs::remove_dir_all(&stage_dir);
        copy_dir_recursive_excluding(&pkg_src, &stage_dir, &["target", ".zig-cache", "zig-out", ".kite-sdk"])?;

        let stage_bin_dir = tmp_root.join("bin");
        let built_bin = compile_plugin_in_staging(
            &stage_dir,
            Some(&stage_bin_dir),
            &plugin_id,
            &manifest_val,
            force_build,
        )?;

        let manifest_ver = manifest_val
            .get("version")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let mut resolved_ver = manifest_ver.unwrap_or("0.1.0").to_string();
        if manifest_ver.is_none() {
            if let Some(cv) = catalog_ver.filter(|s| !s.is_empty()) {
                resolved_ver = cv.to_string();
            }
        }

        let clean_archive = if spec.repo_url.starts_with("git+") {
            spec.repo_url.clone()
        } else {
            format!("git+{}", spec.repo_url)
        };
        let meta = InstallMeta {
            id: plugin_id.clone(),
            source_name: source_name.to_string(),
            version: resolved_ver,
            sha256: None,
            archive_url: clean_archive,
            subpath: spec.subpath.clone(),
            git_commit: head_commit,
            installed_at: now,
        };
        let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
        fs::write(stage_dir.join(".install_meta.json"), meta_json).map_err(|e| e.to_string())?;

        finalize_staged_install(managed_root, &stage_dir, built_bin, &plugin_id, now)?;
        Ok(meta)
    })();

    let _ = fs::remove_dir_all(&tmp_root);
    res
}

fn resolve_local_install_dir(target: &str) -> Result<Option<ResolvedCatalogEntry>, String> {
    let local_path = Path::new(target);
    if local_path.is_dir() && local_path.join("plugin.json").is_file() {
        let abs = local_path
            .canonicalize()
            .map_err(|e| format!("Invalid plugin directory '{}': {}", target, e))?;
        let raw = fs::read_to_string(abs.join("plugin.json")).map_err(|e| e.to_string())?;
        let val: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|e| format!("Invalid plugin.json in {}: {}", abs.display(), e))?;
        let abs_str = abs.to_string_lossy().to_string();
        let entry = entry_from_manifest(
            None,
            &val,
            abs_str.clone(),
            abs_str.clone(),
            None,
            None,
            None,
        )?;
        return Ok(Some(ResolvedCatalogEntry {
            source_name: "local".to_string(),
            source_url: abs_str,
            entry,
        }));
    }
    Ok(None)
}

pub fn install_plugin(target: &str) -> Result<InstallMeta, String> {
    install_plugin_with_options(target, false)
}

pub fn install_plugin_with_options(target: &str, force_build: bool) -> Result<InstallMeta, String> {
    install_plugin_in(&managed_plugin_root(), &user_plugin_root(), target, force_build)
}

pub(crate) fn install_plugin_in(
    managed_root: &Path,
    user_root: &Path,
    target: &str,
    force_build: bool,
) -> Result<InstallMeta, String> {
    if let Some(resolved) = resolve_local_install_dir(target)? {
        return install_resolved_entry_in(managed_root, user_root, &resolved, force_build);
    }
    if let Some(spec) = parse_direct_git_spec(target, true) {
        return install_from_git_spec(
            managed_root,
            user_root,
            &spec,
            "git",
            None,
            None,
            force_build,
        );
    }
    let resolved = find_catalog_entry(target)?;
    install_resolved_entry_in(managed_root, user_root, &resolved, force_build)
}

fn install_resolved_entry_in(
    managed_root: &Path,
    user_root: &Path,
    resolved: &ResolvedCatalogEntry,
    force_build: bool,
) -> Result<InstallMeta, String> {
    let entry = &resolved.entry;
    check_user_symlink_guard(user_root, &entry.id)?;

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

    if local_pkg.is_none() && entry.archive_url.starts_with("git+") {
        if let Some(mut spec) = parse_direct_git_spec(&entry.archive_url, false) {
            if spec.subpath.is_none() {
                spec.subpath = entry.subpath.clone();
            }
            return install_from_git_spec(
                managed_root,
                user_root,
                &spec,
                &resolved.source_name,
                Some(&entry.id),
                (!entry.version.is_empty()).then_some(entry.version.as_str()),
                force_build,
            );
        }
    }

    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let now = elapsed.as_secs();
    let tmp_root = managed_root
        .join(".staging")
        .join(format!("{}-{}-{}", entry.id, std::process::id(), elapsed.as_nanos()));
    let _ = fs::remove_dir_all(&tmp_root);
    fs::create_dir_all(&tmp_root).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp_root, fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
    }

    let res = (|| -> Result<InstallMeta, String> {
        let extract_dir = tmp_root.join("extract");
        fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;

        let pkg_src = if let Some(dir) = local_pkg {
            dir
        } else {
            let archive_bytes = fetch_bytes(&entry.archive_url)?;
            let is_tar_gz = entry.archive_url.ends_with(".tar.gz") || entry.archive_url.ends_with(".tgz");
            let archive_path = tmp_root.join(if is_tar_gz { "pkg.tar.gz" } else { "pkg.zip" });
            fs::write(&archive_path, &archive_bytes).map_err(|e| e.to_string())?;

            if let Some(expected) = &entry.sha256 {
                let expected_norm = expected.trim().to_lowercase();
                if expected_norm.is_empty() {
                    return Err(format!("Empty sha256 digest specified for {}", entry.id));
                }
                let actual = sha256_file(&archive_path)?;
                if actual != expected_norm {
                    return Err(format!(
                        "SHA-256 mismatch for {}: expected {}, got {}",
                        entry.id, expected, actual
                    ));
                }
            }

            if is_tar_gz {
                let mode_out = Command::new("tar")
                    .args(["-tvzf"])
                    .arg(&archive_path)
                    .output()
                    .map_err(|e| format!("Failed to inspect tar archive modes: {}", e))?;
                if !mode_out.status.success() {
                    return Err("Failed to inspect .tar.gz archive".to_string());
                }
                check_archive_modes_safe(&String::from_utf8_lossy(&mode_out.stdout), false)?;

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
                let mode_out = Command::new("unzip")
                    .args(["-Z"])
                    .arg(&archive_path)
                    .output()
                    .map_err(|e| format!("Failed to inspect zip archive modes: {}", e))?;
                if !mode_out.status.success() {
                    return Err("Failed to inspect .zip archive".to_string());
                }
                check_archive_modes_safe(&String::from_utf8_lossy(&mode_out.stdout), true)?;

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

        fs::create_dir_all(managed_root).map_err(|e| e.to_string())?;

        let stage_dir = tmp_root.join("stage");
        let _ = fs::remove_dir_all(&stage_dir);
        copy_dir_recursive_excluding(&pkg_src, &stage_dir, &["target", ".zig-cache", "zig-out", ".kite-sdk"])?;

        let stage_bin_dir = tmp_root.join("bin");
        let built_bin = compile_plugin_in_staging(
            &stage_dir,
            Some(&stage_bin_dir),
            &entry.id,
            &manifest_val,
            force_build,
        )?;

        let manifest_ver = manifest_val
            .get("version")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let resolved_version = match (manifest_ver, entry.version.trim()) {
            (Some(mv), "") => mv,
            (Some(mv), ev) => newer_version_string(&mv, ev),
            (None, "") => "0.1.0".to_string(),
            (None, ev) => ev.to_string(),
        };

        let meta = InstallMeta {
            id: entry.id.clone(),
            source_name: resolved.source_name.clone(),
            version: resolved_version,
            sha256: entry.sha256.clone(),
            archive_url: entry.archive_url.clone(),
            subpath: entry.subpath.clone(),
            git_commit: None,
            installed_at: now,
        };
        let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
        fs::write(stage_dir.join(".install_meta.json"), meta_json).map_err(|e| e.to_string())?;

        finalize_staged_install(managed_root, &stage_dir, built_bin, &entry.id, now)?;
        Ok(meta)
    })();

    let _ = fs::remove_dir_all(&tmp_root);
    res
}

pub fn update_plugins(target: Option<&str>) -> Result<Vec<InstallMeta>, String> {
    update_plugins_with_options(target, false)
}

fn list_installed_in_dir(managed_root: &Path) -> Vec<InstalledPlugin> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(managed_root) else {
        return out;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if !path.join("plugin.json").is_file() {
            continue;
        }
        let Ok(raw) = fs::read_to_string(path.join("plugin.json")) else { continue };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
        let id = val.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if id.is_empty() {
            continue;
        }
        let meta = fs::read_to_string(path.join(".install_meta.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<InstallMeta>(&s).ok());
        let mv = val.get("version").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let cv = meta.as_ref().map(|m| m.version.trim().to_string()).unwrap_or_default();
        let version = match (mv.is_empty(), cv.is_empty()) {
            (false, false) => newer_version_string(&mv, &cv),
            (false, true) => mv,
            (true, false) => cv,
            (true, true) => "local".to_string(),
        };
        out.push(InstalledPlugin {
            id: id.clone(),
            name: val.get("name").and_then(|v| v.as_str()).unwrap_or(&id).to_string(),
            version,
            enabled: true,
            is_symlink: false,
            path,
            meta,
        });
    }
    out
}

pub fn update_plugins_with_options(
    target: Option<&str>,
    force_build: bool,
) -> Result<Vec<InstallMeta>, String> {
    refresh_sources(None)?;
    update_plugins_in(&managed_plugin_root(), &user_plugin_root(), target, force_build)
}

pub(crate) fn update_plugins_in(
    managed_root: &Path,
    user_root: &Path,
    target: Option<&str>,
    force_build: bool,
) -> Result<Vec<InstallMeta>, String> {
    let installed = if managed_root == managed_plugin_root() {
        list_installed_plugins()
    } else {
        list_installed_in_dir(managed_root)
    };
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
                    "Plugin '{}' is locally linked/manual, not managed by install_meta",
                    item.id
                ));
            }
            continue;
        };
        if meta.source_name == "local" {
            let local_src = PathBuf::from(&meta.archive_url);
            if local_src.join("plugin.json").is_file() {
                let candidate_ver = read_manifest_version(&local_src).unwrap_or_default();
                if is_version_newer(&candidate_ver, &item.version)
                    || (target.is_some() && (force_build || candidate_ver != item.version))
                {
                    let new_meta = install_plugin_in(
                        managed_root,
                        user_root,
                        &local_src.to_string_lossy(),
                        force_build || candidate_ver != item.version,
                    )?;
                    updated.push(new_meta);
                }
            } else if target.is_some() {
                return Err(format!(
                    "Local source '{}' for '{}' no longer exists",
                    local_src.display(),
                    item.id
                ));
            }
            continue;
        }
        if meta.source_name == "git" || meta.archive_url.starts_with("git+") {
            if let Some(mut spec) = parse_direct_git_spec(&meta.archive_url, false) {
                if spec.subpath.is_none() {
                    spec.subpath = meta.subpath.clone();
                }
                let upstream = hydrate_git_spec(Some(&meta.id), &spec)?;
                let needs_update = is_version_newer(&upstream.version, &item.version)
                    || (target.is_some() && (force_build || upstream.version != item.version));
                if needs_update {
                    let new_meta = install_from_git_spec(
                        managed_root,
                        user_root,
                        &spec,
                        &meta.source_name,
                        Some(&meta.id),
                        Some(&upstream.version),
                        force_build || upstream.version != item.version,
                    )?;
                    updated.push(new_meta);
                }
                continue;
            }
        }
        let lookup = format!("{}/{}", meta.source_name, meta.id);
        let resolved = find_catalog_entry(&lookup).or_else(|_| find_catalog_entry(&meta.id))?;
        let available_ver = effective_catalog_entry_version(&resolved.entry);
        let needs_update = is_version_newer(&available_ver, &item.version)
            || is_version_newer(&available_ver, &meta.version)
            || target.is_some();
        if needs_update {
            let new_meta = install_resolved_entry_in(managed_root, user_root, &resolved, force_build)?;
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
    let bin_path = managed_bin_root().join(id);
    if bin_path.is_file() {
        let _ = fs::remove_file(&bin_path);
    }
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
    let plugin_id = target
        .trim_end_matches('/')
        .split('/')
        .next_back()
        .unwrap_or(target)
        .to_string();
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

        assert!(check_archive_modes_safe("-rw-r--r-- root/root 12 2026-01-01 00:00 a.txt", false).is_ok());
        assert!(check_archive_modes_safe("lrwxrwxrwx root/root 0 2026-01-01 00:00 bad -> /etc/passwd", false).is_err());
        assert!(check_archive_modes_safe("hrw-r--r-- root/root 0 2026-01-01 00:00 bad link to /etc/passwd", false).is_err());
        assert!(check_archive_modes_safe("Archive: t.zip\n?rw-------  2.0 unx 2 b- stor 26-Nov-27 21:49 a/b.txt\n1 file", true).is_ok());
        assert!(check_archive_modes_safe("Archive: t.zip\nlrwxrwxrwx  2.0 unx 9 tx stor 26-Nov-27 21:49 bad\n", true).is_err());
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
        let doc = parse_catalog_doc(&bytes, &src.url).unwrap();
        let calc = doc.plugins.iter().find(|p| p.id == "calculator").unwrap();
        assert!(!calc.description.is_empty());
        assert!(doc.plugins.iter().any(|p| p.id == "gopass"));
        assert!(doc.plugins.iter().any(|p| p.id == "wallpapers"));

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

    #[test]
    fn test_version_comparison_and_go_staging_compile() {
        assert!(is_version_newer("0.2.0", "0.1.9"));
        assert!(is_version_newer("v1.10.0", "1.2.0"));
        assert!(!is_version_newer("0.2.0", "0.2.0"));
        assert!(!is_version_newer("0.1.0", "0.2.0"));

        if !command_exists_in_path("go") {
            return;
        }
        let example_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/go-ports");
        if !example_dir.join("plugin.json").is_file() {
            return;
        }

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("kite-compile-test-{}-{}", std::process::id(), nanos));
        let stage = tmp.join("pkg");
        let sdk_tmp = tmp.join("sdk");
        copy_dir_recursive_excluding(&example_dir, &stage, &["target", ".zig-cache", "zig-out"]).unwrap();
        crate::sdk::install_sdk_in(&sdk_tmp, "go", None, Some("0.2.0"), false).unwrap();

        let prev_sdk = std::env::var_os("KITE_SDK_DIR");
        std::env::set_var("KITE_SDK_DIR", &sdk_tmp);

        let stage_bin = tmp.join("bin");
        let manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(stage.join("plugin.json")).unwrap()).unwrap();
        let built = compile_plugin_in_staging(&stage, Some(&stage_bin), "go-ports", &manifest, true);

        match prev_sdk {
            Some(v) => std::env::set_var("KITE_SDK_DIR", v),
            None => std::env::remove_var("KITE_SDK_DIR"),
        }

        let built_path = built.unwrap().expect("Expected compiled Go binary path");
        assert!(is_executable_file(&built_path));
        assert_eq!(built_path, stage_bin.join("go-ports"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_pointer_registry_and_tagless_manifest_upgrade() {
        if !command_exists_in_path("git") || !command_exists_in_path("go") {
            return;
        }
        let example_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/go-ports");
        if !example_dir.join("plugin.json").is_file() {
            return;
        }

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("kite-git-test-{}-{}", std::process::id(), nanos));
        let repo_dir = tmp.join("monorepo");
        let repo_sub = repo_dir.join("plugins/go-ports");
        let other_sub = repo_dir.join("plugins/unrelated");
        let managed_root = tmp.join("managed");
        let bin_root = tmp.join("bin");
        let user_root = tmp.join("user");
        let sdk_tmp = tmp.join("sdk");
        fs::create_dir_all(&managed_root).unwrap();
        fs::create_dir_all(&user_root).unwrap();
        fs::create_dir_all(&other_sub).unwrap();
        fs::write(other_sub.join("README.md"), "unrelated").unwrap();
        copy_dir_recursive_excluding(&example_dir, &repo_sub, &["target", ".zig-cache", "zig-out"]).unwrap();
        crate::sdk::install_sdk_in(&sdk_tmp, "go", None, Some("0.2.0"), false).unwrap();

        let git = |args: &[&str]| {
            let st = Command::new("git")
                .current_dir(&repo_dir)
                .env("GIT_AUTHOR_NAME", "KITE Test")
                .env("GIT_AUTHOR_EMAIL", "test@kite.local")
                .env("GIT_COMMITTER_NAME", "KITE Test")
                .env("GIT_COMMITTER_EMAIL", "test@kite.local")
                .args(args)
                .status()
                .unwrap();
            assert!(st.success(), "git {:?} failed", args);
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "initial 0.2.0"]);

        // Test sparse checkout isolates only the requested plugin subpath
        let ssh_spec = parse_direct_git_spec("git@github.com:owner/repo#plugins/go-ports", true).unwrap();
        assert_eq!(ssh_spec.repo_url, "git@github.com:owner/repo");
        assert_eq!(ssh_spec.subpath.as_deref(), Some("plugins/go-ports"));
        let sparse_dest = tmp.join("sparse-check");
        clone_git_repo(
            &format!("file://{}", repo_dir.display()),
            Some("plugins/go-ports"),
            &sparse_dest,
        )
        .unwrap();
        assert!(sparse_dest.join("plugins/go-ports/plugin.json").is_file());
        assert!(!sparse_dest.join("plugins/unrelated/README.md").exists());

        // Test pointer-only registry hydration against the multi-plugin git repo subpath
        let ptr_json = serde_json::json!({
            "schema": 2,
            "name": "test-ptr",
            "plugins": {
                "go-ports": format!("git+file://{}#plugins/go-ports", repo_dir.display())
            }
        });
        let doc = parse_catalog_doc(ptr_json.to_string().as_bytes(), "https://example.invalid/catalogue.json").unwrap();
        assert_eq!(doc.plugins.len(), 1);
        assert_eq!(doc.plugins[0].id, "go-ports");
        assert_eq!(doc.plugins[0].version, "0.2.0");

        let prev_sdk = std::env::var_os("KITE_SDK_DIR");
        std::env::set_var("KITE_SDK_DIR", &sdk_tmp);

        let git_target = format!("git+file://{}#plugins/go-ports", repo_dir.display());
        let meta1 = install_plugin_in(&managed_root, &user_root, &git_target, false).unwrap();
        assert_eq!(meta1.version, "0.2.0");
        assert!(is_executable_file(&bin_root.join("go-ports")));

        // Bump version in plugin.json ONLY (no git tag) and verify update compares local vs upstream plugin.json
        let mut pj: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(repo_sub.join("plugin.json")).unwrap()).unwrap();
        pj["version"] = serde_json::Value::String("0.3.0".to_string());
        fs::write(
            repo_sub.join("plugin.json"),
            serde_json::to_string_pretty(&pj).unwrap(),
        )
        .unwrap();
        git(&["add", "plugins/go-ports/plugin.json"]);
        git(&["commit", "-q", "-m", "bump version to 0.3.0 without git tag"]);

        let updated = update_plugins_in(&managed_root, &user_root, None, false).unwrap();

        match prev_sdk {
            Some(v) => std::env::set_var("KITE_SDK_DIR", v),
            None => std::env::remove_var("KITE_SDK_DIR"),
        }

        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].version, "0.3.0");
        assert!(is_executable_file(&bin_root.join("go-ports")));

        // Verify hidden .staging-*/.backup-* dirs are ignored and failed compiles leave zero leftovers
        let hidden_stage = managed_root.join(".staging-stale-plugin");
        fs::create_dir_all(&hidden_stage).unwrap();
        fs::write(
            hidden_stage.join("plugin.json"),
            r#"{"id":"stale-plug","name":"Stale","api_version":2}"#,
        )
        .unwrap();
        assert!(list_installed_in_dir(&managed_root)
            .iter()
            .all(|p| p.id != "stale-plug"));
        let _ = fs::remove_dir_all(&hidden_stage);

        let broken_src = tmp.join("broken-go");
        fs::create_dir_all(&broken_src).unwrap();
        fs::write(
            broken_src.join("plugin.json"),
            r#"{"id":"broken-go","name":"Broken","version":"0.1.0","sdk":"go","api_version":2,"entrypoint":["./broken-go"]}"#,
        )
        .unwrap();
        fs::write(broken_src.join("go.mod"), "module broken-go\ngo 1.21\n").unwrap();
        fs::write(broken_src.join("main.go"), "package main\nfunc main() { BAD_SYNTAX }\n").unwrap();
        assert!(install_plugin_in(&managed_root, &user_root, broken_src.to_str().unwrap(), false).is_err());
        let stray_stage = fs::read_dir(&managed_root)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with(".staging-"));
        assert!(!stray_stage, "Failed install must not leave .staging-* directories");

        // Verify "." relative pointer works for standalone catalogue.json
        let solo_dir = tmp.join("solo-cat");
        fs::create_dir_all(&solo_dir).unwrap();
        fs::write(
            solo_dir.join("plugin.json"),
            r#"{"id":"solo-plug","name":"Solo","version":"0.4.0","api_version":2}"#,
        )
        .unwrap();
        let solo_cat = r#"{"schema":2,"name":"solo","plugins":{"solo-plug":"."}}"#;
        let solo_doc = parse_catalog_doc(solo_cat.as_bytes(), solo_dir.to_str().unwrap()).unwrap();
        assert_eq!(solo_doc.plugins.len(), 1);
        assert_eq!(solo_doc.plugins[0].id, "solo-plug");
        assert_eq!(solo_doc.plugins[0].version, "0.4.0");
        assert!(solo_doc.plugins[0].subpath.is_none());

        let _ = fs::remove_dir_all(&tmp);
    }
}
