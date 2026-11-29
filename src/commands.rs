use crate::config::KiteConfig;
use crate::model::ResultItem;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct CommandItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub icon: String,
    pub glyph: String,
    pub keywords: String,
    pub action_type: String,
    pub action_value: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct PluginShortcut {
    pub plugin_id: String,
    #[serde(default)]
    pub plugin_name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub glyph: String,
    pub prefix: String,
    #[serde(default)]
    pub prefix_from_config: bool,
    pub shortcut: String,
    #[serde(default)]
    pub shortcut_from_config: bool,
    #[serde(default)]
    pub is_user_dir: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct ShortcutCandidate {
    pub plugin_id: String,
    pub plugin_name: String,
    pub description: String,
    pub icon: String,
    pub glyph: String,
    pub from_config: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrefixMatchResult {
    Single {
        plugin_id: String,
        query: String,
    },
    Conflict {
        prefix: String,
        query: String,
        candidates: Vec<ShortcutCandidate>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutConflict {
    pub kind: &'static str,
    pub trigger: String,
    pub tied_plugins: Vec<String>,
    pub all_plugins: Vec<String>,
    pub resolved_by: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct InlineTriggers {
    #[serde(default)]
    pub require_digit: bool,
    #[serde(default)]
    pub starts_with: Vec<String>,
    #[serde(default)]
    pub contains_any: Vec<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub digit_with_any: Vec<String>,
}

fn default_inline_enabled() -> bool {
    true
}
fn default_inline_min_chars() -> usize {
    2
}
fn default_inline_debounce_ms() -> i32 {
    50
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct InlineManifestSpec {
    #[serde(default = "default_inline_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "default_inline_min_chars")]
    pub min_chars: usize,
    #[serde(default = "default_inline_debounce_ms")]
    pub debounce_ms: i32,
    #[serde(default)]
    pub triggers: InlineTriggers,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct InlineProvider {
    pub plugin_id: String,
    pub plugin_name: String,
    pub role: String,
    pub priority: i32,
    pub priority_from_config: bool,
    pub is_user_dir: bool,
    pub min_chars: usize,
    pub debounce_ms: i32,
    pub triggers: InlineTriggers,
}

fn token_boundary_match(haystack_low: &str, needle_low: &str) -> bool {
    if needle_low.is_empty() {
        return false;
    }
    // Preserve explicit spacing patterns like " in " / " to " directly.
    if needle_low.starts_with(char::is_whitespace) || needle_low.ends_with(char::is_whitespace) {
        return haystack_low.contains(needle_low);
    }
    let bytes = haystack_low.as_bytes();
    for (idx, _) in haystack_low.match_indices(needle_low) {
        let before_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
        let after_idx = idx + needle_low.len();
        let after_ok = after_idx >= bytes.len() || !bytes[after_idx].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

impl InlineTriggers {
    pub fn is_empty(&self) -> bool {
        self.starts_with.iter().all(|s| s.is_empty())
            && self.contains_any.iter().all(|s| s.is_empty())
            && self.keywords.iter().all(|s| s.is_empty())
            && self.digit_with_any.iter().all(|s| s.is_empty())
    }

    pub fn matches(&self, query: &str) -> bool {
        let t = query.trim();
        if t.is_empty() || self.is_empty() {
            return false;
        }
        let has_digit = t.chars().any(|c| c.is_ascii_digit());
        if self.require_digit && !has_digit {
            return false;
        }
        let low = t.to_lowercase();

        if self
            .starts_with
            .iter()
            .filter(|s| !s.is_empty())
            .any(|p| low.starts_with(&p.to_lowercase()))
        {
            return true;
        }
        if self
            .contains_any
            .iter()
            .filter(|s| !s.is_empty())
            .any(|tok| t.contains(tok.as_str()) || low.contains(&tok.to_lowercase()))
        {
            return true;
        }
        if self
            .keywords
            .iter()
            .filter(|s| !s.is_empty())
            .any(|kw| token_boundary_match(&low, &kw.to_lowercase()))
        {
            return true;
        }
        if has_digit
            && self
                .digit_with_any
                .iter()
                .filter(|s| !s.is_empty())
                .any(|tok| low.contains(&tok.to_lowercase()))
        {
            return true;
        }
        false
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub keywords: Option<serde_json::Value>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub shortcut: Option<String>,
    #[serde(default)]
    pub inline: Option<InlineManifestSpec>,
    #[serde(default)]
    pub api_version: Option<i32>,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub glyph: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub command: Option<Vec<String>>,
}

fn manifest_keywords_text(val: Option<&serde_json::Value>, name: &str) -> String {
    let extra = match val {
        Some(serde_json::Value::String(s)) => s.trim().to_lowercase(),
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str())
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    };
    let base = format!("{} plugin addon extension", name.to_lowercase());
    if extra.is_empty() {
        base
    } else {
        format!("{} {}", base, extra)
    }
}

fn is_reserved_builtin_prefix(prefix: &str) -> bool {
    matches!(prefix, ";" | "\"" | "?")
}

fn effective_plugin_shortcuts_for(
    manifest: &PluginManifest,
    cfg: Option<&KiteConfig>,
) -> (String, bool, String, bool) {
    let entry = cfg.and_then(|c| c.plugins.get(&manifest.id));
    let prefix_from_config = entry.and_then(|e| e.prefix.as_ref()).is_some();
    let raw_prefix = entry
        .and_then(|e| e.prefix.as_deref())
        .or(manifest.prefix.as_deref())
        .unwrap_or("")
        .trim();
    let prefix = if raw_prefix.is_empty() || is_reserved_builtin_prefix(raw_prefix) {
        String::new()
    } else {
        raw_prefix.to_string()
    };

    let shortcut_from_config = entry.and_then(|e| e.shortcut.as_ref()).is_some();
    let raw_shortcut = entry
        .and_then(|e| e.shortcut.as_deref())
        .or(manifest.shortcut.as_deref())
        .unwrap_or("")
        .trim();
    let shortcut = if raw_shortcut.is_empty() {
        String::new()
    } else {
        crate::vim::normalize_key_spec(raw_shortcut)
    };
    (prefix, prefix_from_config, shortcut, shortcut_from_config)
}

fn user_plugin_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("~/.config"))
        .join("kite")
        .join("plugin")
}

fn data_plugin_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("~/.local/share"))
        .join("kite")
        .join("plugins")
}

fn has_plugin_api_file(dir: &Path) -> bool {
    dir.join("plugin_api.py").is_file()
}

/// Locate the directory containing the shared `plugin_api.py` module.
pub fn resolve_plugin_api_dir(plugin_dir: Option<&Path>) -> Option<PathBuf> {
    if let Ok(override_dir) = std::env::var("KITE_PLUGIN_API_DIR") {
        let p = PathBuf::from(override_dir);
        if has_plugin_api_file(&p) {
            return Some(p);
        }
    }

    if let Some(dir) = plugin_dir {
        let canonical = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        for ancestor in canonical.ancestors().take(4) {
            if has_plugin_api_file(ancestor) {
                return Some(ancestor.to_path_buf());
            }
        }
    }

    let mut candidates = Vec::new();
    if let Some(cfg_dir) = dirs::config_dir() {
        candidates.push(cfg_dir.join("kite"));
    }
    if let Some(data_dir) = dirs::data_dir() {
        candidates.push(data_dir.join("kite-shell"));
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("Projects").join("kite_plugins"));
    }
    if let Some(sibling) = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("kite_plugins"))
    {
        candidates.push(sibling);
    }

    candidates.into_iter().find(|dir| has_plugin_api_file(dir))
}

/// Build a `PYTHONPATH` value with the shared `plugin_api.py` directory prepended.
pub fn pythonpath_with_plugin_api(plugin_dir: Option<&Path>) -> Result<String, String> {
    let api_dir = resolve_plugin_api_dir(plugin_dir).ok_or_else(|| {
        "Shared plugin_api.py not found; run install.sh or set KITE_PLUGIN_API_DIR".to_string()
    })?;
    let mut paths = vec![api_dir];
    if let Some(existing) = std::env::var_os("PYTHONPATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    std::env::join_paths(paths)
        .map(|os| os.to_string_lossy().into_owned())
        .map_err(|e| format!("Invalid PYTHONPATH: {}", e))
}

struct DiscoveredPlugin {
    manifest: PluginManifest,
    is_user_dir: bool,
}

fn scan_enabled_plugin_manifests(cfg: Option<&KiteConfig>) -> Vec<DiscoveredPlugin> {
    let mut plugins = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    for (root_idx, root) in [user_plugin_dir(), data_plugin_dir()].into_iter().enumerate() {
        let is_user_dir = root_idx == 0;
        if !root.exists() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        let mut dir_plugins = Vec::new();
        for entry_res in entries {
            let Ok(entry) = entry_res else { continue };
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            let manifest_path = path.join("plugin.json");
            if !manifest_path.is_file() {
                continue;
            }
            let Ok(content) = fs::read_to_string(&manifest_path) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_str::<PluginManifest>(&content) else {
                continue;
            };
            if matches!(manifest.role.as_deref(), Some("ranking") | Some("input")) {
                continue;
            }
            let (enabled, _merged_cfg) =
                crate::config::effective_plugin_config(&manifest.id, &path, cfg);
            if !enabled || !seen_ids.insert(manifest.id.clone()) {
                continue;
            }
            dir_plugins.push(DiscoveredPlugin {
                manifest,
                is_user_dir,
            });
        }
        dir_plugins.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
        plugins.extend(dir_plugins);
    }
    plugins
}

fn manifest_icon_and_subtitle(manifest: &PluginManifest) -> (String, String) {
    let desc = manifest
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Plugin")
        .to_string();
    let icon = manifest
        .icon
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("application-x-addon")
        .to_string();
    (icon, desc)
}

pub fn discover_plugin_shortcuts(cfg: Option<&KiteConfig>) -> Vec<PluginShortcut> {
    scan_enabled_plugin_manifests(cfg)
        .into_iter()
        .filter_map(|dp| {
            let (prefix, prefix_from_config, shortcut, shortcut_from_config) =
                effective_plugin_shortcuts_for(&dp.manifest, cfg);
            if prefix.is_empty() && shortcut.is_empty() {
                return None;
            }
            let (icon, description) = manifest_icon_and_subtitle(&dp.manifest);
            Some(PluginShortcut {
                plugin_id: dp.manifest.id,
                plugin_name: dp.manifest.name,
                description,
                icon,
                glyph: dp.manifest.glyph.unwrap_or_else(|| "\u{f1b3}".to_string()),
                prefix,
                prefix_from_config,
                shortcut,
                shortcut_from_config,
                is_user_dir: dp.is_user_dir,
            })
        })
        .collect()
}

pub fn resolve_shortcut_tier<'a, F>(
    items: &'a [&'a PluginShortcut],
    is_from_config: F,
) -> Vec<&'a PluginShortcut>
where
    F: Fn(&PluginShortcut) -> bool,
{
    let Some(best_rank) = items
        .iter()
        .map(|s| (is_from_config(s), s.is_user_dir))
        .max()
    else {
        return Vec::new();
    };
    let mut winners: Vec<&PluginShortcut> = items
        .iter()
        .copied()
        .filter(|s| (is_from_config(s), s.is_user_dir) == best_rank)
        .collect();
    winners.sort_by(|a, b| a.plugin_id.cmp(&b.plugin_id));
    winners
}

pub fn match_plugin_prefix_full(
    shortcuts: &[PluginShortcut],
    text: &str,
) -> Option<PrefixMatchResult> {
    let trimmed = text.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    let mut best_len = 0usize;
    let mut best_prefix: Option<&str> = None;
    let mut matched: Vec<&PluginShortcut> = Vec::new();

    for item in shortcuts {
        if item.prefix.is_empty() || is_reserved_builtin_prefix(&item.prefix) {
            continue;
        }
        if trimmed.starts_with(item.prefix.as_str()) {
            let plen = item.prefix.len();
            if plen > best_len {
                best_len = plen;
                best_prefix = Some(item.prefix.as_str());
                matched.clear();
                matched.push(item);
            } else if plen == best_len {
                matched.push(item);
            }
        }
    }

    let prefix = best_prefix?;
    let query = trimmed[prefix.len()..].trim_start().to_string();
    let winners = resolve_shortcut_tier(&matched, |s| s.prefix_from_config);
    if winners.len() == 1 {
        Some(PrefixMatchResult::Single {
            plugin_id: winners[0].plugin_id.clone(),
            query,
        })
    } else {
        let candidates = winners
            .into_iter()
            .map(|s| ShortcutCandidate {
                plugin_id: s.plugin_id.clone(),
                plugin_name: if s.plugin_name.is_empty() {
                    s.plugin_id.clone()
                } else {
                    s.plugin_name.clone()
                },
                description: s.description.clone(),
                icon: s.icon.clone(),
                glyph: if s.glyph.is_empty() {
                    "\u{f1b3}".to_string()
                } else {
                    s.glyph.clone()
                },
                from_config: s.prefix_from_config,
            })
            .collect();
        Some(PrefixMatchResult::Conflict {
            prefix: prefix.to_string(),
            query,
            candidates,
        })
    }
}

pub fn match_plugin_prefix(shortcuts: &[PluginShortcut], text: &str) -> Option<(String, String)> {
    match match_plugin_prefix_full(shortcuts, text)? {
        PrefixMatchResult::Single { plugin_id, query } => Some((plugin_id, query)),
        PrefixMatchResult::Conflict { .. } => None,
    }
}

pub fn detect_plugin_shortcut_conflicts(shortcuts: &[PluginShortcut]) -> Vec<ShortcutConflict> {
    use std::collections::BTreeMap;
    let mut by_prefix: BTreeMap<String, Vec<&PluginShortcut>> = BTreeMap::new();
    let mut by_keybind: BTreeMap<String, Vec<&PluginShortcut>> = BTreeMap::new();
    for s in shortcuts {
        if !s.prefix.is_empty() {
            by_prefix.entry(s.prefix.clone()).or_default().push(s);
        }
        if !s.shortcut.is_empty() {
            by_keybind.entry(s.shortcut.clone()).or_default().push(s);
        }
    }

    let mut conflicts = Vec::new();
    for (trigger, group) in by_prefix {
        if group.len() > 1 {
            let winners = resolve_shortcut_tier(&group, |s| s.prefix_from_config);
            let all_plugins: Vec<String> = group.iter().map(|s| s.plugin_id.clone()).collect();
            let tied_plugins: Vec<String> = winners.iter().map(|s| s.plugin_id.clone()).collect();
            let resolved_by = (winners.len() == 1).then(|| winners[0].plugin_id.clone());
            conflicts.push(ShortcutConflict {
                kind: "prefix",
                trigger,
                tied_plugins,
                all_plugins,
                resolved_by,
            });
        }
    }
    for (trigger, group) in by_keybind {
        if group.len() > 1 {
            let winners = resolve_shortcut_tier(&group, |s| s.shortcut_from_config);
            let all_plugins: Vec<String> = group.iter().map(|s| s.plugin_id.clone()).collect();
            let tied_plugins: Vec<String> = winners.iter().map(|s| s.plugin_id.clone()).collect();
            let resolved_by = (winners.len() == 1).then(|| winners[0].plugin_id.clone());
            conflicts.push(ShortcutConflict {
                kind: "shortcut",
                trigger,
                tied_plugins,
                all_plugins,
                resolved_by,
            });
        }
    }
    conflicts
}

pub fn plugin_type_slug(supports_inline: bool) -> &'static str {
    if supports_inline {
        "command+inline"
    } else {
        "command"
    }
}

pub fn plugin_type_label(supports_inline: bool) -> &'static str {
    if supports_inline {
        "Command + Inline"
    } else {
        "Command"
    }
}

