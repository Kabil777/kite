use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppItem {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub exec: String,
    pub icon: String,
    pub keywords: String,
    pub frecency: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FrecencyEntry {
    pub count: u32,
    pub last_used: u64,
}

pub type FrecencyMap = HashMap<String, FrecencyEntry>;

fn get_cache_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        PathBuf::from(xdg).join("kite/frecency.json")
    } else if let Some(home) = dirs::home_dir() {
        home.join(".cache/kite/frecency.json")
    } else {
        PathBuf::from("/tmp/kite-frecency.json")
    }
}

pub fn load_frecency() -> FrecencyMap {
    let path = get_cache_path();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(path) {
            if let Ok(map) = serde_json::from_str(&content) {
                return map;
            }
        }
    }
    HashMap::new()
}

pub fn record_launch(app_id: &str) {
    let mut map = load_frecency();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let entry = map.entry(app_id.to_string()).or_default();
    entry.count += 1;
    entry.last_used = now;

    let path = get_cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = fs::write(path, json);
    }
}

fn calculate_frecency_score(entry: &FrecencyEntry, now: u64) -> u32 {
    let age = now.saturating_sub(entry.last_used);
    let recency_multiplier = if age < 3600 * 4 {
        100
    } else if age < 3600 * 24 {
        70
    } else if age < 3600 * 24 * 7 {
        40
    } else if age < 3600 * 24 * 30 {
        20
    } else {
        10
    };
    entry.count * recency_multiplier
}

/// Tokenize a `.desktop` `Exec=` string per the Freedesktop Desktop Entry
/// specification (quotes + backslash escapes) while stripping field codes (`%u`, `%F`, ...).
fn parse_desktop_exec(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut was_quoted = false;
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();

    while let Some(c) = chars.next() {
        match quote {
            Some('\'') => {
                if c == '\'' {
                    quote = None;
                } else {
                    cur.push(c);
                }
            }
            Some('"') => {
                if c == '"' {
                    quote = None;
                } else if c == '\\' {
                    if let Some(&next) = chars.peek() {
                        if matches!(next, '"' | '`' | '$' | '\\') {
                            cur.push(chars.next().unwrap());
                        } else {
                            cur.push('\\');
                        }
                    } else {
                        cur.push('\\');
                    }
                } else {
                    cur.push(c);
                }
            }
            None => {
                if c.is_whitespace() {
                    if in_token {
                        if was_quoted || !cur.starts_with('%') {
                            args.push(std::mem::take(&mut cur));
                        } else {
                            cur.clear();
                        }
                        in_token = false;
                        was_quoted = false;
                    }
                } else if c == '\'' || c == '"' {
                    quote = Some(c);
                    in_token = true;
                    was_quoted = true;
                } else if c == '\\' {
                    in_token = true;
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                } else {
                    in_token = true;
                    cur.push(c);
                }
            }
            Some(_) => {}
        }
    }

    if in_token && (was_quoted || !cur.starts_with('%')) {
        args.push(cur);
    }
    args
}

pub fn desktop_application_dirs() -> Vec<PathBuf> {
    let mut search_dirs = Vec::new();
    if let Some(home) = dirs::home_dir() {
        search_dirs.push(home.join(".local/share/applications"));
    }
    if let Ok(xdg_data_dirs) = std::env::var("XDG_DATA_DIRS") {
        for dir in xdg_data_dirs.split(':') {
            if !dir.is_empty() {
                search_dirs.push(PathBuf::from(dir).join("applications"));
            }
        }
    } else {
        search_dirs.push(PathBuf::from("/usr/local/share/applications"));
        search_dirs.push(PathBuf::from("/usr/share/applications"));
    }
    search_dirs
}

#[derive(Default)]
struct AppIconIndex {
    by_wm_class: HashMap<String, String>,
    by_desktop_id: HashMap<String, String>,
    by_exec: HashMap<String, String>,
}

fn extract_exec_binary(raw: &str) -> Option<String> {
    for tok in raw.split_whitespace() {
        let clean = tok.trim_matches(|c| c == '"' || c == '\'');
        if clean.is_empty() || clean == "env" || clean.contains('=') {
            continue;
        }
        return Path::new(clean)
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase());
    }
    None
}

fn build_app_icon_index_from_dirs(dirs: &[PathBuf]) -> AppIconIndex {
    let mut index = AppIconIndex::default();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let Ok(de) = freedesktop_desktop_entry::DesktopEntry::decode(&path, &content) else {
                continue;
            };
            if let Some(t) = de.type_() {
                if t != "Application" {
                    continue;
                }
            }
            let Some(icon) = de.icon().filter(|s| !s.is_empty()) else {
                continue;
            };
            let icon = icon.to_string();

            if let Some(wm) = de.startup_wm_class().filter(|s| !s.is_empty()) {
                index
                    .by_wm_class
                    .entry(wm.to_lowercase())
                    .or_insert_with(|| icon.clone());
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                index
                    .by_desktop_id
                    .entry(stem.to_lowercase())
                    .or_insert_with(|| icon.clone());
            }
            if let Some(exec_raw) = de.exec() {
                if let Some(bin) = extract_exec_binary(exec_raw) {
                    index.by_exec.entry(bin).or_insert_with(|| icon.clone());
                }
            }
        }
    }
    index
}

impl AppIconIndex {
    fn resolve(&self, candidates: &[&str]) -> Option<String> {
        let keys: Vec<String> = candidates
            .iter()
            .map(|c| c.trim().to_lowercase())
            .filter(|c| !c.is_empty())
            .collect();
        for map in [&self.by_wm_class, &self.by_desktop_id, &self.by_exec] {
            for k in &keys {
                if let Some(icon) = map.get(k) {
                    return Some(icon.clone());
                }
            }
        }
        for k in &keys {
            if let Some((_, tail)) = k.rsplit_once('.') {
                for map in [&self.by_wm_class, &self.by_desktop_id, &self.by_exec] {
                    if let Some(icon) = map.get(tail) {
                        return Some(icon.clone());
                    }
                }
            }
        }
        None
    }
}

