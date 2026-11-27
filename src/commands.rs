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

#[derive(Debug, Clone, serde::Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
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

#[derive(Debug, Clone)]
pub struct InputPluginSpec {
    pub id: String,
    pub package_dir: PathBuf,
    pub command: Option<Vec<String>>,
    pub config: serde_json::Value,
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

pub fn discover_external_plugins(cfg: Option<&KiteConfig>) -> Vec<CommandItem> {
    let mut plugins = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    let roots = vec![user_plugin_dir(), data_plugin_dir()];
    for root in roots {
        if !root.exists() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&root) {
            for entry_res in entries {
                let Ok(entry) = entry_res else { continue };
                let path = entry.path();
                let manifest_path = path.join("plugin.json");
                if !manifest_path.is_file() {
                    continue;
                }
                if let Ok(content) = fs::read_to_string(&manifest_path) {
                    if let Ok(manifest) = serde_json::from_str::<PluginManifest>(&content) {
                        if matches!(manifest.role.as_deref(), Some("ranking") | Some("input")) {
                            continue;
                        }
                        let (enabled, _merged_cfg) =
                            crate::config::effective_plugin_config(&manifest.id, &path, cfg);
                        if !enabled {
                            continue;
                        }
                        if seen_ids.contains(&manifest.id) {
                            continue;
                        }
                        seen_ids.insert(manifest.id.clone());

                        let (icon, subtitle, keywords) = match manifest.id.as_str() {
                            "calculator" => (
                                "accessories-calculator".to_string(),
                                "Or type math directly in search".to_string(),
                                "calculator math numbers calculate units convert currency dates".to_string(),
                            ),
                            "hyprland-wallpapers" => (
                                "preferences-desktop-wallpaper".to_string(),
                                "Plugin".to_string(),
                                format!("{} plugin addon extension", manifest.name.to_lowercase()),
                            ),
                            "gopass" => (
                                "dialog-password".to_string(),
                                "Plugin".to_string(),
                                format!("{} plugin addon extension", manifest.name.to_lowercase()),
                            ),
                            _ => (
                                "application-x-addon".to_string(),
                                "Plugin".to_string(),
                                format!("{} plugin addon extension", manifest.name.to_lowercase()),
                            ),
                        };

                        plugins.push(CommandItem {
                            id: format!("plugin:{}", manifest.id),
                            title: manifest.name.clone(),
                            subtitle,
                            icon,
                            glyph: manifest.glyph.unwrap_or_else(|| "\u{f1b3}".to_string()),
                            keywords,
                            action_type: "plugin".into(),
                            action_value: manifest.id,
                        });
                    }
                }
            }
        }
    }

    plugins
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
            id: "cmd:math".into(),
            title: "Calculator".into(),
            subtitle: "Or type math directly in search".into(),
            icon: "accessories-calculator".into(),
            glyph: "\u{f1ec}".into(),
            keywords: "calculator math numbers calculate units convert".into(),
            action_type: "mode".into(),
            action_value: "math".into(),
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

    let ext_plugins = discover_external_plugins(cfg);
    if ext_plugins.iter().any(|p| p.action_value == "calculator") {
        cmds.retain(|c| c.id != "cmd:math");
    }
    cmds.extend(ext_plugins);
    cmds
}

pub fn discover_input_plugin(cfg: Option<&KiteConfig>) -> Option<InputPluginSpec> {
    let roots = vec![user_plugin_dir(), data_plugin_dir()];
    for root in roots {
        if !root.exists() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry_res in entries {
            let Ok(entry) = entry_res else { continue };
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
            if manifest.role.as_deref() != Some("input") {
                continue;
            }
            let (enabled, merged_cfg) =
                crate::config::effective_plugin_config(&manifest.id, &path, cfg);
            if !enabled {
                continue;
            }
            return Some(InputPluginSpec {
                id: manifest.id,
                package_dir: path,
                command: manifest.command,
                config: merged_cfg,
            });
        }
    }
    None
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
}