pub fn discover_inline_providers(cfg: Option<&KiteConfig>) -> Vec<InlineProvider> {
    if cfg.is_some_and(|c| !c.search.inline.enabled) {
        return Vec::new();
    }
    let pinned_provider = cfg
        .map(|c| c.search.inline.provider.trim())
        .filter(|s| !s.is_empty());
    let order_list = cfg.map(|c| c.search.inline.priority.as_slice()).unwrap_or(&[]);

    let mut providers: Vec<InlineProvider> = scan_enabled_plugin_manifests(cfg)
        .into_iter()
        .filter_map(|dp| {
            if let Some(pin) = pinned_provider {
                if dp.manifest.id != pin {
                    return None;
                }
            }
            let entry = cfg.and_then(|c| c.plugins.get(&dp.manifest.id));
            let inline_spec = dp.manifest.inline?;
            let cfg_inline = entry.and_then(|e| e.inline);
            let enabled = cfg_inline.unwrap_or(inline_spec.enabled);
            if !enabled || inline_spec.triggers.is_empty() {
                return None;
            }
            let cfg_prio = entry.and_then(|e| e.inline_priority);
            let priority = cfg_prio.unwrap_or(inline_spec.priority);
            Some(InlineProvider {
                plugin_id: dp.manifest.id,
                plugin_name: dp.manifest.name,
                role: dp.manifest.role.unwrap_or_else(|| "command".to_string()),
                priority,
                priority_from_config: cfg_prio.is_some(),
                is_user_dir: dp.is_user_dir,
                min_chars: inline_spec.min_chars.clamp(1, 64),
                debounce_ms: inline_spec.debounce_ms.clamp(0, 1000),
                triggers: inline_spec.triggers,
            })
        })
        .collect();

    let order_index = |id: &str| order_list.iter().position(|item| item == id);
    providers.sort_by(|a, b| {
        let ord_cmp = match (order_index(&a.plugin_id), order_index(&b.plugin_id)) {
            (Some(ia), Some(ib)) => ia.cmp(&ib),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        };
        ord_cmp
            .then_with(|| b.priority.cmp(&a.priority))
            .then_with(|| b.priority_from_config.cmp(&a.priority_from_config))
            .then_with(|| b.is_user_dir.cmp(&a.is_user_dir))
            .then_with(|| a.plugin_id.cmp(&b.plugin_id))
    });
    providers
}

