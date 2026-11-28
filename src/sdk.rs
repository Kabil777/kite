use crate::catalog::{
    check_archive_modes_safe, check_archive_paths_safe, copy_dir_recursive_excluding, fetch_bytes,
    sha256_file,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub const SUPPORTED_SDKS: &[&str] = &["rust", "go", "node", "zig", "ruby", "python"];
pub const SDK_RELEASE_BASE: &str = "https://github.com/Kabil777/kite/releases";
const SDK_COPY_EXCLUDES: &[&str] = &["target", "node_modules", ".zig-cache", "zig-out"];

#[derive(Debug, Clone)]
pub struct SdkInfo {
    pub lang: String,
    pub installed: bool,
    pub path: PathBuf,
    pub version: Option<String>,
}

/// Normalize a user-supplied SDK language name or alias to a canonical SDK identifier.
pub fn normalize_lang(raw: &str) -> Result<&'static str, String> {
    match raw.trim().to_lowercase().as_str() {
        "rust" | "rs" => Ok("rust"),
        "go" | "golang" => Ok("go"),
        "node" | "nodejs" | "node.js" | "js" | "ts" | "typescript" => Ok("node"),
        "zig" => Ok("zig"),
        "ruby" | "rb" => Ok("ruby"),
        "python" | "py" | "python3" => Ok("python"),
        other => Err(format!(
            "Unsupported SDK '{}'. Supported languages: {}",
            other,
            SUPPORTED_SDKS.join(", ")
        )),
    }
}

/// Return the root directory under XDG data where KITE SDKs are installed.
pub fn sdk_root_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("KITE_SDK_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("kite-shell")
        .join("sdk")
}