/// Resolve an icon name/path for a window class or app ID via installed `.desktop` entries.
pub fn resolve_icon_for_app_class(candidates: &[&str]) -> Option<String> {
    static INDEX: OnceLock<AppIconIndex> = OnceLock::new();
    let idx = INDEX.get_or_init(|| build_app_icon_index_from_dirs(&desktop_application_dirs()));
    idx.resolve(candidates)
}

pub fn scan_desktop_applications() -> Vec<AppItem> {
    let frecency_map = load_frecency();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let search_dirs = desktop_application_dirs();

    let mut apps = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    for dir in search_dirs {
        if !dir.exists() {
            continue;
        }
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("desktop") {
                continue;
            }

            let file_name = match path.file_name().and_then(|s| s.to_str()) {
                Some(n) => n.to_string(),
                None => continue,
            };

            if seen_ids.contains(&file_name) {
                continue;
            }

            let content = match fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => continue,
            };

            if let Ok(entry) = freedesktop_desktop_entry::DesktopEntry::decode(&path, &content) {
                if entry.no_display() {
                    continue;
                }
                if let Some(type_val) = entry.type_() {
                    if type_val != "Application" {
                        continue;
                    }
                }

                let name = entry.name(None).unwrap_or(std::borrow::Cow::Borrowed("")).to_string();
                if name.is_empty() {
                    continue;
                }

                let exec = entry.exec().unwrap_or("").to_string();
                if exec.is_empty() {
                    continue;
                }

                let subtitle = entry.comment(None).unwrap_or(std::borrow::Cow::Borrowed("")).to_string();
                let icon = entry.icon().unwrap_or("application-x-executable").to_string();
                let keywords = entry.keywords().map(|kw| kw.to_string()).unwrap_or_default();

                let frecency = frecency_map
                    .get(&file_name)
                    .or_else(|| frecency_map.get(&format!("app:{}", file_name)))
                    .map(|f| calculate_frecency_score(f, now))
                    .unwrap_or(0);

                seen_ids.insert(file_name.clone());

                apps.push(AppItem {
                    id: format!("app:{}", file_name),
                    name,
                    subtitle,
                    exec,
                    icon,
                    keywords,
                    frecency,
                });
            }
        }
    }

    // Sort initially by frecency descending, then by name
    apps.sort_by(|a, b| b.frecency.cmp(&a.frecency).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    save_cached_desktop_applications(&apps);
    apps
}

fn get_apps_cache_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        PathBuf::from(xdg).join("kite/apps_index.json")
    } else if let Some(home) = dirs::home_dir() {
        home.join(".cache/kite/apps_index.json")
    } else {
        PathBuf::from("/tmp/kite-apps-index.json")
    }
}

pub fn load_cached_desktop_applications() -> Option<Vec<AppItem>> {
    let path = get_apps_cache_path();
    let content = fs::read_to_string(path).ok()?;
    let mut apps: Vec<AppItem> = serde_json::from_str(&content).ok()?;
    let frecency_map = load_frecency();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    for app in &mut apps {
        app.frecency = frecency_map
            .get(&app.id)
            .map(|e| calculate_frecency_score(e, now))
            .unwrap_or(0);
    }
    apps.sort_by(|a, b| {
        b.frecency
            .cmp(&a.frecency)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Some(apps)
}

pub fn save_cached_desktop_applications(apps: &[AppItem]) {
    let path = get_apps_cache_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(apps) {
        let _ = fs::write(path, json);
    }
}

pub fn launch_app(exec_cmd: &str) -> std::io::Result<()> {
    let parts = parse_desktop_exec(exec_cmd);
    if parts.is_empty() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "Empty exec command"));
    }

    let program = &parts[0];
    let args = &parts[1..];

    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_desktop_exec() {
        assert_eq!(parse_desktop_exec("firefox %u"), vec!["firefox"]);
        assert_eq!(
            parse_desktop_exec("kitty -e htop %F"),
            vec!["kitty", "-e", "htop"]
        );
        assert_eq!(
            parse_desktop_exec("\"/opt/My App/app-bin\" --name=\"Foo \\\"Bar\\\"\" 'arg with spaces' %U"),
            vec![
                "/opt/My App/app-bin",
                "--name=Foo \"Bar\"",
                "arg with spaces",
            ]
        );
    }

    #[test]
    fn test_scan_apps() {
        let apps = scan_desktop_applications();
        assert!(!apps.is_empty(), "Desktop scan should find at least one application");
        assert!(apps[0].id.starts_with("app:"));
    }

    #[test]
    fn test_resolve_icon_from_wm_class() {
        let tmp = std::env::temp_dir().join("kite-icon-index-test");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(
            tmp.join("zen.desktop"),
            "[Desktop Entry]\nType=Application\nName=Zen Browser\nExec=/opt/zen-browser-bin/zen-bin %u\nIcon=zen-browser\nStartupWMClass=zen\n",
        )
        .unwrap();

        let index = build_app_icon_index_from_dirs(&[tmp.clone()]);
        assert_eq!(index.resolve(&["zen"]), Some("zen-browser".to_string()));
        assert_eq!(index.resolve(&["Zen"]), Some("zen-browser".to_string()));
        assert_eq!(index.resolve(&["zen-bin"]), Some("zen-browser".to_string()));
        assert_eq!(index.resolve(&["nonexistent-app"]), None);
        let _ = fs::remove_dir_all(&tmp);
    }
}