pub fn match_inline_providers<'a>(
    providers: &'a [InlineProvider],
    query: &str,
) -> Vec<&'a InlineProvider> {
    let trimmed = query.trim();
    if trimmed.is_empty() || trimmed.starts_with('?') || trimmed.starts_with("plugin:") {
        return Vec::new();
    }
    let char_count = trimmed.chars().count();
    providers
        .iter()
        .filter(|p| char_count >= p.min_chars && p.triggers.matches(trimmed))
        .collect()
}

pub fn min_inline_debounce_ms(providers: &[&InlineProvider]) -> i32 {
    providers
        .iter()
        .map(|p| p.debounce_ms)
        .min()
        .unwrap_or(50)
        .clamp(0, 1000)
}

pub fn discover_external_plugins(cfg: Option<&KiteConfig>) -> Vec<CommandItem> {
    scan_enabled_plugin_manifests(cfg)
        .into_iter()
        .map(|dp| {
            let manifest = dp.manifest;
            let (prefix, _, shortcut, _) = effective_plugin_shortcuts_for(&manifest, cfg);
            let mut shortcut_hints = Vec::new();
            if !prefix.is_empty() {
                shortcut_hints.push(prefix);
            }
            if !shortcut.is_empty() {
                shortcut_hints.push(shortcut);
            }
            let (icon, default_sub) = manifest_icon_and_subtitle(&manifest);
            let subtitle = if shortcut_hints.is_empty() {
                default_sub
            } else if default_sub == "Plugin" {
                format!("Plugin · {}", shortcut_hints.join(" / "))
            } else {
                format!("{} · {}", default_sub, shortcut_hints.join(" / "))
            };
            let keywords = manifest_keywords_text(manifest.keywords.as_ref(), &manifest.name);

            CommandItem {
                id: format!("plugin:{}", manifest.id),
                title: manifest.name,
                subtitle,
                icon,
                glyph: manifest.glyph.unwrap_or_else(|| "\u{f1b3}".to_string()),
                keywords,
                action_type: "plugin".into(),
                action_value: manifest.id,
            }
        })
        .collect()
}