/// Return the installation directory for a specific canonical SDK language.
pub fn sdk_dir(lang: &str) -> Result<PathBuf, String> {
    sdk_dir_in(&sdk_root_dir(), lang)
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// Compute a valid Zig `build.zig.zon` package fingerprint (`checksum << 32 | id`).
fn zig_package_fingerprint(pkg_name: &str) -> u64 {
    let checksum = crc32_ieee(pkg_name.as_bytes()) as u64;
    let id: u64 = 0x4b49_5445; // "KITE" (non-zero, != 0xffffffff)
    (checksum << 32) | id
}

/// Return `(joined RUBYLIB, sdk_ruby_dir)` when the Ruby SDK is installed.
pub fn rubylib_with_sdk() -> Option<(String, PathBuf)> {
    let ruby_dir = sdk_dir("ruby").ok()?;
    if !ruby_dir.join("kite_plugin.rb").is_file() {
        return None;
    }
    let sdk_str = ruby_dir.to_string_lossy().to_string();
    let combined = match std::env::var("RUBYLIB") {
        Ok(prev) if !prev.trim().is_empty() => format!("{}:{}", sdk_str, prev),
        _ => sdk_str,
    };
    Some((combined, ruby_dir))
}

/// Ensure `<plugin_dir>/node_modules/@kite-launcher/sdk` points to `sdk_path`.
pub fn ensure_node_sdk_symlink(plugin_dir: &Path, sdk_path: &Path) -> Result<(), String> {
    if !sdk_path.join("index.mjs").is_file() {
        return Ok(());
    }
    let scope_dir = plugin_dir.join("node_modules").join("@kite-launcher");
    fs::create_dir_all(&scope_dir).map_err(|e| e.to_string())?;
    let link_path = scope_dir.join("sdk");
    if let Ok(meta) = fs::symlink_metadata(&link_path) {
        if meta.file_type().is_symlink() {
            if let Ok(cur) = fs::read_link(&link_path) {
                if cur == sdk_path {
                    return Ok(());
                }
            }
            let _ = fs::remove_file(&link_path);
        } else {
            return Ok(());
        }
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(sdk_path, &link_path).map_err(|e| e.to_string())?;
    #[cfg(not(unix))]
    copy_dir_recursive_excluding(sdk_path, &link_path, SDK_COPY_EXCLUDES)?;
    Ok(())
}

/// Ensure `<plugin_dir>/.kite-sdk` points to `sdk_path` for portable relative `build.zig.zon` imports.
pub fn ensure_zig_sdk_symlink(plugin_dir: &Path, sdk_path: &Path) -> Result<(), String> {
    if !sdk_path.join("build.zig.zon").is_file() {
        return Ok(());
    }
    let link_path = plugin_dir.join(".kite-sdk");
    if let Ok(meta) = fs::symlink_metadata(&link_path) {
        if meta.file_type().is_symlink() {
            if let Ok(cur) = fs::read_link(&link_path) {
                if cur == sdk_path {
                    return Ok(());
                }
            }
            let _ = fs::remove_file(&link_path);
        } else {
            return Ok(());
        }
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(sdk_path, &link_path).map_err(|e| e.to_string())?;
    #[cfg(not(unix))]
    copy_dir_recursive_excluding(sdk_path, &link_path, SDK_COPY_EXCLUDES)?;
    Ok(())
}

/// Wire `node_modules/@kite-launcher/sdk` automatically for Node SDK plugins.
pub(crate) fn ensure_node_sdk_symlink_if_needed(plugin_dir: &Path) -> Result<(), String> {
    let mut uses_node_sdk = false;
    if let Ok(raw) = fs::read_to_string(plugin_dir.join("plugin.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if val
                .get("sdk")
                .and_then(|v| v.as_str())
                .and_then(|s| normalize_lang(s).ok())
                == Some("node")
            {
                uses_node_sdk = true;
            }
        }
    }
    if !uses_node_sdk {
        if let Ok(pkg) = fs::read_to_string(plugin_dir.join("package.json")) {
            if pkg.contains("@kite-launcher/sdk") {
                uses_node_sdk = true;
            }
        }
    }
    if !uses_node_sdk {
        return Ok(());
    }
    let node_sdk = ensure_sdk_installed("node")?;
    ensure_node_sdk_symlink(plugin_dir, &node_sdk)
}

pub fn sdk_dir_in(root: &Path, lang: &str) -> Result<PathBuf, String> {
    let norm = normalize_lang(lang)?;
    Ok(root.join(norm))
}

fn marker_file_for(lang: &str) -> &'static str {
    match lang {
        "rust" => "Cargo.toml",
        "go" => "go.mod",
        "node" => "package.json",
        "zig" => "build.zig.zon",
        "ruby" => "kite_plugin.rb",
        "python" => "plugin_api.py",
        _ => "",
    }
}

fn extract_quoted_field(text: &str, key_prefix: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(key_prefix) {
            if let Some(first_q) = trimmed.find('"') {
                let rest = &trimmed[first_q + 1..];
                if let Some(end_q) = rest.find('"') {
                    let val = rest[..end_q].trim();
                    if !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
            }
        }
    }
    None
}

fn detect_installed_version(dir: &Path, lang: &str) -> Option<String> {
    let stamp = dir.join(".kite-sdk-version");
    if let Ok(s) = fs::read_to_string(&stamp) {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    match lang {
        "rust" => fs::read_to_string(dir.join("Cargo.toml"))
            .ok()
            .and_then(|s| extract_quoted_field(&s, "version")),
        "node" => fs::read_to_string(dir.join("package.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(|s| s.to_string())),
        "zig" => fs::read_to_string(dir.join("build.zig.zon"))
            .ok()
            .and_then(|s| extract_quoted_field(&s, ".version")),
        _ => None,
    }
}

/// List all supported SDKs and their installation status under `sdk_root_dir()`.
pub fn list_sdks() -> Vec<SdkInfo> {
    list_sdks_in(&sdk_root_dir())
}

pub fn list_sdks_in(root: &Path) -> Vec<SdkInfo> {
    SUPPORTED_SDKS
        .iter()
        .map(|&lang| {
            let path = root.join(lang);
            let marker = marker_file_for(lang);
            let installed = !marker.is_empty() && path.join(marker).is_file();
            let version = if installed {
                detect_installed_version(&path, lang)
            } else {
                None
            };
            SdkInfo {
                lang: lang.to_string(),
                installed,
                path,
                version,
            }
        })
        .collect()
}

fn default_local_checkout_candidates(lang: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let manifest_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if lang == "python" {
        out.push(manifest_root.join("sdk").join("python"));
        out.push(manifest_root.join("..").join("kite_plugins"));
        if let Some(home) = dirs::home_dir() {
            out.push(home.join("Projects/kite/sdk/python"));
            out.push(home.join("Projects/kite_plugins"));
        }
        if let Some(data_dir) = dirs::data_dir() {
            out.push(data_dir.join("kite-shell"));
        }
    } else {
        out.push(manifest_root.join("sdk").join(lang));
        if let Some(home) = dirs::home_dir() {
            out.push(home.join("Projects/kite/sdk").join(lang));
        }
    }
    out
}

fn schema_candidate_paths(custom_base: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(base) = custom_base {
        out.push(base.join("kite-plugin-v2.schema.json"));
        out.push(base.join("docs/kite-plugin-v2.schema.json"));
        if let Some(parent) = base.parent() {
            out.push(parent.join("docs/kite-plugin-v2.schema.json"));
            if let Some(gp) = parent.parent() {
                out.push(gp.join("docs/kite-plugin-v2.schema.json"));
            }
        }
    }
    out.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs/kite-plugin-v2.schema.json"));
    if let Some(home) = dirs::home_dir() {
        out.push(home.join("Projects/kite/docs/kite-plugin-v2.schema.json"));
    }
    out
}

fn resolve_local_sdk_dir(lang: &str, custom_source: Option<&str>) -> Result<Option<PathBuf>, String> {
    let marker = marker_file_for(lang);
    if let Some(src) = custom_source {
        if src.starts_with("http://") || src.starts_with("https://") {
            return Ok(None);
        }
        let p = PathBuf::from(src);
        if p.is_file() {
            if src.ends_with(".tar.gz") || src.ends_with(".tgz") {
                return Ok(None);
            }
            if lang == "python" && p.file_name().and_then(|n| n.to_str()) == Some("plugin_api.py") {
                return Ok(p.parent().map(|d| d.to_path_buf()));
            }
            return Err(format!("Unsupported local SDK file '{}'", p.display()));
        }
        if !p.is_dir() {
            return Err(format!("SDK source path does not exist: {}", p.display()));
        }
        for cand in [p.join("sdk").join(lang), p.join(lang), p.clone()] {
            if cand.join(marker).is_file() {
                return Ok(Some(cand));
            }
        }
        if lang == "python" {
            let sibling = p.join("../kite_plugins");
            if sibling.join("plugin_api.py").is_file() {
                return Ok(Some(sibling));
            }
        }
        return Err(format!(
            "Could not locate '{}' SDK (missing {}) under {}",
            lang,
            marker,
            p.display()
        ));
    }

    for cand in default_local_checkout_candidates(lang) {
        if cand.join(marker).is_file() {
            return Ok(Some(cand));
        }
    }
    Ok(None)
}

fn build_release_archive_url(lang: &str, version: Option<&str>) -> (String, String, String) {
    match version {
        Some(raw) => {
            let tag = if raw.starts_with("sdk-v") {
                raw.to_string()
            } else {
                format!("sdk-v{}", raw.trim_start_matches('v'))
            };
            let ver = tag.trim_start_matches("sdk-v").to_string();
            let filename = format!("kite-sdk-{}-{}.tar.gz", lang, ver);
            let base = format!("{}/download/{}", SDK_RELEASE_BASE, tag);
            (format!("{}/{}", base, filename), format!("{}/SHA256SUMS.txt", base), filename)
        }
        None => {
            let filename = format!("kite-sdk-{}.tar.gz", lang);
            let base = format!("{}/latest/download", SDK_RELEASE_BASE);
            (format!("{}/{}", base, filename), format!("{}/SHA256SUMS.txt", base), filename)
        }
    }
}

fn verify_sha256_against_manifest(archive_path: &Path, filename: &str, sums_bytes: &[u8]) -> Result<(), String> {
    let text = String::from_utf8_lossy(sums_bytes);
    let expected = text
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let digest = parts.next()?;
            let name = parts.next()?;
            let clean = name.trim_start_matches('*').trim_start_matches("./");
            if clean == filename || clean.ends_with(&format!("/{}", filename)) {
                Some(digest.to_lowercase())
            } else {
                None
            }
        })
        .ok_or_else(|| format!("SHA256SUMS.txt does not list '{}'", filename))?;
    let actual = sha256_file(archive_path)?;
    if actual != expected {
        return Err(format!(
            "SHA-256 mismatch for {}: expected {}, got {}",
            filename, expected, actual
        ));
    }
    Ok(())
}

fn locate_extracted_sdk(extract_dir: &Path, lang: &str) -> Option<PathBuf> {
    let marker = marker_file_for(lang);
    if extract_dir.join(marker).is_file() {
        return Some(extract_dir.to_path_buf());
    }
    let direct = extract_dir.join(lang);
    if direct.join(marker).is_file() {
        return Some(direct);
    }
    if let Ok(entries) = fs::read_dir(extract_dir) {
        let dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        if dirs.len() == 1 && dirs[0].join(marker).is_file() {
            return Some(dirs[0].clone());
        }
    }
    None
}

fn stage_python_sdk(src_dir: &Path, stage_pkg: &Path) -> Result<(), String> {
    fs::create_dir_all(stage_pkg).map_err(|e| e.to_string())?;
    let api_src = src_dir.join("plugin_api.py");
    if !api_src.is_file() {
        return Err(format!("Missing plugin_api.py in {}", src_dir.display()));
    }
    fs::copy(&api_src, stage_pkg.join("plugin_api.py")).map_err(|e| e.to_string())?;

    if let Some(schema) = schema_candidate_paths(Some(src_dir))
        .into_iter()
        .find(|p| p.is_file())
    {
        fs::copy(schema, stage_pkg.join("kite-plugin-v2.schema.json")).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn sync_python_data_copy(installed_sdk_dir: &Path, root: &Path) {
    if root != sdk_root_dir() {
        return;
    }
    if let Some(parent) = root.parent() {
        let src = installed_sdk_dir.join("plugin_api.py");
        if src.is_file() {
            let _ = fs::copy(src, parent.join("plugin_api.py"));
        }
    }
}

/// Install a single SDK (`rust`, `go`, `node`, `zig`, `ruby`, `python`) into `sdk_root_dir()`.
pub fn install_sdk(
    lang: &str,
    source: Option<&str>,
    version: Option<&str>,
    remote_only: bool,
) -> Result<SdkInfo, String> {
    install_sdk_in(&sdk_root_dir(), lang, source, version, remote_only)
}

pub fn install_sdk_in(
    root: &Path,
    lang: &str,
    source: Option<&str>,
    version: Option<&str>,
    remote_only: bool,
) -> Result<SdkInfo, String> {
    let norm = normalize_lang(lang)?;
    fs::create_dir_all(root).map_err(|e| e.to_string())?;

    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let tmp_root = root
        .join(".staging")
        .join(format!("{}-{}-{}", norm, std::process::id(), elapsed.as_nanos()));
    let _ = fs::remove_dir_all(&tmp_root);
    fs::create_dir_all(&tmp_root).map_err(|e| e.to_string())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp_root, fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
    }

    let result = (|| -> Result<SdkInfo, String> {
        let local_dir = if remote_only {
            None
        } else {
            resolve_local_sdk_dir(norm, source)?
        };

        let stage_pkg = tmp_root.join("pkg");
        if let Some(src_dir) = local_dir {
            if norm == "python" {
                stage_python_sdk(&src_dir, &stage_pkg)?;
            } else {
                copy_dir_recursive_excluding(&src_dir, &stage_pkg, SDK_COPY_EXCLUDES)?;
            }
        } else {
            let (archive_url, sums_url, filename, is_official_release) = match source {
                Some(s) => {
                    let fname = Path::new(s)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("sdk.tar.gz")
                        .to_string();
                    (s.to_string(), None, fname, false)
                }
                None => {
                    let (url, sums, fname) = build_release_archive_url(norm, version);
                    (url, Some(sums), fname, true)
                }
            };

            let archive_bytes = fetch_bytes(&archive_url)?;
            let archive_path = tmp_root.join("sdk.tar.gz");
            fs::write(&archive_path, &archive_bytes).map_err(|e| e.to_string())?;

            if is_official_release {
                if let Some(sums) = sums_url {
                    let sums_bytes = fetch_bytes(&sums)?;
                    verify_sha256_against_manifest(&archive_path, &filename, &sums_bytes)?;
                }
            }

            let mode_out = Command::new("tar")
                .args(["-tvzf"])
                .arg(&archive_path)
                .output()
                .map_err(|e| format!("Failed to inspect tar archive modes: {}", e))?;
            if !mode_out.status.success() {
                return Err(format!("Failed to inspect archive '{}'", archive_url));
            }
            check_archive_modes_safe(&String::from_utf8_lossy(&mode_out.stdout), false)?;

            let list_out = Command::new("tar")
                .args(["-tzf"])
                .arg(&archive_path)
                .output()
                .map_err(|e| format!("Failed to inspect tar archive paths: {}", e))?;
            if !list_out.status.success() {
                return Err(format!("Failed to read archive '{}'", archive_url));
            }
            let paths: Vec<String> = String::from_utf8_lossy(&list_out.stdout)
                .lines()
                .map(|s| s.to_string())
                .collect();
            check_archive_paths_safe(&paths)?;

            let extract_dir = tmp_root.join("extract");
            fs::create_dir_all(&extract_dir).map_err(|e| e.to_string())?;
            let ex_out = Command::new("tar")
                .args(["-xzf"])
                .arg(&archive_path)
                .arg("-C")
                .arg(&extract_dir)
                .output()
                .map_err(|e| format!("Failed to extract tar archive: {}", e))?;
            if !ex_out.status.success() {
                return Err(format!("Failed to extract archive '{}'", archive_url));
            }

            let extracted = locate_extracted_sdk(&extract_dir, norm).ok_or_else(|| {
                format!(
                    "Extracted archive does not contain '{}' SDK ({})",
                    norm,
                    marker_file_for(norm)
                )
            })?;
            if norm == "python" {
                stage_python_sdk(&extracted, &stage_pkg)?;
            } else {
                copy_dir_recursive_excluding(&extracted, &stage_pkg, SDK_COPY_EXCLUDES)?;
            }
        }

        if let Some(ver) = version {
            let _ = fs::write(stage_pkg.join(".kite-sdk-version"), format!("{}\n", ver.trim()));
        }

        let target_dir = root.join(norm);
        let backup_dir = tmp_root.join("backup");
        if target_dir.exists() {
            fs::rename(&target_dir, &backup_dir).map_err(|e| e.to_string())?;
        }
        if let Err(err) = fs::rename(&stage_pkg, &target_dir) {
            if backup_dir.exists() {
                let _ = fs::rename(&backup_dir, &target_dir);
            }
            return Err(format!("Failed to finalize SDK installation: {}", err));
        }

        if norm == "python" {
            sync_python_data_copy(&target_dir, root);
        }

        let detected_ver = detect_installed_version(&target_dir, norm);
        Ok(SdkInfo {
            lang: norm.to_string(),
            installed: true,
            path: target_dir,
            version: detected_ver,
        })
    })();

    let _ = fs::remove_dir_all(&tmp_root);
    result
}

/// Ensure `lang` SDK is installed under `sdk_root_dir()`, installing locally/remotely if missing.
pub fn ensure_sdk_installed(lang: &str) -> Result<PathBuf, String> {
    let norm = normalize_lang(lang)?;
    let dir = sdk_dir(norm)?;
    let marker = marker_file_for(norm);
    if !marker.is_empty() && dir.join(marker).is_file() {
        return Ok(dir);
    }
    let info = install_sdk(norm, None, None, false)?;
    Ok(info.path)
}

/// Remove an installed SDK directory under `sdk_root_dir()`.
pub fn uninstall_sdk(lang: &str) -> Result<PathBuf, String> {
    uninstall_sdk_in(&sdk_root_dir(), lang)
}

pub fn uninstall_sdk_in(root: &Path, lang: &str) -> Result<PathBuf, String> {
    let target = sdk_dir_in(root, lang)?;
    if !target.exists() {
        return Err(format!("SDK '{}' is not installed at {}", lang, target.display()));
    }
    fs::remove_dir_all(&target).map_err(|e| format!("Failed to remove {}: {}", target.display(), e))?;
    Ok(target)
}

fn validate_plugin_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!(
            "Invalid plugin id '{}': use only ASCII letters, digits, '-' or '_'",
            id
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ScaffoldOptions {
    pub with_catalog: bool,
    pub with_git: bool,
}

fn write_or_update_catalog_json(
    catalog_path: &Path,
    default_name: &str,
    plugin_id: &str,
    pointer: &str,
) -> Result<(), String> {
    let mut doc = if catalog_path.is_file() {
        let raw = fs::read_to_string(catalog_path).map_err(|e| e.to_string())?;
        serde_json::from_str::<serde_json::Value>(&raw)
            .map_err(|e| format!("Invalid existing {}: {}", catalog_path.display(), e))?
    } else {
        serde_json::json!({
            "schema": 2,
            "name": default_name,
            "plugins": {}
        })
    };
    let obj = doc
        .as_object_mut()
        .ok_or_else(|| format!("Existing {} must be a JSON object", catalog_path.display()))?;
    obj.entry("schema").or_insert_with(|| serde_json::json!(2));
    obj.entry("name")
        .or_insert_with(|| serde_json::json!(default_name));
    let plugins_val = obj
        .entry("plugins")
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let plugins_map = plugins_val
        .as_object_mut()
        .ok_or_else(|| format!("'plugins' in {} must be a JSON object", catalog_path.display()))?;
    plugins_map.insert(plugin_id.to_string(), serde_json::json!(pointer));
    let formatted = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n";
    fs::write(catalog_path, formatted).map_err(|e| e.to_string())
}

fn ensure_git_repo_and_ignore(
    git_root: &Path,
    plugin_dir: &Path,
    plugin_id: &str,
) -> Result<(), String> {
    let ignore_path = plugin_dir.join(".gitignore");
    if !ignore_path.exists() {
        let content = format!(
            "/target\nCargo.lock\n/.zig-cache\n/zig-out\n/.kite-sdk\n/node_modules\n__pycache__/\n*.py[cod]\n*.o\n*.so\n/{id}\n",
            id = plugin_id
        );
        fs::write(&ignore_path, content).map_err(|e| e.to_string())?;
    }
    if !git_root.join(".git").exists() {
        let out = Command::new("git")
            .arg("-C")
            .arg(git_root)
            .args(["init", "-q"])
            .output()
            .map_err(|e| format!("Failed to run git init in {}: {}", git_root.display(), e))?;
        if !out.status.success() {
            return Err(format!(
                "git init failed in {}: {}",
                git_root.display(),
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
    }
    Ok(())
}

/// Generate a runnable plugin skeleton wired to the installed SDK for `lang`.
pub fn scaffold_plugin(
    plugin_id: &str,
    lang: &str,
    out_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    scaffold_plugin_with_options(plugin_id, lang, out_dir, ScaffoldOptions::default())
}

pub fn scaffold_plugin_with_options(
    plugin_id: &str,
    lang: &str,
    out_dir: Option<&Path>,
    opts: ScaffoldOptions,
) -> Result<PathBuf, String> {
    scaffold_plugin_in_with_options(&sdk_root_dir(), plugin_id, lang, out_dir, opts)
}

pub fn scaffold_plugin_in(
    sdk_root: &Path,
    plugin_id: &str,
    lang: &str,
    out_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    scaffold_plugin_in_with_options(
        sdk_root,
        plugin_id,
        lang,
        out_dir,
        ScaffoldOptions::default(),
    )
}

pub fn scaffold_plugin_in_with_options(
    sdk_root: &Path,
    plugin_id: &str,
    lang: &str,
    out_dir: Option<&Path>,
    opts: ScaffoldOptions,
) -> Result<PathBuf, String> {
    validate_plugin_id(plugin_id)?;
    let norm = normalize_lang(lang)?;
    let sdk_path = sdk_root.join(norm);
    let target_dir = match out_dir {
        Some(dir) => dir.to_path_buf(),
        None => PathBuf::from(plugin_id),
    };
    if target_dir.exists() && fs::read_dir(&target_dir).map(|mut r| r.next().is_some()).unwrap_or(false) {
        return Err(format!(
            "Target directory '{}' already exists and is not empty",
            target_dir.display()
        ));
    }
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

    let sdk_str = sdk_path.to_string_lossy().to_string();
    let entrypoint = match norm {
        "rust" | "go" => serde_json::json!([format!("./{}", plugin_id)]),
        "zig" => serde_json::json!([format!("./zig-out/bin/{}", plugin_id)]),
        "node" => serde_json::json!(["node", "plugin.mjs"]),
        "ruby" => serde_json::json!(["ruby", "plugin.rb"]),
        "python" => serde_json::json!(["python3", "plugin.py"]),
        _ => serde_json::json!([]),
    };

    let mut manifest = serde_json::json!({
        "id": plugin_id,
        "name": plugin_id,
        "version": "0.1.0",
        "sdk": norm,
        "description": format!("KITE v2 plugin built with the {} SDK", norm),
        "api_version": 2
    });
    if !matches!(norm, "rust" | "go" | "zig") {
        manifest["entrypoint"] = entrypoint;
    }
    fs::write(
        target_dir.join("plugin.json"),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;

    match norm {
        "rust" => {
            fs::create_dir_all(target_dir.join("src")).map_err(|e| e.to_string())?;
            fs::write(
                target_dir.join("Cargo.toml"),
                format!(
                    "[package]\nname = \"{id}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nkite-plugin = {{ path = \"{sdk}\" }}\nserde_json = \"1.0\"\n",
                    id = plugin_id,
                    sdk = sdk_str
                ),
            )
            .map_err(|e| e.to_string())?;
            fs::write(
                target_dir.join("src/main.rs"),
                format!(
                    "use kite_plugin::{{Catalog, EventOutcome, Layout, Node, ResultItem, View, serve}};\n\nfn main() {{\n    serve(\n        |query, _host| {{\n            let mut item = ResultItem::copy(\"hello\", format!(\"Hello from {id}: {{}}\", query), query);\n            item.preview = Some(Node::markdown(\"preview\", format!(\"# {id}\\n\\nQuery: `{{}}`\", query)));\n            View {{\n                catalog: Some(Catalog {{\n                    layout: Some(Layout::ListDetail),\n                    placeholder: Some(\"Type to search...\".to_string()),\n                    ..Default::default()\n                }}),\n                results: vec![item],\n                ..Default::default()\n            }}\n        }},\n        |_ev, _host| EventOutcome::Ok,\n    );\n}}\n",
                    id = plugin_id
                ),
            )
            .map_err(|e| e.to_string())?;
        }
        "go" => {
            fs::write(
                target_dir.join("go.mod"),
                format!(
                    "module {id}\n\ngo 1.21\n\nrequire github.com/Kabil777/kite/sdk/go v0.2.0\n\nreplace github.com/Kabil777/kite/sdk/go => {sdk}\n",
                    id = plugin_id,
                    sdk = sdk_str
                ),
            )
            .map_err(|e| e.to_string())?;
            fs::write(
                target_dir.join("main.go"),
                format!(
                    "package main\n\nimport (\n\t\"fmt\"\n\tkite \"github.com/Kabil777/kite/sdk/go\"\n)\n\nfunc main() {{\n\tkite.Serve(\n\t\tfunc(query string, _ kite.Host) kite.View {{\n\t\t\titem := kite.CopyResult(\"hello\", fmt.Sprintf(\"Hello from {id}: %s\", query), query)\n\t\t\tpreview := kite.MarkdownNode(\"preview\", fmt.Sprintf(\"# {id}\\n\\nQuery: `%s`\", query))\n\t\t\titem.Preview = &preview\n\t\t\treturn kite.View{{\n\t\t\t\tCatalog: &kite.Catalog{{Layout: kite.LayoutListDetail, Placeholder: \"Type to search...\"}},\n\t\t\t\tResults: []kite.Result{{item}},\n\t\t\t}}\n\t\t}},\n\t\tnil,\n\t)\n}}\n",
                    id = plugin_id
                ),
            )
            .map_err(|e| e.to_string())?;
        }
        "node" => {
            fs::write(
                target_dir.join("package.json"),
                serde_json::to_string_pretty(&serde_json::json!({
                    "name": plugin_id,
                    "version": "0.1.0",
                    "type": "module",
                    "dependencies": {
                        "@kite-launcher/sdk": "^0.2.0"
                    }
                }))
                .map_err(|e| e.to_string())?
                    + "\n",
            )
            .map_err(|e| e.to_string())?;
            let _ = ensure_node_sdk_symlink(&target_dir, &sdk_path);
            fs::write(
                target_dir.join("plugin.mjs"),
                format!(
                    "import {{ Nodes, Results, serve }} from '@kite-launcher/sdk';\n\nserve((query) => ({{\n  catalog: {{ layout: 'list_detail', placeholder: 'Type to search...' }},\n  results: [\n    Results.copy('hello', `Hello from {id}: ${{query}}`, query, {{\n      preview: Nodes.markdown('preview', `# {id}\\n\\nQuery: \\`${{query}}\\``),\n    }}),\n  ],\n}}));\n",
                    id = plugin_id
                ),
            )
            .map_err(|e| e.to_string())?;
        }
        "zig" => {
            let pkg_ident = plugin_id.replace('-', "_");
            let fp = zig_package_fingerprint(&pkg_ident);
            fs::create_dir_all(target_dir.join("src")).map_err(|e| e.to_string())?;
            let _ = ensure_zig_sdk_symlink(&target_dir, &sdk_path);
            fs::write(
                target_dir.join("build.zig.zon"),
                format!(
                    ".{{\n    .name = .{ident},\n    .version = \"0.1.0\",\n    .fingerprint = 0x{fp:x},\n    .minimum_zig_version = \"0.17.1\",\n    .dependencies = .{{\n        .kite = .{{\n            .path = \".kite-sdk\",\n        }},\n    }},\n    .paths = .{{\"build.zig\", \"build.zig.zon\", \"src\"}},\n}}\n",
                    ident = pkg_ident,
                    fp = fp
                ),
            )
            .map_err(|e| e.to_string())?;
            fs::write(
                target_dir.join("build.zig"),
                format!(
                    "const std = @import(\"std\");\n\npub fn build(b: *std.Build) void {{\n    const target = b.standardTargetOptions(.{{}});\n    const optimize = b.standardOptimizeOption(.{{}});\n    const kite_dep = b.dependency(\"kite\", .{{ .target = target, .optimize = optimize }});\n    const exe = b.addExecutable(.{{\n        .name = \"{id}\",\n        .root_module = b.createModule(.{{\n            .root_source_file = b.path(\"src/main.zig\"),\n            .target = target,\n            .optimize = optimize,\n        }}),\n    }});\n    exe.root_module.addImport(\"kite\", kite_dep.module(\"kite\"));\n    b.installArtifact(exe);\n}}\n",
                    id = plugin_id
                ),
            )
            .map_err(|e| e.to_string())?;
            fs::write(
                target_dir.join("src/main.zig"),
                format!(
                    "const std = @import(\"std\");\nconst kite = @import(\"kite\");\n\nfn onSearch(alloc: std.mem.Allocator, query: []const u8, host: kite.Host) !kite.View {{\n    const title = try std.fmt.allocPrint(alloc, \"Hello from {id}: {{s}}\", .{{query}});\n    const md = try std.fmt.allocPrint(alloc, \"# {id}\\n\\nQuery: `{{s}}`\", .{{query}});\n    var item = try kite.copyResult(alloc, host.plugin_id, \"hello\", title, query);\n    item.preview = kite.markdownNode(\"preview\", md);\n    return .{{\n        .catalog = .{{ .layout = .list_detail, .placeholder = \"Type to search...\" }},\n        .results = try kite.dupeResults(alloc, &.{{item}}),\n    }};\n}}\n\npub fn main(init: std.process.Init) !void {{\n    try kite.serve(init, onSearch, null);\n}}\n",
                    id = plugin_id
                ),
            )
            .map_err(|e| e.to_string())?;
        }
        "ruby" => {
            fs::write(
                target_dir.join("plugin.rb"),
                format!(
                    "# frozen_string_literal: true\n\nsdk_dir = ENV['KITE_SDK_RUBY']\n$LOAD_PATH.unshift(sdk_dir) if sdk_dir && !sdk_dir.empty? && !$LOAD_PATH.include?(sdk_dir)\n$LOAD_PATH.unshift('{sdk}') unless $LOAD_PATH.any? {{ |p| File.exist?(File.join(p, 'kite_plugin.rb')) }}\nrequire 'kite_plugin'\n\nKitePlugin.serve(\n  on_search: ->(query, _host) {{\n    KitePlugin.view(\n      catalog: KitePlugin.catalog(layout: KitePlugin::Layout::LIST_DETAIL, placeholder: 'Type to search...'),\n      results: [\n        KitePlugin.copy_result('hello', \"Hello from {id}: #{{query}}\", query,\n          preview: KitePlugin.markdown_node('preview', \"# {id}\\n\\nQuery: `#{{query}}`\")\n        )\n      ]\n    )\n  }}\n)\n",
                    sdk = sdk_str,
                    id = plugin_id
                ),
            )
            .map_err(|e| e.to_string())?;
        }
        "python" => {
            fs::write(
                target_dir.join("plugin.py"),
                format!(
                    "from pathlib import Path\nimport sys\n\nsys.path.insert(0, str(Path('{sdk}')))\nfrom plugin_api import Catalog, Node, Result, Action, View, serve_stdio\n\n\ndef search(query: str, _host):\n    return View(\n        catalog=Catalog(layout='list_detail', placeholder='Type to search...'),\n        results=[\n            Result(\n                id='hello',\n                title=f'Hello from {id}: {{query}}',\n                action=Action(type='copy', value=query),\n                preview=Node(type='markdown', id='preview', props={{'text': f'# {id}\\n\\nQuery: `{{query}}`'}}),\n            )\n        ],\n    )\n\n\nif __name__ == '__main__':\n    serve_stdio(search, plugin_id='{id}')\n",
                    sdk = sdk_str,
                    id = plugin_id
                ),
            )
            .map_err(|e| e.to_string())?;
        }
        _ => {}
    }

    let mut repo_root_for_git = target_dir.clone();
    if opts.with_catalog {
        let under_plugins_dir = target_dir
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            == Some("plugins")
            && target_dir.file_name().and_then(|n| n.to_str()) == Some(plugin_id);

        if under_plugins_dir {
            if let Some(repo_root) = target_dir.parent().and_then(|p| p.parent()) {
                let catalog_name = repo_root
                    .file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("custom");
                write_or_update_catalog_json(
                    &repo_root.join("catalogue.json"),
                    catalog_name,
                    plugin_id,
                    &format!("./plugins/{}", plugin_id),
                )?;
                repo_root_for_git = repo_root.to_path_buf();
            }
        } else {
            write_or_update_catalog_json(
                &target_dir.join("catalogue.json"),
                plugin_id,
                plugin_id,
                ".",
            )?;
        }
    }

    if opts.with_git {
        ensure_git_repo_and_ignore(&repo_root_for_git, &target_dir, plugin_id)?;
    }

    Ok(target_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_tmp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("kite-sdk-test-{}-{}-{}", tag, std::process::id(), nanos));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_normalize_lang_aliases() {
        assert_eq!(normalize_lang("rs").unwrap(), "rust");
        assert_eq!(normalize_lang("golang").unwrap(), "go");
        assert_eq!(normalize_lang("ts").unwrap(), "node");
        assert_eq!(normalize_lang("py").unwrap(), "python");
        assert_eq!(normalize_lang("rb").unwrap(), "ruby");
        assert_eq!(normalize_lang("zig").unwrap(), "zig");
        assert!(normalize_lang("perl").is_err());
    }

    #[test]
    fn test_install_from_local_checkout_and_uninstall() {
        let root = unique_tmp_dir("local-install");
        let info = install_sdk_in(&root, "go", None, Some("0.2.0"), false).unwrap();
        assert!(info.installed);
        assert!(info.path.join("go.mod").is_file());
        assert_eq!(info.version.as_deref(), Some("0.2.0"));

        let listed = list_sdks_in(&root);
        let go_entry = listed.iter().find(|s| s.lang == "go").unwrap();
        assert!(go_entry.installed);

        uninstall_sdk_in(&root, "go").unwrap();
        assert!(!info.path.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_install_from_tarball_and_reject_unsafe_paths() {
        let tmp = unique_tmp_dir("tarball");
        let sdk_root = tmp.join("installed");
        let tar_path = tmp.join("kite-sdk-rust-0.2.0.tar.gz");
        let repo_sdk = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sdk");

        let status = Command::new("tar")
            .args(["--exclude=target", "-czf"])
            .arg(&tar_path)
            .args(["-C"])
            .arg(&repo_sdk)
            .arg("rust")
            .status()
            .unwrap();
        assert!(status.success());

        let info = install_sdk_in(
            &sdk_root,
            "rust",
            Some(tar_path.to_str().unwrap()),
            None,
            false,
        )
        .unwrap();
        assert!(info.path.join("Cargo.toml").is_file());
        assert_eq!(info.version.as_deref(), Some("0.2.0"));

        // Verify unsafe path traversal in a synthetic tarball is rejected
        let evil_dir = tmp.join("evil");
        fs::create_dir_all(&evil_dir).unwrap();
        fs::write(evil_dir.join("bad"), "x").unwrap();
        let evil_tar = tmp.join("evil.tar.gz");
        let s = Command::new("tar")
            .args(["-czf"])
            .arg(&evil_tar)
            .arg("-C")
            .arg(&evil_dir)
            .args(["--transform", "s|^|../escape/|"])
            .arg("bad")
            .status();
        if let Ok(st) = s {
            if st.success() {
                assert!(install_sdk_in(&sdk_root, "ruby", Some(evil_tar.to_str().unwrap()), None, false).is_err());
            }
        }

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_scaffold_all_languages() {
        let tmp = unique_tmp_dir("scaffold");
        let sdk_root = tmp.join("sdk");
        for lang in SUPPORTED_SDKS {
            let plug_dir = tmp.join(format!("plug-{}", lang));
            let res = scaffold_plugin_in(&sdk_root, &format!("demo_{}", lang), lang, Some(&plug_dir)).unwrap();
            assert!(res.join("plugin.json").is_file());
        }
        assert!(tmp.join("plug-rust/Cargo.toml").is_file());
        assert!(tmp.join("plug-go/go.mod").is_file());
        assert!(tmp.join("plug-node/plugin.mjs").is_file());
        assert!(tmp.join("plug-zig/build.zig.zon").is_file());
        assert!(tmp.join("plug-ruby/plugin.rb").is_file());
        assert!(tmp.join("plug-python/plugin.py").is_file());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_scaffold_with_catalog_and_git() {
        let tmp = unique_tmp_dir("scaffold-opts");
        let sdk_root = tmp.join("sdk");

        // 1. Standalone plugin with catalogue.json (".") + git repo
        let solo_dir = tmp.join("solo-go");
        scaffold_plugin_in_with_options(
            &sdk_root,
            "solo-go",
            "go",
            Some(&solo_dir),
            ScaffoldOptions {
                with_catalog: true,
                with_git: true,
            },
        )
        .unwrap();
        assert!(solo_dir.join(".git").is_dir());
        assert!(solo_dir.join(".gitignore").is_file());
        let solo_cat: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(solo_dir.join("catalogue.json")).unwrap()).unwrap();
        assert_eq!(solo_cat["schema"], 2);
        assert_eq!(solo_cat["plugins"]["solo-go"], ".");

        // 2. Multi-plugin repo layout appends plugins and inits git at repo root
        let mono_root = tmp.join("my-catalog");
        let opts = ScaffoldOptions {
            with_catalog: true,
            with_git: true,
        };
        scaffold_plugin_in_with_options(
            &sdk_root,
            "plug-one",
            "node",
            Some(&mono_root.join("plugins/plug-one")),
            opts,
        )
        .unwrap();
        scaffold_plugin_in_with_options(
            &sdk_root,
            "plug-two",
            "rust",
            Some(&mono_root.join("plugins/plug-two")),
            opts,
        )
        .unwrap();
        assert!(mono_root.join(".git").is_dir());
        assert!(mono_root.join("plugins/plug-one/.gitignore").is_file());
        assert!(mono_root.join("plugins/plug-two/.gitignore").is_file());
        let mono_cat: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(mono_root.join("catalogue.json")).unwrap()).unwrap();
        assert_eq!(mono_cat["plugins"]["plug-one"], "./plugins/plug-one");
        assert_eq!(mono_cat["plugins"]["plug-two"], "./plugins/plug-two");

        // 3. Portable node/ruby imports + node_modules symlink wiring
        let node_mjs = fs::read_to_string(mono_root.join("plugins/plug-one/plugin.mjs")).unwrap();
        assert!(node_mjs.contains("from '@kite-launcher/sdk'"));
        let ruby_dir = tmp.join("ruby-plug");
        scaffold_plugin_in(&sdk_root, "ruby-plug", "ruby", Some(&ruby_dir)).unwrap();
        let ruby_src = fs::read_to_string(ruby_dir.join("plugin.rb")).unwrap();
        assert!(ruby_src.contains("ENV['KITE_SDK_RUBY']") && ruby_src.contains("require 'kite_plugin'"));
        let fake_node_sdk = tmp.join("node-sdk-dist");
        fs::create_dir_all(&fake_node_sdk).unwrap();
        fs::write(fake_node_sdk.join("index.mjs"), "export {};\n").unwrap();
        ensure_node_sdk_symlink(&mono_root.join("plugins/plug-one"), &fake_node_sdk).unwrap();
        assert!(mono_root
            .join("plugins/plug-one/node_modules/@kite-launcher/sdk/index.mjs")
            .is_file());

        let _ = fs::remove_dir_all(&tmp);
    }
}