pub fn get_builtin_commands() -> Vec<CommandItem> {
    get_all_commands(None)
}

pub fn get_all_commands(cfg: Option<&KiteConfig>) -> Vec<CommandItem> {
    let mut cmds = vec![
        CommandItem {
            id: "cmd:clipboard".into(),
            title: "Clipboard history".into(),
            subtitle: "View and paste recent clipboard items".into(),
            icon: "edit-paste".into(),
            glyph: "\u{f0ea}".into(),
            keywords: "clipboard copy paste history text clips".into(),
            action_type: "mode".into(),
            action_value: "clipboard".into(),
        },
        CommandItem {
            id: "cmd:windows".into(),
            title: "Switch windows".into(),
            subtitle: "Focus an open window".into(),
            icon: "preferences-system-windows".into(),
            glyph: "\u{f24d}".into(),
            keywords: "windows switch task focus app".into(),
            action_type: "mode".into(),
            action_value: "windows".into(),
        },
        CommandItem {
            id: "cmd:emoji".into(),
            title: "Emoji".into(),
            subtitle: "Search symbols and emoji".into(),
            icon: "face-smile".into(),
            glyph: "\u{f118}".into(),
            keywords: "emoji smile emoticons symbols characters".into(),
            action_type: "mode".into(),
            action_value: "emoji".into(),
        },
        CommandItem {
            id: "cmd:files".into(),
            title: "Files".into(),
            subtitle: "Browse your home folder".into(),
            icon: "system-file-manager".into(),
            glyph: "\u{f07b}".into(),
            keywords: "files folder browse documents home".into(),
            action_type: "mode".into(),
            action_value: "files".into(),
        },
        CommandItem {
            id: "cmd:web".into(),
            title: "Search web".into(),
            subtitle: "Google autocomplete · Ctrl+L".into(),
            icon: "web-browser".into(),
            glyph: "\u{f1a0}".into(),
            keywords: "web search google internet online".into(),
            action_type: "mode".into(),
            action_value: "web".into(),
        },
        CommandItem {
            id: "cmd:marketplace".into(),
            title: "Plugin marketplace".into(),
            subtitle: "Browse and manage trusted plugins".into(),
            icon: "application-x-addon".into(),
            glyph: "\u{f1b3}".into(),
            keywords: "plugins extensions marketplace addons install update".into(),
            action_type: "marketplace".into(),
            action_value: "marketplace".into(),
        },
    ];

    cmds.extend(discover_external_plugins(cfg));
    cmds
}

pub fn export_ex_commands(cfg: &KiteConfig) -> serde_json::Value {
    let items: Vec<serde_json::Value> = get_all_commands(Some(cfg))
        .into_iter()
        .map(|c| {
            serde_json::json!({
                "id": c.id,
                "title": c.title,
                "subtitle": c.subtitle,
                "keywords": c.keywords,
                "action_type": c.action_type,
                "action_value": c.action_value,
            })
        })
        .collect();
    serde_json::Value::Array(items)
}

pub fn command_to_result_item(cmd: &CommandItem, is_fav: bool) -> ResultItem {
    ResultItem {
        id: cmd.id.clone(),
        title: cmd.title.clone(),
        subtitle: cmd.subtitle.clone(),
        icon: cmd.icon.clone(),
        glyph: cmd.glyph.clone(),
        keywords: cmd.keywords.clone(),
        expression: String::new(),
        type_label: "Plugin".to_string(),
        action_type: cmd.action_type.clone(),
        action_value: cmd.action_value.clone(),
        is_favorite: is_fav,
        is_header: false,
        push: false,
        preview: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_plugin_api_dir_from_plugin_ancestor() {
        let tmp_root = std::env::temp_dir().join("kite-test-plugin-api-res");
        let plugin_dir = tmp_root.join("plugins").join("demo");
        let _ = fs::create_dir_all(&plugin_dir);
        let api_file = tmp_root.join("plugin_api.py");
        fs::write(&api_file, "API_VERSION = 2\n").unwrap();

        let resolved = resolve_plugin_api_dir(Some(&plugin_dir));
        let _ = fs::remove_dir_all(&tmp_root);
        assert_eq!(resolved, Some(tmp_root));
    }

    #[test]
    fn test_plugin_shortcut_resolution_and_prefix_matching() {
        let manifest: PluginManifest = serde_json::from_str(
            r#"{
                "id": "demo-notes",
                "name": "Notes",
                "description": "Quick notes",
                "prefix": "!",
                "shortcut": "Alt+n"
            }"#,
        )
        .unwrap();

        let (p_default, p_cfg_d, s_default, s_cfg_d) = effective_plugin_shortcuts_for(&manifest, None);
        assert_eq!(p_default, "!");
        assert!(!p_cfg_d);
        assert_eq!(s_default, "alt+n");
        assert!(!s_cfg_d);

        let mut cfg = KiteConfig::default();
        cfg.plugins.insert(
            "demo-notes".to_string(),
            crate::config::PluginEntry {
                enabled: Some(true),
                prefix: Some(">".to_string()),
                shortcut: Some("Ctrl+Shift+N".to_string()),
                inline: None,
                inline_priority: None,
                config: serde_json::Value::Null,
            },
        );
        let (p_ovr, p_cfg_o, s_ovr, s_cfg_o) = effective_plugin_shortcuts_for(&manifest, Some(&cfg));
        assert_eq!(p_ovr, ">");
        assert!(p_cfg_o);
        assert_eq!(s_ovr, "ctrl+shift+n");
        assert!(s_cfg_o);

        let single_list = vec![PluginShortcut {
            plugin_id: "demo-notes".to_string(),
            plugin_name: "Notes".to_string(),
            description: "Quick notes".to_string(),
            icon: String::new(),
            glyph: String::new(),
            prefix: ">".to_string(),
            prefix_from_config: true,
            shortcut: s_ovr,
            shortcut_from_config: true,
            is_user_dir: false,
        }];
        assert_eq!(
            match_plugin_prefix(&single_list, "  > todo item"),
            Some(("demo-notes".to_string(), "todo item".to_string()))
        );
        assert_eq!(match_plugin_prefix(&single_list, "todo item"), None);

        // Two plugins claiming the same prefix at equal priority -> returns Conflict chooser
        let tied = vec![
            PluginShortcut {
                plugin_id: "calc-a".to_string(),
                plugin_name: "Calc A".to_string(),
                description: "Math A".to_string(),
                icon: String::new(),
                glyph: String::new(),
                prefix: "=".to_string(),
                prefix_from_config: false,
                shortcut: "alt+c".to_string(),
                shortcut_from_config: false,
                is_user_dir: false,
            },
            PluginShortcut {
                plugin_id: "calc-b".to_string(),
                plugin_name: "Calc B".to_string(),
                description: "Math B".to_string(),
                icon: String::new(),
                glyph: String::new(),
                prefix: "=".to_string(),
                prefix_from_config: false,
                shortcut: "alt+c".to_string(),
                shortcut_from_config: false,
                is_user_dir: false,
            },
        ];
        match match_plugin_prefix_full(&tied, "= 2+2") {
            Some(PrefixMatchResult::Conflict { prefix, query, candidates }) => {
                assert_eq!(prefix, "=");
                assert_eq!(query, "2+2");
                assert_eq!(candidates.len(), 2);
                assert_eq!(candidates[0].plugin_id, "calc-a");
                assert_eq!(candidates[1].plugin_id, "calc-b");
            }
            other => panic!("Expected Conflict, got {:?}", other),
        }
        assert_eq!(detect_plugin_shortcut_conflicts(&tied).len(), 2);

        // Giving calc-b an explicit config.yaml override resolves the conflict cleanly to calc-b
        let mut resolved = tied.clone();
        resolved[1].prefix_from_config = true;
        assert_eq!(
            match_plugin_prefix_full(&resolved, "=2+2"),
            Some(PrefixMatchResult::Single {
                plugin_id: "calc-b".to_string(),
                query: "2+2".to_string(),
            })
        );

        // Built-in cmd:math is removed when calculator plugin is not installed
        let cmds = get_all_commands(Some(&KiteConfig::default()));
        assert!(!cmds.iter().any(|c| c.id == "cmd:math"));
    }

    #[test]
    fn test_inline_provider_triggers_and_priority() {
        let manifest: PluginManifest = serde_json::from_str(
            r#"{
                "id": "calc-inline",
                "name": "Calc Inline",
                "role": "inline",
                "inline": {
                    "enabled": true,
                    "priority": 100,
                    "min_chars": 2,
                    "debounce_ms": 35,
                    "triggers": {
                        "contains_any": ["+", "*", "$"],
                        "keywords": ["usd", " in "],
                        "digit_with_any": ["to"]
                    }
                }
            }"#,
        )
        .unwrap();
        let spec = manifest.inline.clone().unwrap();
        assert!(spec.triggers.matches("10$"));
        assert!(spec.triggers.matches("25 * 4"));
        assert!(spec.triggers.matches("100 usd in inr"));
        assert!(spec.triggers.matches("5 km to mi"));
        // Normal app queries must NOT wake inline plugins
        assert!(!spec.triggers.matches("firefox"));
        assert!(!spec.triggers.matches("terminal"));
        assert!(!spec.triggers.matches("discord"));

        let mut p1 = InlineProvider {
            plugin_id: "calc-a".to_string(),
            plugin_name: "Calc A".to_string(),
            role: "stage".to_string(),
            priority: 100,
            priority_from_config: false,
            is_user_dir: false,
            min_chars: 2,
            debounce_ms: 40,
            triggers: spec.triggers.clone(),
        };
        let mut p2 = p1.clone();
        p2.plugin_id = "calc-b".to_string();
        p2.priority = 120;
        p2.priority_from_config = true;

        let list = vec![p2, p1.clone()];
        let matched = match_inline_providers(&list, "10$ in inr");
        assert_eq!(matched.len(), 2);
        assert_eq!(matched[0].plugin_id, "calc-b");
        assert_eq!(matched[1].plugin_id, "calc-a");
        assert_eq!(min_inline_debounce_ms(&matched), 40);
        // Empty triggers never match everything
        p1.triggers = InlineTriggers::default();
        assert!(!p1.triggers.matches("10$"));
    }
}
